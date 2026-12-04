//! Memory backend for an SPI RAM device using the common `0x03` read and
//! `0x02` write commands and a 16-bit byte address.

use crate::calendar::{Calendar32k, CalendarValueType, Label};
use crate::memory::{Memory, MemoryError};
use core::cell::RefCell;
use core::marker::PhantomData;
use embedded_hal::spi::{Operation, SpiDevice};
use nineto5_core::{U14, U14_MAX, U7, U7_MAX};

const READ_COMMAND: u8 = 0x03;
const WORD_BYTES: usize = 2;

/// `Memory` with cached calendar tables and SPI-backed RAM, using the standard
/// read/write command protocol (`0x03`/`0x02`) and a 16-bit byte address.
///
/// [`Self::load`] reads the type descriptors, spans, label addresses, and entry
/// address from the full calendar image already stored on the device. The SPI
/// device is held in a `RefCell` because `Memory` has read methods taking
/// `&self` while `SpiDevice` transactions are mutable.
pub struct SpiMemory<
    SPI,
    const TYPE_CAPACITY: usize = { Calendar32k::TYPE_CAPACITY },
    const LABEL_CAPACITY: usize = { Calendar32k::LABEL_CAPACITY },
    const PROGRAM_CAPACITY: usize = { Calendar32k::PROGRAM_CAPACITY },
    const RAM_CAPACITY: usize = { Calendar32k::RAM_CAPACITY },
> {
    spi: RefCell<SPI>,
    start_address: U14,
    types: [CalendarValueType; TYPE_CAPACITY],
    type_spans: [U14; TYPE_CAPACITY],
    labels: [U14; LABEL_CAPACITY],
    label_kinds: [U14; LABEL_CAPACITY],
}

/// SPI-backed [`Memory`] implementation that keeps no calendar image or RAM
/// contents in local memory.
///
/// Type descriptors, type spans, label addresses, and the entry label are read
/// from the image whenever requested. This trades additional SPI transactions
/// for a small runtime footprint. The image uses the same layout and protocol
/// as [`SpiMemory`].
pub struct SpiZeroMemory<
    SPI,
    const TYPE_CAPACITY: usize = { Calendar32k::TYPE_CAPACITY },
    const LABEL_CAPACITY: usize = { Calendar32k::LABEL_CAPACITY },
    const PROGRAM_CAPACITY: usize = { Calendar32k::PROGRAM_CAPACITY },
    const RAM_CAPACITY: usize = { Calendar32k::RAM_CAPACITY },
> {
    spi: RefCell<SPI>,
    capacities: PhantomData<
        fn() -> (
            [(); TYPE_CAPACITY],
            [(); LABEL_CAPACITY],
            [(); PROGRAM_CAPACITY],
            [(); RAM_CAPACITY],
        ),
    >,
}

impl<
        SPI,
        const TYPE_CAPACITY: usize,
        const LABEL_CAPACITY: usize,
        const PROGRAM_CAPACITY: usize,
        const RAM_CAPACITY: usize,
    > SpiZeroMemory<SPI, TYPE_CAPACITY, LABEL_CAPACITY, PROGRAM_CAPACITY, RAM_CAPACITY>
