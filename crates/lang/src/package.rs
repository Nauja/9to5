//! Serialized calendar package and source-location indexes.

use crate::calendar::Calendar;
use crate::calendar::{
    Calendar128, Calendar16k, Calendar1k, Calendar256, Calendar2k, Calendar32k, Calendar4k,
    Calendar512, Calendar8k, CalendarMetadata, CalendarRam16k, CalendarRam1k, CalendarRam256,
    CalendarRam2k, CalendarRam32k, CalendarRam4k, CalendarRam512, CalendarRam8k,
};
use crate::memory::{Memory, MemoryError};
use crate::source_map::SourceMap;
use crate::std::string::String;
use crate::std::vec;
use crate::std::vec::Vec;
use crate::{u14, u7, U14_MAX, U7_MAX};
use num_enum::{IntoPrimitive, TryFromPrimitive};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use zerocopy::{AsBytes, FromBytes};

const PACKAGE_MAGIC: &[u8; 4] = b"9T5C";

fn default_lang_version() -> String {
    String::from(env!("CARGO_PKG_VERSION"))
}

/// Failure while recognizing or decoding a compiled calendar package.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PackageDecodeError {
    /// The input does not start with the required `9T5C` package marker.
    #[error("package magic is missing or invalid (expected `9T5C`)")]
    MissingOrInvalidMagic,
    /// The marker is present, but the versioned package data is malformed.
    #[error("invalid package: {0}")]
    InvalidPackage(#[from] postcard::Error),
}

/// Calendar address-space layout selected by the entry schedule's `memory`
/// header.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    IntoPrimitive,
    TryFromPrimitive,
)]
#[repr(u8)]
pub enum MemoryType {
    Calendar128 = 0,
    Calendar256 = 2,
    CalendarRam256 = 3,
    Calendar512 = 4,
    CalendarRam512 = 5,
    Calendar1k = 6,
    CalendarRam1k = 7,
    Calendar2k = 8,
    CalendarRam2k = 9,
    Calendar4k = 10,
    CalendarRam4k = 11,
    Calendar8k = 12,
    CalendarRam8k = 13,
    Calendar16k = 14,
    CalendarRam16k = 15,
    #[default]
    Calendar32k = 16,
    CalendarRam32k = 17,
    /// Dynamically sized calendar with u14-bounded ROM and RAM address spaces.
    Vec = 18,
    // Profiles not listed in the memory model table follow the listed profiles.
}

