//! Errors for loading/embedding a Calendar in a PNG calendar.

/// Error loading a Calendar embedded in a PNG calendar.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    /// Failure reading the PNG bytes (file or stream I/O).
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// No `tEXt` chunk under the Calendar keyword.
    #[error("no calendar embedded in this PNG")]
    NoEmbeddedCalendar,

    /// The embedded payload is not a serialized Calendar.
    #[error("invalid calendar payload: {0}")]
    Deserialize(String),
}

/// Error embedding a Calendar into a PNG calendar.
#[derive(Debug, thiserror::Error)]
pub enum EmbedError {
    /// Failure reading or writing PNG bytes (file or stream I/O).
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// The calendar could not be serialized as a `.9t5c` payload.
    #[error("serializing calendar: {0}")]
    Serialize(String),

    /// `png` isn't a valid PNG (no `IEND` chunk to embed the calendar before).
    #[error("not a PNG (no IEND chunk)")]
    NotAPng,
}
