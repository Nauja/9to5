//! Fixed-capacity ROM calendar image and its memory implementation.

use super::{CalendarMetadata, Label};
use crate::memory::{Memory, MemoryError};
use nineto5_core::{u14, u7, CalendarDay};
use serde::{Deserialize, Serialize};
use zerocopy::{FromBytes, FromZeroes};

const _: () = assert!(
    core::mem::size_of::<crate::CalendarTypeDescriptor>()
        == crate::CalendarTypeDescriptor::WORD_COUNT * core::mem::size_of::<u14>()
);

/// Fixed-capacity ROM image: serialized type descriptors, labels, program,
/// and entry metadata.
#[derive(Debug, Clone, FromZeroes, FromBytes)]
#[repr(C)]
pub struct CalendarRom<
    const TYPE_COUNT: usize = 128,
    const LABEL_COUNT: usize = 1024,
    const PROGRAM_COUNT: usize = { 8_192 - (4 * 128 + 2 * 1024 + CalendarMetadata::WORD_COUNT) },
> {
    /// Serialized type descriptors at the beginning of the ROM image.
    pub types: [crate::CalendarTypeDescriptor; TYPE_COUNT],
    /// Label-index to calendar-word or RAM-byte address mapping.
    pub labels: [CalendarDay; LABEL_COUNT],
    /// Type index for each label. This disambiguates the word and byte address spaces.
    pub label_kinds: [u14; LABEL_COUNT],
    /// ROM program of 14-bit words containing executable opcodes.
    pub program: [u14; PROGRAM_COUNT],
    /// Entry metadata follows ROM so future fields do not shift code or tables.
    pub metadata: CalendarMetadata,
}

impl<const TYPE_COUNT: usize, const LABEL_COUNT: usize, const PROGRAM_COUNT: usize> Default
    for CalendarRom<TYPE_COUNT, LABEL_COUNT, PROGRAM_COUNT>
{
    fn default() -> Self {
        Self {
            types: [crate::CalendarTypeDescriptor::Empty; TYPE_COUNT],
            labels: [0; LABEL_COUNT],
            label_kinds: [0; LABEL_COUNT],
            program: [0; PROGRAM_COUNT],
            metadata: CalendarMetadata::default(),
        }
    }
}

impl<const TYPE_COUNT: usize, const LABEL_COUNT: usize, const PROGRAM_COUNT: usize> Serialize
    for CalendarRom<TYPE_COUNT, LABEL_COUNT, PROGRAM_COUNT>
{
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        #[derive(Serialize)]
        struct SerializedCalendarRom<'a, const T: usize, const L: usize, const P: usize> {
            #[serde(with = "calendar_type_array_serde")]
            types: &'a [crate::CalendarTypeDescriptor; T],
            #[serde(with = "calendar_label_array_serde")]
            labels: &'a [CalendarDay; L],
            #[serde(with = "calendar_label_array_serde")]
            label_kinds: &'a [u14; L],
            #[serde(with = "calendar_program_serde")]
            program: &'a [u14; P],
            metadata: &'a CalendarMetadata,
        }

        SerializedCalendarRom::<TYPE_COUNT, LABEL_COUNT, PROGRAM_COUNT> {
            types: &self.types,
            labels: &self.labels,
            label_kinds: &self.label_kinds,
            program: &self.program,
            metadata: &self.metadata,
        }
        .serialize(serializer)
    }
}

impl<'de, const TYPE_COUNT: usize, const LABEL_COUNT: usize, const PROGRAM_COUNT: usize>
    Deserialize<'de> for CalendarRom<TYPE_COUNT, LABEL_COUNT, PROGRAM_COUNT>
{
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct SerializedCalendarRom<const T: usize, const L: usize, const P: usize> {
            #[serde(default = "default_types", with = "calendar_type_array_serde")]
            types: [crate::CalendarTypeDescriptor; T],
            #[serde(default = "default_labels", with = "calendar_label_array_serde")]
            labels: [CalendarDay; L],
            #[serde(default = "default_label_kinds", with = "calendar_label_array_serde")]
            label_kinds: [u14; L],
            #[serde(with = "calendar_program_serde")]
            program: [u14; P],
            #[serde(default)]
            metadata: CalendarMetadata,
        }

        let value = SerializedCalendarRom::<TYPE_COUNT, LABEL_COUNT, PROGRAM_COUNT>::deserialize(
            deserializer,
        )?;
        Ok(Self {
            types: value.types,
            labels: value.labels,
            label_kinds: value.label_kinds,
            program: value.program,
            metadata: value.metadata,
        })
    }
}

