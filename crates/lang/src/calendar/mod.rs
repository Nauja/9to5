//! Linked calendar image: schedules, shared day map, and label table.
//!
//! Produced by [`nineto5_sck`] and loaded by the host via
//! `Machine::from_bytecode_calendar`. The compile-time name→index map lives on
//! the SCK `Compiler`, not on this image. Label-index allocation cursors also
//! stay on the compiler.

use crate::memory::{Memory, MemoryError};
use nineto5_core::{CalendarDay, U14, U7, U7_MAX};
use serde::{Deserialize, Serialize};
use zerocopy::{AsBytes, FromBytes, FromZeroes};

pub mod ram;
pub mod rom;

pub use ram::CalendarFixedRam;
pub use ram::CalendarRam;
pub use rom::CalendarFixedRom;
pub use rom::CalendarRom;

/// Index of a type in the fixed calendar type table.
pub type CalendarTypeIndex = U7;

/// Built-in types used by the compiler, interned alongside composite types.
pub const PRIMITIVE_CALENDAR_TYPES: [CalendarValueType; 9] = [
    CalendarValueType::Label,
    CalendarValueType::Bool,
    CalendarValueType::Char,
    CalendarValueType::U7,
    CalendarValueType::I7,
    CalendarValueType::U14,
    CalendarValueType::I14,
    CalendarValueType::F14,
    CalendarValueType::Type,
];

/// Storage spans for the built-in types, in the same order as
/// [`PRIMITIVE_CALENDAR_TYPES`].
pub const PRIMITIVE_CALENDAR_TYPE_SPANS: [U14; 9] = [2, 1, 1, 1, 1, 2, 2, 2, 2];

/// Two-byte runtime type descriptor stored directly in the calendar word
/// image. A byte tag plus byte payload avoids enum padding, so the complete
/// calendar can be viewed as U14 words. Composite types store their type-table
/// index in the payload.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, AsBytes, FromZeroes, FromBytes,
)]
#[repr(C)]
pub struct CalendarValueType {
    tag: u8,
    payload: u8,
}

const _: [(); 2] = [(); core::mem::size_of::<CalendarValueType>()];

const TYPE_LABEL: u8 = 0;
const TYPE_BOOL: u8 = 1;
const TYPE_CHAR: u8 = 2;
const TYPE_U7: u8 = 3;
const TYPE_I7: u8 = 4;
const TYPE_U14: u8 = 5;
const TYPE_I14: u8 = 6;
const TYPE_F14: u8 = 7;
const TYPE_TYPE: u8 = 8;
const TYPE_ARRAY: u8 = 9;
const TYPE_PTR: u8 = 10;
const TYPE_RECORD: u8 = 11;
const TYPE_EMPTY: u8 = u8::MAX;

#[allow(non_upper_case_globals, non_snake_case)]
impl CalendarValueType {
    /// Decode the two-byte descriptor stored in one calendar word.
    pub const fn from_word(word: U14) -> Option<Self> {
        let [tag, payload] = word.to_le_bytes();
        let kind = Self { tag, payload };
        if kind.is_valid_tag() {
            Some(kind)
        } else {
            None
        }
    }

    /// Encode this descriptor in one little-endian U14 word.
    pub const fn to_word(self) -> U14 {
        U14::from_le_bytes([self.tag, self.payload])
    }

    pub const Label: Self = Self::new(TYPE_LABEL, 0);
    pub const Bool: Self = Self::new(TYPE_BOOL, 0);
    pub const Char: Self = Self::new(TYPE_CHAR, 0);
    pub const U7: Self = Self::new(TYPE_U7, 0);
    pub const I7: Self = Self::new(TYPE_I7, 0);
    pub const U14: Self = Self::new(TYPE_U14, 0);
    pub const I14: Self = Self::new(TYPE_I14, 0);
    pub const F14: Self = Self::new(TYPE_F14, 0);
    pub const Type: Self = Self::new(TYPE_TYPE, 0);
    /// Unused type-table slot. Reading this descriptor reports no type.
    pub const EMPTY: Self = Self::new(TYPE_EMPTY, 0);

    pub const fn Array(index: CalendarTypeIndex) -> Self {
        Self::new(TYPE_ARRAY, index)
    }

    pub const fn Ptr(index: CalendarTypeIndex) -> Self {
        Self::new(TYPE_PTR, index)
    }

    pub const fn Record(index: CalendarTypeIndex) -> Self {
        Self::new(TYPE_RECORD, index)
    }