where
    SPI: SpiDevice<u8>,
{
    const TYPES_START: usize = 0;
    const TYPE_SPANS_START: usize = TYPE_CAPACITY;
    const LABELS_START: usize = 2 * TYPE_CAPACITY;
    const LABEL_KINDS_START: usize = Self::LABELS_START + LABEL_CAPACITY;
    const PROGRAM_START: usize = 2 * TYPE_CAPACITY + 2 * LABEL_CAPACITY;
    const METADATA_START: usize = Self::PROGRAM_START + PROGRAM_CAPACITY;
    const RAM_START: usize = (Self::METADATA_START + Calendar32k::METADATA_WORDS) * WORD_BYTES;

    /// Create a runtime view over an already populated SPI calendar image.
    /// This does not read or cache any part of the image.
    pub fn new(spi: SPI) -> Self {
        Self {
            spi: RefCell::new(spi),
            capacities: PhantomData,
        }
    }

    /// Recover the underlying SPI device.
    pub fn into_inner(self) -> SPI {
        self.spi.into_inner()
    }

    fn program_end() -> usize {
        Self::PROGRAM_START + PROGRAM_CAPACITY
    }

    fn byte_address(index: U14) -> Result<u16, MemoryError> {
        if usize::from(index) > usize::from(U14_MAX) {
            return Err(MemoryError::OutOfRange);
        }
        u16::try_from(usize::from(index) * WORD_BYTES).map_err(|_| MemoryError::OutOfRange)
    }

    fn read_bytes(&self, address: u16, bytes: &mut [u8]) -> Result<(), MemoryError> {
        let header = [READ_COMMAND, (address >> 8) as u8, address as u8];
        self.spi
            .borrow_mut()
            .transaction(&mut [Operation::Write(&header), Operation::Read(bytes)])
            .map_err(|_| MemoryError::Unavailable)
    }

    fn write_bytes(&self, address: u16, bytes: &[u8]) -> Result<(), MemoryError> {
        let header = [0x02, (address >> 8) as u8, address as u8];
        self.spi
            .borrow_mut()
            .transaction(&mut [Operation::Write(&header), Operation::Write(bytes)])
            .map_err(|_| MemoryError::Unavailable)
    }

    fn ram_byte_address(address: U14) -> Result<u16, MemoryError> {
        let offset = usize::from(address);
        if offset >= RAM_CAPACITY {
            return Err(MemoryError::OutOfRange);
        }
        u16::try_from(
            Self::RAM_START
                .checked_add(offset)
                .ok_or(MemoryError::OutOfRange)?,
        )
        .map_err(|_| MemoryError::OutOfRange)
    }

    fn ram_range_address(start: U14, len: usize) -> Result<Option<u16>, MemoryError> {
        let start = usize::from(start);
        let end = start.checked_add(len).ok_or(MemoryError::OutOfRange)?;
        if end > RAM_CAPACITY {
            return Err(MemoryError::OutOfRange);
        }
        if len == 0 {
            return Ok(None);
        }
        let address =
            Self::ram_byte_address(start.try_into().map_err(|_| MemoryError::OutOfRange)?)?;
        let last_address = Self::RAM_START
            .checked_add(end - 1)
            .ok_or(MemoryError::OutOfRange)?;
        u16::try_from(last_address).map_err(|_| MemoryError::OutOfRange)?;
        Ok(Some(address))
    }

    fn read_image_word(&self, index: usize) -> Result<U14, MemoryError> {
        let index = U14::try_from(index).map_err(|_| MemoryError::OutOfRange)?;
        let address = Self::byte_address(index)?;
        let mut bytes = [0; WORD_BYTES];
        self.read_bytes(address, &mut bytes)?;
        Ok(U14::from(u16::from_le_bytes(bytes)) & U14_MAX)
    }
}

impl<
        SPI,
        const TYPE_CAPACITY: usize,
        const LABEL_CAPACITY: usize,
        const PROGRAM_CAPACITY: usize,
        const RAM_CAPACITY: usize,
    > Memory for SpiZeroMemory<SPI, TYPE_CAPACITY, LABEL_CAPACITY, PROGRAM_CAPACITY, RAM_CAPACITY>
where
    SPI: SpiDevice<u8>,
{
    fn read_ram_byte(&self, address: U14) -> Result<U7, MemoryError> {
        let address = Self::ram_byte_address(address)?;
        let mut byte = [0];
        self.read_bytes(address, &mut byte)?;
        Ok(byte[0] & U7_MAX)
    }
    fn write_ram_byte(&mut self, address: U14, value: U7) -> Result<(), MemoryError> {
        let address = Self::ram_byte_address(address)?;
        self.write_bytes(address, &[value & U7_MAX])
    }
    fn read_ram_bytes(&self, start: U14, output: &mut [U7]) -> Result<(), MemoryError> {
        if let Some(address) = Self::ram_range_address(start, output.len())? {
            self.read_bytes(address, output)?;
        }
        Ok(())
    }
    fn write_ram_bytes(&mut self, start: U14, values: &[U7]) -> Result<(), MemoryError> {
        if let Some(address) = Self::ram_range_address(start, values.len())? {
            self.write_bytes(address, values)?;
        }
        Ok(())
    }
    fn start_address(&self) -> U14 {
        // The Memory API currently cannot return an error for this accessor.
        // A failed read therefore falls back to address zero.
        self.read_image_word(Self::METADATA_START).unwrap_or(0)
    }

    fn stack_pointer_start(&self) -> U14 {
        RAM_CAPACITY.min(usize::from(U14_MAX)) as U14
    }

    fn get_type(&self, index: U14) -> Result<CalendarValueType, MemoryError> {
        let index = usize::from(index);
        if index >= TYPE_CAPACITY {
            return Err(MemoryError::OutOfRange);
        }
        CalendarValueType::from_word(self.read_image_word(Self::TYPES_START + index)?)
            .ok_or(MemoryError::OutOfRange)
    }

    fn get_type_span(&self, index: U14) -> Result<U14, MemoryError> {
        let index = usize::from(index);
        if index >= TYPE_CAPACITY {
            return Err(MemoryError::OutOfRange);
        }
        self.read_image_word(Self::TYPE_SPANS_START + index)
    }

    fn get_label(&self, index: U14) -> Result<Label, MemoryError> {
        let index = usize::from(index);
        if index >= LABEL_CAPACITY {
            return Err(MemoryError::OutOfRange);
        }
        let day = self.read_image_word(Self::LABELS_START + index)?;
        let kind = self.read_image_word(Self::LABEL_KINDS_START + index)? as u8;
        if self.get_type(kind.into()).ok() == Some(CalendarValueType::Label)
            && usize::from(day) >= Self::program_end()
        {
            return Err(MemoryError::OutOfRange);
        }
        if self.get_type(kind.into()).ok() != Some(CalendarValueType::Label)
            && self.read_ram_byte(day)? != kind
        {
            return Err(MemoryError::OutOfRange);
        }
        Ok(Label { day, kind })
    }

    fn read_rom_word(&self, index: U14) -> Result<U14, MemoryError> {
        let address = usize::from(index);
        if !(Self::PROGRAM_START..Self::program_end()).contains(&address) {
            return Err(MemoryError::OutOfRange);
        }
        self.read_image_word(usize::from(index))
    }
}

