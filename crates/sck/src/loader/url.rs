//! HTTP(S) loader: entry schedule and schedules fetched over the network.

use std::io::Read;
use std::path::Path;

use nineto5_ast::{parse_schedule, SourceScheduleHeader};

use crate::loader::error::PackerError;
use crate::loader::schedule::{default_schedule_loader, HomeScheduleLoader, ScheduleLoader};
use crate::loader::Packer;
use crate::loader::{normalize_schedule_lookup_name, schedule_name_from_slug};

/// A loader whose entry schedule is a remote `.9t5` URL.
///
/// `schedules:` dependencies are fetched as `{base}/{name}.9t5`, where `base`
/// is the URL directory containing the entry schedule, then from the schedule
/// fallback (default [`HomeScheduleLoader`]).
pub struct UrlPacker {
    /// Absolute URL of the entry schedule `.9t5`.
    schedule_url: String,
    /// Directory URL (trailing `/`) used to resolve schedule names.
    base_url: String,
    /// Fallback after the URL miss (default: [`HomeScheduleLoader`]).
    fallback: Box<dyn ScheduleLoader>,
}

impl std::fmt::Debug for UrlPacker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UrlPacker")
            .field("schedule_url", &self.schedule_url)
            .field("base_url", &self.base_url)
            .field("fallback", &self.fallback.describe())
            .finish()
    }
}

impl UrlPacker {
    /// Open a loader from an `http://` or `https://` URL to a `.9t5` schedule.
    pub fn from_url(url: impl AsRef<str>) -> Result<Self, PackerError> {
        let schedule_url = url.as_ref().trim().to_string();
        if !(schedule_url.starts_with("http://") || schedule_url.starts_with("https://")) {
            return Err(PackerError::UnsupportedUrl(schedule_url));
        }
        if !url_extension(&schedule_url)
            .is_some_and(|extension| extension.eq_ignore_ascii_case("9t5"))
        {
            return Err(PackerError::UnsupportedUrl(schedule_url));
        }
        // Directory of the entry file, always with a trailing `/`.
        let path_end = schedule_url.find(['?', '#']).unwrap_or(schedule_url.len());
        let url_path = &schedule_url[..path_end];
        let base_url = match url_path.rfind('/') {
            Some(index) => url_path[..=index].to_string(),
            None => return Err(PackerError::UnsupportedUrl(schedule_url)),
        };
        // Probe the entry schedule so open fails early on 404 / network errors.
        let _ = fetch_text(&schedule_url)?;
        Ok(Self {
            schedule_url,
            base_url,
            fallback: default_schedule_loader(),
        })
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

    /// Absolute URL of the entry schedule.
    pub fn schedule_url(&self) -> &str {
        &self.schedule_url
    }

    /// Base URL (with trailing `/`) used for `schedules:` lookups.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Resolve a schedule dependency: `{base}{name}.9t5`, then the fallback.
    pub fn load_schedule_source(&mut self, name: &str) -> Result<String, PackerError> {
        let name = normalize_schedule_lookup_name(name)?;
        let txt = format!("{name}.9t5");
        let url = format!("{}{txt}", self.base_url);
        match fetch_text(&url) {
            Ok(source) => return Ok(source),
            Err(PackerError::Http { .. }) => {}
            Err(other) => return Err(other),
        }

        if let Some(source) = self.fallback.load_schedule_source(name)? {
            return Ok(source);
        }

        Err(PackerError::ScheduleLoad {
            name: name.to_string(),
            message: format!(
                "no such schedule (looked for {txt} under {} and {})",
                self.base_url,
                self.fallback.describe()
            ),
        })
    }

    fn read_schedule_text(&self) -> Result<String, PackerError> {
        fetch_text(&self.schedule_url)
    }
}

impl Packer for UrlPacker {
    fn entry_schedule_name_hint(&self) -> Option<String> {
        let path = self
            .schedule_url
            .split(['?', '#'])
            .next()
            .unwrap_or(&self.schedule_url);
        path.rsplit('/')
            .next()
            .filter(|filename| !filename.is_empty())
            .map(schedule_name_from_slug)
    }

    fn load_entry_schedule_header(&mut self) -> Result<SourceScheduleHeader, PackerError> {
        self.read_schedule_text()?
            .parse::<SourceScheduleHeader>()
            .map_err(|e| PackerError::SourceDecode(e.to_string()))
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

fn fetch_text(url: &str) -> Result<String, PackerError> {
    let bytes = fetch_bytes(url)?;
    String::from_utf8(bytes).map_err(|error| PackerError::Http {
        url: url.to_string(),
        message: error.to_string(),
    })
}

/// Fetch a remote source file as UTF-8 text.
pub(crate) fn fetch_source_text(url: &str) -> Result<String, PackerError> {
    fetch_text(url)
}

/// Extract the lowercase extension from the path portion of an HTTP(S) URL.
pub(crate) fn url_extension(url: &str) -> Option<&str> {
    let path_end = url.find(['?', '#']).unwrap_or(url.len());
    let path = &url[..path_end];
    let file_name = path.rsplit('/').next()?;
    let (_, extension) = file_name.rsplit_once('.')?;
    Some(extension)
}

fn fetch_bytes(url: &str) -> Result<Vec<u8>, PackerError> {
    let response = ureq::get(url).call().map_err(|error| PackerError::Http {
        url: url.to_string(),
        message: error.to_string(),
    })?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .read_to_end(&mut bytes)
        .map_err(|error| PackerError::Http {
            url: url.to_string(),
            message: error.to_string(),
        })?;
    Ok(bytes)
}
