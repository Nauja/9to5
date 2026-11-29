//! Shared validation for `schedules:` dependency names / lookup paths.

use crate::loader::error::PackerError;

/// Derive a valid schedule identifier from a filename slug or lookup path.
///
/// The `.9t5` extension and parent directories are ignored. Non-identifier
/// separators start a new upper-cased word (`my-schedule` → `MySchedule`).
pub(crate) fn schedule_name_from_slug(slug: &str) -> String {
    let file = slug.rsplit('/').next().unwrap_or(slug);
    let stem = file
        .rsplit_once('.')
        .filter(|(_, extension)| extension.eq_ignore_ascii_case("9t5"))
        .map(|(stem, _)| stem)
        .unwrap_or(file);
    let mut name = String::new();
    let mut uppercase_next = true;
    for character in stem.chars() {
        if character.is_ascii_alphanumeric() {
            if name.is_empty() && character.is_ascii_digit() {
                name.push_str("Schedule");
            }
            if uppercase_next {
                name.extend(character.to_uppercase());
            } else {
                name.push(character);
            }
            uppercase_next = false;
        } else if character == '_' && !name.is_empty() {
            name.push('_');
            uppercase_next = true;
        } else {
            uppercase_next = true;
        }
    }
    if name.is_empty() {
        "Schedule".to_string()
    } else {
        name
    }
}

/// Normalize a schedule lookup name (`schedules:` entry or relative path).
///
/// Allows nested paths like `lib/math`. Rejects `\`, empty segments, `.`, and
/// `..` so lookups cannot escape the loader root / URL base.
pub fn normalize_schedule_lookup_name(name: &str) -> Result<&str, PackerError> {
    let name = name.trim().trim_start_matches('/');
    if name.is_empty() {
        return Err(PackerError::ScheduleLoad {
            name: name.to_string(),
            message: "empty schedule name".into(),
        });
    }
    if name.contains('\\') {
        return Err(PackerError::ScheduleLoad {
            name: name.to_string(),
            message: "schedule name must use '/' separators, not '\\'".into(),
        });
    }
    for segment in name.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(PackerError::ScheduleLoad {
                name: name.to_string(),
                message: "schedule name must not contain empty, '.', or '..' path segments".into(),
            });
        }
    }
    Ok(name)
}