impl<
        SPI,
        const TYPE_CAPACITY: usize,
        const LABEL_CAPACITY: usize,
        const PROGRAM_CAPACITY: usize,
        const RAM_CAPACITY: usize,
    > SpiMemory<SPI, TYPE_CAPACITY, LABEL_CAPACITY, PROGRAM_CAPACITY, RAM_CAPACITY>
where
    SPI: SpiDevice<u8>,
{
    const TYPES_START: usize = 0;
    const TYPE_SPANS_START: usize = TYPE_CAPACITY;
    const LABELS_START: usize = 2 * TYPE_CAPACITY;
    const LABEL_KINDS_START: usize = Self::LABELS_START + LABEL_CAPACITY;
    const PROGRAM_START: usize = 2 * TYPE_CAPACITY + 2 * LABEL_CAPACITY;
    const METADATA_START: usize = Self::PROGRAM_START + PROGRAM_CAPACITY;
    const RAM_START: usize = (Self::METADATA_START + Calendar32k::METADATA_WORDS) * WORD_BYTES;

    /// Read calendar metadata from an SPI RAM image and prepare a runtime view.
    ///
    /// The device must contain the fixed type and label tables and the
    /// configured program, with each U14 word stored little-endian at byte
    /// address `word_index * 2`.
    pub fn load(spi: SPI) -> Result<Self, MemoryError> {
        let mut memory = Self {
            spi: RefCell::new(spi),
            start_address: 0,
            types: [CalendarValueType::Label; TYPE_CAPACITY],
            type_spans: [0; TYPE_CAPACITY],
            labels: [0; LABEL_CAPACITY],
            label_kinds: [0; LABEL_CAPACITY],
        };

        for offset in 0..TYPE_CAPACITY {
            let word = memory.read_image_word((Self::TYPES_START + offset) as U14)?;
            memory.types[offset] =
                CalendarValueType::from_word(word).ok_or(MemoryError::OutOfRange)?;
        }
        for offset in 0..TYPE_CAPACITY {
            memory.type_spans[offset] =
                memory.read_image_word((Self::TYPE_SPANS_START + offset) as U14)?;
        }
        for offset in 0..LABEL_CAPACITY {
            memory.labels[offset] = memory.read_image_word((Self::LABELS_START + offset) as U14)?;
            memory.label_kinds[offset] =
                memory.read_image_word((Self::LABEL_KINDS_START + offset) as U14)?;
        }
        memory.start_address = memory.read_image_word(Self::METADATA_START as U14)?;
        Ok(memory)
    }

    /// Recover the underlying SPI device.
    pub fn into_inner(self) -> SPI {
        self.spi.into_inner()
    }

    fn byte_address(index: U14) -> Result<u16, MemoryError> {
        let index = usize::from(index);
        if index > usize::from(U14_MAX) {
            return Err(MemoryError::OutOfRange);
        }
        let offset = index * WORD_BYTES;
        u16::try_from(offset).map_err(|_| MemoryError::OutOfRange)
    }

    fn program_end() -> usize {
        Self::PROGRAM_START + PROGRAM_CAPACITY
    }

    fn read_image_word(&self, index: U14) -> Result<U14, MemoryError> {
        let address = Self::byte_address(index)?;
        let mut bytes = [0; WORD_BYTES];
        self.read_bytes(address, &mut bytes)?;
        Ok(U14::from(u16::from_le_bytes(bytes)) & U14_MAX)
    }

    fn read_bytes(&self, address: u16, bytes: &mut [u8]) -> Result<(), MemoryError> {
        let header = [READ_COMMAND, (address >> 8) as u8, address as u8];
        let mut spi = self.spi.borrow_mut();
        spi.transaction(&mut [Operation::Write(&header), Operation::Read(bytes)])
            .map_err(|_| MemoryError::Unavailable)
    }

    fn write_bytes(&self, address: u16, bytes: &[u8]) -> Result<(), MemoryError> {
        let header = [0x02, (address >> 8) as u8, address as u8];
        self.spi
            .borrow_mut()
            .transaction(&mut [Operation::Write(&header), Operation::Write(bytes)])
            .map_err(|_| MemoryError::Unavailable)
    }

    fn ram_byte_address(address: U14) -> Result<u16, MemoryError> {
        let offset = usize::from(address);
        if offset >= RAM_CAPACITY {
            return Err(MemoryError::OutOfRange);
        }
        u16::try_from(
            Self::RAM_START
                .checked_add(offset)
                .ok_or(MemoryError::OutOfRange)?,
        )
        .map_err(|_| MemoryError::OutOfRange)
    }

    fn ram_range_address(start: U14, len: usize) -> Result<Option<u16>, MemoryError> {
        let start = usize::from(start);
        let end = start.checked_add(len).ok_or(MemoryError::OutOfRange)?;
        if end > RAM_CAPACITY {
            return Err(MemoryError::OutOfRange);
        }
        if len == 0 {
            return Ok(None);
        }
        let address =
            Self::ram_byte_address(start.try_into().map_err(|_| MemoryError::OutOfRange)?)?;
        let last_address = Self::RAM_START
            .checked_add(end - 1)
            .ok_or(MemoryError::OutOfRange)?;
        u16::try_from(last_address).map_err(|_| MemoryError::OutOfRange)?;
        Ok(Some(address))
    }
}

