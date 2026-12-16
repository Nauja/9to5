//! Source-location and display metadata attached to compiled calendar packages.

#[cfg(feature = "source-map")]
use crate::schedule::Schedule;
#[cfg(feature = "source-map")]
use crate::std::string::String;
#[cfg(feature = "source-map")]
use crate::std::vec::Vec;
#[cfg(feature = "source-map")]
use crate::{u14, u7, CalendarDay, SourceDay, BITS_PER_DAY};
#[cfg(feature = "source-map")]
use hashbrown::HashMap;
use serde::{Deserialize, Serialize};

/// Source and compiled locations for calendar days, instructions, and slots.
/// This remains an empty type when source-map support is disabled so package
/// construction has the same API in both feature configurations.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceMap {
    /// Exclusive end of the executable opcode words in the shared program.
    #[cfg(feature = "source-map")]
    #[serde(default)]
    pub opcode_end: u14,
    /// Number of initialized words in the fixed-capacity shared program.
    #[cfg(feature = "source-map")]
    #[serde(default)]
    pub program_size: u14,
    /// Logical day count used to split compiled code and data addresses.
    #[cfg(feature = "source-map")]
    #[serde(default)]
    pub program_map_size: u14,
    /// Index of the entry schedule in [`Self::schedules`].
    #[cfg(feature = "source-map")]
    #[serde(default)]
    pub entry: u32,
    /// Schedule metadata and authored sources, kept outside the runtime image.
    #[cfg(feature = "source-map")]
    #[serde(default)]
    pub schedules: Vec<Schedule>,
    /// Display metadata for record values, kept outside runtime memory.
    #[cfg(feature = "source-map")]
    #[serde(default)]
    pub record_types: Vec<RecordType>,
    /// Number of initialized entries in the fixed calendar type table.
    #[cfg(feature = "source-map")]
    #[serde(default)]
    pub type_count: u32,
    /// Event-bit values for authored instruction days, kept for calendar views.
    #[cfg(feature = "source-map")]
    #[serde(default)]
    pub event_bytes: HashMap<CalendarDay, u7>,
    /// Label metadata keyed by each label entry's absolute program word index.
    #[cfg(feature = "source-map")]
    #[serde(default)]
    pub labels: HashMap<CalendarDay, SourceMapLabel>,
    /// Compiled memory day to its authored source calendar day.
    #[cfg(feature = "source-map")]
    #[serde(default)]
    pub compiled_to_source_day: HashMap<CalendarDay, SourceDay>,
    /// Instruction-start address to the compiled day containing it.
    /// This reverse index avoids scanning every source slot in display loops.
    #[cfg(feature = "source-map")]
    #[serde(default)]
    pub program_to_compiled_day: HashMap<u14, CalendarDay>,
    /// Per-day source and instruction metadata, indexed by compiled day.
    #[cfg(feature = "source-map")]
    #[serde(default)]
    pub days: HashMap<CalendarDay, SourceMapDay>,
    /// First opcode address for each compiled day that contains instructions.
    /// This display map is kept in package source metadata, not the ROM program.
    #[cfg(feature = "source-map")]
    #[serde(default)]
    pub program_map: HashMap<CalendarDay, u14>,
}

/// Scalar field in a packed user-defined record.
#[cfg(feature = "source-map")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordField {
    pub name: String,
    pub kind: u14,
    pub offset: u14,
}

/// Compiled record layout used by package metadata and display tools.
/// Offsets and size are measured in seven-bit days.
#[cfg(feature = "source-map")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordType {
    pub name: String,
    /// Runtime type-table index for this generic record, when present.
    #[serde(default)]
    pub type_index: Option<u7>,
    /// Name of the schedule that defines this record type.
    #[serde(default)]
    pub schedule: String,
    /// Stable host ABI tag for a host-defined record, when present.
    #[serde(default)]
    pub host_tag: Option<crate::u14>,
    pub fields: Vec<RecordField>,
    pub span: u14,
}

/// Authored source location for one lowered instruction.
#[cfg(feature = "source-map")]
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SourceMapInstruction {
    /// Exact authored instruction text, e.g. `"book +2h"`.
    pub raw: String,
    /// 1-based line number in the source schedule.
    pub line_no: u32,
    /// Authored source day counted from 0001-01-01, before compiler relocation.
    #[serde(default)]
    pub source_day: SourceDay,
    /// 1-based Unicode-scalar column of the authored instruction.
    #[serde(default)]
    pub column: u32,
    /// Instruction width in Unicode scalars, for source highlighting.
    #[serde(default)]
    pub length: u32,
}

/// Tooling/source identity for one runtime label-table entry.
#[cfg(feature = "source-map")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceMapLabel {
    /// Qualified label name (`Schedule.Label`) or bare globally exported name.
    pub name: String,
    /// Index of the schedule that defined the label.
    pub schedule: u32,
    /// Authored source-calendar day before compiler relocation.
    pub source_day: SourceDay,
    /// Whether this authored label is exported globally.
    #[serde(default)]
    pub global: bool,
    /// Whether this label names a typed value rather than a schedule entry.
    pub is_data: bool,
}

#[cfg(feature = "source-map")]
impl SourceMapLabel {
    pub fn bare_name(&self) -> &str {
        self.name
            .split_once('.')
            .map(|(_, name)| name)
            .unwrap_or(self.name.as_str())
    }
}

/// Source-map metadata for every working-hour slot in a compiled day.
#[cfg(feature = "source-map")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceMapDay {
    #[serde(default)]
    pub slots: [SourceMapSlot; BITS_PER_DAY as usize],
}

#[cfg(feature = "source-map")]
impl Default for SourceMapDay {
    fn default() -> Self {
        Self {
            slots: core::array::from_fn(|_| SourceMapSlot::default()),
        }
    }
}

/// Program location and authored source attached to one working-hour slot.
#[cfg(feature = "source-map")]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceMapSlot {
    pub instruction: u14,
    pub source: SourceMapInstruction,
}

#[cfg(feature = "source-map")]
impl SourceMap {
    /// Number of labels recorded in the source map.
    pub fn label_count(&self) -> usize {
        self.labels.len()
    }

    /// Iterate over label indices in a stable order for tools and displays.
    pub fn label_indices(&self) -> impl Iterator<Item = CalendarDay> + '_ {
        let mut indices = self.labels.keys().copied().collect::<Vec<_>>();
        indices.sort_unstable();
        indices.into_iter()
    }

    pub fn instruction_for_slot(&self, day: CalendarDay, hour: u8) -> Option<u14> {
        let slot = self.days.get(&day)?.slots.get(hour as usize)?;
        let occupied = self.event_bytes.get(&day).copied().unwrap_or(0);
        (occupied & (1 << hour) != 0).then_some(slot.instruction)
    }

    pub fn source_for_slot(&self, day: CalendarDay, hour: u8) -> Option<&SourceMapInstruction> {
        let slot = self.days.get(&day)?.slots.get(hour as usize)?;
        (!slot.source.raw.is_empty()).then_some(&slot.source)
    }

    /// Find the compiled day containing an instruction start.
    pub fn compiled_day_for_instruction(&self, instruction: u14) -> Option<CalendarDay> {
        self.program_to_compiled_day.get(&instruction).copied()
    }

    pub fn source_day_for_day(&self, day: CalendarDay) -> Option<SourceDay> {
        self.compiled_to_source_day.get(&day).copied()
    }
}
