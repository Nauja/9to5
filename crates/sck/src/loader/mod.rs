//! SourceSchedule / schedule source loaders used by [`crate::Compiler`].
//!
//! Directory ([`SourcePacker`]), HTTP(S) ([`UrlPacker`]), and in-memory
//! ([`MemPacker`]) variants. Each may fall back to a [`ScheduleLoader`]
//! (default [`HomeScheduleLoader`]). Precompiled `.9t5c` / packaged PNG bytes
//! are loaded via [`crate::load_path`], not this module.

#[cfg(feature = "bf")]
mod bf;
mod error;
mod mem;
mod schedule;
mod schedule_name;
mod source;
#[cfg(feature = "net")]
mod url;

#[cfg(feature = "bf")]
pub use bf::BfPacker;
pub use error::PackerError;
pub use mem::MemPacker;
pub use schedule::{HomeScheduleLoader, ScheduleLoader};
pub use schedule_name::normalize_schedule_lookup_name;
pub(crate) use schedule_name::schedule_name_from_slug;
pub use source::SourcePacker;
#[cfg(feature = "net")]
pub use url::UrlPacker;

use std::path::{Path, PathBuf};

use nineto5_ast::{SourceSchedule, SourceScheduleHeader};

/// Parsed schedule paired with the exact source text it was loaded from.
#[derive(Debug, Clone)]
pub struct LoadedSchedule {
    pub schedule: SourceSchedule,
    pub source: String,
}

/// Read the entry schedule and `schedules:` dependencies during compilation.
pub trait Packer {
    /// Parse only the entry schedule's header.
    fn load_entry_schedule_header(&mut self) -> Result<SourceScheduleHeader, PackerError>;

    /// Filename-derived schedule identifier for an unnamed entry source, if available.
    fn entry_schedule_name_hint(&self) -> Option<String> {
        None
    }

    /// Parse the entry schedule.
    fn load_entry_schedule(&mut self) -> Result<LoadedSchedule, PackerError>;

    /// Load one `schedules:` dependency by request name.
    ///
    /// [`SourcePacker`] resolves `{name}.9t5` under the loader root, then a
    /// [`ScheduleLoader`] fallback. [`UrlPacker`] fetches `{base}/{name}.9t5`,
    /// then the same fallback. [`MemPacker`] reads an in-memory map, then the
    /// fallback. The default fallback is [`HomeScheduleLoader`].
    fn load_schedule(&mut self, name: &str) -> Result<LoadedSchedule, PackerError>;
}

impl Packer for Box<dyn Packer> {
    fn load_entry_schedule_header(&mut self) -> Result<SourceScheduleHeader, PackerError> {
        (**self).load_entry_schedule_header()
    }

    fn entry_schedule_name_hint(&self) -> Option<String> {
        (**self).entry_schedule_name_hint()
    }

    fn load_entry_schedule(&mut self) -> Result<LoadedSchedule, PackerError> {
        (**self).load_entry_schedule()
    }

    fn load_schedule(&mut self, name: &str) -> Result<LoadedSchedule, PackerError> {
        (**self).load_schedule(name)
    }
}

/// True when `path` is an `http://` or `https://` URL string.
fn path_as_url(path: &Path) -> Option<&str> {
    let text = path.to_str()?;
    if text.starts_with("http://") || text.starts_with("https://") {
        Some(text)
    } else {
        None
    }
}

/// Open local source paths or HTTP(S) URLs for supported schedule source types.
///
/// Same as [`from_path_with_home`] with no explicit home (falls back to
/// [`HomeScheduleLoader`] / `$NINETO5_HOME` when set).
pub fn from_path(path: impl AsRef<Path>) -> Result<Box<dyn Packer>, PackerError> {
    from_path_with_home(path, None)
}

/// Open sources like [`from_path`], with an optional home directory for the
/// default [`HomeScheduleLoader`] fallback (`{home}/schedules/{name}.9t5`).
///
/// When `home` is `Some`, it replaces `$NINETO5_HOME` for this loader.
/// Prefer [`SourcePacker::with_schedule_loader`] for a custom fallback.
///
/// - `http://` / `https://` … `.9t5` → [`UrlPacker`] (`net` feature)
/// - `http://` / `https://` … `.b`, `.bf`, or `.ook` → generated schedule (`net` + `bf` features)
/// - `.9t5` → [`SourcePacker`] with root = parent directory of the file
/// - `.b` / `.bf` → generated in-memory schedules (`bf` feature)
/// - `.ook` → generated in-memory schedules (`bf` feature)
///
/// `.9t5c` / PNG calendars are handled by
/// [`crate::load_path`] / [`crate::compile_path`], not here.
pub fn from_path_with_home(
    path: impl AsRef<Path>,
    home: Option<&Path>,
) -> Result<Box<dyn Packer>, PackerError> {
    let path = path.as_ref();

    if let Some(url) = path_as_url(path) {
        #[cfg(feature = "net")]
        {
            let extension = url::url_extension(url)
                .unwrap_or_default()
                .to_ascii_lowercase();
            match extension.as_str() {
                "9t5" => {
                    let mut loader = UrlPacker::from_url(url)?;
                    if let Some(home) = home {
                        loader = loader.with_home(home);
                    }
                    return Ok(Box::new(loader));
                }
                "b" | "bf" | "ook" => {
                    #[cfg(feature = "bf")]
                    {
                        let source = url::fetch_source_text(url)?;
                        let source = if extension == "ook" {
                            nineto5_bf::ook_to_brainfuck(&source)
                                .map_err(|error| PackerError::SourceDecode(error.to_string()))?
                        } else {
                            source
                        };
                        let name = url
                            .split(['?', '#'])
                            .next()
                            .unwrap_or(url)
                            .rsplit('/')
                            .next()
                            .and_then(|file_name| file_name.rsplit_once('.'))
                            .map(|(stem, _)| stem)
                            .filter(|stem| !stem.is_empty())
                            .unwrap_or("Brainfuck");
                        let loader = BfPacker::from_source_today(&source, name, home)?;
                        return Ok(Box::new(loader));
                    }
                    #[cfg(not(feature = "bf"))]
                    return Err(PackerError::BrainfuckFeatureDisabled);
                }
                _ => return Err(PackerError::UnsupportedUrl(url.to_string())),
            }
        }
        #[cfg(not(feature = "net"))]
        {
            let _ = (url, home);
            return Err(PackerError::NetFeatureDisabled);
        }
    }

    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    match extension.as_str() {
        "9t5" => {
            let mut loader = SourcePacker::from_schedule_path(path)?;
            if let Some(home) = home {
                loader = loader.with_home(home);
            }
            Ok(Box::new(loader))
        }
        "b" | "bf" | "ook" => {
            #[cfg(feature = "bf")]
            {
                Ok(Box::new(BfPacker::from_path(path, home)?))
            }
            #[cfg(not(feature = "bf"))]
            {
                let _ = home;
                Err(PackerError::BrainfuckFeatureDisabled)
            }
        }
        _ => Err(PackerError::UnsupportedPath(PathBuf::from(path))),
    }
}