impl<const TYPE_COUNT: usize, const LABEL_COUNT: usize, const PROGRAM_COUNT: usize>
    CalendarRom<TYPE_COUNT, LABEL_COUNT, PROGRAM_COUNT>
{
    pub const TYPE_CAPACITY: usize = TYPE_COUNT;
    pub const LABEL_CAPACITY: usize = LABEL_COUNT;
    pub const PROGRAM_CAPACITY: usize = PROGRAM_COUNT;
    pub const METADATA_WORDS: usize = CalendarMetadata::WORD_COUNT;
    pub const TYPES_START: usize = 0;
    pub const TYPE_WORDS: usize = crate::CalendarTypeDescriptor::WORD_COUNT;
    pub const LABELS_START: usize = Self::TYPES_START + Self::TYPE_WORDS * TYPE_COUNT;
    pub const LABEL_KINDS_START: usize = Self::LABELS_START + LABEL_COUNT;
    pub const PROGRAM_START: usize = Self::LABEL_KINDS_START + LABEL_COUNT;
    pub const PROGRAM_END: usize = Self::PROGRAM_START + PROGRAM_COUNT;
    pub const METADATA_START: usize = Self::PROGRAM_END;
    pub const MEMORY_WORDS: usize = Self::METADATA_START + Self::METADATA_WORDS;

    /// View the fixed ROM image as its u14 word-address space.
    pub fn as_u14_words(&self) -> &[u14] {
        // SAFETY: the repr(C) descriptor is eight bytes (four u14 words),
        // followed by consecutive u14 arrays and metadata.
        unsafe {
            core::slice::from_raw_parts((self as *const Self).cast::<u14>(), Self::MEMORY_WORDS)
        }
    }

    /// Mutably view the packed fixed ROM image as u14 words.
    pub fn as_u14_words_mut(&mut self) -> &mut [u14] {
        // SAFETY: same layout guarantees as `as_u14_words`.
        unsafe {
            core::slice::from_raw_parts_mut((self as *mut Self).cast::<u14>(), Self::MEMORY_WORDS)
        }
    }

    /// Replace a descriptor and update its packed words and runtime indices.
    pub fn set_type(
        &mut self,
        index: usize,
        descriptor: crate::CalendarTypeDescriptor,
    ) -> Result<(), MemoryError> {
        if index >= TYPE_COUNT {
            return Err(MemoryError::out_of_range(index));
        }
        self.types[index] = descriptor;
        Ok(())
    }
}

impl<const TYPE_COUNT: usize, const LABEL_COUNT: usize, const PROGRAM_COUNT: usize> Memory
    for CalendarRom<TYPE_COUNT, LABEL_COUNT, PROGRAM_COUNT>
{
    fn start_address(&self) -> u14 {
        self.metadata.start_address
    }

    fn stack_pointer_start(&self) -> u14 {
        0
    }

    fn get_type(
        &self,
        index: crate::CalendarTypeIndex,
    ) -> Result<&crate::CalendarTypeDescriptor, MemoryError> {
        self.types
            .get(usize::from(index))
            .ok_or_else(|| MemoryError::out_of_range(usize::from(index)))
    }

    fn get_label(&self, index: u14) -> Result<Label, MemoryError> {
        let day = *self
            .labels
            .get(usize::from(index))
            .ok_or_else(|| MemoryError::out_of_range(usize::from(index)))?;
        let kind = *self
            .label_kinds
            .get(usize::from(index))
            .ok_or_else(|| MemoryError::out_of_range(usize::from(index)))? as u7;
        if self.is_label_type(kind.into()) && usize::from(day) >= Self::PROGRAM_END {
            return Err(MemoryError::out_of_range(usize::from(day)));
        }
        Ok(Label { day, kind })
    }

    fn read_rom_word(&self, index: u14) -> Result<u14, MemoryError> {
        let address = usize::from(index);
        if !(Self::PROGRAM_START..Self::PROGRAM_END).contains(&address) {
            return Err(MemoryError::out_of_range(address));
        }
        self.as_u14_words()
            .get(address)
            .copied()
            .ok_or_else(|| MemoryError::out_of_range(address))
    }

    fn read_ram_byte(&self, address: u14) -> Result<u7, MemoryError> {
        Err(MemoryError::out_of_range(usize::from(address)))
    }

    fn write_ram_byte(&mut self, address: u14, _value: u7) -> Result<(), MemoryError> {
        Err(MemoryError::out_of_range(usize::from(address)))
    }

    fn read_ram_bytes(&self, start: u14, _output: &mut [u7]) -> Result<(), MemoryError> {
        Err(MemoryError::out_of_range(usize::from(start)))
    }

    fn write_ram_bytes(&mut self, start: u14, _values: &[u7]) -> Result<(), MemoryError> {
        Err(MemoryError::out_of_range(usize::from(start)))
    }
}

fn default_types<const TYPE_COUNT: usize>() -> [crate::CalendarTypeDescriptor; TYPE_COUNT] {
    [crate::CalendarTypeDescriptor::Empty; TYPE_COUNT]
}

fn default_labels<const LABEL_COUNT: usize>() -> [CalendarDay; LABEL_COUNT] {
    [0; LABEL_COUNT]
}

fn default_label_kinds<const LABEL_COUNT: usize>() -> [u14; LABEL_COUNT] {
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
    use crate::std::vec::Vec;
    use crate::CalendarTypeDescriptor;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S, const N: usize>(
        types: &[CalendarTypeDescriptor; N],
        serializer: S,
    ) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        types.as_slice().serialize(serializer)
    }

    pub fn deserialize<'de, D, const N: usize>(
        deserializer: D,
    ) -> Result<[CalendarTypeDescriptor; N], D::Error>
    where
        D: Deserializer<'de>,
    {
        let values = Vec::<CalendarTypeDescriptor>::deserialize(deserializer)?;
        if values.len() != N {
            return Err(serde::de::Error::invalid_length(
                values.len(),
                &"exactly the declared calendar type capacity",
            ));
        }
        let mut types = [CalendarTypeDescriptor::Empty; N];
        types.copy_from_slice(&values);
        Ok(types)
    }
}

mod calendar_program_serde {
    use crate::std::vec::Vec;
    use nineto5_core::u14;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S, const N: usize>(
        program: &[u14; N],
        serializer: S,
    ) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        program.as_slice().serialize(serializer)
    }

    pub fn deserialize<'de, D, const N: usize>(deserializer: D) -> Result<[u14; N], D::Error>
    where
        D: Deserializer<'de>,
    {
        let values = Vec::<u14>::deserialize(deserializer)?;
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
