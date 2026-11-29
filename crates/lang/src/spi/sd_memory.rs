//! Calendar memory backed by an SD card's 512-byte block interface.
//!
//! SD cards use block commands rather than the byte-addressed `0x03`/`0x02`
//! protocol used by serial SRAM. [`SdMemory`] uses `embedded-sdmmc`'s `SdCard`
//! driver, which sends those SD block commands over its supplied SPI device.

use crate::calendar::{Calendar, Calendar16k, CalendarValueType, Label};
use crate::memory::{Memory, MemoryError};
use core::cell::RefCell;
use core::marker::PhantomData;
use embedded_hal::{delay::DelayNs, spi::SpiDevice};
use embedded_sdmmc::{Block, BlockDevice, BlockIdx, SdCard};
use nineto5_core::{U14, U14_MAX, U7, U7_MAX};

/// SD card logical block size used by the card protocol.
pub const SD_BLOCK_SIZE: usize = 512;
const WORD_BYTES: usize = 2;

/// Minimal block interface required from an SD card driver.
///
/// This is implemented for [`embedded_sdmmc::SdCard`], so callers can supply
/// the SPI device and delay provider directly to [`SdMemory::from_spi`].
/// Block numbers are absolute card block numbers.
pub trait SdBlockDevice {
    /// Read one complete 512-byte block.
    fn read_block(
        &mut self,
        block: u32,
        bytes: &mut [u8; SD_BLOCK_SIZE],
    ) -> Result<(), MemoryError>;

    /// Write one complete 512-byte block.
    fn write_block(&mut self, block: u32, bytes: &[u8; SD_BLOCK_SIZE]) -> Result<(), MemoryError>;
}

struct BlockCache {
    block: Option<u32>,
    bytes: [u8; SD_BLOCK_SIZE],
}

impl BlockCache {
    const fn new() -> Self {
        Self {
            block: None,
            bytes: [0; SD_BLOCK_SIZE],
        }
    }
}

impl<SPI, DELAYER> SdBlockDevice for SdCard<SPI, DELAYER>
where
    SPI: SpiDevice<u8>,
    DELAYER: DelayNs,
{
    fn read_block(
        &mut self,
        block: u32,
        bytes: &mut [u8; SD_BLOCK_SIZE],
    ) -> Result<(), MemoryError> {
        let mut blocks = [Block::new()];
        BlockDevice::read(self, &mut blocks, BlockIdx(block), "9to5 memory read")
            .map_err(|_| MemoryError::Unavailable)?;
        bytes.copy_from_slice(&blocks[0].contents);
        Ok(())
    }

    fn write_block(&mut self, block: u32, bytes: &[u8; SD_BLOCK_SIZE]) -> Result<(), MemoryError> {
        let mut data = Block::new();
        data.contents.copy_from_slice(bytes);
        BlockDevice::write(self, &[data], BlockIdx(block)).map_err(|_| MemoryError::Unavailable)
    }
}

/// SD-card-backed [`Memory`] over a contiguous raw block range.
///
/// The calendar image starts at `base_block` and uses the same word layout as
/// [`crate::calendar::Calendar16k`]. Only the current 512-byte sector is
/// cached; type descriptors, spans, labels, and the start label are read from
/// the card on demand. Writes update and write back the affected sector.
///
/// This is suitable for loading and inspecting calendars or for low-write
/// workloads. Since runtime writes are synchronous SD block writes, it is not
/// a substitute for RAM when a schedule performs frequent mutations.
pub struct SdMemory<
    DEVICE,
    const TYPE_CAPACITY: usize = { Calendar16k::TYPE_CAPACITY },
    const LABEL_CAPACITY: usize = { Calendar16k::LABEL_CAPACITY },
    const ARENA_CAPACITY: usize = { Calendar16k::ARENA_CAPACITY },
> {
    device: RefCell<DEVICE>,
    cache: RefCell<BlockCache>,
    base_block: u32,
    /// Exclusive end of addressable memory.
    memory_end: usize,
    capacities: PhantomData<
        fn() -> (
            [(); TYPE_CAPACITY],
            [(); LABEL_CAPACITY],
            [(); ARENA_CAPACITY],
        ),
    >,
}

impl<
        DEVICE,
        const TYPE_CAPACITY: usize,
        const LABEL_CAPACITY: usize,
        const ARENA_CAPACITY: usize,
    > SdMemory<DEVICE, TYPE_CAPACITY, LABEL_CAPACITY, ARENA_CAPACITY>
