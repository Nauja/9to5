//! Fixed-capacity ROM calendar image and its memory implementation.

use super::{
    CalendarMetadata, CalendarValueType, Label, PRIMITIVE_CALENDAR_TYPES,
    PRIMITIVE_CALENDAR_TYPE_SPANS,
};
use crate::memory::{Memory, MemoryError};
use crate::std::vec::Vec;
use nineto5_core::{CalendarDay, U14, U7};
use serde::{Deserialize, Serialize};
use zerocopy::{FromBytes, FromZeroes};

/// Fixed-capacity ROM image: descriptors, labels, program, and entry metadata.
#[derive(Debug, Clone, Serialize, Deserialize, FromZeroes, FromBytes)]
#[repr(C)]
pub struct CalendarFixedRom<
    const TYPE_COUNT: usize = 128,
    const LABEL_COUNT: usize = 1024,
    const PROGRAM_COUNT: usize = { 8_192 - (2 * 128 + 2 * 1024 + CalendarMetadata::WORD_COUNT) },
> {
    /// Type descriptors, separate from the ROM program.
    #[serde(default = "default_types", with = "calendar_type_array_serde")]
    pub types: [CalendarValueType; TYPE_COUNT],
    /// Storage span for each type entry, at the matching index in `types`.
    #[serde(
        default = "default_type_spans",
        with = "calendar_type_span_array_serde"
    )]
    pub type_spans: [U14; TYPE_COUNT],
    /// Label-index to calendar-word or RAM-byte address mapping.
    #[serde(default = "default_labels", with = "calendar_label_array_serde")]
    pub labels: [CalendarDay; LABEL_COUNT],
    /// Type index for each label. This disambiguates the word and byte address spaces.
    #[serde(default = "default_label_kinds", with = "calendar_label_array_serde")]
    pub label_kinds: [U14; LABEL_COUNT],
    /// ROM program of 14-bit words containing executable opcodes.
    #[serde(with = "calendar_program_serde")]
    pub program: [U14; PROGRAM_COUNT],
    /// Entry metadata follows ROM so future fields do not shift code or tables.
    #[serde(default)]
    pub metadata: CalendarMetadata,
}

/// Dynamically sized ROM image stored as one contiguous vector of U14 words.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalendarRom {
    /// Complete ROM section sequence: types, spans, labels, kinds, program, metadata.
    pub words: Vec<U14>,
    type_count: usize,
    label_count: usize,
    program_count: usize,
}

impl CalendarRom {
    /// Create a ROM image with the requested section capacities.
    pub fn new(type_count: usize, label_count: usize, program_count: usize) -> Self {
        let metadata_words = CalendarMetadata::WORD_COUNT;
        let type_spans_start = type_count;
        let labels_start = type_spans_start + type_count;
        let label_kinds_start = labels_start + label_count;
        let program_start = label_kinds_start + label_count;
        let metadata_start = program_start + program_count;
        let word_count = metadata_start + metadata_words;
        let mut words = Vec::new();
        words.resize(word_count, 0);
        for index in 0..type_count {
            if let Some(word) = words.get_mut(index) {
                *word = CalendarValueType::EMPTY.to_word();
            }
        }
        for (index, kind) in PRIMITIVE_CALENDAR_TYPES.iter().copied().enumerate() {
            if let Some(word) = words.get_mut(index) {
                *word = kind.to_word();
            }
        }
        for (index, span) in PRIMITIVE_CALENDAR_TYPE_SPANS.iter().copied().enumerate() {
            if let Some(word) = words.get_mut(type_spans_start + index) {
                *word = span;
            }
        }
        Self {
            words,
            type_count,
            label_count,
            program_count,
        }
    }

    /// Construct a dynamic ROM backend from an already laid out word image.
    pub fn from_words(
        type_count: usize,
        label_count: usize,
        program_count: usize,
        words: Vec<U14>,
    ) -> Self {
        Self {
            words,
            type_count,
            label_count,
            program_count,
        }
    }

    pub const fn type_capacity(&self) -> usize {
        self.type_count
    }

    pub fn as_u14_words(&self) -> &[U14] {
        &self.words
    }

    pub fn as_u14_words_mut(&mut self) -> &mut [U14] {
        &mut self.words
    }

    pub const fn label_capacity(&self) -> usize {
        self.label_count
    }

    pub const fn program_capacity(&self) -> usize {
        self.program_count
    }

    pub const fn types_start(&self) -> usize {
        0
    }

    pub const fn type_spans_start(&self) -> usize {
        self.type_count
    }

