//! Linked calendar image: schedules, shared day map, and label table.
//!
//! Produced by [`nineto5_sck`] and loaded by the host via
//! `Machine::from_bytecode_calendar`. The compile-time name→index map lives on
//! the SCK `Compiler`, not on this image. Label-index allocation cursors also
//! stay on the compiler.

use crate::memory::{Memory, MemoryError};
use crate::std::vec::Vec;
use crate::types::{CalendarTypeDescriptor, CalendarTypeIndex};
use nineto5_core::{CalendarDay, u7, u14};
use serde::{Deserialize, Serialize};
use zerocopy::{AsBytes, FromBytes, FromZeroes};

pub mod ram;
pub mod rom;

pub use ram::CalendarFixedRam;
pub use ram::CalendarRam;
pub use rom::CalendarFixedRom;
pub use rom::CalendarRom;

/// Index of a legacy generic record in the compiler's record metadata.
pub type CalendarRecordIndex = u7;

/// Built-in types used by the compiler, interned alongside composite types.
pub const PRIMITIVE_CALENDAR_TYPES: [CalendarTypeDescriptor; 9] = [
    CalendarTypeDescriptor::Label,
    CalendarTypeDescriptor::Bool,
    CalendarTypeDescriptor::Char,
    CalendarTypeDescriptor::U7,
    CalendarTypeDescriptor::I7,
    CalendarTypeDescriptor::U14,
    CalendarTypeDescriptor::I14,
    CalendarTypeDescriptor::F14,
    CalendarTypeDescriptor::Type,
];

/// Storage spans for the built-in types, in the same order as
/// [`PRIMITIVE_CALENDAR_TYPES`].
/// Runtime label target: a calendar-word code address or RAM-byte value
/// address, selected by `kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Label {
    /// Linked u14 address. A `Label` calendar type means a calendar-word
    /// address; other types mean a zero-based RAM byte offset.
    pub day: CalendarDay,
    /// Header-value type.
    pub kind: CalendarTypeIndex,
}

/// Entry metadata stored after the ROM program in [`CalendarRom`].
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, AsBytes, FromZeroes, FromBytes,
)]
#[repr(C)]
pub struct CalendarMetadata {
    /// u14 program address of the entry instruction.
    pub start_address: u14,
}

const _: [(); 0] = [(); core::mem::size_of::<CalendarMetadata>() % core::mem::size_of::<u14>()];

impl CalendarMetadata {
    /// Number of u14 words occupied by the metadata section.
    pub const WORD_COUNT: usize = core::mem::size_of::<Self>() / core::mem::size_of::<u14>();
}

impl Default for CalendarMetadata {
    fn default() -> Self {
        Self { start_address: 0 }
    }
}

/// Runtime image with configurable type, label, ROM, and RAM capacities.
pub trait Calendar {
    fn metadata(&self) -> &CalendarMetadata;
    /// Decode the runtime type table into semantic calendar types.
    fn types(&self) -> Vec<CalendarTypeDescriptor>;
    fn program_words(&self) -> &[u14];
    fn ram_bytes_mut(&mut self) -> &mut [u7];
    fn as_u14_words(&self) -> &[u14];
    fn as_u14_words_mut(&mut self) -> &mut [u14];
}

#[derive(Debug, Clone, Serialize, Deserialize, FromZeroes, FromBytes)]
#[repr(C)]
pub struct CalendarRomRam<R: Memory, M: Memory> {
    /// ROM backend containing code and calendar metadata.
    pub rom: R,
    /// RAM backend containing mutable data and stack storage.
    pub ram: M,
}

/// Dynamically sized calendar using vector-backed ROM and RAM sections.
pub type CalendarVec = CalendarRomRam<CalendarRom, CalendarRam>;