impl MemoryType {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Calendar32k => "32k",
            Self::Calendar16k => "16k",
            Self::Calendar8k => "8k",
            Self::Calendar4k => "4k",
            Self::CalendarRam16k => "ram16k",
            Self::CalendarRam8k => "ram8k",
            Self::CalendarRam4k => "ram4k",
            Self::Vec => "vec",
            Self::Calendar256 => "256",
            Self::Calendar512 => "512",
            Self::Calendar1k => "1k",
            Self::Calendar2k => "2k",
            Self::CalendarRam256 => "ram256",
            Self::CalendarRam512 => "ram512",
            Self::CalendarRam1k => "ram1k",
            Self::CalendarRam2k => "ram2k",
            Self::Calendar128 => "128",
            Self::CalendarRam32k => "ram32k",
        }
    }

    /// Maximum number of words in this profile's ROM image.
    ///
    /// For `vec`, the exact layout is package-specific and is available from
    /// [`Package::memory_words`]. This returns the u14-addressable upper bound.
    pub const fn memory_words(self) -> usize {
        match self {
            Self::Calendar32k => Calendar32k::MEMORY_WORDS,
            Self::Calendar128 => Calendar128::MEMORY_WORDS,
            Self::Calendar16k => Calendar16k::MEMORY_WORDS,
            Self::Calendar8k => Calendar8k::MEMORY_WORDS,
            Self::Calendar4k => Calendar4k::MEMORY_WORDS,
            Self::CalendarRam16k => CalendarRam16k::MEMORY_WORDS,
            Self::CalendarRam8k => CalendarRam8k::MEMORY_WORDS,
            Self::CalendarRam4k => CalendarRam4k::MEMORY_WORDS,
            Self::Vec => U14_MAX as usize + 1 + CalendarMetadata::WORD_COUNT,
            Self::Calendar256 => Calendar256::MEMORY_WORDS,
            Self::Calendar512 => Calendar512::MEMORY_WORDS,
            Self::Calendar1k => Calendar1k::MEMORY_WORDS,
            Self::Calendar2k => Calendar2k::MEMORY_WORDS,
            Self::CalendarRam256 => CalendarRam256::MEMORY_WORDS,
            Self::CalendarRam512 => CalendarRam512::MEMORY_WORDS,
            Self::CalendarRam1k => CalendarRam1k::MEMORY_WORDS,
            Self::CalendarRam2k => CalendarRam2k::MEMORY_WORDS,
            Self::CalendarRam32k => CalendarRam32k::MEMORY_WORDS,
        }
    }

    /// Dedicated RAM byte capacity for this profile.
    pub const fn ram_capacity(self) -> usize {
        match self {
            Self::Calendar32k => Calendar32k::RAM_CAPACITY,
            Self::Calendar128 => Calendar128::RAM_CAPACITY,
            Self::Calendar16k => Calendar16k::RAM_CAPACITY,
            Self::Calendar8k => Calendar8k::RAM_CAPACITY,
            Self::Calendar4k => Calendar4k::RAM_CAPACITY,
            Self::CalendarRam16k => CalendarRam16k::RAM_CAPACITY,
            Self::CalendarRam8k => CalendarRam8k::RAM_CAPACITY,
            Self::CalendarRam4k => CalendarRam4k::RAM_CAPACITY,
            Self::Vec => U14_MAX as usize + 1,
            Self::Calendar256 => Calendar256::RAM_CAPACITY,
            Self::Calendar512 => Calendar512::RAM_CAPACITY,
            Self::Calendar1k => Calendar1k::RAM_CAPACITY,
            Self::Calendar2k => Calendar2k::RAM_CAPACITY,
            Self::CalendarRam256 => CalendarRam256::RAM_CAPACITY,
            Self::CalendarRam512 => CalendarRam512::RAM_CAPACITY,
            Self::CalendarRam1k => CalendarRam1k::RAM_CAPACITY,
            Self::CalendarRam2k => CalendarRam2k::RAM_CAPACITY,
            Self::CalendarRam32k => CalendarRam32k::RAM_CAPACITY,
        }
    }

    pub const fn type_capacity(self) -> usize {
        match self {
            Self::Calendar32k => Calendar32k::TYPE_CAPACITY,
            Self::Calendar128 => Calendar128::TYPE_CAPACITY,
            Self::Calendar16k => Calendar16k::TYPE_CAPACITY,
            Self::Calendar8k => Calendar8k::TYPE_CAPACITY,
            Self::Calendar4k => Calendar4k::TYPE_CAPACITY,
            Self::CalendarRam16k => CalendarRam16k::TYPE_CAPACITY,
            Self::CalendarRam8k => CalendarRam8k::TYPE_CAPACITY,
            Self::CalendarRam4k => CalendarRam4k::TYPE_CAPACITY,
            Self::Vec => U7_MAX as usize + 1,
            Self::Calendar256 => Calendar256::TYPE_CAPACITY,
            Self::Calendar512 => Calendar512::TYPE_CAPACITY,
            Self::Calendar1k => Calendar1k::TYPE_CAPACITY,
            Self::Calendar2k => Calendar2k::TYPE_CAPACITY,
            Self::CalendarRam256 => CalendarRam256::TYPE_CAPACITY,
            Self::CalendarRam512 => CalendarRam512::TYPE_CAPACITY,
            Self::CalendarRam1k => CalendarRam1k::TYPE_CAPACITY,
            Self::CalendarRam2k => CalendarRam2k::TYPE_CAPACITY,
            Self::CalendarRam32k => CalendarRam32k::TYPE_CAPACITY,
        }
    }

    pub const fn label_capacity(self) -> usize {
        match self {
            Self::Calendar32k => Calendar32k::LABEL_CAPACITY,
            Self::Calendar128 => Calendar128::LABEL_CAPACITY,
            Self::Calendar16k => Calendar16k::LABEL_CAPACITY,
            Self::Calendar8k => Calendar8k::LABEL_CAPACITY,
            Self::Calendar4k => Calendar4k::LABEL_CAPACITY,
            Self::CalendarRam16k => CalendarRam16k::LABEL_CAPACITY,
            Self::CalendarRam8k => CalendarRam8k::LABEL_CAPACITY,
            Self::CalendarRam4k => CalendarRam4k::LABEL_CAPACITY,
            Self::Vec => U14_MAX as usize + 1,
            Self::Calendar256 => Calendar256::LABEL_CAPACITY,
            Self::Calendar512 => Calendar512::LABEL_CAPACITY,
            Self::Calendar1k => Calendar1k::LABEL_CAPACITY,
            Self::Calendar2k => Calendar2k::LABEL_CAPACITY,
            Self::CalendarRam256 => CalendarRam256::LABEL_CAPACITY,
            Self::CalendarRam512 => CalendarRam512::LABEL_CAPACITY,
            Self::CalendarRam1k => CalendarRam1k::LABEL_CAPACITY,
            Self::CalendarRam2k => CalendarRam2k::LABEL_CAPACITY,
            Self::CalendarRam32k => CalendarRam32k::LABEL_CAPACITY,
        }
    }

    pub const fn program_start(self) -> usize {
        crate::CalendarTypeDescriptor::WORD_COUNT * self.type_capacity() + 2 * self.label_capacity()
    }

    pub const fn program_capacity(self) -> usize {
        if matches!(self, Self::Vec) {
            U14_MAX as usize + 1
        } else {
            self.memory_words() - self.program_start() - CalendarMetadata::WORD_COUNT
        }
    }

    pub const fn metadata_start(self) -> usize {
        self.program_start() + self.program_capacity()
    }

    pub const fn types_start(self) -> usize {
        0
    }

    pub const fn labels_start(self) -> usize {
        crate::CalendarTypeDescriptor::WORD_COUNT * self.type_capacity()
    }

    pub const fn label_kinds_start(self) -> usize {
        self.labels_start() + self.label_capacity()
    }

    /// Parse the entry schedule's `memory:` value.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "32k" => Some(Self::Calendar32k),
            "16k" => Some(Self::Calendar16k),
            "8k" => Some(Self::Calendar8k),
            "4k" => Some(Self::Calendar4k),
            "ram16k" => Some(Self::CalendarRam16k),
            "ram32k" => Some(Self::CalendarRam32k),
            "ram8k" => Some(Self::CalendarRam8k),
            "ram4k" => Some(Self::CalendarRam4k),
            "vec" => Some(Self::Vec),
            "256" => Some(Self::Calendar256),
            "512" => Some(Self::Calendar512),
            "1k" => Some(Self::Calendar1k),
            "2k" => Some(Self::Calendar2k),
            "ram256" => Some(Self::CalendarRam256),
            "ram512" => Some(Self::CalendarRam512),
            "ram1k" => Some(Self::CalendarRam1k),
            "ram2k" => Some(Self::CalendarRam2k),
            "128" => Some(Self::Calendar128),
            _ => None,
        }
    }
}