    pub const fn labels_start(&self) -> usize {
        2 * self.type_count
    }

    pub const fn label_kinds_start(&self) -> usize {
        self.labels_start() + self.label_count
    }

    pub const fn program_start(&self) -> usize {
        self.label_kinds_start() + self.label_count
    }

    pub const fn program_end(&self) -> usize {
        self.program_start() + self.program_count
    }

    pub const fn metadata_start(&self) -> usize {
        self.program_end()
    }

    fn type_at(&self, index: usize) -> Option<CalendarValueType> {
        if index >= self.type_count {
            return None;
        }
        self.words
            .get(self.types_start() + index)
            .copied()
            .and_then(CalendarValueType::from_word)
    }

    fn type_span_at(&self, index: usize) -> Option<U14> {
        if index >= self.type_count {
            return None;
        }
        self.words.get(self.type_spans_start() + index).copied()
    }

    fn label_at(&self, index: usize) -> Option<CalendarDay> {
        if index >= self.label_count {
            return None;
        }
        self.words.get(self.labels_start() + index).copied()
    }

    fn label_kind_at(&self, index: usize) -> Option<U14> {
        if index >= self.label_count {
            return None;
        }
        self.words.get(self.label_kinds_start() + index).copied()
    }
}

impl Memory for CalendarRom {
    fn start_address(&self) -> U14 {
        self.words
            .get(self.metadata_start())
            .copied()
            .unwrap_or_default()
    }

    fn stack_pointer_start(&self) -> U14 {
        0
    }

    fn get_type(&self, index: U14) -> Result<CalendarValueType, MemoryError> {
        self.type_at(usize::from(index))
            .ok_or(MemoryError::OutOfRange)
    }

    fn get_type_span(&self, index: U14) -> Result<U14, MemoryError> {
        self.type_span_at(usize::from(index))
            .ok_or(MemoryError::OutOfRange)
    }

    fn get_label(&self, index: U14) -> Result<Label, MemoryError> {
        let index = usize::from(index);
        let day = self.label_at(index).ok_or(MemoryError::OutOfRange)?;
        let kind = self.label_kind_at(index).ok_or(MemoryError::OutOfRange)? as U7;
        if self.get_type(kind.into()).ok() == Some(CalendarValueType::Label)
            && usize::from(day) >= self.program_end()
        {
            return Err(MemoryError::OutOfRange);
        }
        Ok(Label { day, kind })
    }

    fn read_rom_word(&self, index: U14) -> Result<U14, MemoryError> {
        let address = usize::from(index);
        if !(self.program_start()..self.program_end()).contains(&address) {
            return Err(MemoryError::OutOfRange);
        }
        self.words
            .get(address)
            .copied()
            .ok_or(MemoryError::OutOfRange)
    }

    fn read_ram_byte(&self, _address: U14) -> Result<U7, MemoryError> {
        Err(MemoryError::OutOfRange)
    }

    fn write_ram_byte(&mut self, _address: U14, _value: U7) -> Result<(), MemoryError> {
        Err(MemoryError::OutOfRange)
    }

    fn read_ram_bytes(&self, _start: U14, _output: &mut [U7]) -> Result<(), MemoryError> {
        Err(MemoryError::OutOfRange)
    }

    fn write_ram_bytes(&mut self, _start: U14, _values: &[U7]) -> Result<(), MemoryError> {
        Err(MemoryError::OutOfRange)
    }
}

impl<const TYPE_COUNT: usize, const LABEL_COUNT: usize, const PROGRAM_COUNT: usize> Default
    for CalendarFixedRom<TYPE_COUNT, LABEL_COUNT, PROGRAM_COUNT>
{
    fn default() -> Self {
        let mut types = [CalendarValueType::EMPTY; TYPE_COUNT];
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
            label_kinds: [0; LABEL_COUNT],
            program: [0; PROGRAM_COUNT],
            metadata: CalendarMetadata::default(),
        }
    }
}

