//! Day, label, address, and schedule metadata types.

use crate::std::string::String;
use crate::std::vec::Vec;
use hashbrown::HashMap;
use nineto5_core::{ArenaIndex, CalendarDay};
use serde::{Deserialize, Serialize};

/// A serializable value retained from an unmodeled schedule-header entry.
///
/// This avoids making the language runtime depend on host-specific header
/// conventions while keeping arbitrary metadata in compiled calendars.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScheduleHeaderValue {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<ScheduleHeaderValue>),
    Object(HashMap<String, ScheduleHeaderValue>),
}

impl ScheduleHeaderValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(value) => Some(value),
            _ => None,
        }
    }
}

/// A reference to an instruction in the calendar-wide 32-bit word arena.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[repr(C)]
pub struct InstructionRef {
    pub word_offset: Option<ArenaIndex>,
}

impl InstructionRef {
    pub fn is_empty(&self) -> bool {
        self.word_offset.is_none()
    }
}

impl Default for InstructionRef {
    fn default() -> Self {
        Self { word_offset: None }
    }
}

/// Build metadata associated with a loaded schedule.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[repr(C)]
pub struct ScheduleHeader {
    /// Optional authored name of this schedule.
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub blurb: Option<String>,
    /// Optional semantic version declared by this schedule.
    #[serde(default)]
    pub version: Option<String>,
    /// Optional calendar memory profile declared by this schedule.
    #[serde(default)]
    pub calendar_type: Option<crate::CalendarType>,
    /// Header entries retained for embedding hosts to interpret.
    #[serde(default)]
    pub extra: HashMap<String, ScheduleHeaderValue>,
}

/// One named schedule in a linked image: layout bounds and authored metadata.
///
/// Day storage lives on [`crate::Calendar32k`]; [`Self::start`] / [`Self::span`]
/// describe the contiguous global day range reserved for this schedule.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[repr(C)]
pub struct Schedule {
    pub header: ScheduleHeader,
    /// First global day of this schedule's laid-out region.
    #[serde(default)]
    pub start: CalendarDay,
    /// Contiguous reserved length `[start, start + span)`.
    #[serde(default)]
    pub span: u32,
    /// Full authored `.9t5` (YAML header + body), when available.
    #[serde(default)]
    pub source: Option<String>,
    /// Authored source-calendar day corresponding to the first compiled day.
    /// Kept last so older serialized schedules can omit this metadata.
    #[serde(default)]
    pub source_start_day: u32,
}

impl Schedule {
    pub fn new() -> Self {
        Self::default()
    }

    /// Exclusive end day of this schedule's reserved region.
    pub fn end(&self) -> i32 {
        self.start_day().saturating_add(self.span as i32)
    }

    /// Compiled start address as a signed index for calendar range operations.
    pub fn start_day(&self) -> i32 {
        i32::from(self.start)
    }

    /// Whether `day` lies in `[start, start + span)`.
    pub fn contains_day(&self, day: i32) -> bool {
        day >= self.start_day() && day < self.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Bytecode;

    #[test]
    fn bytecode_fits_four_bytes() {
        assert_eq!(size_of::<Bytecode>(), 2);
    }

    #[test]
    fn contains_day_uses_start_and_span() {
        let mut schedule = Schedule::new();
        schedule.start = 10;
        schedule.span = 5;
        assert!(schedule.contains_day(10));
        assert!(schedule.contains_day(14));
        assert!(!schedule.contains_day(15));
        assert!(!schedule.contains_day(9));
        assert_eq!(schedule.end(), 15);
    }
}
