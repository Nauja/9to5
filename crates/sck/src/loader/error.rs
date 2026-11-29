use std::path::PathBuf;
use thiserror::Error;

/// Errors from opening or reading schedule / schedule sources.
#[derive(Debug, Error)]
pub enum PackerError {
    /// Path extension is not a supported source kind.
    #[error("unsupported source path \"{0}\" (expected .9t5, .b, .bf, or .ook)")]
    UnsupportedPath(PathBuf),
    /// A Brainfuck or Ook! source was selected without enabling the `bf` feature.
    #[error("Brainfuck and Ook! inputs require the nineto5-sck `bf` feature")]
    BrainfuckFeatureDisabled,
    /// String is not a supported `http(s)` schedule URL.
    #[error(
        "unsupported source URL \"{0}\" (expected http(s) URL ending in .9t5, .b, .bf, or .ook)"
    )]
    UnsupportedUrl(String),
    /// HTTP fetch failed (`net` feature).
    #[error("fetching \"{url}\": {message}")]
    Http { url: String, message: String },
    /// A remote URL was requested but the `net` feature is disabled.
    #[error("URL sources require the nineto5-sck `net` feature")]
    NetFeatureDisabled,
    /// Filesystem I/O failed.
    #[error("{context}: {source}")]
    Io {
        context: String,
        #[source]
        source: std::io::Error,
    },
    /// Entry schedule source is missing.
    #[error("missing schedule source")]
    MissingSchedule,
    /// A source failed to decode or parse.
    #[error("loading sources: {0}")]
    SourceDecode(String),
    /// Failed to load a `schedules:` dependency.
    #[error("schedule \"{name}\": {message}")]
    ScheduleLoad { name: String, message: String },
}