/// The compiled calendar words and the tooling metadata kept beside them.
/// The calendar words are sized for the selected profile, not the largest one.
#[derive(Debug, Clone, Serialize)]
pub struct Package {
    /// Version of the `nineto5-lang` crate that produced this package.
    #[serde(default = "default_lang_version")]
    pub version: String,
    pub calendar_type: MemoryType,
    /// Actual type table size for dynamically sized `vec` calendars.
    #[serde(default)]
    pub type_count: usize,
    /// Actual label table size for dynamically sized `vec` calendars.
    #[serde(default)]
    pub label_count: usize,
    /// Actual ROM program size for dynamically sized `vec` calendars.
    #[serde(default)]
    pub program_count: usize,
    pub rom: Vec<u14>,
    /// Decoded type descriptors cached for reference-returning memory access.
    #[serde(skip)]
    pub types: Vec<crate::CalendarTypeDescriptor>,
    /// Dedicated RAM bytes; indexed independently from the calendar program.
    pub ram: Vec<u7>,
    pub source_map: SourceMap,
}

impl<'de> Deserialize<'de> for Package {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct SerializedPackage {
            #[serde(default = "default_lang_version")]
            version: String,
            calendar_type: MemoryType,
            #[serde(default)]
            type_count: usize,
            #[serde(default)]
            label_count: usize,
            #[serde(default)]
            program_count: usize,
            rom: Vec<u14>,
            ram: Vec<u7>,
            source_map: SourceMap,
        }

        let package = SerializedPackage::deserialize(deserializer)?;
        let count = if package.calendar_type == MemoryType::Vec {
            package.type_count
        } else {
            package.calendar_type.type_capacity()
        };
        let types = decode_type_table(&package.rom, count);
        Ok(Self {
            version: package.version,
            calendar_type: package.calendar_type,
            type_count: package.type_count,
            label_count: package.label_count,
            program_count: package.program_count,
            rom: package.rom,
            types,
            ram: package.ram,
            source_map: package.source_map,
        })
    }
}

impl Default for Package {
    fn default() -> Self {
        let calendar_type = MemoryType::default();
        let mut calendar = vec![0; calendar_type.memory_words()];
        let descriptors = vec![crate::CalendarTypeDescriptor::Empty; calendar_type.type_capacity()];
        for (index, descriptor) in descriptors.iter().enumerate() {
            let [tag, payload, span, indices] = (*descriptor).into();
            let start =
                calendar_type.types_start() + index * crate::CalendarTypeDescriptor::WORD_COUNT;
            calendar[start] = tag;
            calendar[start + 1] = payload;
            calendar[start + 2] = span;
            calendar[start + 3] = indices;
        }
        let types = decode_type_table(&calendar, calendar_type.type_capacity());
        Self {
            version: default_lang_version(),
            calendar_type,
            type_count: calendar_type.type_capacity(),
            label_count: calendar_type.label_capacity(),
            program_count: calendar_type.program_capacity(),
            rom: calendar,
            types,
            ram: vec![0; calendar_type.ram_capacity()],
            source_map: SourceMap::default(),
        }
    }
}

