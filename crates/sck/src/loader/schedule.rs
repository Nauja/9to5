//! Fallback schedule resolution shared by schedule loaders.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::loader::error::PackerError;
use crate::loader::normalize_schedule_lookup_name;

/// Secondary lookup for `schedules:` dependencies after a schedule loader's
/// primary resolution fails.
///
/// [`HomeScheduleLoader`] is the default used by [`crate::SourcePacker`],
/// [`crate::UrlPacker`], and [`crate::MemPacker`].
pub trait ScheduleLoader: Send {
    /// Load schedule source text for `name` (may include `/` segments).
    ///
    /// Return `Ok(None)` when this loader does not have the schedule so the
    /// caller can report a combined not-found error.
    fn load_schedule_source(&mut self, name: &str) -> Result<Option<String>, PackerError>;

    /// Short description for error messages (e.g. `$NINETO5_HOME/schedules`).
    fn describe(&self) -> String;
}

impl ScheduleLoader for Box<dyn ScheduleLoader> {
    fn load_schedule_source(&mut self, name: &str) -> Result<Option<String>, PackerError> {
        (**self).load_schedule_source(name)
    }

    fn describe(&self) -> String {
        (**self).describe()
    }
}

/// Resolve schedules under `{home}/schedules/{name}.9t5`.
///
/// When constructed without an explicit home, uses `$NINETO5_HOME` if set.
#[derive(Debug, Clone, Default)]
pub struct HomeScheduleLoader {
    home: Option<PathBuf>,
}

impl HomeScheduleLoader {
    /// Look up `$NINETO5_HOME/schedules` when the environment variable is set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Look up `{home}/schedules` (replaces `$NINETO5_HOME` for this loader).
    pub fn from_home(home: impl AsRef<Path>) -> Self {
        Self {
            home: Some(home.as_ref().to_path_buf()),
        }
    }

    /// Explicit home directory, when set via [`Self::from_home`].
    pub fn home(&self) -> Option<&Path> {
        self.home.as_deref()
    }

    fn resolve_home(&self) -> Option<PathBuf> {
        if let Some(home) = &self.home {
            return Some(home.clone());
        }
        env::var_os("NINETO5_HOME").map(PathBuf::from)
    }

    /// Path to a dependency in the configured schedule home, if it exists.
    pub fn dependency_path(&self, name: &str) -> Result<Option<PathBuf>, PackerError> {
        let name = normalize_schedule_lookup_name(name)?;
        Ok(self
            .resolve_home()
            .map(|home| home.join("schedules").join(format!("{name}.9t5")))
            .filter(|path| path.is_file()))
    }
}

impl ScheduleLoader for HomeScheduleLoader {
    fn load_schedule_source(&mut self, name: &str) -> Result<Option<String>, PackerError> {
        let Some(path) = self.dependency_path(name)? else {
            return Ok(None);
        };
        let source = fs::read_to_string(&path).map_err(|source| PackerError::Io {
            context: format!("reading {}", path.display()),
            source,
        })?;
        Ok(Some(source))
    }

    fn describe(&self) -> String {
        match &self.home {
            Some(home) => format!("{}/schedules", home.display()),
            None => "$NINETO5_HOME/schedules".to_string(),
        }
    }
}

/// Boxed [`HomeScheduleLoader`] used as the default fallback on schedule loaders.
pub(crate) fn default_schedule_loader() -> Box<dyn ScheduleLoader> {
    Box::new(HomeScheduleLoader::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loader::MemPacker;
    use crate::Packer;
    use std::collections::BTreeMap;

    struct MapScheduleLoader(BTreeMap<String, String>);

    impl ScheduleLoader for MapScheduleLoader {
        fn load_schedule_source(&mut self, name: &str) -> Result<Option<String>, PackerError> {
            let key = name.trim_start_matches('/').to_lowercase();
            Ok(self.0.get(&key).cloned())
        }

        fn describe(&self) -> String {
            "map fallback".into()
        }
    }

    #[test]
    fn mem_loader_uses_custom_schedule_fallback() {
        let dep = "name: Dep\n---\nMon 1 Jan 1970:\n  09:00 halt\n";
        let schedule = "name: Prog\nschedules:\n  - dep\n---\nMon 1 Jan 1970:\n  09:00 halt\n";
        let mut fallback = BTreeMap::new();
        fallback.insert("dep".into(), dep.into());
        let mut loader = MemPacker::new(schedule, BTreeMap::new())
            .with_schedule_loader(MapScheduleLoader(fallback));
        let schedule = loader.load_schedule("dep").expect("fallback loads dep");
        assert_eq!(schedule.schedule.header.name, "Dep");
    }
}
