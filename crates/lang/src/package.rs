//! Serialized calendar package and source-location indexes.

use crate::calendar::Calendar;
use crate::calendar::{
    Calendar128, Calendar16k, Calendar1k, Calendar256, Calendar2k, Calendar32k, Calendar4k,
    Calendar512, Calendar64, Calendar8k, CalendarMetadata, CalendarRam128, CalendarRam16k,
    CalendarRam1k, CalendarRam256, CalendarRam2k, CalendarRam4k, CalendarRam512, CalendarRam8k,
    CalendarRom128, CalendarRom16k, CalendarRom1k, CalendarRom256, CalendarRom2k, CalendarRom4k,
    CalendarRom512, CalendarRom8k, CalendarValueType,
};
use crate::memory::{Memory, MemoryError};
use crate::source_map::SourceMap;
use crate::std::string::String;
use crate::std::vec;
use crate::std::vec::Vec;
use crate::{U14, U14_MAX, U7, U7_MAX};
use serde::{Deserialize, Serialize};
use zerocopy::{AsBytes, FromBytes};

const PACKAGE_MAGIC: &[u8; 4] = b"9T5C";
const LEGACY_PACKAGE_VERSIONS: [u8; 2] = [1, 5];
const LEGACY_PACKAGE_HEADER_SIZE: usize = 6;

fn default_lang_version() -> String {
    String::from(env!("CARGO_PKG_VERSION"))
}

/// Failure while recognizing or decoding a compiled calendar package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackageDecodeError {
    /// The input does not start with the required `9T5C` package marker.
    MissingOrInvalidMagic,
    /// The marker is present, but the versioned package data is malformed.
    InvalidPackage(postcard::Error),
}

impl core::fmt::Display for PackageDecodeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::MissingOrInvalidMagic => {
                f.write_str("package magic is missing or invalid (expected `9T5C`)")
            }
            Self::InvalidPackage(error) => write!(f, "invalid package: {error}"),
        }
    }
}

impl core::error::Error for PackageDecodeError {}

impl From<postcard::Error> for PackageDecodeError {
    fn from(error: postcard::Error) -> Self {
        Self::InvalidPackage(error)
    }
}

/// Calendar address-space layout selected by the entry schedule's `memory`
/// header.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum CalendarType {
    #[default]
    Calendar32k = 0,
    Calendar16k = 1,
    Calendar8k = 2,
    Calendar4k = 3,
    CalendarRom16k = 4,
    CalendarRom8k = 5,
    CalendarRom4k = 6,
    CalendarRom2k = 7,
    CalendarRam16k = 8,
    CalendarRam8k = 9,
    CalendarRam4k = 10,
    /// Dynamically sized calendar with U14-bounded ROM and RAM address spaces.
    Vec = 11,
    Calendar256 = 12,
    Calendar512 = 13,
    Calendar1k = 14,
    Calendar2k = 15,
    CalendarRom128 = 16,
    CalendarRam256 = 17,
    CalendarRom256 = 18,
    CalendarRam512 = 19,
    CalendarRom512 = 20,
    CalendarRam1k = 21,
    CalendarRom1k = 22,
    CalendarRam2k = 23,
    Calendar128 = 24,
    Calendar64 = 25,
    CalendarRam128 = 26,
}