fn decode_type_table(words: &[u14], count: usize) -> Vec<crate::CalendarTypeDescriptor> {
    let types: Vec<_> = (0..count)
        .map(|index| {
            let start = crate::CalendarTypeDescriptor::WORD_COUNT * index;
            match (
                words.get(start),
                words.get(start + 1),
                words.get(start + 2),
                words.get(start + 3),
            ) {
                (Some(&tag), Some(&payload), Some(&span), Some(&indices)) => {
                    crate::CalendarTypeDescriptor::from_words(tag, payload, span, indices)
                        .unwrap_or(crate::CalendarTypeDescriptor::Empty)
                }
                _ => crate::CalendarTypeDescriptor::Empty,
            }
        })
        .collect();
    types
}

impl Package {
    /// Construct a package from the raw u14 memory image for its selected
    /// profile. The word vector is resized to the profile's address-space size.
    #[cfg(feature = "source-map")]
    pub fn new(calendar_type: MemoryType, calendar: Vec<u14>, source_map: SourceMap) -> Self {
        Self::new_with_ram(
            calendar_type,
            calendar,
            vec![0; calendar_type.ram_capacity()],
            source_map,
        )
    }

    #[cfg(feature = "source-map")]
    pub fn new_with_ram(
        calendar_type: MemoryType,
        calendar: Vec<u14>,
        ram: Vec<u7>,
        source_map: SourceMap,
    ) -> Self {
        if calendar_type == MemoryType::Vec {
            let type_count = usize::try_from(source_map.type_count).unwrap_or(usize::MAX);
            let label_count = source_map.label_count();
            let program_count = if source_map.program_size == 0 {
                calendar.len().saturating_sub(
                    crate::CalendarTypeDescriptor::WORD_COUNT * type_count
                        + 2 * label_count
                        + CalendarMetadata::WORD_COUNT,
                )
            } else {
                usize::from(source_map.program_size)
            };
            return Self::new_vec_with_ram(
                type_count,
                label_count,
                program_count,
                calendar,
                ram,
                source_map,
            );
        }
        Self::new_fixed_with_ram(calendar_type, calendar, ram, source_map)
    }

    fn new_fixed_with_ram(
        calendar_type: MemoryType,
        calendar: Vec<u14>,
        ram: Vec<u7>,
        source_map: SourceMap,
    ) -> Self {
        let mut words = calendar;
        words.resize(calendar_type.memory_words(), 0);
        words.truncate(calendar_type.memory_words());
        let types = decode_type_table(&words, calendar_type.type_capacity());
        Self {
            version: default_lang_version(),
            calendar_type,
            type_count: calendar_type.type_capacity(),
            label_count: calendar_type.label_capacity(),
            program_count: calendar_type.program_capacity(),
            rom: words,
            types,
            ram: {
                let mut ram = ram;
                ram.resize(calendar_type.ram_capacity(), 0);
                ram.truncate(calendar_type.ram_capacity());
                ram
            },
            source_map,
        }
    }

    /// Construct a dynamically sized vector calendar with explicit section sizes.
    pub fn new_vec_with_ram(
        type_count: usize,
        label_count: usize,
        program_count: usize,
        calendar: Vec<u14>,
        ram: Vec<u7>,
        source_map: SourceMap,
    ) -> Self {
        let types = decode_type_table(&calendar, type_count);
        Self {
            version: default_lang_version(),
            calendar_type: MemoryType::Vec,
            type_count,
            label_count,
            program_count,
            rom: calendar,
            types,
            ram,
            source_map,
        }
    }

    pub const fn calendar_type(&self) -> MemoryType {
        self.calendar_type
    }

    pub const fn memory_words(&self) -> usize {
        self.rom.len()
    }

    pub const fn type_capacity(&self) -> usize {
        if matches!(self.calendar_type, MemoryType::Vec) {
            self.type_count
        } else {
            self.calendar_type.type_capacity()
        }
    }

    pub const fn label_capacity(&self) -> usize {
        if matches!(self.calendar_type, MemoryType::Vec) {
            self.label_count
        } else {
            self.calendar_type.label_capacity()
        }
    }

    pub const fn program_capacity(&self) -> usize {
        if matches!(self.calendar_type, MemoryType::Vec) {
            (U14_MAX as usize + 1).saturating_sub(self.program_start())
        } else {
            self.calendar_type.program_capacity()
        }
    }

