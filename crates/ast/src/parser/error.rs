//! Parser error and result types.

use nineto5_core::std::string::String;

use chumsky::error::Rich;
use chumsky::span::SimpleSpan;

use crate::Instruction;

/// Owned chumsky [`Rich`] error — spans are byte offsets into the input that
/// was parsed. Suitable for Ariadne reporting without borrowing the source.
pub type OwnedRich = Rich<'static, char, SimpleSpan>;

/// Structured parse error — covers instruction/body grammar failures, the
/// header- and document-shape failures specific to a whole `.9t5`
/// [`SourceSchedule`](crate::SourceSchedule)/[`SourceScheduleHeader`](crate::SourceScheduleHeader)
/// (a YAML header, a mandatory `---` separator line, then a schedule body), and
/// — with the `std` feature — the underlying `Read` failing during
/// [`AstNode::from_reader`](crate::AstNode::from_reader).
#[derive(Debug, thiserror::Error)]
pub enum ParseError {
    /// A grammar error carrying a chumsky [`Rich`] (spans are byte offsets
    /// into the input that was parsed).
    #[error("{0}")]
    Chumsky(OwnedRich),

    /// No line consisting of just `---` (optional surrounding whitespace)
    /// was found — the YAML header / `---` separator is mandatory.
    #[error("a `.9t5` schedule must start with a YAML header followed by a `---` line")]
    MissingHeaderSeparator,

    /// Chumsky returned success with no output, or an empty error list —
    /// should be unreachable if the combinators are wired correctly.
    #[error("internal parser error")]
    Internal,

    /// The underlying `Read` failed while
    /// [`AstNode::from_reader`](crate::AstNode::from_reader) was reading.
    #[cfg(feature = "std")]
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// Any other parse failure, with a human-readable message (typically a
    /// YAML header failure with the `yaml` feature).
    #[error("{0}")]
    Message(String),
}

/// Result type for instruction parsing.
pub type ParseResult = Result<Instruction, ParseError>;
