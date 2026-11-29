//! `.9t5` Schedule parsing: a YAML header, a mandatory `---` separator line,
//! then a schedule body. Reuses `parser::body`'s `next_physical_line`/
//! `parse_body_from_input` — the header scan is the exact same line-at-a-time
//! `custom()` technique, and once the `---` line is found, the remaining
//! `InputRef` is handed straight to `parse_body_from_input` so the (often
//! much larger) body still gets `parser::body`'s own lazy, `IoInput`-friendly
//! parsing, with zero extra buffering.
//!
//! The `---` separator scan itself never touches `serde_norway` (or `std`),
//! so this whole module builds under `no_std` + `alloc`; only interpreting
//! the header *text* as YAML needs the `yaml` feature (see
//! `parse_header_fields`).

use nineto5_core::std::string::String;
use nineto5_core::std::vec::Vec;

#[cfg(feature = "yaml")]
use nineto5_core::std::format;

use chumsky::input::{Input, InputRef, ValueInput};
use chumsky::prelude::*;
use chumsky::span::SimpleSpan;

use crate::parser::error::ParseError;
use crate::{SourceSchedule, SourceScheduleHeader};

use super::body::parse_body_from_input;
use super::util::{next_physical_line, PErr};

/// Parse the YAML front-matter text (everything before the `---` separator)
/// into a [`SourceScheduleHeader`] via `serde_norway`. An empty/blank header (no
/// front matter fields at all) short-circuits to the all-defaults header
/// rather than asking the YAML parser to make sense of nothing.
#[cfg(feature = "yaml")]
fn parse_header_fields(header: &str) -> Result<SourceScheduleHeader, ParseError> {
    if header.trim().is_empty() {
        return Ok(SourceScheduleHeader::default());
    }
    serde_norway::from_str(header)
        .map_err(|e| ParseError::Message(format!("invalid YAML header: {e}")))
}

/// Without the `yaml` feature, header text is scanned only for the mandatory
/// `---` separator (by [`scan_header_lines`], before this is ever called) —
/// it's never interpreted, so the header is always the all-defaults
/// [`SourceScheduleHeader`].
#[cfg(not(feature = "yaml"))]
fn parse_header_fields(_header: &str) -> Result<SourceScheduleHeader, ParseError> {
    Ok(SourceScheduleHeader::default())
}

/// Scans lines until a line that trims to exactly `---`, accumulating
/// everything before it as header text. Returns `None` if EOF is reached
/// first (no separator found — the header is mandatory, so this is always a
/// caller-side error, not a valid "no header" case).
fn scan_header_lines<'src, 'parse, I>(
    inp: &mut InputRef<'src, 'parse, I, PErr<'src, I>>,
) -> Option<String>
where
    I: Input<'src, Token = u8> + ValueInput<'src>,
{
    let mut header_lines: Vec<String> = Vec::new();
    while let Some(line) = next_physical_line(inp) {
        if line.text.trim() == "---" {
            return Some(header_lines.join("\n"));
        }
        header_lines.push(line.text);
    }
    None
}

fn parse_header_from_input<'src, 'parse, I>(
    inp: &mut InputRef<'src, 'parse, I, PErr<'src, I>>,
) -> Result<SourceScheduleHeader, ParseError>
where
    I: Input<'src, Token = u8> + ValueInput<'src>,
{
    let Some(header_text) = scan_header_lines(inp) else {
        return Err(ParseError::MissingHeaderSeparator);
    };
    // Only the header was asked for — drain the rest of the stream without
    // interpreting it (a malformed body shouldn't fail a header-only parse),
    // since chumsky's top-level `parse()` requires the whole input consumed.
    while inp.next().is_some() {}
    parse_header_fields(&header_text)
}

fn parse_schedule_from_input<'src, 'parse, I>(
    inp: &mut InputRef<'src, 'parse, I, PErr<'src, I>>,
) -> Result<SourceSchedule, ParseError>
where
    I: Input<'src, Token = u8, Span = SimpleSpan> + ValueInput<'src>,
{
    // Early `Err` (bad YAML, body grammar failure, …) can leave unread bytes;
    // chumsky's top-level `parse()` requires full consumption, so drain on
    // failure the same way `parse_header_from_input` does — otherwise
    // `into_output()` is `None` and the real `ParseError` is replaced by
    // [`ParseError::Internal`].
    let result = (|| {
        let Some(header_text) = scan_header_lines(inp) else {
            return Err(ParseError::MissingHeaderSeparator);
        };
        let header = parse_header_fields(&header_text)?;
        let body = parse_body_from_input(inp)?;
        if let Some(first_day) = body.entries.iter().find(|entry| !entry.is_data()) {
            if !matches!(first_day.day, crate::DayRef::Absolute(_)) {
                return Err(ParseError::Message(
                    "the first day header must have an absolute date".into(),
                ));
            }
        }
        Ok(SourceSchedule { header, body })
    })();
    if result.is_err() {
        while inp.next().is_some() {}
    }
    result
}

pub(crate) fn header_parser<'src, I>(
) -> impl Parser<'src, I, Result<SourceScheduleHeader, ParseError>, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    custom(|inp| Ok(parse_header_from_input(inp)))
}

