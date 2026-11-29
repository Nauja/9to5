//! Linked calendar image: schedules, shared day map, and label table.
//!
//! Produced by [`nineto5_sck`] and loaded by the host via
//! `Machine::from_bytecode_calendar`. The compile-time name→index map lives on
//! the SCK `Compiler`, not on this image. Label-index allocation cursors also
//! stay on the compiler.

use crate::memory::{Memory, MemoryError};
use nineto5_core::{ArenaIndex, ArenaWord, CalendarDay, U14, U14_MAX, U7, U7_MAX};
use serde::{Deserialize, Serialize};
use zerocopy::{AsBytes, FromBytes, FromZeroes};

/// Index of a type in the fixed calendar type table.
pub type CalendarTypeIndex = U7;

/// Primitive types occupy the initial entries of every calendar type table.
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

/// Storage spans of the primitive type entries, in the same order as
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
        get_type: &mut dyn FnMut(ArenaIndex) -> Option<CalendarValueType>,
    ) -> Option<Self> {
        self.pointer_target()
            .and_then(|index| Self::from_table(ArenaIndex::from(index), get_type))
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
    pub fn span_at(type_index: ArenaIndex, spans: &[U14]) -> Option<U14> {
        spans.get(usize::from(type_index)).copied()
    }

    /// Look up the type descriptor at `type_index`.
    pub fn from_table(
        type_index: ArenaIndex,
        get_type: &mut dyn FnMut(ArenaIndex) -> Option<CalendarValueType>,
    ) -> Option<Self> {
        get_type(type_index).filter(|kind| kind.is_valid_tag())
    }

    /// Look up an entry from the contiguous fixed-capacity type table.
    pub fn from_slice(type_index: ArenaIndex, types: &[CalendarValueType]) -> Option<Self> {
        Self::from_table(type_index, &mut |index| {
            types.get(usize::from(index)).copied()
        })
    }

    /// Find an entry represented by this descriptor. Composite arrays with
    /// different spans share a descriptor, so callers needing an exact array
    /// type must retain its type index instead of using this lookup.
    pub fn index_of_type_with(
        calendar_type: CalendarValueType,
        get_type: &mut dyn FnMut(ArenaIndex) -> Option<CalendarValueType>,
    ) -> Option<ArenaIndex> {
        let mut index: ArenaIndex = 0;
        while index <= ArenaIndex::from(U7_MAX) {
            let Some(candidate) = get_type(index) else {
                return None;
            };
            if candidate == calendar_type {
                return Some(index);
            }
            index = index.checked_add(1)?;
        }
        None
    }
}

/// Runtime label target: instruction or data address and its calendar type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Label {
    /// Linked memory address in days (`0..=U14_MAX`).
    pub day: CalendarDay,
    /// Header-value type.
    pub kind: CalendarTypeIndex,
}

/// Entry and ROM boundary metadata stored at the start of [`CalendarN`].
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, AsBytes, FromZeroes, FromBytes,
)]
#[repr(C)]
pub struct CalendarMetadata {
    /// U14 arena address of the entry instruction.
    pub start_address: U14,
    /// Exclusive end of the ROM region and start of RAM.
    pub rom_end: U14,
}

const _: [(); 4] = [(); core::mem::size_of::<CalendarMetadata>()];

impl Default for CalendarMetadata {
    fn default() -> Self {
        Self {
            start_address: 0,
            rom_end: 0,
        }
    }
}

/// Runtime image with configurable type and label table capacities. The
/// default-capacity [`Calendar16k`] layout occupies the complete 16K-word
/// address space.
pub trait Calendar {
    fn metadata(&self) -> &CalendarMetadata;
    fn metadata_mut(&mut self) -> &mut CalendarMetadata;
    fn types(&self) -> &[CalendarValueType];
    fn types_mut(&mut self) -> &mut [CalendarValueType];
    fn type_spans(&self) -> &[U14];
    fn type_spans_mut(&mut self) -> &mut [U14];
    fn labels(&self) -> &[CalendarDay];
    fn labels_mut(&mut self) -> &mut [CalendarDay];
    fn arena_words(&self) -> &[ArenaWord];
    fn arena_words_mut(&mut self) -> &mut [ArenaWord];
    fn as_u14_words(&self) -> &[U14];
    fn as_u14_words_mut(&mut self) -> &mut [U14];
}

