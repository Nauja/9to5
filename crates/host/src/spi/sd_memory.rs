//! Calendar memory backed by an SD card's 512-byte block interface.
//!
//! SD cards use block commands rather than the byte-addressed `0x03`/`0x02`
//! protocol used by serial SRAM. [`SdMemory`] uses `embedded-sdmmc`'s `SdCard`
//! driver, which sends those SD block commands over its supplied SPI device.

use core::cell::RefCell;
use core::marker::PhantomData;
use embedded_hal::{delay::DelayNs, spi::SpiDevice};
use embedded_sdmmc::{Block, BlockDevice, BlockIdx, SdCard};
use nineto5_core::{u14, u7, U14_MAX, U7_MAX};
use nineto5_lang::calendar::{Calendar, Calendar32k, Label};
use nineto5_lang::memory::{Memory, MemoryError};
use nineto5_lang::CalendarTypeDescriptor;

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
/// [`nineto5_lang::calendar::Calendar32k`]. Only the current 512-byte sector is
/// cached; type descriptors are loaded at construction, while labels and the
/// start label are read from the card on demand. Writes update and write back
/// the affected sector.
///
/// This is suitable for loading and inspecting calendars or for low-write
/// workloads. Since runtime writes are synchronous SD block writes, it is not
/// a substitute for RAM when a schedule performs frequent mutations.
pub struct SdMemory<
    DEVICE,
    const TYPE_CAPACITY: usize = { Calendar32k::TYPE_CAPACITY },
    const LABEL_CAPACITY: usize = { Calendar32k::LABEL_CAPACITY },
    const PROGRAM_CAPACITY: usize = { Calendar32k::PROGRAM_CAPACITY },
    const RAM_CAPACITY: usize = { Calendar32k::RAM_CAPACITY },