    /// Raw memory image for copying into a concrete runtime calendar layout.
    pub fn calendar_words(&self) -> &[u14] {
        &self.rom
    }

    /// Mutable raw memory image for callers that need to edit the package
    /// before viewing it through a concrete calendar layout.
    pub fn calendar_words_mut(&mut self) -> &mut [u14] {
        &mut self.rom
    }

    /// Source metadata for the entry schedule, when source maps are present.
    #[cfg(feature = "source-map")]
    pub fn schedule(&self) -> &crate::Schedule {
        self.source_map
            .schedules
            .get(usize::try_from(self.source_map.entry).unwrap_or(usize::MAX))
            .expect("package entry schedule is missing from its source map")
    }

    /// Retained display name of the entry schedule.
    #[cfg(feature = "source-map")]
    pub fn entry_name(&self) -> Option<&str> {
        self.schedule().header.name.as_deref()
    }

    /// Find a qualified label's dense index from source metadata.
    #[cfg(feature = "source-map")]
    pub fn label_index(&self, name: &str) -> Option<u14> {
        self.source_map
            .labels
            .iter()
            .find_map(|(&index, label)| (label.name == name).then_some(index))
    }

    /// Resolve a qualified label using the runtime's memory mapping.
    #[cfg(feature = "source-map")]
    pub fn label_named(&self, name: &str) -> Option<crate::Label> {
        use crate::Memory;
        self.label_index(name)
            .and_then(|index| self.get_label(index).ok())
    }

    pub const fn program_start(&self) -> usize {
        crate::CalendarTypeDescriptor::WORD_COUNT * self.type_capacity() + 2 * self.label_capacity()
    }

    pub const fn program_end(&self) -> usize {
        self.program_start()
            + if matches!(self.calendar_type, MemoryType::Vec) {
                self.program_count
            } else {
                self.program_capacity()
            }
    }

    pub const fn metadata_start(&self) -> usize {
        self.program_end()
    }

    pub const fn types_start(&self) -> usize {
        0
    }

    pub const fn labels_start(&self) -> usize {
        crate::CalendarTypeDescriptor::WORD_COUNT * self.type_capacity()
    }

    pub const fn label_kinds_start(&self) -> usize {
        self.labels_start() + self.label_capacity()
    }