#[derive(Debug, Clone, Serialize, Deserialize, FromZeroes, FromBytes)]
#[repr(C)]
pub struct CalendarN<
    const TYPE_COUNT: usize = 128,
    const LABEL_COUNT: usize = 1024,
    const ARENA_COUNT: usize = { U14_MAX as usize + 1 - (2 * 128 + 1024 + 2) },
> {
    /// Entry and ROM boundary metadata at the start of the calendar image.
    #[serde(default)]
    pub metadata: CalendarMetadata,
    /// Type descriptors, separate from the shared instruction/data arena.
    #[serde(default = "default_types", with = "calendar_type_array_serde")]
    pub types: [CalendarValueType; TYPE_COUNT],
    /// Storage span for each type entry, at the matching index in `types`.
    #[serde(
        default = "default_type_spans",
        with = "calendar_type_span_array_serde"
    )]
    pub type_spans: [U14; TYPE_COUNT],
    /// Label-index to absolute calendar-memory address mapping.
    #[serde(default = "default_labels", with = "calendar_label_array_serde")]
    pub labels: [CalendarDay; LABEL_COUNT],
    /// Shared arena of 14-bit words containing opcodes, the program map, ROM,
    /// and RAM, in that order.
    #[serde(with = "calendar_arena_serde")]
    pub arena: [ArenaWord; ARENA_COUNT],
}

/// Default-capacity calendar image occupying exactly the 16K-word address
/// space.
pub type Calendar16k = CalendarN<128, 1024, { U14_MAX as usize + 1 - (2 * 128 + 1024 + 2) }>;
/// Default-table calendar whose complete memory image occupies 8,192 U14 words.
pub type Calendar8k = CalendarN<128, 1024, { 8_192 - (2 * 128 + 1024 + 2) }>;
/// Default-table calendar whose complete memory image occupies 4,096 U14 words.
pub type Calendar4k = CalendarN<128, 512, { 4_096 - (2 * 128 + 512 + 2) }>;
/// Compact calendar with 64 type slots, 256 labels, and 2,048 total U14 words.
pub type Calendar2k = CalendarN<64, 256, { 2_048 - (2 * 64 + 256 + 2) }>;

const _: [(); Calendar16k::MEMORY_WORDS * core::mem::size_of::<U14>()] =
    [(); core::mem::size_of::<Calendar16k>()];
const _: [(); 8_192 * core::mem::size_of::<U14>()] = [(); core::mem::size_of::<Calendar8k>()];
const _: [(); 4_096 * core::mem::size_of::<U14>()] = [(); core::mem::size_of::<Calendar4k>()];
const _: [(); 2_048 * core::mem::size_of::<U14>()] = [(); core::mem::size_of::<Calendar2k>()];

impl<const TYPE_COUNT: usize, const LABEL_COUNT: usize, const ARENA_COUNT: usize> Default
    for CalendarN<TYPE_COUNT, LABEL_COUNT, ARENA_COUNT>
{
    fn default() -> Self {
        let mut types = [CalendarValueType::Label; TYPE_COUNT];
        for (target, primitive) in types.iter_mut().zip(PRIMITIVE_CALENDAR_TYPES) {
            *target = primitive;
        }
        let mut type_spans = [0; TYPE_COUNT];
        for (target, span) in type_spans.iter_mut().zip(PRIMITIVE_CALENDAR_TYPE_SPANS) {
            *target = span;
        }
        Self {
            types,
            type_spans,
            labels: [0; LABEL_COUNT],
            arena: [0; ARENA_COUNT],
            metadata: CalendarMetadata {
                start_address: 0,
                rom_end: Self::ARENA_START as U14,
            },
        }
    }
}

