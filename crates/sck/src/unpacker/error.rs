use std::path::PathBuf;
use thiserror::Error;

/// Errors from opening or decoding a packaged [`crate::Calendar32k`].
#[derive(Debug, Error)]
pub enum UnpackError {
    /// Path is not a supported package kind.
    #[error("unsupported package path \"{0:?}\" (expected .9t5c or .png)")]
    UnsupportedPath(PathBuf),
    /// URL is not a supported package kind.
    #[error("unsupported package URL \"{0}\" (expected http(s) URL ending in .9t5c or .png)")]
    UnsupportedUrl(String),
    /// HTTP fetch failed (`net` feature).
    #[error("fetching \"{url}\": {message}")]
    Http { url: String, message: String },
    /// A remote URL was requested but the `net` feature is disabled.
    #[error("URL packages require the nineto5-sck `net` feature")]
    NetFeatureDisabled,
    /// A PNG package was requested but the `png` feature is disabled.
    #[error("PNG packages require the nineto5-sck `png` feature")]
    PngFeatureDisabled,
    /// Filesystem I/O failed.
    #[error("{context}: {source}")]
    Io {
        context: String,
        #[source]
        source: std::io::Error,
    },
    /// PNG has no embedded `.9t5c` package chunk.
    #[error("{0}")]
    NoEmbeddedPackage(String),
    /// Postcard / package decode failed.
    #[error("{0}")]
    Deserialize(String),
}
