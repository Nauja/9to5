//! Serialized calendar package and source-location indexes.

use crate::calendar::Calendar;
use crate::calendar::{
    Calendar16k, Calendar2k, Calendar4k, Calendar8k, CalendarMetadata, CalendarValueType,
};
use crate::source_map::SourceMap;
use crate::std::string::String;
use crate::std::vec;
use crate::std::vec::Vec;
use crate::ArenaWord;
use crate::{CalendarDay, U14, U14_MAX};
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

/// Calendar address-space layout selected by the entry schedule's `calendar`
/// header.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum CalendarType {
    #[default]
    Calendar16k = 0,
    Calendar8k = 1,
    Calendar4k = 2,
    Calendar2k = 3,
}

impl CalendarType {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Calendar16k => "16k",
            Self::Calendar8k => "8k",
            Self::Calendar4k => "4k",
            Self::Calendar2k => "2k",
        }
    }

    /// Number of U14 memory words available to this calendar layout.
    pub const fn memory_words(self) -> usize {
        match self {
            Self::Calendar16k => Calendar16k::MEMORY_WORDS,
            Self::Calendar8k => Calendar8k::MEMORY_WORDS,
            Self::Calendar4k => Calendar4k::MEMORY_WORDS,
            Self::Calendar2k => Calendar2k::MEMORY_WORDS,
        }
    }

    pub const fn type_capacity(self) -> usize {
        match self {
            Self::Calendar16k => Calendar16k::TYPE_CAPACITY,
            Self::Calendar8k => Calendar8k::TYPE_CAPACITY,
            Self::Calendar4k => Calendar4k::TYPE_CAPACITY,
            Self::Calendar2k => Calendar2k::TYPE_CAPACITY,
        }
    }

    pub const fn label_capacity(self) -> usize {
        match self {
            Self::Calendar16k => Calendar16k::LABEL_CAPACITY,
            Self::Calendar8k => Calendar8k::LABEL_CAPACITY,
            Self::Calendar4k => Calendar4k::LABEL_CAPACITY,
            Self::Calendar2k => Calendar2k::LABEL_CAPACITY,
        }
    }

    pub const fn arena_start(self) -> usize {
        2 + 2 * self.type_capacity() + self.label_capacity()
    }

    pub const fn arena_capacity(self) -> usize {
        self.memory_words() - self.arena_start()
    }

    /// Parse the entry schedule's `calendar:` value.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "16k" => Some(Self::Calendar16k),
            "8k" => Some(Self::Calendar8k),
            "4k" => Some(Self::Calendar4k),
            "2k" => Some(Self::Calendar2k),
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
    pub calendar: Vec<U14>,
    pub source_map: SourceMap,
}

impl Default for Package {
    fn default() -> Self {
        let calendar_type = CalendarType::default();
        let mut calendar = vec![0; calendar_type.memory_words()];
        calendar[1] = calendar_type.arena_start() as U14;
        for (index, kind) in crate::calendar::PRIMITIVE_CALENDAR_TYPES.iter().enumerate() {
            calendar[2 + index] = kind.to_word();
        }
        for (index, span) in crate::calendar::PRIMITIVE_CALENDAR_TYPE_SPANS
            .iter()
            .enumerate()
        {
            calendar[2 + calendar_type.type_capacity() + index] = *span;
        }
        Self {
            version: default_lang_version(),
            calendar_type,
            calendar,
            source_map: SourceMap::default(),
        }
    }
}

impl Package {
    /// Construct a package from the raw U14 memory image for its selected
    /// profile. The word vector is resized to the profile's address-space size.
    pub fn new(calendar_type: CalendarType, calendar: Vec<U14>, source_map: SourceMap) -> Self {
        let mut words = calendar;
        words.resize(calendar_type.memory_words(), 0);
        words.truncate(calendar_type.memory_words());
        Self {
            version: default_lang_version(),
            calendar_type,
            calendar: words,
            source_map,
        }
    }

    pub const fn calendar_type(&self) -> CalendarType {
        self.calendar_type
    }

    pub const fn memory_words(&self) -> usize {
        self.calendar_type.memory_words()
    }

    /// Raw memory image for copying into a concrete runtime calendar layout.
    pub fn calendar_words(&self) -> &[U14] {
        &self.calendar
    }

