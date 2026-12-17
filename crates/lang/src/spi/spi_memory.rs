//! Memory backend for an SPI RAM device using the common `0x03` read and
//! `0x02` write commands and a 16-bit byte address.

use crate::calendar::{Calendar32k, Label};
use crate::memory::{Memory, MemoryError};
use crate::{CalendarTypeDescriptor, CalendarTypeIndex};
use core::cell::RefCell;
use core::marker::PhantomData;
use embedded_hal::spi::{Operation, SpiDevice};
use nineto5_core::{u14, u7, U14_MAX, U7_MAX};

const READ_COMMAND: u8 = 0x03;
const WORD_BYTES: usize = 2;

/// `Memory` with cached calendar tables and SPI-backed RAM, using the standard
/// read/write command protocol (`0x03`/`0x02`) and a 16-bit byte address.
///
/// [`Self::load`] reads the type descriptors, label addresses, and entry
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
    start_address: u14,
    pub types: [CalendarTypeDescriptor; TYPE_CAPACITY],
    labels: [u14; LABEL_CAPACITY],
    label_kinds: [u14; LABEL_CAPACITY],
}

/// SPI-backed [`Memory`] implementation that keeps no calendar image or RAM
/// contents in local memory.
///
/// Type descriptors are loaded into a fixed array at construction. Label
/// addresses and the entry label are read from the image whenever requested.
/// This trades additional SPI transactions for a small runtime footprint.
/// The image uses the same layout and protocol as [`SpiMemory`].
pub struct SpiZeroMemory<
    SPI,
    const TYPE_CAPACITY: usize = { Calendar32k::TYPE_CAPACITY },
    const LABEL_CAPACITY: usize = { Calendar32k::LABEL_CAPACITY },
    const PROGRAM_CAPACITY: usize = { Calendar32k::PROGRAM_CAPACITY },
    const RAM_CAPACITY: usize = { Calendar32k::RAM_CAPACITY },