fn default_types<const TYPE_COUNT: usize>() -> [CalendarValueType; TYPE_COUNT] {
    let mut types = [CalendarValueType::Label; TYPE_COUNT];
    for (target, primitive) in types.iter_mut().zip(PRIMITIVE_CALENDAR_TYPES) {
        *target = primitive;
    }
    types
}

fn default_type_spans<const TYPE_COUNT: usize>() -> [U14; TYPE_COUNT] {
    let mut spans = [0; TYPE_COUNT];
    for (target, span) in spans.iter_mut().zip(PRIMITIVE_CALENDAR_TYPE_SPANS) {
        *target = span;
    }
    spans
}

fn default_labels<const LABEL_COUNT: usize>() -> [CalendarDay; LABEL_COUNT] {
    [0; LABEL_COUNT]
}

mod calendar_label_array_serde {
    use crate::std::vec::Vec;
    use nineto5_core::CalendarDay;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S, const N: usize>(
        labels: &[CalendarDay; N],
        serializer: S,
    ) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        labels.as_slice().serialize(serializer)
    }

    pub fn deserialize<'de, D, const N: usize>(
        deserializer: D,
    ) -> Result<[CalendarDay; N], D::Error>
    where
        D: Deserializer<'de>,
    {
        let values = Vec::<CalendarDay>::deserialize(deserializer)?;
        if values.len() != N {
            return Err(serde::de::Error::invalid_length(
                values.len(),
                &"exactly the declared label capacity",
            ));
        }
        let mut labels = [0; N];
        labels.copy_from_slice(&values);
        Ok(labels)
    }
}

mod calendar_type_array_serde {
    use super::CalendarValueType;
    use crate::std::vec::Vec;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S, const N: usize>(
        types: &[CalendarValueType; N],
        serializer: S,
    ) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        types.as_slice().serialize(serializer)
    }

    pub fn deserialize<'de, D, const N: usize>(
        deserializer: D,
    ) -> Result<[CalendarValueType; N], D::Error>
    where
        D: Deserializer<'de>,
    {
        let values = Vec::<CalendarValueType>::deserialize(deserializer)?;
        if values.len() != N {
            return Err(serde::de::Error::invalid_length(
                values.len(),
                &"exactly the declared calendar type capacity",
            ));
        }
        let mut types = [CalendarValueType::Label; N];
        types.copy_from_slice(&values);
        Ok(types)
    }
}

mod calendar_type_span_array_serde {
    use crate::std::vec::Vec;
    use nineto5_core::U14;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S, const N: usize>(spans: &[U14; N], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        spans.as_slice().serialize(serializer)
    }

    pub fn deserialize<'de, D, const N: usize>(deserializer: D) -> Result<[U14; N], D::Error>
    where
        D: Deserializer<'de>,
    {
        let values = Vec::<U14>::deserialize(deserializer)?;
        if values.len() != N {
            return Err(serde::de::Error::invalid_length(
                values.len(),
                &"exactly the declared calendar type capacity",
            ));
        }
        let mut spans = [0; N];
        spans.copy_from_slice(&values);
        Ok(spans)
    }
}

mod calendar_arena_serde {
    use crate::std::vec::Vec;
    use nineto5_core::ArenaWord;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S, const N: usize>(
        arena: &[ArenaWord; N],
        serializer: S,
    ) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        arena.as_slice().serialize(serializer)
    }

    pub fn deserialize<'de, D, const N: usize>(deserializer: D) -> Result<[ArenaWord; N], D::Error>
    where
        D: Deserializer<'de>,
    {
        let values = Vec::<ArenaWord>::deserialize(deserializer)?;
        if values.len() != N {
            return Err(serde::de::Error::invalid_length(
                values.len(),
                &"the declared calendar arena capacity",
            ));
        }
        let mut arena = [0; N];
        arena.copy_from_slice(&values);
        Ok(arena)
    }
}