    const fn new(tag: u8, payload: u8) -> Self {
        Self { tag, payload }
    }

    pub const fn array_element(self) -> Option<CalendarTypeIndex> {
        if self.tag == TYPE_ARRAY {
            Some(self.payload)
        } else {
            None
        }
    }

    pub const fn pointer_target(self) -> Option<CalendarTypeIndex> {
        if self.tag == TYPE_PTR {
            Some(self.payload)
        } else {
            None
        }
    }

    pub const fn record_index(self) -> Option<CalendarTypeIndex> {
        if self.tag == TYPE_RECORD {
            Some(self.payload)
        } else {
            None
        }
    }

    pub const fn is_array(self) -> bool {
        self.tag == TYPE_ARRAY
    }
    pub const fn is_pointer(self) -> bool {
        self.tag == TYPE_PTR
    }
    pub const fn is_record(self) -> bool {
        self.tag == TYPE_RECORD
    }

    pub const fn is_composite(self) -> bool {
        self.is_array() || self.is_record()
    }

    pub const fn is_valid_tag(self) -> bool {
        self.tag <= TYPE_RECORD
    }
}

impl Default for CalendarValueType {
    fn default() -> Self {
        Self::Label
    }
}

impl CalendarValueType {
    pub fn pointee_type(
        self,
        get_type: &mut dyn FnMut(U14) -> Option<CalendarValueType>,
    ) -> Option<Self> {
        self.pointer_target()
            .and_then(|index| Self::from_table(U14::from(index), get_type))
    }

    pub const fn is_signed(self) -> bool {
        matches!(self, Self::I7 | Self::I14)
    }

    pub const fn width_bits(self) -> Option<u8> {
        Some(match self.tag {
            TYPE_LABEL | TYPE_U14 | TYPE_I14 | TYPE_F14 | TYPE_TYPE | TYPE_PTR => 14,
            TYPE_BOOL | TYPE_CHAR | TYPE_U7 | TYPE_I7 => 7,
            TYPE_ARRAY | TYPE_RECORD => return None,
            _ => return None,
        })
    }

    pub fn cast_to(self, destination: Self, value: u32) -> Option<u32> {
        let source_width = self.width_bits()?;
        let destination_width = destination.width_bits()?;
        let source_mask = (1u32 << source_width) - 1;
        let destination_mask = (1u32 << destination_width) - 1;
        let raw = value & source_mask;
        let extended = if self.is_signed() {
            let shift = 32 - u32::from(source_width);
            (((raw << shift) as i32) >> shift) as u32
        } else {
            raw
        };
        Some(extended & destination_mask)
    }

    /// Read a type's storage span from the parallel fixed-capacity span table.
    pub fn span_at(type_index: U14, spans: &[U14]) -> Option<U14> {
        spans.get(usize::from(type_index)).copied()
    }

    /// Look up the type descriptor at `type_index`.
    pub fn from_table(
        type_index: U14,
        get_type: &mut dyn FnMut(U14) -> Option<CalendarValueType>,
    ) -> Option<Self> {
        get_type(type_index).filter(|kind| kind.is_valid_tag())
    }

    /// Look up an entry from the contiguous fixed-capacity type table.
    pub fn from_slice(type_index: U14, types: &[CalendarValueType]) -> Option<Self> {
        Self::from_table(type_index, &mut |index| {
            types.get(usize::from(index)).copied()
        })
    }

    /// Find an entry represented by this descriptor. Composite arrays with
    /// different spans share a descriptor, so callers needing an exact array
    /// type must retain its type index instead of using this lookup.
    pub fn index_of_type_with(
        calendar_type: CalendarValueType,
        get_type: &mut dyn FnMut(U14) -> Option<CalendarValueType>,
    ) -> Option<U14> {
        let mut index: U14 = 0;
        while index <= U14::from(U7_MAX) {
            if get_type(index) == Some(calendar_type) {
                return Some(index);
            }
            index = index.checked_add(1)?;
        }
        None
    }
}

/// Runtime label target: a calendar-word code address or RAM-byte value
/// address, selected by `kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Label {
    /// Linked U14 address. A `Label` calendar type means a calendar-word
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
    /// U14 program address of the entry instruction.
    pub start_address: U14,
}

const _: [(); 0] = [(); core::mem::size_of::<CalendarMetadata>() % core::mem::size_of::<U14>()];

impl CalendarMetadata {
    /// Number of U14 words occupied by the metadata section.
    pub const WORD_COUNT: usize = core::mem::size_of::<Self>() / core::mem::size_of::<U14>();
}