> {
    device: RefCell<DEVICE>,
    cache: RefCell<BlockCache>,
    base_block: u32,
    /// Type descriptors read from the image when this view is loaded.
    pub types: [CalendarTypeDescriptor; TYPE_CAPACITY],
    /// Exclusive end of addressable memory.
    memory_end: usize,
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
        DEVICE,
        const TYPE_CAPACITY: usize,
        const LABEL_CAPACITY: usize,
        const PROGRAM_CAPACITY: usize,
        const RAM_CAPACITY: usize,
    > SdMemory<DEVICE, TYPE_CAPACITY, LABEL_CAPACITY, PROGRAM_CAPACITY, RAM_CAPACITY>
where
    DEVICE: SdBlockDevice,
{
    const LABELS_START: usize = CalendarTypeDescriptor::WORD_COUNT * TYPE_CAPACITY;
    const LABEL_KINDS_START: usize = Self::LABELS_START + LABEL_CAPACITY;
    const PROGRAM_START: usize =
        CalendarTypeDescriptor::WORD_COUNT * TYPE_CAPACITY + 2 * LABEL_CAPACITY;
    const PROGRAM_END: usize = Self::PROGRAM_START + PROGRAM_CAPACITY;
    const METADATA_START: usize = Self::PROGRAM_END;
    const IMAGE_WORDS: usize = Self::METADATA_START + Calendar32k::METADATA_WORDS;

    /// Load the type table and create a view over a calendar image stored in
    /// consecutive SD blocks.
    pub fn new(device: DEVICE, base_block: u32) -> Result<Self, MemoryError> {
        let memory = Self {
            device: RefCell::new(device),
            cache: RefCell::new(BlockCache::new()),
            base_block,
            memory_end: Self::IMAGE_WORDS,
            types: [CalendarTypeDescriptor::Empty; TYPE_CAPACITY],
            capacities: PhantomData,
        };
        let mut memory = memory;
        for index in 0..TYPE_CAPACITY {
            let start = CalendarTypeDescriptor::WORD_COUNT * index;
            let tag = memory.read_image_raw_word(start)?;
            let payload = memory.read_image_raw_word(start + 1)?;
            let span = memory.read_image_raw_word(start + 2)?;
            let indices = memory.read_image_raw_word(start + 3)?;
            memory.types[index] = CalendarTypeDescriptor::from_words(tag, payload, span, indices)
                .ok_or_else(|| MemoryError::out_of_range(start))?;
        }
        Ok(memory)
    }

    /// Restrict addressable memory for a smaller calendar image.
    pub fn with_memory_end(mut self, memory_end: usize) -> Self {
        self.memory_end = memory_end.min(Self::IMAGE_WORDS);
        self
    }

    /// Create the SD-card driver and memory view directly from an SPI device.
    pub fn from_spi<SPI, DELAYER>(
        spi: SPI,
        delay: DELAYER,
        base_block: u32,
    ) -> Result<
        SdMemory<
            SdCard<SPI, DELAYER>,
            TYPE_CAPACITY,
            LABEL_CAPACITY,
            PROGRAM_CAPACITY,
            RAM_CAPACITY,
        >,
        MemoryError,
    >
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
            return Err(MemoryError::out_of_range(self.memory_end));
        }
        for (index, word) in words.iter_mut().enumerate() {
            *word = self.read_image_word(index)?;
        }
        for index in 0..TYPE_CAPACITY {
            let type_index = nineto5_lang::CalendarTypeIndex::try_from(index)
                .map_err(|_| MemoryError::out_of_range(index))?;
            let descriptor = *self.get_type(type_index)?;
            calendar.set_type(index, descriptor)?;
        }
        let ram = calendar.ram_bytes_mut();
        for (address, byte) in ram.iter_mut().enumerate() {
            let byte_offset = self
                .memory_end
                .checked_mul(WORD_BYTES)
                .and_then(|offset| offset.checked_add(address))
                .ok_or_else(|| MemoryError::out_of_range(address))?;
            let block = self
                .base_block
                .checked_add(
                    u32::try_from(byte_offset / SD_BLOCK_SIZE)
                        .map_err(|_| MemoryError::out_of_range(byte_offset))?,
                )
                .ok_or_else(|| MemoryError::out_of_range(byte_offset))?;
            let offset = byte_offset % SD_BLOCK_SIZE;
            *byte = self.with_block(block, |bytes| bytes[offset])? & U7_MAX;
        }
        Ok(())
    }

    fn image_byte_address(&self, word_index: usize) -> Result<(u32, usize), MemoryError> {
        if word_index > usize::from(U14_MAX) {
            return Err(MemoryError::out_of_range(word_index));
        }
        let byte_offset = word_index
            .checked_mul(WORD_BYTES)
            .ok_or_else(|| MemoryError::out_of_range(word_index))?;
        let relative_block = byte_offset / SD_BLOCK_SIZE;
        let block = self
            .base_block
            .checked_add(
                u32::try_from(relative_block)
                    .map_err(|_| MemoryError::out_of_range(byte_offset))?,
            )
            .ok_or_else(|| MemoryError::out_of_range(byte_offset))?;
        Ok((block, byte_offset % SD_BLOCK_SIZE))
    }

    fn program_limit(&self) -> usize {
        self.memory_end
            .saturating_sub(Calendar32k::METADATA_WORDS)
            .min(Self::PROGRAM_END)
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

    fn update_block<R>(
        &self,
        block: u32,
        f: impl FnOnce(&mut [u8; SD_BLOCK_SIZE]) -> R,
    ) -> Result<R, MemoryError> {
        let mut cache = self.cache.borrow_mut();
        if cache.block != Some(block) {
            self.device
                .borrow_mut()
                .read_block(block, &mut cache.bytes)?;
            cache.block = Some(block);
        }
        let result = f(&mut cache.bytes);
        self.device.borrow_mut().write_block(block, &cache.bytes)?;
        Ok(result)
    }

    fn ram_range(&self, start: u14, len: usize) -> Result<Option<usize>, MemoryError> {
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
        let byte_start = self
            .memory_end
            .checked_mul(WORD_BYTES)
            .and_then(|offset| offset.checked_add(start))
            .ok_or_else(|| MemoryError::out_of_range(start))?;
        byte_start
            .checked_add(len - 1)
            .ok_or_else(|| MemoryError::out_of_range(start.saturating_add(len - 1)))?;
        Ok(Some(byte_start))
    }

    fn block_address(&self, byte_offset: usize) -> Result<(u32, usize), MemoryError> {
        let block = self
            .base_block
            .checked_add(
                u32::try_from(byte_offset / SD_BLOCK_SIZE)
                    .map_err(|_| MemoryError::out_of_range(byte_offset))?,
            )
            .ok_or_else(|| MemoryError::out_of_range(byte_offset))?;
        Ok((block, byte_offset % SD_BLOCK_SIZE))
    }

    fn read_image_word(&self, word_index: usize) -> Result<u14, MemoryError> {
        Ok(self.read_image_raw_word(word_index)? & U14_MAX)
    }

    fn read_image_raw_word(&self, word_index: usize) -> Result<u14, MemoryError> {
        let (block, byte_offset) = self.image_byte_address(word_index)?;
        self.with_block(block, |bytes| {
            u14::from(u16::from_le_bytes([
                bytes[byte_offset],
                bytes[byte_offset + 1],
            ]))
        })
    }
}