> {
    spi: RefCell<SPI>,
    /// Type descriptors read from the image when this view is loaded.
    pub types: [CalendarTypeDescriptor; TYPE_CAPACITY],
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
    const LABELS_START: usize = CalendarTypeDescriptor::WORD_COUNT * TYPE_CAPACITY;
    const LABEL_KINDS_START: usize = Self::LABELS_START + LABEL_CAPACITY;
    const PROGRAM_START: usize =
        CalendarTypeDescriptor::WORD_COUNT * TYPE_CAPACITY + 2 * LABEL_CAPACITY;
    const METADATA_START: usize = Self::PROGRAM_START + PROGRAM_CAPACITY;
    const RAM_START: usize = (Self::METADATA_START + Calendar32k::METADATA_WORDS) * WORD_BYTES;

    /// Load the type table and create a runtime view over an SPI calendar image.
    pub fn load(spi: SPI) -> Result<Self, MemoryError> {
        let memory = Self {
            spi: RefCell::new(spi),
            types: [CalendarTypeDescriptor::Empty; TYPE_CAPACITY],
            capacities: PhantomData,
        };
        let mut memory = memory;
        for index in 0..TYPE_CAPACITY {
            let start = CalendarTypeDescriptor::WORD_COUNT * index;
            let tag = memory.read_image_word(start)?;
            let payload = memory.read_image_word(start + 1)?;
            let span = memory.read_image_word(start + 2)?;
            let indices = memory.read_image_raw_word((start + 3) as u14)?;
            memory.types[index] = CalendarTypeDescriptor::from_words(tag, payload, span, indices)
                .ok_or_else(|| MemoryError::out_of_range(start))?;
        }
        Ok(memory)
    }

    /// Recover the underlying SPI device.
    pub fn into_inner(self) -> SPI {
        self.spi.into_inner()
    }

    fn program_end() -> usize {
        Self::PROGRAM_START + PROGRAM_CAPACITY
    }

    fn byte_address(index: u14) -> Result<u16, MemoryError> {
        if usize::from(index) > usize::from(U14_MAX) {
            return Err(MemoryError::out_of_range(usize::from(index)));
        }
        u16::try_from(usize::from(index) * WORD_BYTES)
            .map_err(|_| MemoryError::out_of_range(usize::from(index)))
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

    fn ram_byte_address(address: u14) -> Result<u16, MemoryError> {
        let offset = usize::from(address);
        if offset >= RAM_CAPACITY {
            return Err(MemoryError::out_of_range(offset));
        }
        u16::try_from(
            Self::RAM_START
                .checked_add(offset)
                .ok_or_else(|| MemoryError::out_of_range(offset))?,
        )
        .map_err(|_| MemoryError::out_of_range(offset))
    }

    fn ram_range_address(start: u14, len: usize) -> Result<Option<u16>, MemoryError> {
        let start = usize::from(start);
        let end = start
            .checked_add(len)
            .ok_or_else(|| MemoryError::out_of_range(start.saturating_add(len)))?;
        if end > RAM_CAPACITY {
            return Err(MemoryError::out_of_range(start.max(RAM_CAPACITY)));
        }
        if len == 0 {
            return Ok(None);
        }
        let address = Self::ram_byte_address(
            start
                .try_into()
                .map_err(|_| MemoryError::out_of_range(start))?,
        )?;
        let last_address = Self::RAM_START
            .checked_add(end - 1)
            .ok_or_else(|| MemoryError::out_of_range(start.saturating_add(len - 1)))?;
        u16::try_from(last_address)
            .map_err(|_| MemoryError::out_of_range(start.saturating_add(len - 1)))?;
        Ok(Some(address))
    }

    fn read_image_word(&self, index: usize) -> Result<u14, MemoryError> {
        let index = u14::try_from(index).map_err(|_| MemoryError::out_of_range(index))?;
        Ok(self.read_image_raw_word(index)? & U14_MAX)
    }

    fn read_image_raw_word(&self, index: u14) -> Result<u14, MemoryError> {
        let address = Self::byte_address(index)?;
        let mut bytes = [0; WORD_BYTES];
        self.read_bytes(address, &mut bytes)?;
        Ok(u14::from(u16::from_le_bytes(bytes)))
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
    fn read_ram_byte(&self, address: u14) -> Result<u7, MemoryError> {
        let address = Self::ram_byte_address(address)?;
        let mut byte = [0];
        self.read_bytes(address, &mut byte)?;
        Ok(byte[0] & U7_MAX)
    }
    fn write_ram_byte(&mut self, address: u14, value: u7) -> Result<(), MemoryError> {
        let address = Self::ram_byte_address(address)?;
        self.write_bytes(address, &[value & U7_MAX])
    }
    fn read_ram_bytes(&self, start: u14, output: &mut [u7]) -> Result<(), MemoryError> {
        if let Some(address) = Self::ram_range_address(start, output.len())? {
            self.read_bytes(address, output)?;
        }
        Ok(())
    }
    fn write_ram_bytes(&mut self, start: u14, values: &[u7]) -> Result<(), MemoryError> {
        if let Some(address) = Self::ram_range_address(start, values.len())? {
            self.write_bytes(address, values)?;
        }
        Ok(())
    }
    fn start_address(&self) -> u14 {
        // The Memory API currently cannot return an error for this accessor.
        // A failed read therefore falls back to address zero.
        self.read_image_word(Self::METADATA_START).unwrap_or(0)
    }

    fn stack_pointer_start(&self) -> u14 {
        RAM_CAPACITY.min(usize::from(U14_MAX)) as u14
    }

    fn get_type(
        &self,
        index: crate::CalendarTypeIndex,
    ) -> Result<&CalendarTypeDescriptor, MemoryError> {
        self.types
            .get(usize::from(index))
            .ok_or_else(|| MemoryError::out_of_range(usize::from(index)))
    }

    fn get_label(&self, index: u14) -> Result<Label, MemoryError> {
        let index = usize::from(index);
        if index >= LABEL_CAPACITY {
            return Err(MemoryError::out_of_range(index));
        }
        let day = self.read_image_word(Self::LABELS_START + index)?;
        let kind = self.read_image_word(Self::LABEL_KINDS_START + index)? as u8;
        if self.is_label_type(kind.into()) && usize::from(day) >= Self::program_end() {
            return Err(MemoryError::out_of_range(usize::from(day)));
        }
        Ok(Label { day, kind })
    }

    fn read_rom_word(&self, index: u14) -> Result<u14, MemoryError> {
        let address = usize::from(index);
        if !(Self::PROGRAM_START..Self::program_end()).contains(&address) {
            return Err(MemoryError::out_of_range(address));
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
    const LABELS_START: usize = CalendarTypeDescriptor::WORD_COUNT * TYPE_CAPACITY;
    const LABEL_KINDS_START: usize = Self::LABELS_START + LABEL_CAPACITY;
    const PROGRAM_START: usize =
        CalendarTypeDescriptor::WORD_COUNT * TYPE_CAPACITY + 2 * LABEL_CAPACITY;
    const METADATA_START: usize = Self::PROGRAM_START + PROGRAM_CAPACITY;
    const RAM_START: usize = (Self::METADATA_START + Calendar32k::METADATA_WORDS) * WORD_BYTES;

    /// Read calendar metadata from an SPI RAM image and prepare a runtime view.
    ///
    /// The device must contain the fixed type and label tables and the
    /// configured program, with each u14 word stored little-endian at byte
    /// address `word_index * 2`.
    pub fn load(spi: SPI) -> Result<Self, MemoryError> {
        let mut memory = Self {
            spi: RefCell::new(spi),
            start_address: 0,
            types: [CalendarTypeDescriptor::Empty; TYPE_CAPACITY],
            labels: [0; LABEL_CAPACITY],
            label_kinds: [0; LABEL_CAPACITY],
        };

        for offset in 0..TYPE_CAPACITY {
            let start = Self::TYPES_START + CalendarTypeDescriptor::WORD_COUNT * offset;
            let tag = memory.read_image_word(start as u14)?;
            let payload = memory.read_image_word((start + 1) as u14)?;
            let span = memory.read_image_word((start + 2) as u14)?;
            let indices = memory.read_image_raw_word((start + 3) as u14)?;
            memory.types[offset] = CalendarTypeDescriptor::from_words(tag, payload, span, indices)
                .ok_or_else(|| MemoryError::out_of_range(start))?;
        }
        for offset in 0..LABEL_CAPACITY {
            memory.labels[offset] = memory.read_image_word((Self::LABELS_START + offset) as u14)?;
            memory.label_kinds[offset] =
                memory.read_image_word((Self::LABEL_KINDS_START + offset) as u14)?;
        }
        memory.start_address = memory.read_image_word(Self::METADATA_START as u14)?;
        Ok(memory)
    }

    /// Recover the underlying SPI device.
    pub fn into_inner(self) -> SPI {
        self.spi.into_inner()
    }

    fn byte_address(index: u14) -> Result<u16, MemoryError> {
        let index = usize::from(index);
        if index > usize::from(U14_MAX) {
            return Err(MemoryError::out_of_range(index));
        }
        let offset = index * WORD_BYTES;
        u16::try_from(offset).map_err(|_| MemoryError::out_of_range(index))
    }

    fn program_end() -> usize {
        Self::PROGRAM_START + PROGRAM_CAPACITY
    }

    fn read_image_word(&self, index: u14) -> Result<u14, MemoryError> {
        Ok(self.read_image_raw_word(index)? & U14_MAX)
    }

    fn read_image_raw_word(&self, index: u14) -> Result<u14, MemoryError> {
        let address = Self::byte_address(index)?;
        let mut bytes = [0; WORD_BYTES];
        self.read_bytes(address, &mut bytes)?;
        Ok(u14::from(u16::from_le_bytes(bytes)))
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

    fn ram_byte_address(address: u14) -> Result<u16, MemoryError> {
        let offset = usize::from(address);
        if offset >= RAM_CAPACITY {
            return Err(MemoryError::out_of_range(offset));
        }
        u16::try_from(
            Self::RAM_START
                .checked_add(offset)
                .ok_or_else(|| MemoryError::out_of_range(offset))?,
        )
        .map_err(|_| MemoryError::out_of_range(offset))
    }

    fn ram_range_address(start: u14, len: usize) -> Result<Option<u16>, MemoryError> {
        let start = usize::from(start);
        let end = start
            .checked_add(len)
            .ok_or_else(|| MemoryError::out_of_range(start.saturating_add(len)))?;
        if end > RAM_CAPACITY {
            return Err(MemoryError::out_of_range(start.max(RAM_CAPACITY)));
        }
        if len == 0 {
            return Ok(None);
        }
        let address = Self::ram_byte_address(
            start
                .try_into()
                .map_err(|_| MemoryError::out_of_range(start))?,
        )?;
        let last_address = Self::RAM_START
            .checked_add(end - 1)
            .ok_or_else(|| MemoryError::out_of_range(start.saturating_add(len - 1)))?;
        u16::try_from(last_address)
            .map_err(|_| MemoryError::out_of_range(start.saturating_add(len - 1)))?;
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
    fn read_ram_byte(&self, address: u14) -> Result<u7, MemoryError> {
        let address = Self::ram_byte_address(address)?;
        let mut byte = [0];
        self.read_bytes(address, &mut byte)?;
        Ok(byte[0] & U7_MAX)
    }
    fn write_ram_byte(&mut self, address: u14, value: u7) -> Result<(), MemoryError> {
        let address = Self::ram_byte_address(address)?;
        self.write_bytes(address, &[value & U7_MAX])
    }
    fn read_ram_bytes(&self, start: u14, output: &mut [u7]) -> Result<(), MemoryError> {
        if let Some(address) = Self::ram_range_address(start, output.len())? {
            self.read_bytes(address, output)?;
        }
        Ok(())
    }
    fn write_ram_bytes(&mut self, start: u14, values: &[u7]) -> Result<(), MemoryError> {
        if let Some(address) = Self::ram_range_address(start, values.len())? {
            self.write_bytes(address, values)?;
        }
        Ok(())
    }
    fn start_address(&self) -> u14 {
        self.start_address
    }

    fn stack_pointer_start(&self) -> u14 {
        RAM_CAPACITY.min(usize::from(U14_MAX)) as u14
    }

    fn get_type(&self, index: CalendarTypeIndex) -> Result<&CalendarTypeDescriptor, MemoryError> {
        self.types
            .get(usize::from(index))
            .ok_or_else(|| MemoryError::out_of_range(usize::from(index)))
    }

    fn get_label(&self, index: u14) -> Result<Label, MemoryError> {
        let day = *self
            .labels
            .get(usize::from(index))
            .ok_or_else(|| MemoryError::out_of_range(usize::from(index)))?;
        let kind = self.label_kinds[usize::from(index)] as u8;
        if self.is_label_type(kind.into()) && usize::from(day) >= Self::program_end() {
            return Err(MemoryError::out_of_range(usize::from(day)));
        }
        Ok(Label { day, kind })
    }

    fn read_rom_word(&self, index: u14) -> Result<u14, MemoryError> {
        let address = usize::from(index);
        if !(Self::PROGRAM_START..Self::program_end()).contains(&address) {
            return Err(MemoryError::out_of_range(address));
        }
        self.read_image_word(index)
    }
}