impl<
        SPI,
        const TYPE_CAPACITY: usize,
        const LABEL_CAPACITY: usize,
        const PROGRAM_CAPACITY: usize,
        const RAM_CAPACITY: usize,
    > Memory for SpiMemory<SPI, TYPE_CAPACITY, LABEL_CAPACITY, PROGRAM_CAPACITY, RAM_CAPACITY>
where
    SPI: SpiDevice<u8>,
{
    fn read_ram_byte(&self, address: U14) -> Result<U7, MemoryError> {
        let address = Self::ram_byte_address(address)?;
        let mut byte = [0];
        self.read_bytes(address, &mut byte)?;
        Ok(byte[0] & U7_MAX)
    }
    fn write_ram_byte(&mut self, address: U14, value: U7) -> Result<(), MemoryError> {
        let address = Self::ram_byte_address(address)?;
        self.write_bytes(address, &[value & U7_MAX])
    }
    fn read_ram_bytes(&self, start: U14, output: &mut [U7]) -> Result<(), MemoryError> {
        if let Some(address) = Self::ram_range_address(start, output.len())? {
            self.read_bytes(address, output)?;
        }
        Ok(())
    }
    fn write_ram_bytes(&mut self, start: U14, values: &[U7]) -> Result<(), MemoryError> {
        if let Some(address) = Self::ram_range_address(start, values.len())? {
            self.write_bytes(address, values)?;
        }
        Ok(())
    }
    fn start_address(&self) -> U14 {
        self.start_address
    }

    fn stack_pointer_start(&self) -> U14 {
        RAM_CAPACITY.min(usize::from(U14_MAX)) as U14
    }

    fn get_type(&self, index: U14) -> Result<CalendarValueType, MemoryError> {
        self.types
            .get(usize::from(index))
            .copied()
            .ok_or(MemoryError::OutOfRange)
    }

    fn get_type_span(&self, index: U14) -> Result<U14, MemoryError> {
        self.type_spans
            .get(usize::from(index))
            .copied()
            .ok_or(MemoryError::OutOfRange)
    }

    fn get_label(&self, index: U14) -> Result<Label, MemoryError> {
        let day = *self
            .labels
            .get(usize::from(index))
            .ok_or(MemoryError::OutOfRange)?;
        let kind = self.label_kinds[usize::from(index)] as u8;
        if self.get_type(kind.into()).ok() == Some(CalendarValueType::Label)
            && usize::from(day) >= Self::program_end()
        {
            return Err(MemoryError::OutOfRange);
        }
        if self.get_type(kind.into()).ok() != Some(CalendarValueType::Label)
            && self.read_ram_byte(day)? != kind
        {
            return Err(MemoryError::OutOfRange);
        }
        Ok(Label { day, kind })
    }

    fn read_rom_word(&self, index: U14) -> Result<U14, MemoryError> {
        let address = usize::from(index);
        if !(Self::PROGRAM_START..Self::program_end()).contains(&address) {
            return Err(MemoryError::OutOfRange);
        }
        self.read_image_word(index)
    }
}