impl CalendarType {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Calendar32k => "32k",
            Self::Calendar16k => "16k",
            Self::Calendar8k => "8k",
            Self::Calendar4k => "4k",
            Self::CalendarRom16k => "rom16k",
            Self::CalendarRom8k => "rom8k",
            Self::CalendarRom4k => "rom4k",
            Self::CalendarRom2k => "rom2k",
            Self::CalendarRam16k => "ram16k",
            Self::CalendarRam8k => "ram8k",
            Self::CalendarRam4k => "ram4k",
            Self::Vec => "vec",
            Self::Calendar256 => "256",
            Self::Calendar512 => "512",
            Self::Calendar1k => "1k",
            Self::Calendar2k => "2k",
            Self::CalendarRom128 => "rom128",
            Self::CalendarRam256 => "ram256",
            Self::CalendarRom256 => "rom256",
            Self::CalendarRam512 => "ram512",
            Self::CalendarRom512 => "rom512",
            Self::CalendarRam1k => "ram1k",
            Self::CalendarRom1k => "rom1k",
            Self::CalendarRam2k => "ram2k",
            Self::Calendar128 => "128",
            Self::Calendar64 => "64",
            Self::CalendarRam128 => "ram128",
        }
    }

    /// Maximum number of words in this profile's ROM image.
    ///
    /// For `vec`, the exact layout is package-specific and is available from
    /// [`Package::memory_words`]. This returns the U14-addressable upper bound.
    pub const fn memory_words(self) -> usize {
        match self {
            Self::Calendar32k => Calendar32k::MEMORY_WORDS,
            Self::Calendar128 => Calendar128::MEMORY_WORDS,
            Self::Calendar64 => Calendar64::MEMORY_WORDS,
            Self::CalendarRam128 => CalendarRam128::MEMORY_WORDS,
            Self::Calendar16k => Calendar16k::MEMORY_WORDS,
            Self::Calendar8k => Calendar8k::MEMORY_WORDS,
            Self::Calendar4k => Calendar4k::MEMORY_WORDS,
            Self::CalendarRom16k => CalendarRom16k::MEMORY_WORDS,
            Self::CalendarRom8k => CalendarRom8k::MEMORY_WORDS,
            Self::CalendarRom4k => CalendarRom4k::MEMORY_WORDS,
            Self::CalendarRom2k => CalendarRom2k::MEMORY_WORDS,
            Self::CalendarRam16k => CalendarRam16k::MEMORY_WORDS,
            Self::CalendarRam8k => CalendarRam8k::MEMORY_WORDS,
            Self::CalendarRam4k => CalendarRam4k::MEMORY_WORDS,
            Self::Vec => U14_MAX as usize + 1 + CalendarMetadata::WORD_COUNT,
            Self::Calendar256 => Calendar256::MEMORY_WORDS,
            Self::Calendar512 => Calendar512::MEMORY_WORDS,
            Self::Calendar1k => Calendar1k::MEMORY_WORDS,
            Self::Calendar2k => Calendar2k::MEMORY_WORDS,
            Self::CalendarRom128 => CalendarRom128::MEMORY_WORDS,
            Self::CalendarRam256 => CalendarRam256::MEMORY_WORDS,
            Self::CalendarRom256 => CalendarRom256::MEMORY_WORDS,
            Self::CalendarRam512 => CalendarRam512::MEMORY_WORDS,
            Self::CalendarRom512 => CalendarRom512::MEMORY_WORDS,
            Self::CalendarRam1k => CalendarRam1k::MEMORY_WORDS,
            Self::CalendarRom1k => CalendarRom1k::MEMORY_WORDS,
            Self::CalendarRam2k => CalendarRam2k::MEMORY_WORDS,
        }
    }

    /// Dedicated RAM byte capacity for this profile.
    pub const fn ram_capacity(self) -> usize {
        match self {
            Self::Calendar32k => Calendar32k::RAM_CAPACITY,
            Self::Calendar128 => Calendar128::RAM_CAPACITY,
            Self::Calendar64 => Calendar64::RAM_CAPACITY,
            Self::CalendarRam128 => CalendarRam128::RAM_CAPACITY,
            Self::Calendar16k => Calendar16k::RAM_CAPACITY,
            Self::Calendar8k => Calendar8k::RAM_CAPACITY,
            Self::Calendar4k => Calendar4k::RAM_CAPACITY,
            Self::CalendarRom16k => CalendarRom16k::RAM_CAPACITY,
            Self::CalendarRom8k => CalendarRom8k::RAM_CAPACITY,
            Self::CalendarRom4k => CalendarRom4k::RAM_CAPACITY,
            Self::CalendarRom2k => CalendarRom2k::RAM_CAPACITY,
            Self::CalendarRam16k => CalendarRam16k::RAM_CAPACITY,
            Self::CalendarRam8k => CalendarRam8k::RAM_CAPACITY,
            Self::CalendarRam4k => CalendarRam4k::RAM_CAPACITY,
            Self::Vec => U14_MAX as usize + 1,
            Self::Calendar256 => Calendar256::RAM_CAPACITY,
            Self::Calendar512 => Calendar512::RAM_CAPACITY,
            Self::Calendar1k => Calendar1k::RAM_CAPACITY,
            Self::Calendar2k => Calendar2k::RAM_CAPACITY,
            Self::CalendarRom128 => CalendarRom128::RAM_CAPACITY,
            Self::CalendarRam256 => CalendarRam256::RAM_CAPACITY,
            Self::CalendarRom256 => CalendarRom256::RAM_CAPACITY,
            Self::CalendarRam512 => CalendarRam512::RAM_CAPACITY,
            Self::CalendarRom512 => CalendarRom512::RAM_CAPACITY,
            Self::CalendarRam1k => CalendarRam1k::RAM_CAPACITY,
            Self::CalendarRom1k => CalendarRom1k::RAM_CAPACITY,
            Self::CalendarRam2k => CalendarRam2k::RAM_CAPACITY,
        }
    }

    pub const fn type_capacity(self) -> usize {
        match self {
            Self::Calendar32k => Calendar32k::TYPE_CAPACITY,
            Self::Calendar128 => Calendar128::TYPE_CAPACITY,
            Self::Calendar64 => Calendar64::TYPE_CAPACITY,
            Self::CalendarRam128 => CalendarRam128::TYPE_CAPACITY,
            Self::Calendar16k => Calendar16k::TYPE_CAPACITY,
            Self::Calendar8k => Calendar8k::TYPE_CAPACITY,
            Self::Calendar4k => Calendar4k::TYPE_CAPACITY,
            Self::CalendarRom16k => CalendarRom16k::TYPE_CAPACITY,
            Self::CalendarRom8k => CalendarRom8k::TYPE_CAPACITY,
            Self::CalendarRom4k => CalendarRom4k::TYPE_CAPACITY,
            Self::CalendarRom2k => CalendarRom2k::TYPE_CAPACITY,
            Self::CalendarRam16k => CalendarRam16k::TYPE_CAPACITY,
            Self::CalendarRam8k => CalendarRam8k::TYPE_CAPACITY,
            Self::CalendarRam4k => CalendarRam4k::TYPE_CAPACITY,
            Self::Vec => U7_MAX as usize + 1,
            Self::Calendar256 => Calendar256::TYPE_CAPACITY,
            Self::Calendar512 => Calendar512::TYPE_CAPACITY,
            Self::Calendar1k => Calendar1k::TYPE_CAPACITY,
            Self::Calendar2k => Calendar2k::TYPE_CAPACITY,
            Self::CalendarRom128 => CalendarRom128::TYPE_CAPACITY,
            Self::CalendarRam256 => CalendarRam256::TYPE_CAPACITY,
            Self::CalendarRom256 => CalendarRom256::TYPE_CAPACITY,
            Self::CalendarRam512 => CalendarRam512::TYPE_CAPACITY,
            Self::CalendarRom512 => CalendarRom512::TYPE_CAPACITY,
            Self::CalendarRam1k => CalendarRam1k::TYPE_CAPACITY,
            Self::CalendarRom1k => CalendarRom1k::TYPE_CAPACITY,
            Self::CalendarRam2k => CalendarRam2k::TYPE_CAPACITY,
        }
    }

    pub const fn label_capacity(self) -> usize {
        match self {
            Self::Calendar32k => Calendar32k::LABEL_CAPACITY,
            Self::Calendar128 => Calendar128::LABEL_CAPACITY,
            Self::Calendar64 => Calendar64::LABEL_CAPACITY,
            Self::CalendarRam128 => CalendarRam128::LABEL_CAPACITY,
            Self::Calendar16k => Calendar16k::LABEL_CAPACITY,
            Self::Calendar8k => Calendar8k::LABEL_CAPACITY,
            Self::Calendar4k => Calendar4k::LABEL_CAPACITY,
            Self::CalendarRom16k => CalendarRom16k::LABEL_CAPACITY,
            Self::CalendarRom8k => CalendarRom8k::LABEL_CAPACITY,
            Self::CalendarRom4k => CalendarRom4k::LABEL_CAPACITY,
            Self::CalendarRom2k => CalendarRom2k::LABEL_CAPACITY,
            Self::CalendarRam16k => CalendarRam16k::LABEL_CAPACITY,
            Self::CalendarRam8k => CalendarRam8k::LABEL_CAPACITY,
            Self::CalendarRam4k => CalendarRam4k::LABEL_CAPACITY,
            Self::Vec => U14_MAX as usize + 1,
            Self::Calendar256 => Calendar256::LABEL_CAPACITY,
            Self::Calendar512 => Calendar512::LABEL_CAPACITY,
            Self::Calendar1k => Calendar1k::LABEL_CAPACITY,
            Self::Calendar2k => Calendar2k::LABEL_CAPACITY,
            Self::CalendarRom128 => CalendarRom128::LABEL_CAPACITY,
            Self::CalendarRam256 => CalendarRam256::LABEL_CAPACITY,
            Self::CalendarRom256 => CalendarRom256::LABEL_CAPACITY,
            Self::CalendarRam512 => CalendarRam512::LABEL_CAPACITY,
            Self::CalendarRom512 => CalendarRom512::LABEL_CAPACITY,
            Self::CalendarRam1k => CalendarRam1k::LABEL_CAPACITY,
            Self::CalendarRom1k => CalendarRom1k::LABEL_CAPACITY,
            Self::CalendarRam2k => CalendarRam2k::LABEL_CAPACITY,
        }
    }

    pub const fn program_start(self) -> usize {
        2 * self.type_capacity() + 2 * self.label_capacity()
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

    pub const fn type_spans_start(self) -> usize {
        self.type_capacity()
    }

    pub const fn labels_start(self) -> usize {
        2 * self.type_capacity()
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
            "64" => Some(Self::Calendar64),
            "ram128" => Some(Self::CalendarRam128),
            _ => None,
        }
    }
}