/// Calendar with a 24K-byte ROM and 8K-byte RAM (32 KiB total storage).
pub type Calendar32k = CalendarRomRam<
    CalendarFixedRom<128, 1024, { 13_107 - (2 * 128 + 2 * 1024 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<6_554>,
>;
/// Calendar with a 12K-byte ROM and 4K-byte RAM (16 KiB total storage).
pub type Calendar16k = CalendarRomRam<
    CalendarFixedRom<128, 1024, { 6_553 - (2 * 128 + 2 * 1024 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<3_278>,
>;
/// Calendar with a 6K-byte ROM and 2K-byte RAM (8 KiB total storage).
pub type Calendar8k = CalendarRomRam<
    CalendarFixedRom<128, 512, { 3_276 - (2 * 128 + 2 * 512 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<1_640>,
>;
/// Calendar with a 3K-byte ROM and 1K-byte RAM (4 KiB total storage).
pub type Calendar4k = CalendarRomRam<
    CalendarFixedRom<64, 256, { 1_638 - (2 * 64 + 2 * 256 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<820>,
>;

/// RAM-heavy 8K profile: 8 KiB ROM and 8 KiB RAM (16 KiB total).
pub type CalendarRam16k = CalendarRomRam<
    CalendarFixedRom<128, 512, { 4_096 - (2 * 128 + 2 * 512 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<8_192>,
>;
/// RAM-heavy 32K profile: 16 KiB ROM and 16 KiB RAM.
pub type CalendarRam32k = CalendarRomRam<
    CalendarFixedRom<128, 1024, { 8_192 - (2 * 128 + 2 * 1024 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<16_384>,
>;
/// RAM-heavy 4K profile: 4 KiB ROM and 4 KiB RAM (8 KiB total).
pub type CalendarRam8k = CalendarRomRam<
    CalendarFixedRom<128, 256, { 2_048 - (2 * 128 + 2 * 256 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<4_096>,
>;
/// RAM-heavy 2K profile: 2 KiB ROM and 2 KiB RAM (4 KiB total).
pub type CalendarRam4k = CalendarRomRam<
    CalendarFixedRom<64, 128, { 1_024 - (2 * 64 + 2 * 128 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<2_048>,
>;

/// 128-byte profile with six type slots and two labels.
pub type Calendar128 = CalendarRomRam<
    CalendarFixedRom<6, 2, { 51 - (2 * 6 + 2 * 2 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<26>,
>;
/// 128-byte RAM profile with six type slots and two labels.
pub type CalendarRam128 = CalendarRomRam<
    CalendarFixedRom<6, 2, { 32 - (2 * 6 + 2 * 2 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<64>,
>;

/// Compact 256 profile: one custom type, eight labels.
pub type Calendar256 = CalendarRomRam<
    CalendarFixedRom<10, 8, { 102 - (2 * 10 + 2 * 8 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<52>,
>;
/// Compact 512 profile: seven custom types and sixteen labels.
pub type Calendar512 = CalendarRomRam<
    CalendarFixedRom<16, 16, { 204 - (2 * 16 + 2 * 16 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<104>,
>;
/// Compact 1-KiB profile: seven custom types and thirty-two labels.
pub type Calendar1k = CalendarRomRam<
    CalendarFixedRom<16, 32, { 409 - (2 * 16 + 2 * 32 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<206>,
>;
/// Compact 2-KiB profile: twenty-three custom types and sixty-four labels.
pub type Calendar2k = CalendarRomRam<
    CalendarFixedRom<32, 64, { 819 - (2 * 32 + 2 * 64 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<410>,
>;
/// RAM-heavy 128 profile: 128-byte ROM and 128-byte RAM.
pub type CalendarRam256 = CalendarRomRam<
    CalendarFixedRom<10, 2, { 64 - (2 * 10 + 2 * 2 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<128>,
>;
/// RAM-heavy 256 profile: 256-byte ROM and 256-byte RAM.
pub type CalendarRam512 = CalendarRomRam<
    CalendarFixedRom<10, 8, { 128 - (2 * 10 + 2 * 8 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<256>,
>;
/// RAM-heavy 512 profile: 512-byte ROM and 512-byte RAM.
pub type CalendarRam1k = CalendarRomRam<
    CalendarFixedRom<16, 16, { 256 - (2 * 16 + 2 * 16 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<512>,
>;
/// RAM-heavy 1-KiB profile: 1-KiB ROM and 1-KiB RAM.
pub type CalendarRam2k = CalendarRomRam<
    CalendarFixedRom<16, 32, { 512 - (2 * 16 + 2 * 32 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<1_024>,
>;

const _: [(); Calendar128::MEMORY_WORDS * 2 + Calendar128::RAM_CAPACITY] =
    [(); core::mem::size_of::<Calendar128>()];
const _: [(); CalendarRam128::MEMORY_WORDS * 2 + CalendarRam128::RAM_CAPACITY] =
    [(); core::mem::size_of::<CalendarRam128>()];
const _: [(); Calendar32k::MEMORY_WORDS * core::mem::size_of::<u14>() + Calendar32k::RAM_CAPACITY] =
    [(); core::mem::size_of::<Calendar32k>()];
const _: [(); Calendar16k::MEMORY_WORDS * 2 + Calendar16k::RAM_CAPACITY] =
    [(); core::mem::size_of::<Calendar16k>()];
const _: [(); Calendar8k::MEMORY_WORDS * 2 + Calendar8k::RAM_CAPACITY] =
    [(); core::mem::size_of::<Calendar8k>()];
const _: [(); Calendar4k::MEMORY_WORDS * 2 + Calendar4k::RAM_CAPACITY] =
    [(); core::mem::size_of::<Calendar4k>()];
const _: [(); Calendar256::MEMORY_WORDS * 2 + Calendar256::RAM_CAPACITY] =
    [(); core::mem::size_of::<Calendar256>()];
const _: [(); Calendar512::MEMORY_WORDS * 2 + Calendar512::RAM_CAPACITY] =
    [(); core::mem::size_of::<Calendar512>()];
const _: [(); Calendar1k::MEMORY_WORDS * 2 + Calendar1k::RAM_CAPACITY] =
    [(); core::mem::size_of::<Calendar1k>()];
const _: [(); Calendar2k::MEMORY_WORDS * 2 + Calendar2k::RAM_CAPACITY] =
    [(); core::mem::size_of::<Calendar2k>()];
const _: [(); CalendarRam256::MEMORY_WORDS * 2 + CalendarRam256::RAM_CAPACITY] =
    [(); core::mem::size_of::<CalendarRam256>()];
const _: [(); CalendarRam512::MEMORY_WORDS * 2 + CalendarRam512::RAM_CAPACITY] =
    [(); core::mem::size_of::<CalendarRam512>()];
const _: [(); CalendarRam1k::MEMORY_WORDS * 2 + CalendarRam1k::RAM_CAPACITY] =
    [(); core::mem::size_of::<CalendarRam1k>()];
const _: [(); CalendarRam2k::MEMORY_WORDS * 2 + CalendarRam2k::RAM_CAPACITY] =
    [(); core::mem::size_of::<CalendarRam2k>()];
const _: [(); CalendarRam16k::MEMORY_WORDS * 2 + CalendarRam16k::RAM_CAPACITY] =
    [(); core::mem::size_of::<CalendarRam16k>()];
const _: [(); CalendarRam32k::MEMORY_WORDS * 2 + CalendarRam32k::RAM_CAPACITY] =
    [(); core::mem::size_of::<CalendarRam32k>()];
const _: [(); CalendarRam8k::MEMORY_WORDS * 2 + CalendarRam8k::RAM_CAPACITY] =
    [(); core::mem::size_of::<CalendarRam8k>()];
const _: [(); CalendarRam4k::MEMORY_WORDS * 2 + CalendarRam4k::RAM_CAPACITY] =
    [(); core::mem::size_of::<CalendarRam4k>()];

impl<R: Memory + Default, M: Memory + Default> Default for CalendarRomRam<R, M> {
    fn default() -> Self {
        Self {
            rom: R::default(),
            ram: M::default(),
        }
    }
}

impl<R: Memory + Default, M: Memory + Default> CalendarRomRam<R, M> {
    pub fn new() -> Self {
        Self::default()
    }
}

impl<R: Memory, M: Memory> CalendarRomRam<R, M> {
    pub const fn from_backends(rom: R, ram: M) -> Self {
        Self { rom, ram }
    }
}

impl<
    const TYPE_COUNT: usize,
    const LABEL_COUNT: usize,
    const PROGRAM_COUNT: usize,
    const RAM_COUNT: usize,
>
    CalendarRomRam<
        CalendarFixedRom<TYPE_COUNT, LABEL_COUNT, PROGRAM_COUNT>,
        CalendarFixedRam<RAM_COUNT>,
    >
{
    pub const TYPE_CAPACITY: usize = TYPE_COUNT;
    pub const LABEL_CAPACITY: usize = LABEL_COUNT;
    pub const PROGRAM_CAPACITY: usize = PROGRAM_COUNT;
    pub const RAM_CAPACITY: usize = RAM_COUNT;
    pub const TYPES_CAPACITY: usize = TYPE_COUNT;
    pub const LABELS_CAPACITY: usize = LABEL_COUNT;
    pub const PROGRAM_WORD_CAPACITY: usize = PROGRAM_COUNT;
    pub const METADATA_WORDS: usize = CalendarMetadata::WORD_COUNT;
    pub const TYPES_START: usize =
        CalendarFixedRom::<TYPE_COUNT, LABEL_COUNT, PROGRAM_COUNT>::TYPES_START;
    pub const LABELS_START: usize =
        CalendarFixedRom::<TYPE_COUNT, LABEL_COUNT, PROGRAM_COUNT>::LABELS_START;
    pub const LABEL_KINDS_START: usize =
        CalendarFixedRom::<TYPE_COUNT, LABEL_COUNT, PROGRAM_COUNT>::LABEL_KINDS_START;
    pub const PROGRAM_START: usize =
        CalendarFixedRom::<TYPE_COUNT, LABEL_COUNT, PROGRAM_COUNT>::PROGRAM_START;
    pub const PROGRAM_END: usize =
        CalendarFixedRom::<TYPE_COUNT, LABEL_COUNT, PROGRAM_COUNT>::PROGRAM_END;
    pub const METADATA_START: usize =
        CalendarFixedRom::<TYPE_COUNT, LABEL_COUNT, PROGRAM_COUNT>::METADATA_START;
    pub const MEMORY_WORDS: usize =
        CalendarFixedRom::<TYPE_COUNT, LABEL_COUNT, PROGRAM_COUNT>::MEMORY_WORDS;
}

impl<
    const TYPE_COUNT: usize,
    const LABEL_COUNT: usize,
    const PROGRAM_COUNT: usize,
    const RAM_COUNT: usize,
> Calendar
    for CalendarRomRam<
        CalendarFixedRom<TYPE_COUNT, LABEL_COUNT, PROGRAM_COUNT>,
        CalendarFixedRam<RAM_COUNT>,
    >
{
    fn types(&self) -> Vec<CalendarTypeDescriptor> {
        self.rom.types.to_vec()
    }
    fn program_words(&self) -> &[u14] {
        &self.rom.program
    }
    fn ram_bytes_mut(&mut self) -> &mut [u7] {
        &mut self.ram.bytes
    }
    fn metadata(&self) -> &CalendarMetadata {
        &self.rom.metadata
    }
    fn as_u14_words(&self) -> &[u14] {
        self.rom.as_u14_words()
    }
    fn as_u14_words_mut(&mut self) -> &mut [u14] {
        self.rom.as_u14_words_mut()
    }
}

impl Calendar for CalendarRomRam<CalendarRom, CalendarRam> {
    fn metadata(&self) -> &CalendarMetadata {
        let start = self.rom.metadata_start();
        CalendarMetadata::ref_from(
            self.rom.words[start..start + CalendarMetadata::WORD_COUNT].as_bytes(),
        )
        .expect("calendar metadata words have their declared representation")
    }

    fn types(&self) -> Vec<CalendarTypeDescriptor> {
        (0..self.rom.type_capacity())
            .map(|index| {
                self.rom
                    .get_type(index as u7)
                    .unwrap_or(CalendarTypeDescriptor::Empty)
            })
            .collect()
    }

    fn program_words(&self) -> &[u14] {
        let start = self.rom.program_start();
        &self.rom.words[start..start + self.rom.program_capacity()]
    }

    fn ram_bytes_mut(&mut self) -> &mut [u7] {
        &mut self.ram.bytes
    }

    fn as_u14_words(&self) -> &[u14] {
        &self.rom.words
    }

    fn as_u14_words_mut(&mut self) -> &mut [u14] {
        &mut self.rom.words
    }
}

impl<R: Memory, M: Memory> Memory for CalendarRomRam<R, M> {
    fn read_ram_byte(&self, address: u14) -> Result<u7, MemoryError> {
        self.ram.read_ram_byte(address)
    }

    fn start_address(&self) -> u14 {
        self.rom.start_address()
    }

    fn stack_pointer_start(&self) -> u14 {
        self.ram.stack_pointer_start()
    }

    fn get_label(&self, index: u14) -> Result<Label, MemoryError> {
        self.rom.get_label(index)
    }

    fn write_ram_byte(&mut self, address: u14, value: u7) -> Result<(), MemoryError> {
        self.ram.write_ram_byte(address, value)
    }

    fn read_ram_bytes(&self, start: u14, output: &mut [u7]) -> Result<(), MemoryError> {
        self.ram.read_ram_bytes(start, output)
    }

    fn write_ram_bytes(&mut self, start: u14, values: &[u7]) -> Result<(), MemoryError> {
        self.ram.write_ram_bytes(start, values)
    }

    fn clear_ram_range(&mut self, start: u14, count: usize) -> Result<(), MemoryError> {
        self.ram.clear_ram_range(start, count)
    }

    fn get_type(&self, index: CalendarTypeIndex) -> Result<CalendarTypeDescriptor, MemoryError> {
        self.rom.get_type(index)
    }

    fn read_rom_word(&self, index: u14) -> Result<u14, MemoryError> {
        self.rom.read_rom_word(index)
    }
}

#[cfg(all(test, feature = "std"))]
mod tests {
    use super::*;
    use crate::{Package, SourceMap};
    use nineto5_core::U7_MAX;

    fn set_rom_byte(calendar: &mut Calendar32k, address: usize, value: u7) {
        let word = &mut calendar.as_u14_words_mut()[address];
        *word = (*word & !u14::from(U7_MAX)) | u14::from(value & U7_MAX);
    }

    #[test]
    fn postcard_round_trip_empty_image() {
        let mut package = Package::default();
        let mut source_map = SourceMap::default();
        source_map.entry = 0;
        source_map.schedules.push(crate::schedule::Schedule::new());
        package.source_map = source_map;
        let loaded = Package::from_bytes(&package.to_bytes().unwrap()).unwrap();
        assert_eq!(loaded.source_map.entry, 0);
        assert_eq!(loaded.source_map.schedules.len(), 1);
    }

    #[test]
    fn postcard_round_trip_preserves_day_values() {
        let mut package = Package::default();
        let day_a = package.calendar_type.program_start() + 30;
        let day_b = package.calendar_type.program_start() + 10;
        package.rom[day_a] = 1;
        package.rom[day_b] = 2;
        let loaded = Package::from_bytes(&package.to_bytes().unwrap()).unwrap();
        assert_eq!(
            loaded.read_rom_word(u14::try_from(day_b).unwrap()).unwrap() & u14::from(U7_MAX),
            2
        );
        assert_eq!(
            loaded.read_rom_word(u14::try_from(day_a).unwrap()).unwrap() & u14::from(U7_MAX),
            1
        );
    }

    #[test]
    fn maximum_day_round_trips() {
        let mut calendar = Calendar32k::new();
        let last = Calendar32k::PROGRAM_END - 1;
        set_rom_byte(&mut calendar, last, 1);
        assert_eq!(calendar.as_u14_words()[last] & u14::from(U7_MAX), 1);
        assert_eq!(calendar.as_u14_words()[last - 1] & u14::from(U7_MAX), 0);
    }
}