impl<const TYPE_COUNT: usize, const LABEL_COUNT: usize, const ARENA_COUNT: usize>
    CalendarN<TYPE_COUNT, LABEL_COUNT, ARENA_COUNT>
{
    pub const TYPE_CAPACITY: usize = TYPE_COUNT;
    pub const LABEL_CAPACITY: usize = LABEL_COUNT;
    pub const ARENA_CAPACITY: usize = ARENA_COUNT;
    pub const TYPES_CAPACITY: usize = TYPE_COUNT;
    pub const LABELS_CAPACITY: usize = LABEL_COUNT;
    pub const ARENA_WORD_CAPACITY: usize = ARENA_COUNT;
    pub const METADATA_START: usize = 0;
    pub const TYPES_START: usize = 2;
    pub const TYPE_SPANS_START: usize = Self::TYPES_START + TYPE_COUNT;
    pub const LABELS_START: usize = Self::TYPE_SPANS_START + TYPE_COUNT;
    pub const ARENA_START: usize = Self::LABELS_START + LABEL_COUNT;
    pub const ARENA_END: usize = Self::ARENA_START + ARENA_COUNT;
    pub const MEMORY_WORDS: usize = Self::ARENA_END;

    pub fn new() -> Self {
        Self::default()
    }

    /// View this fixed calendar image as its U14 word-address space.
    pub fn as_u14_words(&self) -> &[U14] {
        // SAFETY: repr(C) fields consist entirely of two-byte words. The
        // CalendarValueType is two bytes, CalendarMetadata is two words, and
        // the arrays contain only two-byte elements.
        unsafe {
            core::slice::from_raw_parts((self as *const Self).cast::<U14>(), Self::MEMORY_WORDS)
        }
    }

    /// Mutably view this calendar image as its U14 word-address space.
    pub fn as_u14_words_mut(&mut self) -> &mut [U14] {
        // SAFETY: same layout guarantees as `as_u14_words`; this mutable
        // reference is exclusive for the lifetime of the returned view.
        unsafe {
            core::slice::from_raw_parts_mut((self as *mut Self).cast::<U14>(), Self::MEMORY_WORDS)
        }
    }
}

impl<const TYPE_COUNT: usize, const LABEL_COUNT: usize, const ARENA_COUNT: usize> Calendar
    for CalendarN<TYPE_COUNT, LABEL_COUNT, ARENA_COUNT>
{
    fn types(&self) -> &[CalendarValueType] {
        &self.types
    }
    fn types_mut(&mut self) -> &mut [CalendarValueType] {
        &mut self.types
    }
    fn type_spans(&self) -> &[U14] {
        &self.type_spans
    }
    fn type_spans_mut(&mut self) -> &mut [U14] {
        &mut self.type_spans
    }
    fn labels(&self) -> &[CalendarDay] {
        &self.labels
    }
    fn labels_mut(&mut self) -> &mut [CalendarDay] {
        &mut self.labels
    }
    fn arena_words(&self) -> &[ArenaWord] {
        &self.arena
    }
    fn arena_words_mut(&mut self) -> &mut [ArenaWord] {
        &mut self.arena
    }
    fn metadata(&self) -> &CalendarMetadata {
        &self.metadata
    }
    fn metadata_mut(&mut self) -> &mut CalendarMetadata {
        &mut self.metadata
    }
    fn as_u14_words(&self) -> &[U14] {
        self.as_u14_words()
    }
    fn as_u14_words_mut(&mut self) -> &mut [U14] {
        self.as_u14_words_mut()
    }
}

impl<T: Calendar> Memory for T {
    fn size(&self) -> usize {
        self.as_u14_words().len()
    }

    fn rom_end(&self) -> usize {
        let end = usize::from(self.metadata().rom_end);
        if end == 0 {
            self.size()
        } else {
            end.min(self.size())
        }
    }