impl<
        DEVICE,
        const TYPE_CAPACITY: usize,
        const LABEL_CAPACITY: usize,
        const PROGRAM_CAPACITY: usize,
        const RAM_CAPACITY: usize,
    > Memory for SdMemory<DEVICE, TYPE_CAPACITY, LABEL_CAPACITY, PROGRAM_CAPACITY, RAM_CAPACITY>
where
    DEVICE: SdBlockDevice,
{
    fn read_ram_byte(&self, address: u14) -> Result<u7, MemoryError> {
        let byte_offset = self
            .ram_range(address, 1)?
            .ok_or_else(|| MemoryError::out_of_range(usize::from(address)))?;
        let (block, offset) = self.block_address(byte_offset)?;
        self.with_block(block, |bytes| bytes[offset] & U7_MAX)
    }
    fn write_ram_byte(&mut self, address: u14, value: u7) -> Result<(), MemoryError> {
        let byte_offset = self
            .ram_range(address, 1)?
            .ok_or_else(|| MemoryError::out_of_range(usize::from(address)))?;
        let (block, offset) = self.block_address(byte_offset)?;
        self.update_block(block, |bytes| bytes[offset] = value & U7_MAX)
    }
    fn read_ram_bytes(&self, start: u14, output: &mut [u7]) -> Result<(), MemoryError> {
        let Some(mut byte_offset) = self.ram_range(start, output.len())? else {
            return Ok(());
        };
        let mut copied = 0;
        while copied < output.len() {
            let (block, block_offset) = self.block_address(byte_offset)?;
            let count = (SD_BLOCK_SIZE - block_offset).min(output.len() - copied);
            self.with_block(block, |bytes| {
                output[copied..copied + count]
                    .copy_from_slice(&bytes[block_offset..block_offset + count]);
            })?;
            byte_offset += count;
            copied += count;
        }
        for value in output {
            *value &= U7_MAX;
        }
        Ok(())
    }
    fn write_ram_bytes(&mut self, start: u14, values: &[u7]) -> Result<(), MemoryError> {
        let Some(mut byte_offset) = self.ram_range(start, values.len())? else {
            return Ok(());
        };
        let mut copied = 0;
        while copied < values.len() {
            let (block, block_offset) = self.block_address(byte_offset)?;
            let count = (SD_BLOCK_SIZE - block_offset).min(values.len() - copied);
            self.update_block(block, |bytes| {
                for (target, value) in bytes[block_offset..block_offset + count]
                    .iter_mut()
                    .zip(&values[copied..copied + count])
                {
                    *target = *value & U7_MAX;
                }
            })?;
            byte_offset += count;
            copied += count;
        }
        Ok(())
    }
    fn start_address(&self) -> u14 {
        // Memory's current accessor cannot return an I/O error. Match the
        // runtime's existing fallback for an unavailable entry address.
        self.read_image_word(Self::METADATA_START).unwrap_or(0)
    }

    fn stack_pointer_start(&self) -> u14 {
        RAM_CAPACITY.min(usize::from(U14_MAX)) as u14
    }

    fn get_type(
        &self,
        index: nineto5_lang::CalendarTypeIndex,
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
        if self.is_label_type(kind.into()) && usize::from(day) >= self.program_limit() {
            return Err(MemoryError::out_of_range(usize::from(day)));
        }
        Ok(Label { day, kind })
    }

    fn read_rom_word(&self, index: u14) -> Result<u14, MemoryError> {
        let address = usize::from(index);
        if !(Self::PROGRAM_START..self.program_limit()).contains(&address) {
            return Err(MemoryError::out_of_range(address));
        }
        self.read_image_word(usize::from(index))
    }
}