pub(crate) fn schedule_parser<'src, I>(
) -> impl Parser<'src, I, Result<SourceSchedule, ParseError>, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    custom(move |inp| Ok(parse_schedule_from_input(inp)))
}

/// Parse a `.9t5` schedule's YAML header from a chumsky `Input` (may be
/// `&[u8]`, or — for [`crate::AstNode::from_reader`] — chumsky's own
/// `IoInput<R>`). The header is mandatory: input with no `---` separator
/// line is a [`ParseError::MissingHeaderSeparator`].
pub fn parse_schedule_header<'src, I>(input: I) -> Result<SourceScheduleHeader, ParseError>
where
    I: Input<'src, Token = u8> + ValueInput<'src>,
{
    header_parser()
        .parse(input)
        .into_output()
        .unwrap_or_else(|| Err(ParseError::Internal))
}

/// Parse a whole `.9t5` schedule (YAML header, mandatory `---` separator,
/// then body) from a chumsky `Input`. See [`parse_schedule_header`].
pub fn parse_schedule<'src, I>(input: I) -> Result<SourceSchedule, ParseError>
where
    I: Input<'src, Token = u8, Span = SimpleSpan> + ValueInput<'src>,
{
    schedule_parser()
        .parse(input)
        .into_output()
        .unwrap_or_else(|| Err(ParseError::Internal))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Instruction;

    #[test]
    fn parses_tiny_schedule() {
        let schedule =
            parse_schedule("name: hi\n---\nMon 13 Apr 1970:\n  09:00 halt\n".as_bytes()).unwrap();
        #[cfg(feature = "yaml")]
        assert_eq!(schedule.header.name, "hi");
        #[cfg(not(feature = "yaml"))]
        assert_eq!(schedule.header, SourceScheduleHeader::default());
        assert_eq!(schedule.body.entries.len(), 1);
        assert_eq!(
            schedule.body.entries[0].slots[0].instruction,
            Instruction::Halt { cond: None }
        );
    }

    #[test]
    fn parses_from_byte_slice() {
        let bytes = b"name: stream\n---\nMon 13 Apr 1970:\n  10:00 halt\n";
        let schedule = parse_schedule(bytes.as_slice()).unwrap();
        #[cfg(feature = "yaml")]
        assert_eq!(schedule.header.name, "stream");
        #[cfg(not(feature = "yaml"))]
        assert_eq!(schedule.header, SourceScheduleHeader::default());
        assert_eq!(
            schedule.body.entries[0].slots[0].instruction,
            Instruction::Halt { cond: None }
        );
    }

    #[test]
    fn missing_separator_is_a_parse_error() {
        let err = parse_schedule("Mon 13 Apr 1970:\n  09:00 halt\n".as_bytes()).unwrap_err();
        assert!(matches!(err, ParseError::MissingHeaderSeparator));
    }

    #[test]
    fn header_only_parse_ignores_body_validity() {
        // The body here ("not a real body") would fail `parse_schedule`, but a
        // header-only parse shouldn't care — it must drain, not interpret, it.
        let header = parse_schedule_header("name: hi\n---\nnot a real body\n".as_bytes()).unwrap();
        #[cfg(feature = "yaml")]
        assert_eq!(header.name, "hi");
        #[cfg(not(feature = "yaml"))]
        assert_eq!(header, SourceScheduleHeader::default());
    }

    #[test]
    fn header_missing_separator_is_a_parse_error() {
        let err = parse_schedule_header("name: hi\n".as_bytes()).unwrap_err();
        assert!(matches!(err, ParseError::MissingHeaderSeparator));
    }

    #[test]
    fn unrecognized_instruction_is_not_swallowed_by_trailing_input() {
        // Trailing valid lines after the bad instruction used to leave unread
        // bytes, so chumsky EOF failure replaced the real error with
        // [`ParseError::Internal`].
        let src = "name: hi\n---\nMon 13 Apr 1970:\n  09:00 prient 9am, 3pm\n  10:00 halt\n";
        let err = parse_schedule(src.as_bytes()).unwrap_err();
        assert!(
            !matches!(err, ParseError::Internal),
            "real error must not be swallowed: {err}"
        );
        let ParseError::Chumsky(rich) = err else {
            panic!("expected a Chumsky error, got: {err:?}");
        };
        let span = rich.span().into_range();
        let snippet = &src[span.clone()];
        assert!(
            snippet.contains("prient") || src[span.start..].starts_with('p'),
            "span should point at the bad instruction, got {:?}: {:?}",
            span,
            snippet
        );
        assert!(
            !rich.to_string().is_empty(),
            "expected a concrete instruction error"
        );
    }

    #[cfg(feature = "yaml")]
    #[test]
    fn invalid_yaml_header_is_not_swallowed_by_body() {
        let err =
            parse_schedule("name: [unclosed\n---\nMon 13 Apr 1970:\n  09:00 halt\n".as_bytes())
                .unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("invalid YAML header"),
            "expected invalid YAML header, got: {msg}"
        );
        assert!(
            !matches!(err, ParseError::Internal),
            "real error must not be swallowed: {err}"
        );
    }
}
