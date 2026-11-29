//! Brainfuck source conversion and schedule loading.

use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use nineto5_ast::SourceScheduleHeader;
use nineto5_core::date::UNIX_EPOCH_DAY_INDEX;

use super::{MemPacker, Packer, PackerError};

/// Converts a Brainfuck source file into 9to5 schedules when constructed, then
/// serves those generated schedules through the [`Packer`] interface.
pub struct BfPacker {
    inner: MemPacker,
    source: String,
}

impl std::fmt::Debug for BfPacker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BfPacker")
            .field("inner", &self.inner)
            .finish()
    }
}

impl BfPacker {
    /// Read and convert a `.b`, `.bf`, or `.ook` source file.
    pub fn from_path(path: impl AsRef<Path>, home: Option<&Path>) -> Result<Self, PackerError> {
        let path = path.as_ref();
        let is_ook = path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("ook"));
        let source = fs::read_to_string(path).map_err(|source| PackerError::Io {
            context: format!(
                "reading {} source {}",
                if is_ook { "Ook!" } else { "Brainfuck" },
                path.display()
            ),
            source,
        })?;
        let source = if is_ook {
            nineto5_bf::ook_to_brainfuck(&source)
                .map_err(|error| PackerError::SourceDecode(error.to_string()))?
        } else {
            source
        };
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .filter(|stem| !stem.is_empty())
            .unwrap_or("Brainfuck");
        let name = super::schedule_name::schedule_name_from_slug(name);
        Self::from_source(&source, &name, today_day()?, home)
    }

    /// Convert Brainfuck source immediately and serve the generated schedules.
    pub fn from_source(
        source: &str,
        name: &str,
        start_day: i32,
        home: Option<&Path>,
    ) -> Result<Self, PackerError> {
        let generated_source = nineto5_bf::compile(source, name, start_day)
            .map_err(|error| PackerError::SourceDecode(error.to_string()))?;
        let mut inner = MemPacker::new(generated_source.clone(), Default::default());
        if let Some(home) = home {
            inner = inner.with_home(home);
        }
        Ok(Self {
            inner,
            source: generated_source,
        })
    }

    /// Convert Brainfuck source using the current host date as the schedule anchor.
    pub fn from_source_today(
        source: &str,
        name: &str,
        home: Option<&Path>,
    ) -> Result<Self, PackerError> {
        Self::from_source(source, name, today_day()?, home)
    }

    /// Generated single-file 9to5 schedule source.
    pub fn source(&self) -> &str {
        &self.source
    }
}

impl Packer for BfPacker {
    fn entry_schedule_name_hint(&self) -> Option<String> {
        self.inner.entry_schedule_name_hint()
    }

    fn load_entry_schedule_header(&mut self) -> Result<SourceScheduleHeader, PackerError> {
        self.inner.load_entry_schedule_header()
    }

    fn load_entry_schedule(&mut self) -> Result<super::LoadedSchedule, PackerError> {
        self.inner.load_entry_schedule()
    }

    fn load_schedule(&mut self, name: &str) -> Result<super::LoadedSchedule, PackerError> {
        self.inner.load_schedule(name)
    }
}

fn today_day() -> Result<i32, PackerError> {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| PackerError::SourceDecode(format!("system clock: {error}")))?;
    let days = i64::try_from(elapsed.as_secs() / 86_400)
        .map_err(|_| PackerError::SourceDecode("system date is out of range".into()))?;
    i32::try_from(UNIX_EPOCH_DAY_INDEX + days)
        .map_err(|_| PackerError::SourceDecode("system date is out of range".into()))
}