/// The compiled calendar words and the tooling metadata kept beside them.
/// The calendar words are sized for the selected profile, not the largest one.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Package {
    /// Version of the `nineto5-lang` crate that produced this package.
    #[serde(default = "default_lang_version")]
    pub version: String,
    pub calendar_type: CalendarType,
    /// Actual type table size for dynamically sized `vec` calendars.
    #[serde(default)]
    pub type_count: usize,
    /// Actual label table size for dynamically sized `vec` calendars.
    #[serde(default)]
    pub label_count: usize,
    /// Actual ROM program size for dynamically sized `vec` calendars.
    #[serde(default)]
    pub program_count: usize,
    pub rom: Vec<U14>,
    /// Dedicated RAM bytes; indexed independently from the calendar program.
    pub ram: Vec<U7>,
    pub source_map: SourceMap,
}

impl Default for Package {
    fn default() -> Self {
        let calendar_type = CalendarType::default();
        let mut calendar = vec![0; calendar_type.memory_words()];
        for index in 0..calendar_type.type_capacity() {
            calendar[calendar_type.types_start() + index] = CalendarValueType::EMPTY.to_word();
        }
        for (index, kind) in crate::calendar::PRIMITIVE_CALENDAR_TYPES.iter().enumerate() {
            calendar[calendar_type.types_start() + index] = kind.to_word();
        }
        for (index, span) in crate::calendar::PRIMITIVE_CALENDAR_TYPE_SPANS
            .iter()
            .enumerate()
        {
            calendar[calendar_type.type_spans_start() + index] = *span;
        }
        Self {
            version: default_lang_version(),
            calendar_type,
            type_count: calendar_type.type_capacity(),
            label_count: calendar_type.label_capacity(),
            program_count: calendar_type.program_capacity(),
            rom: calendar,
            ram: vec![0; calendar_type.ram_capacity()],
            source_map: SourceMap::default(),
        }
    }
}

