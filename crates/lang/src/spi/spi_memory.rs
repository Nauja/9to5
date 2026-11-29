//! Memory backend for an SPI RAM device using the common `0x03` read and
//! `0x02` write commands and a 16-bit byte address.

use crate::calendar::{Calendar16k, CalendarValueType, Label};
use crate::memory::{Memory, MemoryError};
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::marker::PhantomData;
use embedded_hal::spi::{Operation, SpiDevice};
use nineto5_core::{U14, U14_MAX, U7, U7_MAX};

const READ_COMMAND: u8 = 0x03;
const WRITE_COMMAND: u8 = 0x02;
const WORD_BYTES: usize = 2;

/// `Memory` backed by an SPI RAM chip with the standard read/write command
/// protocol (`0x03`/`0x02`) and a 16-bit byte address.
///
/// [`Self::load`] reads the type descriptors, spans, label addresses, and entry
/// address from the full calendar image already stored on the device. The SPI
/// device is held in a `RefCell` because `Memory` has read methods taking
/// `&self` while `SpiDevice` transactions are mutable.
pub struct SpiMemory<
    SPI,
    const TYPE_CAPACITY: usize = { Calendar16k::TYPE_CAPACITY },
    const LABEL_CAPACITY: usize = { Calendar16k::LABEL_CAPACITY },
    const ARENA_CAPACITY: usize = { Calendar16k::ARENA_CAPACITY },
> {
    spi: RefCell<SPI>,
    start_address: U14,
    rom_end: U14,
    types: [CalendarValueType; TYPE_CAPACITY],
    type_spans: [U14; TYPE_CAPACITY],
    labels: [U14; LABEL_CAPACITY],
}

/// SPI-backed [`Memory`] implementation that keeps no calendar tables in RAM.
///
/// Type descriptors, type spans, label addresses, and the entry label are read
/// from the image whenever requested. This trades additional SPI transactions
/// for a small runtime footprint. The image uses the same layout and protocol
/// as [`SpiMemory`].
pub struct SpiZeroMemory<
    SPI,
    const TYPE_CAPACITY: usize = { Calendar16k::TYPE_CAPACITY },
    const LABEL_CAPACITY: usize = { Calendar16k::LABEL_CAPACITY },
    const ARENA_CAPACITY: usize = { Calendar16k::ARENA_CAPACITY },
> {
    spi: RefCell<SPI>,
    capacities: PhantomData<
        fn() -> (
            [(); TYPE_CAPACITY],
            [(); LABEL_CAPACITY],
            [(); ARENA_CAPACITY],
        ),
    >,
}

impl<SPI, const TYPE_CAPACITY: usize, const LABEL_CAPACITY: usize, const ARENA_CAPACITY: usize>
    SpiZeroMemory<SPI, TYPE_CAPACITY, LABEL_CAPACITY, ARENA_CAPACITY>