impl<const TYPE_COUNT: usize, const LABEL_COUNT: usize, const PROGRAM_COUNT: usize>
    CalendarFixedRom<TYPE_COUNT, LABEL_COUNT, PROGRAM_COUNT>
{
    pub const TYPE_CAPACITY: usize = TYPE_COUNT;
    pub const LABEL_CAPACITY: usize = LABEL_COUNT;
    pub const PROGRAM_CAPACITY: usize = PROGRAM_COUNT;
    pub const METADATA_WORDS: usize = CalendarMetadata::WORD_COUNT;
    pub const TYPES_START: usize = 0;
    pub const TYPE_SPANS_START: usize = Self::TYPES_START + TYPE_COUNT;
    pub const LABELS_START: usize = Self::TYPE_SPANS_START + TYPE_COUNT;
    pub const LABEL_KINDS_START: usize = Self::LABELS_START + LABEL_COUNT;
    pub const PROGRAM_START: usize = Self::LABEL_KINDS_START + LABEL_COUNT;
    pub const PROGRAM_END: usize = Self::PROGRAM_START + PROGRAM_COUNT;
    pub const METADATA_START: usize = Self::PROGRAM_END;
    pub const MEMORY_WORDS: usize = Self::METADATA_START + Self::METADATA_WORDS;

    /// View the fixed ROM image as its U14 word-address space.
    pub fn as_u14_words(&self) -> &[U14] {
        // SAFETY: repr(C) fields consist entirely of two-byte words. The
        // CalendarValueType and CalendarMetadata representations are whole
        // U14 words, and the arrays contain only two-byte elements.
        unsafe {
            core::slice::from_raw_parts((self as *const Self).cast::<U14>(), Self::MEMORY_WORDS)
        }
    }

    /// Mutably view the fixed ROM image as its U14 word-address space.
    pub fn as_u14_words_mut(&mut self) -> &mut [U14] {
        // SAFETY: same layout guarantees as `as_u14_words`; this mutable
        // reference is exclusive for the lifetime of the returned view.
        unsafe {
            core::slice::from_raw_parts_mut((self as *mut Self).cast::<U14>(), Self::MEMORY_WORDS)
        }
    }
}

impl<const TYPE_COUNT: usize, const LABEL_COUNT: usize, const PROGRAM_COUNT: usize> Memory
    for CalendarFixedRom<TYPE_COUNT, LABEL_COUNT, PROGRAM_COUNT>
{
    fn start_address(&self) -> U14 {
        self.metadata.start_address
    }

    fn stack_pointer_start(&self) -> U14 {
        0
    }

    fn get_type(&self, index: U14) -> Result<CalendarValueType, MemoryError> {
        self.types
            .get(usize::from(index))
            .copied()
            .filter(|kind| kind.is_valid_tag())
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
        let kind = *self
            .label_kinds
            .get(usize::from(index))
            .ok_or(MemoryError::OutOfRange)? as U7;
        if self.get_type(kind.into()).ok() == Some(CalendarValueType::Label)
            && usize::from(day) >= Self::PROGRAM_END
        {
            return Err(MemoryError::OutOfRange);
        }
        Ok(Label { day, kind })
    }

    fn read_rom_word(&self, index: U14) -> Result<U14, MemoryError> {
        let address = usize::from(index);
        if !(Self::PROGRAM_START..Self::PROGRAM_END).contains(&address) {
            return Err(MemoryError::OutOfRange);
        }
        self.as_u14_words()
            .get(address)
            .copied()
            .ok_or(MemoryError::OutOfRange)
    }

    fn read_ram_byte(&self, _address: U14) -> Result<U7, MemoryError> {
        Err(MemoryError::OutOfRange)
    }

    fn write_ram_byte(&mut self, _address: U14, _value: U7) -> Result<(), MemoryError> {
        Err(MemoryError::OutOfRange)
    }

    fn read_ram_bytes(&self, _start: U14, _output: &mut [U7]) -> Result<(), MemoryError> {
        Err(MemoryError::OutOfRange)
    }

    fn write_ram_bytes(&mut self, _start: U14, _values: &[U7]) -> Result<(), MemoryError> {
        Err(MemoryError::OutOfRange)
    }
}

fn default_types<const TYPE_COUNT: usize>() -> [CalendarValueType; TYPE_COUNT] {
    let mut types = [CalendarValueType::EMPTY; TYPE_COUNT];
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

fn default_label_kinds<const LABEL_COUNT: usize>() -> [U14; LABEL_COUNT] {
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

mod calendar_program_serde {
    use crate::std::vec::Vec;
    use nineto5_core::U14;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S, const N: usize>(
        program: &[U14; N],
        serializer: S,
    ) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        program.as_slice().serialize(serializer)
    }

    pub fn deserialize<'de, D, const N: usize>(deserializer: D) -> Result<[U14; N], D::Error>
    where
        D: Deserializer<'de>,
    {
        let values = Vec::<U14>::deserialize(deserializer)?;
        if values.len() != N {
            return Err(serde::de::Error::invalid_length(
                values.len(),
                &"the declared calendar program capacity",
            ));
        }
        let mut program = [0; N];
        program.copy_from_slice(&values);
        Ok(program)
    }
}