    #[cfg(feature = "alloc")]
    pub fn to_bytes(&self) -> Result<Vec<u8>, postcard::Error> {
        #[cfg(feature = "source-map")]
        let source_map = postcard::to_allocvec(&self.source_map)?;
        #[cfg(not(feature = "source-map"))]
        let source_map = Vec::new();

        // SCK is responsible for emitting valid U7/U14 values. Preserve each
        // image slot byte-for-byte here because descriptor fields may occupy
        // the full 16-bit storage slot even when their logical parts are U7.
        if (self.calendar_type != MemoryType::Vec
            && self.rom.len() != self.calendar_type.memory_words()
            || self.calendar_type == MemoryType::Vec
                && (self.type_count > MemoryType::Vec.type_capacity()
                    || self.label_count > MemoryType::Vec.label_capacity()
                    || self.program_start() + self.program_count > usize::from(U14_MAX) + 1
                    || self.rom.len() != self.program_end() + CalendarMetadata::WORD_COUNT))
            || (self.calendar_type != MemoryType::Vec
                && self.ram.len() != self.calendar_type.ram_capacity())
            || self.ram.len() > usize::from(U14_MAX) + 1
            || source_map.len() > u32::MAX as usize
            || self.version.len() > u8::MAX as usize
        {
            return Err(postcard::Error::SerdeSerCustom);
        }

        let source_map_header_len = if cfg!(feature = "source-map") { 4 } else { 0 };
        let mut bytes = Vec::with_capacity(
            PACKAGE_MAGIC.len()
                + 1
                + self.version.len()
                + 1
                + self.rom.len() * 2
                + 2
                + self.ram.len()
                + source_map_header_len
                + source_map.len(),
        );
        bytes.extend_from_slice(PACKAGE_MAGIC);
        bytes.push(self.version.len() as u8);
        bytes.extend_from_slice(self.version.as_bytes());
        bytes.push(u8::from(self.calendar_type));
        if self.calendar_type == MemoryType::Vec {
            for count in [self.type_count, self.label_count, self.program_count] {
                let count = u16::try_from(count).map_err(|_| postcard::Error::SerdeSerCustom)?;
                bytes.extend_from_slice(&count.to_le_bytes());
            }
        }
        bytes.extend(self.rom.iter().flat_map(|word| word.to_le_bytes()));
        bytes.extend_from_slice(&(self.ram.len() as u16).to_le_bytes());
        bytes.extend_from_slice(&self.ram);
        #[cfg(feature = "source-map")]
        bytes.extend_from_slice(&(source_map.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&source_map);
        Ok(bytes)
    }

    #[cfg(feature = "alloc")]
    /// Decode a versioned package. Unmarked raw calendar images are rejected
    /// because they do not identify which calendar profile they use.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, PackageDecodeError> {
        if !bytes.starts_with(PACKAGE_MAGIC) {
            return Err(PackageDecodeError::MissingOrInvalidMagic);
        }
        let invalid =
            || PackageDecodeError::InvalidPackage(postcard::Error::DeserializeBadEncoding);
        if bytes.len() < PACKAGE_MAGIC.len() + 2 {
            return Err(PackageDecodeError::InvalidPackage(
                postcard::Error::DeserializeUnexpectedEnd,
            ));
        }
        let version_len = usize::from(bytes[4]);
        if version_len == 0 {
            return Err(invalid());
        }
        let version_start = 5usize;
        let version_end = version_start.checked_add(version_len).ok_or_else(invalid)?;
        let version =
            core::str::from_utf8(bytes.get(version_start..version_end).ok_or_else(|| {
                PackageDecodeError::InvalidPackage(postcard::Error::DeserializeUnexpectedEnd)
            })?)
            .map_err(|_| invalid())?;
        let calendar_type_offset = version_end;
        let calendar_type = *bytes.get(calendar_type_offset).ok_or_else(|| {
            PackageDecodeError::InvalidPackage(postcard::Error::DeserializeUnexpectedEnd)
        })?;
        let version = String::from(version);
        let image_start = calendar_type_offset + 1;
        let calendar_type = MemoryType::try_from(calendar_type).map_err(|_| invalid())?;
        let (type_count, label_count, program_count, image_start) =
            if calendar_type == MemoryType::Vec {
                let counts_end = image_start.checked_add(6).ok_or_else(invalid)?;
                let counts = bytes.get(image_start..counts_end).ok_or_else(|| {
                    PackageDecodeError::InvalidPackage(postcard::Error::DeserializeUnexpectedEnd)
                })?;
                let count = |offset: usize| {
                    usize::from(u16::from_le_bytes([counts[offset], counts[offset + 1]]))
                };
                let type_count = count(0);
                let label_count = count(2);
                let program_count = count(4);
                if type_count > MemoryType::Vec.type_capacity()
                    || label_count > MemoryType::Vec.label_capacity()
                    || crate::CalendarTypeDescriptor::WORD_COUNT * type_count
                        + 2 * label_count
                        + program_count
                        > usize::from(U14_MAX) + 1
                {
                    return Err(invalid());
                }
                (type_count, label_count, program_count, counts_end)
            } else {
                (
                    calendar_type.type_capacity(),
                    calendar_type.label_capacity(),
                    calendar_type.program_capacity(),
                    image_start,
                )
            };
        let memory_words = if calendar_type == MemoryType::Vec {
            crate::CalendarTypeDescriptor::WORD_COUNT * type_count
                + 2 * label_count
                + program_count
                + CalendarMetadata::WORD_COUNT
        } else {
            calendar_type.memory_words()
        };
        let calendar_bytes = memory_words.checked_mul(2).ok_or_else(invalid)?;
        let image_end = image_start
            .checked_add(calendar_bytes)
            .ok_or_else(invalid)?;
        if bytes.len() < image_end {
            return Err(PackageDecodeError::InvalidPackage(
                postcard::Error::DeserializeUnexpectedEnd,
            ));
        }
        let ram_len_end = image_end.checked_add(2).ok_or_else(invalid)?;
        let ram_len_bytes: [u8; 2] = bytes
            .get(image_end..ram_len_end)
            .ok_or_else(|| {
                PackageDecodeError::InvalidPackage(postcard::Error::DeserializeUnexpectedEnd)
            })?
            .try_into()
            .map_err(|_| invalid())?;
        let ram_len = usize::from(u16::from_le_bytes(ram_len_bytes));
        if (calendar_type != MemoryType::Vec && ram_len != calendar_type.ram_capacity())
            || (calendar_type == MemoryType::Vec && ram_len > usize::from(U14_MAX) + 1)
        {
            return Err(invalid());
        }
        let ram_end = ram_len_end.checked_add(ram_len).ok_or_else(invalid)?;
        let ram = bytes
            .get(ram_len_end..ram_end)
            .ok_or_else(|| {
                PackageDecodeError::InvalidPackage(postcard::Error::DeserializeUnexpectedEnd)
            })?
            .to_vec();
        let mut words = Vec::with_capacity(memory_words);
        for pair in bytes[image_start..image_end].chunks_exact(2) {
            // Retain full storage slots; SCK validates the logical field values.
            let word = u14::from_le_bytes([pair[0], pair[1]]);
            words.push(word);
        }
        let (_source_start, _source_end) = if bytes.len() == ram_end {
            (ram_end, ram_end)
        } else {
            let length_end = ram_end.checked_add(4).ok_or_else(invalid)?;
            let length_bytes: [u8; 4] = bytes
                .get(ram_end..length_end)
                .ok_or_else(|| {
                    PackageDecodeError::InvalidPackage(postcard::Error::DeserializeUnexpectedEnd)
                })?
                .try_into()
                .map_err(|_| invalid())?;
            let source_len = u32::from_le_bytes(length_bytes) as usize;
            if source_len == 0 {
                return Err(invalid());
            }
            let source_end = length_end.checked_add(source_len).ok_or_else(invalid)?;
            if source_end != bytes.len() {
                return Err(invalid());
            }
            (length_end, source_end)
        };
        #[cfg(feature = "source-map")]
        {
            let source_map = if _source_start == _source_end {
                SourceMap::default()
            } else {
                postcard::from_bytes(&bytes[_source_start.._source_end])?
            };
            let mut package = if calendar_type == MemoryType::Vec {
                Self::new_vec_with_ram(
                    type_count,
                    label_count,
                    program_count,
                    words,
                    ram,
                    source_map,
                )
            } else {
                Self::new_with_ram(calendar_type, words, ram, source_map)
            };
            package.version = version;
            Ok(package)
        }
        #[cfg(not(feature = "source-map"))]
        {
            // Validate the source-map length and the package boundary above,
            // then skip the optional trailing metadata payload.
            let mut package = if calendar_type == MemoryType::Vec {
                Self::new_vec_with_ram(
                    type_count,
                    label_count,
                    program_count,
                    words,
                    ram,
                    SourceMap::default(),
                )
            } else {
                Self::new_fixed_with_ram(calendar_type, words, ram, SourceMap::default())
            };
            package.version = version;
            Ok(package)
        }
    }
}