where
    SPI: SpiDevice<u8>,
{
    const TYPES_START: usize = 2;
    const TYPE_SPANS_START: usize = 2 + TYPE_CAPACITY;
    const LABELS_START: usize = 2 + 2 * TYPE_CAPACITY;
    const ARENA_START: usize = 2 + 2 * TYPE_CAPACITY + LABEL_CAPACITY;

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

    fn arena_end() -> usize {
        Self::ARENA_START + ARENA_CAPACITY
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

    fn write_bytes(&mut self, address: u16, bytes: &[u8]) -> Result<(), MemoryError> {
        let header = [WRITE_COMMAND, (address >> 8) as u8, address as u8];
        self.spi
            .get_mut()
            .transaction(&mut [Operation::Write(&header), Operation::Write(bytes)])
            .map_err(|_| MemoryError::Unavailable)
    }

    fn read_image_word(&self, index: usize) -> Result<U14, MemoryError> {
        let index = U14::try_from(index).map_err(|_| MemoryError::OutOfRange)?;
        let address = Self::byte_address(index)?;
        let mut bytes = [0; WORD_BYTES];
        self.read_bytes(address, &mut bytes)?;
        Ok(U14::from(u16::from_le_bytes(bytes)) & U14_MAX)
    }

    fn write_word_at(&mut self, index: U14, value: U14) -> Result<(), MemoryError> {
        if !(Self::ARENA_START..Self::arena_end()).contains(&usize::from(index)) {
            return Err(MemoryError::OutOfRange);
        }
        let address = Self::byte_address(index)?;
        self.write_bytes(address, &(value & U14_MAX).to_le_bytes())
    }
}

impl<SPI, const TYPE_CAPACITY: usize, const LABEL_CAPACITY: usize, const ARENA_CAPACITY: usize>
    Memory for SpiZeroMemory<SPI, TYPE_CAPACITY, LABEL_CAPACITY, ARENA_CAPACITY>
where
    SPI: SpiDevice<u8>,
{
    fn size(&self) -> usize {
        Self::arena_end()
    }

    fn start_address(&self) -> U14 {
        // The Memory API currently cannot return an error for this accessor.
        // A failed read therefore falls back to address zero.
        self.read_image_word(0).unwrap_or(0)
    }

    fn stack_pointer_start(&self) -> U14 {
        self.size().saturating_sub(3).min(usize::from(U14_MAX)) as U14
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
        if usize::from(day) >= Self::arena_end() {
            return Err(MemoryError::OutOfRange);
        }
        let rom_end = self.read_image_word(1)?;
        let kind = if usize::from(day) < usize::from(rom_end) {
            0
        } else {
            self.read_high_byte(day)?
        };
        Ok(Label { day, kind })
    }

    fn read_word(&self, index: U14) -> Result<U14, MemoryError> {
        if !(Self::ARENA_START..Self::arena_end()).contains(&usize::from(index)) {
            return Err(MemoryError::OutOfRange);
        }
        self.read_image_word(usize::from(index))
    }

    fn write_word(&mut self, index: U14, value: U14) -> Result<(), MemoryError> {
        self.write_word_at(index, value)
    }

    fn read_low_byte(&self, index: U14) -> Result<U7, MemoryError> {
        Ok((self.read_word(index)? & U14::from(U7_MAX)) as U7)
    }

    fn write_low_byte(&mut self, index: U14, value: U7) -> Result<(), MemoryError> {
        let old = self.read_word(index)?;
        self.write_word_at(
            index,
            (old & (U14::from(U7_MAX) << 7)) | U14::from(value & U7_MAX),
        )
    }

    fn read_high_byte(&self, index: U14) -> Result<U7, MemoryError> {
        Ok(((self.read_word(index)? >> 7) & U14::from(U7_MAX)) as U7)
    }

    fn write_high_byte(&mut self, index: U14, value: U7) -> Result<(), MemoryError> {
        let old = self.read_word(index)?;
        self.write_word_at(
            index,
            (old & U14::from(U7_MAX)) | (U14::from(value & U7_MAX) << 7),
        )
    }

    fn read_words(&self, start: U14, output: &mut [U14]) -> Result<(), MemoryError> {
        let first = usize::from(start);
        let end = first
            .checked_add(output.len())
            .ok_or(MemoryError::OutOfRange)?;
        if first < Self::ARENA_START || end > Self::arena_end() {
            return Err(MemoryError::OutOfRange);
        }
        let mut bytes = vec![0; output.len() * WORD_BYTES];
        self.read_bytes(Self::byte_address(start)?, &mut bytes)?;
        for (word, pair) in output.iter_mut().zip(bytes.chunks_exact(WORD_BYTES)) {
            *word = U14::from(u16::from_le_bytes([pair[0], pair[1]])) & U14_MAX;
        }
        Ok(())
    }

    fn write_words(&mut self, start: U14, values: &[U14]) -> Result<(), MemoryError> {
        let first = usize::from(start);
        let end = first
            .checked_add(values.len())
            .ok_or(MemoryError::OutOfRange)?;
        if first < Self::ARENA_START || end > Self::arena_end() {
            return Err(MemoryError::OutOfRange);
        }
        let mut bytes = Vec::with_capacity(values.len() * WORD_BYTES);
        for &word in values {
            bytes.extend_from_slice(&(word & U14_MAX).to_le_bytes());
        }
        self.write_bytes(Self::byte_address(start)?, &bytes)
    }

    fn read_low_bytes(&self, start: U14, output: &mut [U7]) -> Result<(), MemoryError> {
        let mut words = vec![0; output.len()];
        self.read_words(start, &mut words)?;
        for (byte, word) in output.iter_mut().zip(words) {
            *byte = (word & U14::from(U7_MAX)) as U7;
        }
        Ok(())
    }

    fn write_low_bytes(&mut self, start: U14, values: &[U7]) -> Result<(), MemoryError> {
        let mut words = vec![0; values.len()];
        self.read_words(start, &mut words)?;
        for (word, &byte) in words.iter_mut().zip(values) {
            *word = (*word & (U14::from(U7_MAX) << 7)) | U14::from(byte & U7_MAX);
        }
        self.write_words(start, &words)
    }
}

impl<SPI, const TYPE_CAPACITY: usize, const LABEL_CAPACITY: usize, const ARENA_CAPACITY: usize>
    SpiMemory<SPI, TYPE_CAPACITY, LABEL_CAPACITY, ARENA_CAPACITY>
where
    SPI: SpiDevice<u8>,
{
    const TYPES_START: usize = 2;
    const TYPE_SPANS_START: usize = 2 + TYPE_CAPACITY;
    const LABELS_START: usize = 2 + 2 * TYPE_CAPACITY;
    const ARENA_START: usize = 2 + 2 * TYPE_CAPACITY + LABEL_CAPACITY;

    /// Read calendar metadata from an SPI RAM image and prepare a runtime view.
    ///
    /// The device must contain the fixed type and label tables and the
    /// configured arena, with each U14 word stored little-endian at byte
    /// address `word_index * 2`.
    pub fn load(spi: SPI) -> Result<Self, MemoryError> {
        let mut memory = Self {
            spi: RefCell::new(spi),
            start_address: 0,
            rom_end: 0,
            types: [CalendarValueType::Label; TYPE_CAPACITY],
            type_spans: [0; TYPE_CAPACITY],
            labels: [0; LABEL_CAPACITY],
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
        }
        memory.start_address = memory.read_image_word(0)?;
        memory.rom_end = memory.read_image_word(1)?;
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

    fn arena_end() -> usize {
        Self::ARENA_START + ARENA_CAPACITY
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

    fn write_bytes(&mut self, address: u16, bytes: &[u8]) -> Result<(), MemoryError> {
        let header = [WRITE_COMMAND, (address >> 8) as u8, address as u8];
        self.spi
            .get_mut()
            .transaction(&mut [Operation::Write(&header), Operation::Write(bytes)])
            .map_err(|_| MemoryError::Unavailable)
    }

    fn write_word_at(&mut self, index: U14, value: U14) -> Result<(), MemoryError> {
        if !(Self::ARENA_START..Self::arena_end()).contains(&usize::from(index)) {
            return Err(MemoryError::OutOfRange);
        }
        let address =
            SpiMemory::<SPI, TYPE_CAPACITY, LABEL_CAPACITY, ARENA_CAPACITY>::byte_address(index)?;
        let bytes = (value & U14_MAX).to_le_bytes();
        self.write_bytes(address, &bytes)
    }
}

impl<SPI, const TYPE_CAPACITY: usize, const LABEL_CAPACITY: usize, const ARENA_CAPACITY: usize>
    Memory for SpiMemory<SPI, TYPE_CAPACITY, LABEL_CAPACITY, ARENA_CAPACITY>
where
    SPI: SpiDevice<u8>,
{
    fn size(&self) -> usize {
        Self::arena_end()
    }

    fn start_address(&self) -> U14 {
        self.start_address
    }

    fn stack_pointer_start(&self) -> U14 {
        self.size().saturating_sub(3).min(usize::from(U14_MAX)) as U14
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
        if usize::from(day) >= Self::arena_end() {
            return Err(MemoryError::OutOfRange);
        }
        let kind = if usize::from(day) < usize::from(self.rom_end) {
            0
        } else {
            self.read_high_byte(day)?
        };
        Ok(Label { day, kind })
    }

    fn read_word(&self, index: U14) -> Result<U14, MemoryError> {
        if !(Self::ARENA_START..Self::arena_end()).contains(&usize::from(index)) {
            return Err(MemoryError::OutOfRange);
        }
        self.read_image_word(index)
    }

    fn write_word(&mut self, index: U14, value: U14) -> Result<(), MemoryError> {
        self.write_word_at(index, value)
    }

    fn read_low_byte(&self, index: U14) -> Result<U7, MemoryError> {
        Ok((self.read_word(index)? & U14::from(U7_MAX)) as U7)
    }

    fn write_low_byte(&mut self, index: U14, value: U7) -> Result<(), MemoryError> {
        let old = self.read_word(index)?;
        self.write_word_at(
            index,
            (old & (U14::from(U7_MAX) << 7)) | U14::from(value & U7_MAX),
        )
    }

    fn read_high_byte(&self, index: U14) -> Result<U7, MemoryError> {
        Ok(((self.read_word(index)? >> 7) & U14::from(U7_MAX)) as U7)
    }

    fn write_high_byte(&mut self, index: U14, value: U7) -> Result<(), MemoryError> {
        let old = self.read_word(index)?;
        self.write_word_at(
            index,
            (old & U14::from(U7_MAX)) | (U14::from(value & U7_MAX) << 7),
        )
    }

    fn read_words(&self, start: U14, output: &mut [U14]) -> Result<(), MemoryError> {
        let first = usize::from(start);
        let end = first
            .checked_add(output.len())
            .ok_or(MemoryError::OutOfRange)?;
        if first < Self::ARENA_START || end > Self::arena_end() {
            return Err(MemoryError::OutOfRange);
        }
        let mut bytes = vec![0; output.len() * WORD_BYTES];
        self.read_bytes(Self::byte_address(start)?, &mut bytes)?;
        for (word, pair) in output.iter_mut().zip(bytes.chunks_exact(WORD_BYTES)) {
            *word = U14::from(u16::from_le_bytes([pair[0], pair[1]])) & U14_MAX;
        }
        Ok(())
    }

    fn write_words(&mut self, start: U14, values: &[U14]) -> Result<(), MemoryError> {
        let first = usize::from(start);
        let end = first
            .checked_add(values.len())
            .ok_or(MemoryError::OutOfRange)?;
        if first < Self::ARENA_START || end > Self::arena_end() {
            return Err(MemoryError::OutOfRange);
        }
        let mut bytes = Vec::with_capacity(values.len() * WORD_BYTES);
        for &word in values {
            bytes.extend_from_slice(&(word & U14_MAX).to_le_bytes());
        }
        self.write_bytes(Self::byte_address(start)?, &bytes)
    }

    fn read_low_bytes(&self, start: U14, output: &mut [U7]) -> Result<(), MemoryError> {
        let mut words = vec![0; output.len()];
        self.read_words(start, &mut words)?;
        for (byte, word) in output.iter_mut().zip(words) {
            *byte = (word & U14::from(U7_MAX)) as U7;
        }
        Ok(())
    }

    fn write_low_bytes(&mut self, start: U14, values: &[U7]) -> Result<(), MemoryError> {
        let mut words = vec![0; values.len()];
        self.read_words(start, &mut words)?;
        for (word, &byte) in words.iter_mut().zip(values) {
            *word = (*word & (U14::from(U7_MAX) << 7)) | U14::from(byte & U7_MAX);
        }
        self.write_words(start, &words)
    }
}
