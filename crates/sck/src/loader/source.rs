use std::fs;
use std::path::{Path, PathBuf};

use nineto5_ast::{parse_schedule, SourceScheduleHeader};

use crate::loader::error::PackerError;
use crate::loader::schedule::{default_schedule_loader, HomeScheduleLoader, ScheduleLoader};
use crate::loader::Packer;
use crate::loader::{normalize_schedule_lookup_name, schedule_name_from_slug};

#[derive(Debug, Clone)]
enum EntrySchedule {
    File(PathBuf),
    Memory(String),
}

/// A source calendar rooted at a directory, with one entry schedule.
pub struct SourcePacker {
    root: PathBuf,
    entry: EntrySchedule,
    /// Fallback after `{root}/{name}.9t5` misses (default: [`HomeScheduleLoader`]).
    fallback: Box<dyn ScheduleLoader>,
}

impl std::fmt::Debug for SourcePacker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SourcePacker")
            .field("root", &self.root)
            .field("entry", &self.entry)
            .field("fallback", &self.fallback.describe())
            .finish()
    }
}

impl SourcePacker {
    /// Build a directory loader from an entry schedule path (`*.9t5`).
    ///
    /// The loader root is the parent directory of `schedule_path`.
    pub fn from_schedule_path(schedule_path: impl AsRef<Path>) -> Result<Self, PackerError> {
        let schedule_path = schedule_path.as_ref();
        if !schedule_path.is_file() {
            return Err(PackerError::Io {
                context: format!("opening {}", schedule_path.display()),
                source: std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "schedule file not found",
                ),
            });
        }
        let root = schedule_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        Ok(Self {
            root,
            entry: EntrySchedule::File(schedule_path.to_path_buf()),
            fallback: default_schedule_loader(),
        })
    }

    /// Build a directory loader rooted at `root`, expecting `schedule.9t5`.
    pub fn from_root(root: impl AsRef<Path>) -> Result<Self, PackerError> {
        let root = root.as_ref().to_path_buf();
        let schedule_path = root.join("schedule.9t5");
        if !schedule_path.is_file() {
            return Err(PackerError::MissingSchedule);
        }
        Ok(Self {
            root,
            entry: EntrySchedule::File(schedule_path),
            fallback: default_schedule_loader(),
        })
    }

    /// In-memory source text; `schedules:` resolve under `root`, then the
    /// schedule fallback (default [`HomeScheduleLoader`]).
    pub fn from_source(root: impl AsRef<Path>, source: impl Into<String>) -> Self {
        Self {
            root: root.as_ref().to_path_buf(),
            entry: EntrySchedule::Memory(source.into()),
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

    /// Packer root directory (parent of the entry schedule, or the root
    /// passed to [`Self::from_schedule`] / [`Self::from_root`]).
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Path to the entry schedule `.9t5`, when backed by a file.
    pub fn schedule_path(&self) -> Option<&Path> {
        match &self.entry {
            EntrySchedule::File(path) => Some(path),
            EntrySchedule::Memory(_) => None,
        }
    }

    /// Path to a dependency beside the entry schedule, if it exists.
    pub fn local_dependency_path(&self, name: &str) -> Result<Option<PathBuf>, PackerError> {
        let name = normalize_schedule_lookup_name(name)?;
        let path = self.root.join(format!("{name}.9t5"));
        Ok(path.is_file().then_some(path))
    }

    /// Resolve `{name}.9t5` under `{root}/`, then the schedule fallback.
    ///
    /// `name` may include `/` segments (e.g. `lib/math`) for nested schedule
    /// directories. `..` and empty segments are rejected.
    pub fn load_schedule_source(&mut self, name: &str) -> Result<String, PackerError> {
        let name = normalize_schedule_lookup_name(name)?;
        let txt = format!("{name}.9t5");
        if let Some(path) = self.local_dependency_path(name)? {
            return fs::read_to_string(&path).map_err(|source| PackerError::Io {
                context: format!("reading {}", path.display()),
                source,
            });
        }

        if let Some(source) = self.fallback.load_schedule_source(name)? {
            return Ok(source);
        }

        Err(PackerError::ScheduleLoad {
            name: name.to_string(),
            message: format!(
                "no such file (looked for {txt} under {} and {})",
                self.root.display(),
                self.fallback.describe()
            ),
        })
    }

    fn read_schedule_text(&self) -> Result<String, PackerError> {
        match &self.entry {
            EntrySchedule::File(path) => {
                fs::read_to_string(path).map_err(|source| PackerError::Io {
                    context: format!("reading {}", path.display()),
                    source,
                })
            }
            EntrySchedule::Memory(source) => Ok(source.clone()),
        }
    }
}

impl Packer for SourcePacker {
    fn entry_schedule_name_hint(&self) -> Option<String> {
        match &self.entry {
            EntrySchedule::File(path) => path
                .file_name()
                .and_then(|name| name.to_str())
                .map(schedule_name_from_slug),
            EntrySchedule::Memory(_) => None,
        }
    }

    fn load_entry_schedule_header(&mut self) -> Result<SourceScheduleHeader, PackerError> {
        match &self.entry {
            EntrySchedule::Memory(source) => source
                .parse::<SourceScheduleHeader>()
                .map_err(|e| PackerError::SourceDecode(e.to_string())),
            EntrySchedule::File(_) => self
                .read_schedule_text()?
                .parse::<SourceScheduleHeader>()
                .map_err(|e| PackerError::SourceDecode(e.to_string())),
        }
    }

    fn load_entry_schedule(&mut self) -> Result<super::LoadedSchedule, PackerError> {
        let source = self.read_schedule_text()?;
        let schedule = parse_schedule(source.as_bytes())
            .map_err(|e| PackerError::SourceDecode(e.to_string()))?;
        Ok(super::LoadedSchedule { schedule, source })
    }

    fn load_schedule(&mut self, name: &str) -> Result<super::LoadedSchedule, PackerError> {
        let source = self.load_schedule_source(name)?;
        let schedule = parse_schedule(source.as_bytes())
            .map_err(|e| PackerError::SourceDecode(e.to_string()))?;
        Ok(super::LoadedSchedule { schedule, source })
    }
}