impl Package {
    /// Construct a package from the raw U14 memory image for its selected
    /// profile. The word vector is resized to the profile's address-space size.
    pub fn new(calendar_type: CalendarType, calendar: Vec<U14>, source_map: SourceMap) -> Self {
        Self::new_with_ram(
            calendar_type,
            calendar,
            vec![0; calendar_type.ram_capacity()],
            source_map,
        )
    }

    pub fn new_with_ram(
        calendar_type: CalendarType,
        calendar: Vec<U14>,
        ram: Vec<U7>,
        source_map: SourceMap,
    ) -> Self {
        if calendar_type == CalendarType::Vec {
            let type_count = source_map.type_count;
            let label_count = source_map.label_count();
            let program_count = if source_map.program_size == 0 {
                calendar
                    .len()
                    .saturating_sub(2 * type_count + 2 * label_count + CalendarMetadata::WORD_COUNT)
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
        let mut words = calendar;
        words.resize(calendar_type.memory_words(), 0);
        words.truncate(calendar_type.memory_words());
        Self {
            version: default_lang_version(),
            calendar_type,
            type_count: calendar_type.type_capacity(),
            label_count: calendar_type.label_capacity(),
            program_count: calendar_type.program_capacity(),
            rom: words,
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
        calendar: Vec<U14>,
        ram: Vec<U7>,
        source_map: SourceMap,
    ) -> Self {
        Self {
            version: default_lang_version(),
            calendar_type: CalendarType::Vec,
            type_count,
            label_count,
            program_count,
            rom: calendar,
            ram,
            source_map,
        }
    }

    /// Convert a vector-profile package into its vector-backed runtime calendar.
    #[cfg(feature = "alloc")]
    pub fn into_calendar_vec(self) -> Option<crate::calendar::CalendarVec> {
        if self.calendar_type != CalendarType::Vec
            || self.rom.len() != self.program_end() + CalendarMetadata::WORD_COUNT
            || self.ram.len() > usize::from(U14_MAX) + 1
        {
            return None;
        }
        Some(crate::calendar::CalendarRomRam::from_backends(
            crate::calendar::CalendarRom::from_words(
                self.type_count,
                self.label_count,
                self.program_count,
                self.rom,
            ),
            crate::calendar::CalendarRam { bytes: self.ram },
        ))
    }

    pub const fn calendar_type(&self) -> CalendarType {
        self.calendar_type
    }

    pub const fn memory_words(&self) -> usize {
        self.rom.len()
    }

    pub const fn type_capacity(&self) -> usize {
        if matches!(self.calendar_type, CalendarType::Vec) {
            self.type_count
        } else {
            self.calendar_type.type_capacity()
        }
    }

    pub const fn label_capacity(&self) -> usize {
        if matches!(self.calendar_type, CalendarType::Vec) {
            self.label_count
        } else {
            self.calendar_type.label_capacity()
        }
    }

    pub const fn program_capacity(&self) -> usize {
        if matches!(self.calendar_type, CalendarType::Vec) {
            (U14_MAX as usize + 1).saturating_sub(self.program_start())
        } else {
            self.calendar_type.program_capacity()
        }
    }

    /// Raw memory image for copying into a concrete runtime calendar layout.
    pub fn calendar_words(&self) -> &[U14] {
        &self.rom
    }

    /// Mutable raw memory image for callers that need to edit the package
    /// before viewing it through a concrete calendar layout.
    pub fn calendar_words_mut(&mut self) -> &mut [U14] {
        &mut self.rom
    }

    /// Source metadata for the entry schedule, when source maps are present.
    #[cfg(feature = "source-map")]
    pub fn schedule(&self) -> &crate::Schedule {
        self.source_map
            .schedules
            .get(self.source_map.entry as usize)
            .expect("package entry schedule is missing from its source map")
    }

    /// Retained display name of the entry schedule.
    #[cfg(feature = "source-map")]
    pub fn entry_name(&self) -> Option<&str> {
        self.schedule().header.name.as_deref()
    }

    /// Find a qualified label's dense index from source metadata.
    #[cfg(feature = "source-map")]
    pub fn label_index(&self, name: &str) -> Option<U14> {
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
        2 * self.type_capacity() + 2 * self.label_capacity()
    }

    pub const fn program_end(&self) -> usize {
        self.program_start()
            + if matches!(self.calendar_type, CalendarType::Vec) {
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

    pub const fn type_spans_start(&self) -> usize {
        self.type_capacity()
    }

    pub const fn labels_start(&self) -> usize {
        2 * self.type_capacity()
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

        if (self.calendar_type != CalendarType::Vec
            && self.rom.len() != self.calendar_type.memory_words()
            || self.calendar_type == CalendarType::Vec
                && (self.type_count > CalendarType::Vec.type_capacity()
                    || self.label_count > CalendarType::Vec.label_capacity()
                    || self.program_start() + self.program_count > usize::from(U14_MAX) + 1
                    || self.rom.len() != self.program_end() + CalendarMetadata::WORD_COUNT))
            || self.rom.iter().any(|word| *word > U14_MAX)
            || (self.calendar_type != CalendarType::Vec
                && self.ram.len() != self.calendar_type.ram_capacity())
            || self.ram.len() > usize::from(U14_MAX) + 1
            || self.ram.iter().any(|byte| *byte > 0x7f)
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
        bytes.push(self.calendar_type as u8);
        if self.calendar_type == CalendarType::Vec {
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
        if bytes.len() < LEGACY_PACKAGE_HEADER_SIZE {
            return Err(PackageDecodeError::InvalidPackage(
                postcard::Error::DeserializeUnexpectedEnd,
            ));
        }
        let (version, calendar_type, image_start) = if LEGACY_PACKAGE_VERSIONS.contains(&bytes[4])
            && bytes[5] <= 2
        {
            (
                String::from("unknown"),
                bytes[5],
                LEGACY_PACKAGE_HEADER_SIZE,
            )
        } else {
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
            (
                String::from(version),
                calendar_type,
                calendar_type_offset + 1,
            )
        };
        let calendar_type = match calendar_type {
            0 => CalendarType::Calendar32k,
            1 => CalendarType::Calendar16k,
            2 => CalendarType::Calendar8k,
            3 => CalendarType::Calendar4k,
            4 => CalendarType::CalendarRom16k,
            5 => CalendarType::CalendarRom8k,
            6 => CalendarType::CalendarRom4k,
            7 => CalendarType::CalendarRom2k,
            8 => CalendarType::CalendarRam16k,
            9 => CalendarType::CalendarRam8k,
            10 => CalendarType::CalendarRam4k,
            11 => CalendarType::Vec,
            12 => CalendarType::Calendar256,
            13 => CalendarType::Calendar512,
            14 => CalendarType::Calendar1k,
            15 => CalendarType::Calendar2k,
            16 => CalendarType::CalendarRom128,
            17 => CalendarType::CalendarRam256,
            18 => CalendarType::CalendarRom256,
            19 => CalendarType::CalendarRam512,
            20 => CalendarType::CalendarRom512,
            21 => CalendarType::CalendarRam1k,
            22 => CalendarType::CalendarRom1k,
            23 => CalendarType::CalendarRam2k,
            24 => CalendarType::Calendar128,
            25 => CalendarType::Calendar64,
            26 => CalendarType::CalendarRam128,
            _ => return Err(invalid()),
        };
        let (type_count, label_count, program_count, image_start) =
            if calendar_type == CalendarType::Vec {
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
                if type_count > CalendarType::Vec.type_capacity()
                    || label_count > CalendarType::Vec.label_capacity()
                    || 2 * type_count + 2 * label_count + program_count > usize::from(U14_MAX) + 1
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
        let memory_words = if calendar_type == CalendarType::Vec {
            2 * type_count + 2 * label_count + program_count + CalendarMetadata::WORD_COUNT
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
        if (calendar_type != CalendarType::Vec && ram_len != calendar_type.ram_capacity())
            || (calendar_type == CalendarType::Vec && ram_len > usize::from(U14_MAX) + 1)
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
        if ram.iter().any(|byte| *byte > 0x7f) {
            return Err(invalid());
        }
        let mut words = Vec::with_capacity(memory_words);
        for pair in bytes[image_start..image_end].chunks_exact(2) {
            let word = U14::from_le_bytes([pair[0], pair[1]]);
            if word > U14_MAX {
                return Err(invalid());
            }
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
            let mut package = if calendar_type == CalendarType::Vec {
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
            let mut package = if calendar_type == CalendarType::Vec {
                Self::new_vec_with_ram(
                    type_count,
                    label_count,
                    program_count,
                    words,
                    ram,
                    SourceMap::default(),
                )
            } else {
                Self::new_with_ram(calendar_type, words, ram, SourceMap::default())
            };
            package.version = version;
            Ok(package)
        }
    }
}

impl Calendar for Package {
    fn types(&self) -> &[CalendarValueType] {
        let start = self.types_start();
        let words = &self.rom[start..start + self.type_capacity()];
        // SAFETY: CalendarValueType is exactly two bytes, and the U14 word
        // storage has sufficient alignment for its two u8 fields.
        unsafe { core::slice::from_raw_parts(words.as_ptr().cast(), words.len()) }
    }

    fn type_spans(&self) -> &[U14] {
        let capacity = self.type_capacity();
        let start = self.type_spans_start();
        &self.rom[start..start + capacity]
    }

    fn program_words(&self) -> &[U14] {
        &self.rom[self.program_start()..self.metadata_start()]
    }

    fn ram_bytes_mut(&mut self) -> &mut [U7] {
        &mut self.ram
    }

    fn metadata(&self) -> &CalendarMetadata {
        let start = self.metadata_start();
        CalendarMetadata::ref_from(self.rom[start..start + CalendarMetadata::WORD_COUNT].as_bytes())
            .expect("calendar metadata words have their declared representation")
    }

    fn as_u14_words(&self) -> &[U14] {
        &self.rom
    }

    fn as_u14_words_mut(&mut self) -> &mut [U14] {
        &mut self.rom
    }
}

impl Memory for Package {
    fn start_address(&self) -> U14 {
        Calendar::metadata(self).start_address
    }

    fn stack_pointer_start(&self) -> U14 {
        self.ram.len().min(usize::from(U14_MAX)) as U14
    }

    fn get_type(&self, index: U14) -> Result<CalendarValueType, MemoryError> {
        Calendar::types(self)
            .get(usize::from(index))
            .copied()
            .ok_or(MemoryError::OutOfRange)
    }

    fn get_type_span(&self, index: U14) -> Result<U14, MemoryError> {
        Calendar::type_spans(self)
            .get(usize::from(index))
            .copied()
            .ok_or(MemoryError::OutOfRange)
    }

    fn get_label(&self, index: U14) -> Result<crate::calendar::Label, MemoryError> {
        let label_index = usize::from(index);
        if label_index >= self.label_capacity() {
            return Err(MemoryError::OutOfRange);
        }
        let day = *self
            .rom
            .get(self.labels_start() + label_index)
            .ok_or(MemoryError::OutOfRange)?;
        let kind = *self
            .rom
            .get(self.label_kinds_start() + label_index)
            .ok_or(MemoryError::OutOfRange)? as U7;
        let program_end = self.metadata_start();
        if self.get_type(kind.into()).ok() == Some(CalendarValueType::Label)
            && usize::from(day) >= program_end
        {
            return Err(MemoryError::OutOfRange);
        }
        if self.get_type(kind.into()).ok() != Some(CalendarValueType::Label)
            && self.read_ram_byte(day)? != kind
        {
            return Err(MemoryError::OutOfRange);
        }
        Ok(crate::calendar::Label { day, kind })
    }

    fn read_rom_word(&self, index: U14) -> Result<U14, MemoryError> {
        let address = usize::from(index);
        if !(self.program_start()..self.metadata_start()).contains(&address) {
            return Err(MemoryError::OutOfRange);
        }
        self.rom
            .get(address)
            .copied()
            .ok_or(MemoryError::OutOfRange)
    }

    fn read_ram_byte(&self, address: U14) -> Result<U7, MemoryError> {
        self.ram
            .get(usize::from(address))
            .copied()
            .ok_or(MemoryError::OutOfRange)
    }

    fn write_ram_byte(&mut self, address: U14, value: U7) -> Result<(), MemoryError> {
        *self
            .ram
            .get_mut(usize::from(address))
            .ok_or(MemoryError::OutOfRange)? = value & U7_MAX;
        Ok(())
    }

    fn read_ram_bytes(&self, start: U14, output: &mut [U7]) -> Result<(), MemoryError> {
        let start = usize::from(start);
        let end = start
            .checked_add(output.len())
            .filter(|&end| end <= self.ram.len() && end <= usize::from(U14_MAX) + 1)
            .ok_or(MemoryError::OutOfRange)?;
        output.copy_from_slice(self.ram.get(start..end).ok_or(MemoryError::OutOfRange)?);
        Ok(())
    }

    fn write_ram_bytes(&mut self, start: U14, values: &[U7]) -> Result<(), MemoryError> {
        let start = usize::from(start);
        let end = start
            .checked_add(values.len())
            .filter(|&end| end <= self.ram.len() && end <= usize::from(U14_MAX) + 1)
            .ok_or(MemoryError::OutOfRange)?;
        let target = self
            .ram
            .get_mut(start..end)
            .ok_or(MemoryError::OutOfRange)?;
        for (target, value) in target.iter_mut().zip(values) {
            *target = value & U7_MAX;
        }
        Ok(())
    }
}