impl Calendar for Package {
    fn types(&self) -> Vec<crate::types::CalendarTypeDescriptor> {
        self.types.clone()
    }

    fn set_type(
        &mut self,
        index: usize,
        descriptor: crate::CalendarTypeDescriptor,
    ) -> Result<(), MemoryError> {
        if index >= self.types.len() {
            return Err(MemoryError::out_of_range(index));
        }
        self.types[index] = descriptor;
        for (index, descriptor) in self.types.iter().enumerate() {
            let [tag, payload, span, indices] = (*descriptor).into();
            let start = crate::CalendarTypeDescriptor::WORD_COUNT * index;
            let words = self
                .rom
                .get_mut(start..start + crate::CalendarTypeDescriptor::WORD_COUNT)
                .ok_or_else(|| MemoryError::out_of_range(start))?;
            words[0] = tag;
            words[1] = payload;
            words[2] = span;
            words[3] = indices;
        }
        Ok(())
    }

    fn program_words(&self) -> &[u14] {
        &self.rom[self.program_start()..self.metadata_start()]
    }

    fn ram_bytes_mut(&mut self) -> &mut [u7] {
        &mut self.ram
    }

    fn metadata(&self) -> &CalendarMetadata {
        let start = self.metadata_start();
        CalendarMetadata::ref_from(self.rom[start..start + CalendarMetadata::WORD_COUNT].as_bytes())
            .expect("calendar metadata words have their declared representation")
    }

    fn as_u14_words(&self) -> &[u14] {
        &self.rom
    }

    fn as_u14_words_mut(&mut self) -> &mut [u14] {
        &mut self.rom
    }
}

impl Memory for Package {
    fn start_address(&self) -> u14 {
        Calendar::metadata(self).start_address
    }

    fn stack_pointer_start(&self) -> u14 {
        self.ram.len().min(usize::from(U14_MAX)) as u14
    }

    fn get_type(
        &self,
        index: crate::CalendarTypeIndex,
    ) -> Result<&crate::CalendarTypeDescriptor, MemoryError> {
        self.types
            .get(usize::from(index))
            .ok_or_else(|| MemoryError::out_of_range(usize::from(index)))
    }