    /// Mutable raw memory image for callers that need to edit the package
    /// before viewing it through a concrete calendar layout.
    pub fn calendar_words_mut(&mut self) -> &mut [U14] {
        &mut self.calendar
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

    pub const fn arena_start(&self) -> usize {
        self.calendar_type.arena_start()
    }

    pub const fn arena_end(&self) -> usize {
        self.memory_words()
    }

    #[cfg(feature = "alloc")]
    pub fn to_bytes(&self) -> Result<Vec<u8>, postcard::Error> {
        #[cfg(feature = "source-map")]
        let source_map = postcard::to_allocvec(&self.source_map)?;
        #[cfg(not(feature = "source-map"))]
        let source_map = Vec::new();

        if self.calendar.len() != self.calendar_type.memory_words()
            || self.calendar.iter().any(|word| *word > U14_MAX)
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
                + self.calendar.len() * 2
                + source_map_header_len
                + source_map.len(),
        );
        bytes.extend_from_slice(PACKAGE_MAGIC);
        bytes.push(self.version.len() as u8);
        bytes.extend_from_slice(self.version.as_bytes());
        bytes.push(self.calendar_type as u8);
        bytes.extend(self.calendar.iter().flat_map(|word| word.to_le_bytes()));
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
            0 => CalendarType::Calendar16k,
            1 => CalendarType::Calendar8k,
            2 => CalendarType::Calendar4k,
            3 => CalendarType::Calendar2k,
            _ => return Err(invalid()),
        };
        let calendar_bytes = calendar_type
            .memory_words()
            .checked_mul(2)
            .ok_or_else(invalid)?;
        let image_end = image_start
            .checked_add(calendar_bytes)
            .ok_or_else(invalid)?;
        if bytes.len() < image_end {
            return Err(PackageDecodeError::InvalidPackage(
                postcard::Error::DeserializeUnexpectedEnd,
            ));
        }
        let mut words = Vec::with_capacity(calendar_type.memory_words());
        for pair in bytes[image_start..image_end].chunks_exact(2) {
            let word = U14::from_le_bytes([pair[0], pair[1]]);
            if word > U14_MAX {
                return Err(invalid());
            }
            words.push(word);
        }
        let (_source_start, _source_end) = if bytes.len() == image_end {
            (image_end, image_end)
        } else {
            let length_end = image_end.checked_add(4).ok_or_else(invalid)?;
            let length_bytes: [u8; 4] = bytes
                .get(image_end..length_end)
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
            let mut package = Self::new(calendar_type, words, source_map);
            package.version = version;
            Ok(package)
        }
        #[cfg(not(feature = "source-map"))]
        {
            // Validate the source-map length and the package boundary above,
            // then skip the optional trailing metadata payload.
            let mut package = Self::new(calendar_type, words, SourceMap::default());
            package.version = version;
            Ok(package)
        }
    }
}

impl Calendar for Package {
    fn types(&self) -> &[CalendarValueType] {
        let words = &self.calendar[2..2 + self.calendar_type.type_capacity()];
        // SAFETY: CalendarValueType is exactly two bytes, and the U14 word
        // storage has sufficient alignment for its two u8 fields.
        unsafe { core::slice::from_raw_parts(words.as_ptr().cast(), words.len()) }
    }

    fn types_mut(&mut self) -> &mut [CalendarValueType] {
        let capacity = self.calendar_type.type_capacity();
        let words = &mut self.calendar[2..2 + capacity];
        // SAFETY: same layout argument as `types`, with exclusive access to
        // the source words.
        unsafe { core::slice::from_raw_parts_mut(words.as_mut_ptr().cast(), words.len()) }
    }

    fn type_spans(&self) -> &[U14] {
        let capacity = self.calendar_type.type_capacity();
        &self.calendar[2 + capacity..2 + 2 * capacity]
    }

    fn type_spans_mut(&mut self) -> &mut [U14] {
        let capacity = self.calendar_type.type_capacity();
        &mut self.calendar[2 + capacity..2 + 2 * capacity]
    }

    fn labels(&self) -> &[CalendarDay] {
        let start = 2 + 2 * self.calendar_type.type_capacity();
        &self.calendar[start..self.calendar_type.arena_start()]
    }

    fn labels_mut(&mut self) -> &mut [CalendarDay] {
        let start = 2 + 2 * self.calendar_type.type_capacity();
        let end = self.calendar_type.arena_start();
        &mut self.calendar[start..end]
    }

    fn arena_words(&self) -> &[ArenaWord] {
        &self.calendar[self.calendar_type.arena_start()..self.calendar_type.memory_words()]
    }

    fn arena_words_mut(&mut self) -> &mut [ArenaWord] {
        let start = self.calendar_type.arena_start();
        let end = self.calendar_type.memory_words();
        &mut self.calendar[start..end]
    }

    fn metadata(&self) -> &CalendarMetadata {
        CalendarMetadata::ref_from(self.calendar[..2].as_bytes())
            .expect("calendar metadata words have their declared representation")
    }

    fn metadata_mut(&mut self) -> &mut CalendarMetadata {
        CalendarMetadata::mut_from(self.calendar[..2].as_bytes_mut())
            .expect("calendar metadata words have their declared representation")
    }

    fn as_u14_words(&self) -> &[U14] {
        &self.calendar
    }

    fn as_u14_words_mut(&mut self) -> &mut [U14] {
        &mut self.calendar
    }
}