    fn start_address(&self) -> U14 {
        self.metadata().start_address
    }

    fn stack_pointer_start(&self) -> U14 {
        self.size().saturating_sub(3).min(usize::from(U14_MAX)) as U14
    }

    fn get_label(&self, index: U14) -> Result<Label, MemoryError> {
        let day = *self
            .labels()
            .get(usize::from(index))
            .ok_or(MemoryError::OutOfRange)?;
        if usize::from(day) >= self.size() {
            return Err(MemoryError::OutOfRange);
        }
        let kind = if usize::from(day) < usize::from(self.metadata().rom_end) {
            0
        } else {
            self.read_high_byte(day)?
        };
        Ok(Label { day, kind })
    }

    fn get_type(&self, index: U14) -> Result<CalendarValueType, MemoryError> {
        self.types()
            .get(usize::from(index))
            .copied()
            .ok_or(MemoryError::OutOfRange)
    }

    fn get_type_span(&self, index: U14) -> Result<U14, MemoryError> {
        self.type_spans()
            .get(usize::from(index))
            .copied()
            .ok_or(MemoryError::OutOfRange)
    }

    fn read_word(&self, index: U14) -> Result<U14, MemoryError> {
        let address = usize::from(index);
        if address >= self.size() {
            return Err(MemoryError::OutOfRange);
        }
        self.as_u14_words()
            .get(address)
            .copied()
            .ok_or(MemoryError::OutOfRange)
    }

    fn write_word(&mut self, index: U14, value: U14) -> Result<(), MemoryError> {
        let address = usize::from(index);
        if address >= self.size() {
            return Err(MemoryError::OutOfRange);
        }
        *self
            .as_u14_words_mut()
            .get_mut(address)
            .ok_or(MemoryError::OutOfRange)? = value & U14_MAX;
        Ok(())
    }

    fn read_low_byte(&self, index: U14) -> Result<U7, MemoryError> {
        let address = usize::from(index);
        if address >= self.size() {
            return Err(MemoryError::OutOfRange);
        }
        self.as_u14_words()
            .get(address)
            .copied()
            .map(|word| (word & U14::from(U7_MAX)) as U7)
            .ok_or(MemoryError::OutOfRange)
    }

    fn write_low_byte(&mut self, index: U14, value: U7) -> Result<(), MemoryError> {
        let address = usize::from(index);
        if address >= self.size() {
            return Err(MemoryError::OutOfRange);
        }
        let word = self
            .as_u14_words_mut()
            .get_mut(address)
            .ok_or(MemoryError::OutOfRange)?;
        *word = (*word & (U14::from(U7_MAX) << 7)) | U14::from(value & U7_MAX);
        Ok(())
    }

    fn read_high_byte(&self, index: U14) -> Result<U7, MemoryError> {
        let address = usize::from(index);
        if address >= self.size() {
            return Err(MemoryError::OutOfRange);
        }
        self.as_u14_words()
            .get(address)
            .copied()
            .map(|word| ((word >> 7) & U14::from(U7_MAX)) as U7)
            .ok_or(MemoryError::OutOfRange)
    }

    fn write_high_byte(&mut self, index: U14, value: U7) -> Result<(), MemoryError> {
        let address = usize::from(index);
        if address >= self.size() {
            return Err(MemoryError::OutOfRange);
        }
        let word = self
            .as_u14_words_mut()
            .get_mut(address)
            .ok_or(MemoryError::OutOfRange)?;
        *word = (*word & U14::from(U7_MAX)) | (U14::from(value & U7_MAX) << 7);
        Ok(())
    }

    fn read_words(&self, start: U14, output: &mut [U14]) -> Result<(), MemoryError> {
        let start = usize::from(start);
        let end = start
            .checked_add(output.len())
            .filter(|&end| end <= self.size())
            .ok_or(MemoryError::OutOfRange)?;
        output.copy_from_slice(
            self.as_u14_words()
                .get(start..end)
                .ok_or(MemoryError::OutOfRange)?,
        );
        Ok(())
    }