impl Default for CalendarMetadata {
    fn default() -> Self {
        Self { start_address: 0 }
    }
}

/// Runtime image with configurable type, label, ROM, and RAM capacities.
pub trait Calendar {
    fn metadata(&self) -> &CalendarMetadata;
    fn types(&self) -> &[CalendarValueType];
    fn type_spans(&self) -> &[U14];
    fn program_words(&self) -> &[U14];
    fn ram_bytes_mut(&mut self) -> &mut [U7];
    fn as_u14_words(&self) -> &[U14];
    fn as_u14_words_mut(&mut self) -> &mut [U14];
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

/// ROM-heavy 16K profile: about 28.8 KiB ROM and 3.2 KiB RAM (32 KiB total).
pub type CalendarRom16k = CalendarRomRam<
    CalendarFixedRom<128, 1024, { 14_745 - (2 * 128 + 2 * 1024 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<3_278>,
>;
/// ROM-heavy 8K profile: 14,744 bytes ROM and 1,640 bytes RAM (16 KiB total).
pub type CalendarRom8k = CalendarRomRam<
    CalendarFixedRom<128, 1024, { 7_372 - (2 * 128 + 2 * 1024 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<1_640>,
>;
/// ROM-heavy 4K profile: 7,372 bytes ROM and 820 bytes RAM (8 KiB total).
pub type CalendarRom4k = CalendarRomRam<
    CalendarFixedRom<128, 512, { 3_686 - (2 * 128 + 2 * 512 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<820>,
>;
/// ROM-heavy 2K profile: 3,686 bytes ROM and 410 bytes RAM (4 KiB total).
pub type CalendarRom2k = CalendarRomRam<
    CalendarFixedRom<64, 256, { 1_843 - (2 * 64 + 2 * 256 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<410>,
>;
/// RAM-heavy 8K profile: 8 KiB ROM and 8 KiB RAM (16 KiB total).
pub type CalendarRam16k = CalendarRomRam<
    CalendarFixedRom<128, 512, { 4_096 - (2 * 128 + 2 * 512 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<8_192>,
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
/// Smallest executable base profile: one custom type, two labels, and one program word.
pub type Calendar64 = CalendarRomRam<
    CalendarFixedRom<10, 2, { 26 - (2 * 10 + 2 * 2 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<12>,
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
/// ROM-heavy 128 profile: 230-byte ROM and 26-byte RAM.
pub type CalendarRom128 = CalendarRomRam<
    CalendarFixedRom<10, 16, { 115 - (2 * 10 + 2 * 16 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<26>,
>;
/// RAM-heavy 128 profile: 128-byte ROM and 128-byte RAM.
pub type CalendarRam256 = CalendarRomRam<
    CalendarFixedRom<10, 2, { 64 - (2 * 10 + 2 * 2 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<128>,
>;
/// ROM-heavy 256 profile: 460-byte ROM and 52-byte RAM.
pub type CalendarRom256 = CalendarRomRam<
    CalendarFixedRom<16, 32, { 230 - (2 * 16 + 2 * 32 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<52>,
>;
/// RAM-heavy 256 profile: 256-byte ROM and 256-byte RAM.
pub type CalendarRam512 = CalendarRomRam<
    CalendarFixedRom<10, 8, { 128 - (2 * 10 + 2 * 8 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<256>,
>;
/// ROM-heavy 512 profile: 920-byte ROM and 104-byte RAM.
pub type CalendarRom512 = CalendarRomRam<
    CalendarFixedRom<32, 64, { 460 - (2 * 32 + 2 * 64 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<104>,
>;
/// RAM-heavy 512 profile: 512-byte ROM and 512-byte RAM.
pub type CalendarRam1k = CalendarRomRam<
    CalendarFixedRom<16, 16, { 256 - (2 * 16 + 2 * 16 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<512>,
>;
/// ROM-heavy 1-KiB profile: 1,842-byte ROM and 206-byte RAM.
pub type CalendarRom1k = CalendarRomRam<
    CalendarFixedRom<32, 64, { 921 - (2 * 32 + 2 * 64 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<206>,
>;
/// RAM-heavy 1-KiB profile: 1-KiB ROM and 1-KiB RAM.
pub type CalendarRam2k = CalendarRomRam<
    CalendarFixedRom<16, 32, { 512 - (2 * 16 + 2 * 32 + CalendarMetadata::WORD_COUNT) }>,
    CalendarFixedRam<1_024>,
>;

const _: [(); Calendar128::MEMORY_WORDS * 2 + Calendar128::RAM_CAPACITY] =
    [(); core::mem::size_of::<Calendar128>()];
const _: [(); Calendar64::MEMORY_WORDS * 2 + Calendar64::RAM_CAPACITY] =
    [(); core::mem::size_of::<Calendar64>()];
const _: [(); CalendarRam128::MEMORY_WORDS * 2 + CalendarRam128::RAM_CAPACITY] =
    [(); core::mem::size_of::<CalendarRam128>()];
const _: [(); Calendar32k::MEMORY_WORDS * core::mem::size_of::<U14>() + Calendar32k::RAM_CAPACITY] =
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
const _: [(); CalendarRom128::MEMORY_WORDS * 2 + CalendarRom128::RAM_CAPACITY] =
    [(); core::mem::size_of::<CalendarRom128>()];
const _: [(); CalendarRam256::MEMORY_WORDS * 2 + CalendarRam256::RAM_CAPACITY] =
    [(); core::mem::size_of::<CalendarRam256>()];
const _: [(); CalendarRom256::MEMORY_WORDS * 2 + CalendarRom256::RAM_CAPACITY] =
    [(); core::mem::size_of::<CalendarRom256>()];
const _: [(); CalendarRam512::MEMORY_WORDS * 2 + CalendarRam512::RAM_CAPACITY] =
    [(); core::mem::size_of::<CalendarRam512>()];
const _: [(); CalendarRom512::MEMORY_WORDS * 2 + CalendarRom512::RAM_CAPACITY] =
    [(); core::mem::size_of::<CalendarRom512>()];
const _: [(); CalendarRam1k::MEMORY_WORDS * 2 + CalendarRam1k::RAM_CAPACITY] =
    [(); core::mem::size_of::<CalendarRam1k>()];
const _: [(); CalendarRom1k::MEMORY_WORDS * 2 + CalendarRom1k::RAM_CAPACITY] =
    [(); core::mem::size_of::<CalendarRom1k>()];
const _: [(); CalendarRam2k::MEMORY_WORDS * 2 + CalendarRam2k::RAM_CAPACITY] =
    [(); core::mem::size_of::<CalendarRam2k>()];
const _: [(); CalendarRom16k::MEMORY_WORDS * 2 + CalendarRom16k::RAM_CAPACITY] =
    [(); core::mem::size_of::<CalendarRom16k>()];
const _: [(); CalendarRom8k::MEMORY_WORDS * 2 + CalendarRom8k::RAM_CAPACITY] =
    [(); core::mem::size_of::<CalendarRom8k>()];
const _: [(); CalendarRom4k::MEMORY_WORDS * 2 + CalendarRom4k::RAM_CAPACITY] =
    [(); core::mem::size_of::<CalendarRom4k>()];
const _: [(); CalendarRom2k::MEMORY_WORDS * 2 + CalendarRom2k::RAM_CAPACITY] =
    [(); core::mem::size_of::<CalendarRom2k>()];
const _: [(); CalendarRam16k::MEMORY_WORDS * 2 + CalendarRam16k::RAM_CAPACITY] =
    [(); core::mem::size_of::<CalendarRam16k>()];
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
    pub const TYPE_SPANS_START: usize =
        CalendarFixedRom::<TYPE_COUNT, LABEL_COUNT, PROGRAM_COUNT>::TYPE_SPANS_START;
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
    fn types(&self) -> &[CalendarValueType] {
        &self.rom.types
    }
    fn type_spans(&self) -> &[U14] {
        &self.rom.type_spans
    }
    fn program_words(&self) -> &[U14] {
        &self.rom.program
    }
    fn ram_bytes_mut(&mut self) -> &mut [U7] {
        &mut self.ram.bytes
    }
    fn metadata(&self) -> &CalendarMetadata {
        &self.rom.metadata
    }
    fn as_u14_words(&self) -> &[U14] {
        self.rom.as_u14_words()
    }
    fn as_u14_words_mut(&mut self) -> &mut [U14] {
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

    fn types(&self) -> &[CalendarValueType] {
        let words = &self.rom.words
            [self.rom.types_start()..self.rom.types_start() + self.rom.type_capacity()];
        // SAFETY: descriptors have the same two-byte representation as U14.
        unsafe { core::slice::from_raw_parts(words.as_ptr().cast(), words.len()) }
    }

    fn type_spans(&self) -> &[U14] {
        let start = self.rom.type_spans_start();
        &self.rom.words[start..start + self.rom.type_capacity()]
    }

    fn program_words(&self) -> &[U14] {
        let start = self.rom.program_start();
        &self.rom.words[start..start + self.rom.program_capacity()]
    }

    fn ram_bytes_mut(&mut self) -> &mut [U7] {
        &mut self.ram.bytes
    }

    fn as_u14_words(&self) -> &[U14] {
        &self.rom.words
    }

    fn as_u14_words_mut(&mut self) -> &mut [U14] {
        &mut self.rom.words
    }
}

impl<R: Memory, M: Memory> Memory for CalendarRomRam<R, M> {
    fn read_ram_byte(&self, address: U14) -> Result<U7, MemoryError> {
        self.ram.read_ram_byte(address)
    }

    fn start_address(&self) -> U14 {
        self.rom.start_address()
    }

    fn stack_pointer_start(&self) -> U14 {
        self.ram.stack_pointer_start()
    }

    fn get_label(&self, index: U14) -> Result<Label, MemoryError> {
        self.rom.get_label(index)
    }

    fn write_ram_byte(&mut self, address: U14, value: U7) -> Result<(), MemoryError> {
        self.ram.write_ram_byte(address, value)
    }

    fn read_ram_bytes(&self, start: U14, output: &mut [U7]) -> Result<(), MemoryError> {
        self.ram.read_ram_bytes(start, output)
    }

    fn write_ram_bytes(&mut self, start: U14, values: &[U7]) -> Result<(), MemoryError> {
        self.ram.write_ram_bytes(start, values)
    }

    fn clear_ram_range(&mut self, start: U14, count: usize) -> Result<(), MemoryError> {
        self.ram.clear_ram_range(start, count)
    }

    fn get_type(&self, index: U14) -> Result<CalendarValueType, MemoryError> {
        self.rom.get_type(index)
    }

    fn get_type_span(&self, index: U14) -> Result<U14, MemoryError> {
        self.rom.get_type_span(index)
    }

    fn read_rom_word(&self, index: U14) -> Result<U14, MemoryError> {
        self.rom.read_rom_word(index)
    }
}

#[cfg(all(test, feature = "std"))]
mod tests {
    use super::*;
    use crate::{Package, SourceMap};

    fn set_byte(calendar: &mut Calendar32k, address: usize, value: U7) {
        let word = &mut calendar.as_u14_words_mut()[address];
        *word = (*word & !U14::from(U7_MAX)) | U14::from(value & U7_MAX);
    }

    #[test]
    fn postcard_round_trip_empty_image() {
        let image = Calendar32k::new();
        let mut source_map = SourceMap::default();
        source_map.entry = 0;
        source_map.schedules.push(crate::schedule::Schedule::new());
        let package = Package::new(
            crate::CalendarType::Calendar32k,
            image.as_u14_words().to_vec(),
            source_map,
        );
        let loaded = Package::from_bytes(&package.to_bytes().unwrap()).unwrap();
        assert_eq!(loaded.source_map.entry, 0);
        assert_eq!(loaded.source_map.schedules.len(), 1);
    }

    #[test]
    fn postcard_round_trip_preserves_day_values() {
        let mut image = Calendar32k::new();
        let day_a = Calendar32k::PROGRAM_START + 30;
        let day_b = Calendar32k::PROGRAM_START + 10;
        set_byte(&mut image, day_a, 1);
        set_byte(&mut image, day_b, 2);
        let package = Package::new(
            crate::CalendarType::Calendar32k,
            image.as_u14_words().to_vec(),
            SourceMap::default(),
        );
        let loaded = Package::from_bytes(&package.to_bytes().unwrap()).unwrap();
        assert_eq!(
            loaded.read_rom_word(U14::try_from(day_b).unwrap()).unwrap() & U14::from(U7_MAX),
            2
        );
        assert_eq!(
            loaded.read_rom_word(U14::try_from(day_a).unwrap()).unwrap() & U14::from(U7_MAX),
            1
        );
    }

    #[test]
    fn maximum_day_round_trips() {
        let mut calendar = Calendar32k::new();
        let last = Calendar32k::PROGRAM_END - 1;
        set_byte(&mut calendar, last, 1);
        assert_eq!(calendar.as_u14_words()[last] & U14::from(U7_MAX), 1);
        assert_eq!(calendar.as_u14_words()[last - 1] & U14::from(U7_MAX), 0);
    }
}
