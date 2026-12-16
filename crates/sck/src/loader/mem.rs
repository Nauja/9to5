//! In-memory schedule + schedule map (tests, WASM hosts).

use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::Path;

use nineto5_ast::{parse_schedule, AstNode, SourceSchedule, SourceScheduleHeader};

use crate::loader::error::PackerError;
use crate::loader::schedule::{default_schedule_loader, HomeScheduleLoader, ScheduleLoader};
use crate::loader::Packer;

/// SourceSchedule source plus an optional map of `schedules:` dependency sources.
///
/// Missing map entries fall through to the schedule fallback (default
/// [`HomeScheduleLoader`]).
pub struct MemPacker {
    schedule: String,
    schedules: BTreeMap<String, String>,
    fallback: Box<dyn ScheduleLoader>,
}

impl std::fmt::Debug for MemPacker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemPacker")
            .field("schedule_len", &self.schedule.len())
            .field("schedules", &self.schedules.keys().collect::<Vec<_>>())
            .field("fallback", &self.fallback.describe())
            .finish()
    }
}

impl Default for MemPacker {
    fn default() -> Self {
        Self {
            schedule: String::new(),
            schedules: BTreeMap::new(),
            fallback: default_schedule_loader(),
        }
    }
}

impl MemPacker {
    /// Build from raw `.9t5` sources. SourceSchedule keys are lowercased for lookup.
    pub fn new(schedule: impl Into<String>, schedules: BTreeMap<String, String>) -> Self {
        let schedules = schedules
            .into_iter()
            .map(|(key, source)| (key.to_lowercase(), source))
            .collect();
        Self {
            schedule: schedule.into(),
            schedules,
            fallback: default_schedule_loader(),
        }
    }

    /// Replace the schedule fallback (default is [`HomeScheduleLoader`]).
    pub fn with_schedule_loader(mut self, fallback: impl ScheduleLoader + 'static) -> Self {
        self.fallback = Box::new(fallback);
        self
    }

    /// Use [`HomeScheduleLoader::from_home`] as the schedule fallback.
    pub fn with_home(self, home: impl AsRef<Path>) -> Self {
        self.with_schedule_loader(HomeScheduleLoader::from_home(home))
    }

    fn parse(source: &str, context: &str) -> Result<SourceSchedule, PackerError> {
        parse_schedule(source.as_bytes())
            .map_err(|error| PackerError::SourceDecode(format!("{context}: {error}")))
    }
}

impl Packer for MemPacker {
    fn load_entry_schedule_header(&mut self) -> Result<SourceScheduleHeader, PackerError> {
        SourceScheduleHeader::from_reader(Cursor::new(self.schedule.as_bytes()))
            .map_err(|error| PackerError::SourceDecode(error.to_string()))
    }

    fn load_entry_schedule(&mut self) -> Result<super::LoadedSchedule, PackerError> {
        Ok(super::LoadedSchedule {
            schedule: Self::parse(&self.schedule, "schedule")?,
            source: self.schedule.clone(),
        })
    }

    fn load_schedule(&mut self, name: &str) -> Result<super::LoadedSchedule, PackerError> {
        let key = name.trim_start_matches('/').to_lowercase();
        let source = if let Some(source) = self.schedules.get(&key) {
            source.clone()
        } else if let Some(source) = self.fallback.load_schedule_source(name)? {
            source
        } else {
            return Err(PackerError::ScheduleLoad {
                name: name.to_owned(),
                message: format!(
                    "unknown schedule \"{name}\" (not in memory map; also tried {})",
                    self.fallback.describe()
                ),
            });
        };
        Ok(super::LoadedSchedule {
            schedule: Self::parse(&source, name)?,
            source,
        })
    }
}