    fn write_words(&mut self, start: U14, values: &[U14]) -> Result<(), MemoryError> {
        let start = usize::from(start);
        let end = start
            .checked_add(values.len())
            .filter(|&end| end <= self.size())
            .ok_or(MemoryError::OutOfRange)?;
        let words = self
            .as_u14_words_mut()
            .get_mut(start..end)
            .ok_or(MemoryError::OutOfRange)?;
        for (word, &value) in words.iter_mut().zip(values) {
            *word = value & U14_MAX;
        }
        Ok(())
    }

    fn read_low_bytes(&self, start: U14, output: &mut [U7]) -> Result<(), MemoryError> {
        let start = usize::from(start);
        let end = start
            .checked_add(output.len())
            .filter(|&end| end <= self.size())
            .ok_or(MemoryError::OutOfRange)?;
        for (value, &word) in output.iter_mut().zip(
            self.as_u14_words()
                .get(start..end)
                .ok_or(MemoryError::OutOfRange)?,
        ) {
            *value = (word & U14::from(U7_MAX)) as U7;
        }
        Ok(())
    }

    fn write_low_bytes(&mut self, start: U14, values: &[U7]) -> Result<(), MemoryError> {
        let start = usize::from(start);
        let end = start
            .checked_add(values.len())
            .filter(|&end| end <= self.size())
            .ok_or(MemoryError::OutOfRange)?;
        for (word, &value) in self
            .as_u14_words_mut()
            .get_mut(start..end)
            .ok_or(MemoryError::OutOfRange)?
            .iter_mut()
            .zip(values)
        {
            *word = (*word & (U14::from(U7_MAX) << 7)) | U14::from(value & U7_MAX);
        }
        Ok(())
    }
}

#[cfg(all(test, feature = "std"))]
mod tests {
    use super::*;
    use crate::{Package, SourceMap};

    fn set_byte(calendar: &mut Calendar16k, address: usize, value: U7) {
        let word = &mut calendar.as_u14_words_mut()[address];
        *word = (*word & !U14::from(U7_MAX)) | U14::from(value & U7_MAX);
    }

    #[test]
    fn postcard_round_trip_empty_image() {
        let image = Calendar16k::new();
        let mut source_map = SourceMap::default();
        source_map.entry = 0;
        source_map.schedules.push(crate::schedule::Schedule::new());
        let package = Package::new(
            crate::CalendarType::Calendar16k,
            image.as_u14_words().to_vec(),
            source_map,
        );
        let loaded = Package::from_bytes(&package.to_bytes().unwrap()).unwrap();
        assert_eq!(loaded.source_map.entry, 0);
        assert_eq!(loaded.source_map.schedules.len(), 1);
    }

    #[test]
    fn postcard_round_trip_preserves_day_values() {
        let mut image = Calendar16k::new();
        let day_a = Calendar16k::ARENA_START + 30;
        let day_b = Calendar16k::ARENA_START + 10;
        set_byte(&mut image, day_a, 1);
        set_byte(&mut image, day_b, 2);
        let package = Package::new(
            crate::CalendarType::Calendar16k,
            image.as_u14_words().to_vec(),
            SourceMap::default(),
        );
        let loaded = Package::from_bytes(&package.to_bytes().unwrap()).unwrap();
        assert_eq!(loaded.calendar[day_b] & U14::from(U7_MAX), 2);
        assert_eq!(loaded.calendar[day_a] & U14::from(U7_MAX), 1);
    }

    #[test]
    fn maximum_day_round_trips() {
        let mut calendar = Calendar16k::new();
        let last = Calendar16k::ARENA_END - 1;
        set_byte(&mut calendar, last, 1);
        assert_eq!(calendar.as_u14_words()[last] & U14::from(U7_MAX), 1);
        assert_eq!(calendar.as_u14_words()[last - 1] & U14::from(U7_MAX), 0);
    }
}