where
    DEVICE: SdBlockDevice,
{
    const TYPES_START: usize = 2;
    const TYPE_SPANS_START: usize = 2 + TYPE_CAPACITY;
    const LABELS_START: usize = 2 + 2 * TYPE_CAPACITY;
    const ARENA_START: usize = 2 + 2 * TYPE_CAPACITY + LABEL_CAPACITY;
    const ARENA_END: usize = Self::ARENA_START + ARENA_CAPACITY;

    /// Create a view over a calendar image stored in consecutive SD blocks.
    /// No card reads occur until a `Memory` method is called.
    pub fn new(device: DEVICE, base_block: u32) -> Self {
        Self {
            device: RefCell::new(device),
            cache: RefCell::new(BlockCache::new()),
            base_block,
            memory_end: Self::ARENA_END,
            capacities: PhantomData,
        }
    }

    /// Restrict addressable memory for a smaller calendar image.
    pub fn with_memory_end(mut self, memory_end: usize) -> Self {
        self.memory_end = memory_end.min(Self::ARENA_END);
        self
    }

    /// Create the SD-card driver and memory view directly from an SPI device.
    pub fn from_spi<SPI, DELAYER>(
        spi: SPI,
        delay: DELAYER,
        base_block: u32,
    ) -> SdMemory<SdCard<SPI, DELAYER>, TYPE_CAPACITY, LABEL_CAPACITY, ARENA_CAPACITY>
    where
        SPI: SpiDevice<u8>,
        DELAYER: DelayNs,
    {
        SdMemory::new(SdCard::new(spi, delay), base_block)
    }

    /// Recover the underlying SD block device.
    pub fn into_inner(self) -> DEVICE {
        self.device.into_inner()
    }

    /// Copy this memory image into an internal runtime calendar.
    pub fn copy_to_calendar<C: Calendar>(&self, calendar: &mut C) -> Result<(), MemoryError> {
        let words = calendar.as_u14_words_mut();
        if words.len() > self.memory_end {
            return Err(MemoryError::OutOfRange);
        }
        for (index, word) in words.iter_mut().enumerate() {
            *word = self.read_image_word(index)?;
        }
        Ok(())
    }

    fn image_byte_address(&self, word_index: usize) -> Result<(u32, usize), MemoryError> {
        if word_index > usize::from(U14_MAX) {
            return Err(MemoryError::OutOfRange);
        }
        let byte_offset = word_index
            .checked_mul(WORD_BYTES)
            .ok_or(MemoryError::OutOfRange)?;
        let relative_block = byte_offset / SD_BLOCK_SIZE;
        let block = self
            .base_block
            .checked_add(u32::try_from(relative_block).map_err(|_| MemoryError::OutOfRange)?)
            .ok_or(MemoryError::OutOfRange)?;
        Ok((block, byte_offset % SD_BLOCK_SIZE))
    }

    fn with_block<R>(
        &self,
        block: u32,
        f: impl FnOnce(&[u8; SD_BLOCK_SIZE]) -> R,
    ) -> Result<R, MemoryError> {
        let mut cache = self.cache.borrow_mut();
        if cache.block != Some(block) {
            self.device
                .borrow_mut()
                .read_block(block, &mut cache.bytes)?;
            cache.block = Some(block);
        }
        Ok(f(&cache.bytes))
    }

    fn read_image_word(&self, word_index: usize) -> Result<U14, MemoryError> {
        Ok(self.read_image_raw_word(word_index)? & U14_MAX)
    }

    fn read_image_raw_word(&self, word_index: usize) -> Result<U14, MemoryError> {
        let (block, byte_offset) = self.image_byte_address(word_index)?;
        self.with_block(block, |bytes| {
            U14::from(u16::from_le_bytes([
                bytes[byte_offset],
                bytes[byte_offset + 1],
            ]))
        })
    }

    fn write_image_word(&mut self, word_index: U14, value: U14) -> Result<(), MemoryError> {
        let word_index = usize::from(word_index);
        if !(Self::ARENA_START..self.memory_end).contains(&word_index) {
            return Err(MemoryError::OutOfRange);
        }
        let (block, byte_offset) = self.image_byte_address(word_index)?;
        let mut cache = self.cache.borrow_mut();
        if cache.block != Some(block) {
            self.device.get_mut().read_block(block, &mut cache.bytes)?;
            cache.block = Some(block);
        }
        cache.bytes[byte_offset..byte_offset + WORD_BYTES]
            .copy_from_slice(&(value & U14_MAX).to_le_bytes());
        match self.device.get_mut().write_block(block, &cache.bytes) {
            Ok(()) => Ok(()),
            Err(error) => {
                cache.block = None;
                Err(error)
            }
        }
    }
}

impl<
        DEVICE,
        const TYPE_CAPACITY: usize,
        const LABEL_CAPACITY: usize,
        const ARENA_CAPACITY: usize,
    > Memory for SdMemory<DEVICE, TYPE_CAPACITY, LABEL_CAPACITY, ARENA_CAPACITY>
where
    DEVICE: SdBlockDevice,
{
    fn size(&self) -> usize {
        self.memory_end
    }

    fn start_address(&self) -> U14 {
        // Memory's current accessor cannot return an I/O error. Match the
        // runtime's existing fallback for an unavailable entry address.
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
        CalendarValueType::from_word(self.read_image_raw_word(Self::TYPES_START + index)?)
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
        if usize::from(day) >= self.memory_end {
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
        if !(Self::ARENA_START..self.memory_end).contains(&usize::from(index)) {
            return Err(MemoryError::OutOfRange);
        }
        self.read_image_word(usize::from(index))
    }

    fn write_word(&mut self, index: U14, value: U14) -> Result<(), MemoryError> {
        self.write_image_word(index, value)
    }

    fn read_low_byte(&self, index: U14) -> Result<U7, MemoryError> {
        Ok((self.read_word(index)? & U14::from(U7_MAX)) as U7)
    }

    fn write_low_byte(&mut self, index: U14, value: U7) -> Result<(), MemoryError> {
        let old = self.read_word(index)?;
        self.write_image_word(
            index,
            (old & (U14::from(U7_MAX) << 7)) | U14::from(value & U7_MAX),
        )
    }

    fn read_high_byte(&self, index: U14) -> Result<U7, MemoryError> {
        Ok(((self.read_word(index)? >> 7) & U14::from(U7_MAX)) as U7)
    }

    fn write_high_byte(&mut self, index: U14, value: U7) -> Result<(), MemoryError> {
        let old = self.read_word(index)?;
        self.write_image_word(
            index,
            (old & U14::from(U7_MAX)) | (U14::from(value & U7_MAX) << 7),
        )
    }
}