    fn get_label(&self, index: u14) -> Result<crate::calendar::Label, MemoryError> {
        let label_index = usize::from(index);
        if label_index >= self.label_capacity() {
            return Err(MemoryError::out_of_range(label_index));
        }
        let day = *self
            .rom
            .get(self.labels_start() + label_index)
            .ok_or_else(|| MemoryError::out_of_range(self.labels_start() + label_index))?;
        let kind = *self
            .rom
            .get(self.label_kinds_start() + label_index)
            .ok_or_else(|| MemoryError::out_of_range(self.label_kinds_start() + label_index))?
            as u7;
        let program_end = self.metadata_start();
        if self.is_label_type(kind.into()) && usize::from(day) >= program_end {
            return Err(MemoryError::out_of_range(usize::from(day)));
        }
        Ok(crate::calendar::Label { day, kind })
    }

    fn read_rom_word(&self, index: u14) -> Result<u14, MemoryError> {
        let address = usize::from(index);
        if !(self.program_start()..self.metadata_start()).contains(&address) {
            return Err(MemoryError::out_of_range(address));
        }
        self.rom
            .get(address)
            .copied()
            .ok_or_else(|| MemoryError::out_of_range(address))
    }

    fn read_ram_byte(&self, address: u14) -> Result<u7, MemoryError> {
        self.ram
            .get(usize::from(address))
            .copied()
            .ok_or_else(|| MemoryError::out_of_range(usize::from(address)))
    }

    fn read_ram_word(&self, address: u14) -> Result<u14, MemoryError> {
        let mut bytes = [0; 2];
        self.read_ram_bytes(address, &mut bytes)?;
        Ok(u16::from(bytes[0]) | (u16::from(bytes[1]) << 7))
    }

    fn write_ram_byte(&mut self, address: u14, value: u7) -> Result<(), MemoryError> {
        *self
            .ram
            .get_mut(usize::from(address))
            .ok_or_else(|| MemoryError::out_of_range(usize::from(address)))? = value & U7_MAX;
        Ok(())
    }

    fn read_ram_bytes(&self, start: u14, output: &mut [u7]) -> Result<(), MemoryError> {
        let start = usize::from(start);
        let end = start
            .checked_add(output.len())
            .filter(|&end| end <= self.ram.len() && end <= usize::from(U14_MAX) + 1)
            .ok_or_else(|| {
                MemoryError::out_of_range(start.max(self.ram.len().min(usize::from(U14_MAX) + 1)))
            })?;
        output.copy_from_slice(
            self.ram
                .get(start..end)
                .ok_or_else(|| MemoryError::out_of_range(start))?,
        );
        Ok(())
    }

    fn write_ram_bytes(&mut self, start: u14, values: &[u7]) -> Result<(), MemoryError> {
        let start = usize::from(start);
        let end = start
            .checked_add(values.len())
            .filter(|&end| end <= self.ram.len() && end <= usize::from(U14_MAX) + 1)
            .ok_or_else(|| {
                MemoryError::out_of_range(start.max(self.ram.len().min(usize::from(U14_MAX) + 1)))
            })?;
        let target = self
            .ram
            .get_mut(start..end)
            .ok_or_else(|| MemoryError::out_of_range(start))?;
        for (target, value) in target.iter_mut().zip(values) {
            *target = value & U7_MAX;
        }
        Ok(())
    }

    fn clear_ram_range(&mut self, start: u14, count: usize) -> Result<(), MemoryError> {
        let start = usize::from(start);
        let end = start
            .checked_add(count)
            .filter(|&end| end <= self.ram.len() && end <= usize::from(U14_MAX) + 1)
            .ok_or_else(|| {
                MemoryError::out_of_range(start.max(self.ram.len().min(usize::from(U14_MAX) + 1)))
            })?;
        self.ram
            .get_mut(start..end)
            .ok_or_else(|| MemoryError::out_of_range(start))?
            .fill(0);
        Ok(())
    }

    fn copy_ram_range(
        &mut self,
        source: u14,
        destination: u14,
        count: usize,
    ) -> Result<(), MemoryError> {
        if count == 0 {
            return Ok(());
        }
        let source_start = usize::from(source);
        let destination_start = usize::from(destination);
        let max_end = usize::from(U14_MAX) + 1;
        let source_end = source_start
            .checked_add(count)
            .filter(|&end| end <= self.ram.len() && end <= max_end)
            .ok_or_else(|| {
                MemoryError::out_of_range(source_start.max(self.ram.len().min(max_end)))
            })?;
        let destination_end = destination_start
            .checked_add(count)
            .filter(|&end| end <= self.ram.len() && end <= max_end)
            .ok_or_else(|| {
                MemoryError::out_of_range(destination_start.max(self.ram.len().min(max_end)))
            })?;
        self.ram
            .get(source_start..source_end)
            .ok_or_else(|| MemoryError::out_of_range(source_start))?;
        self.ram
            .get(destination_start..destination_end)
            .ok_or_else(|| MemoryError::out_of_range(destination_start))?;
        self.ram
            .copy_within(source_start..source_end, destination_start);
        Ok(())
    }
}
