//! Shared string / keyword helpers (ASCII whitespace, CI prefixes, label names).
//!
//! Also hosts chumsky combinators for case-insensitive keywords.

use nineto5_core::std::format;
use nineto5_core::std::string::String;
use nineto5_core::std::vec::Vec;

use chumsky::extra;
use chumsky::input::{Input, InputRef, ValueInput};
use chumsky::prelude::*;

pub(crate) type PErr<'src, I> = extra::Err<Rich<'src, u8, <I as Input<'src>>::Span>>;

/// Run `parser`; on failure rewind the input to the pre-parse cursor.
pub(crate) fn parse_rewind<'src, 'parse, I, O, P>(
    inp: &mut InputRef<'src, 'parse, I, PErr<'src, I>>,
    parser: P,
) -> Result<O, Rich<'src, u8, I::Span>>
where
    I: Input<'src, Token = u8> + ValueInput<'src>,
    P: Parser<'src, I, O, PErr<'src, I>>,
{
    let before = inp.save();
    match inp.parse(parser) {
        Ok(v) => Ok(v),
        Err(e) => {
            inp.rewind(before);
            Err(e)
        }
    }
}

/// Lift a borrowed chumsky [`Rich`] (byte tokens) into an owned
/// [`ParseError::Chumsky`] (char tokens, [`SimpleSpan`] offsets).
pub(crate) fn rich_to_parse_error<'a, S>(e: Rich<'a, u8, S>) -> crate::parser::error::ParseError
where
    S: chumsky::span::Span<Offset = usize> + Clone,
{
    crate::parser::error::ParseError::Chumsky(
        e.map_span(|s| SimpleSpan::from(s.start()..s.end()))
            .map_token(|b| b as char)
            .into_owned(),
    )
}

/// One physical line read from an input.
pub(crate) struct PhysicalLine {
    pub text: String,
}

/// Reads one physical line of input (up to `\n` or EOF, trailing `\r`
/// stripped), matching `str::lines()`'s own semantics — including that a
/// string with no trailing `\n` still yields its last (partial) line, and a
/// string ending exactly in `\n` yields no phantom trailing empty line.
/// `None` means end of input. Shared by `parser::body`'s schedule-body
/// scanner and `parser::schedule`'s header/`---`-separator scanner.
pub(crate) fn next_physical_line<'src, 'parse, I>(
    inp: &mut InputRef<'src, 'parse, I, PErr<'src, I>>,
) -> Option<PhysicalLine>
where
    I: Input<'src, Token = u8> + ValueInput<'src>,
{
    let mut buf: Vec<u8> = Vec::new();
    let mut saw_any = false;
    loop {
        match inp.next() {
            Some(b'\n') => {
                saw_any = true;
                break;
            }
            Some(b) => {
                buf.push(b);
                saw_any = true;
            }
            None => break,
        }
    }
    if !saw_any {
        return None;
    }
    if buf.last() == Some(&b'\r') {
        buf.pop();
    }
    Some(PhysicalLine {
        text: String::from_utf8(buf)
            .unwrap_or_else(|e| String::from_utf8_lossy(&e.into_bytes()).into_owned()),
    })
}

/// One or more ASCII whitespace characters.
pub(crate) fn ws<'src, I>() -> impl Parser<'src, I, (), PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    any()
        .filter(|c: &u8| c.is_ascii_whitespace())
        .repeated()
        .at_least(1)
        .ignored()
}

/// Zero or more ASCII whitespace characters.
pub(crate) fn ws_opt<'src, I>() -> impl Parser<'src, I, (), PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    any()
        .filter(|c: &u8| c.is_ascii_whitespace())
        .repeated()
        .ignored()
}

fn is_ident_cont(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'-'
}

/// Case-sensitive (lowercase) keyword (ASCII). Rejects when glued to an identifier continuation.
pub(crate) fn keyword<'src, I>(
    word: &'static str,
) -> impl Parser<'src, I, (), PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    any()
        .repeated()
        .exactly(word.len())
        .collect::<Vec<u8>>()
        .try_map(move |bs: Vec<u8>, span| {
            if bs == word.as_bytes() {
                Ok(())
            } else {
                Err(Rich::custom(span, format!("expected `{word}`")))
            }
        })
        .then_ignore(any().filter(|c: &u8| is_ident_cont(*c)).not())
}

/// Case-sensitive keyword that must be followed by ≥1 horizontal whitespace
/// (space/tab only). Newlines are intentionally excluded so event-line
/// parsers do not swallow the line ending and pull arguments from the next day.
pub(crate) fn keyword_ws<'src, I>(
    word: &'static str,
) -> impl Parser<'src, I, (), PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    keyword(word).then_ignore(
        any()
            .filter(|c: &u8| *c == b' ' || *c == b'\t')
            .repeated()
            .at_least(1)
            .ignored(),
    )
}

/// `,` with optional surrounding ASCII whitespace.
pub(crate) fn comma<'src, I>() -> impl Parser<'src, I, (), PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    ws_opt()
        .ignore_then(just(b','))
        .then_ignore(ws_opt())
        .ignored()
}

/// English month abbreviations (Jan–Dec), zero-based index into the year.
pub(crate) const MONTHS: [&str; 12] = nineto5_core::MONTHS_SHORT_LOWER;

/// One or more ASCII digits as a `u32` (overflow clamps via `unwrap_or(0)`).
pub(crate) fn ascii_digits<'src, I>() -> impl Parser<'src, I, u32, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    any()
        .filter(|c: &u8| c.is_ascii_digit())
        .repeated()
        .at_least(1)
        .collect::<Vec<u8>>()
        .map(|bytes| {
            String::from_utf8(bytes)
                .expect("ascii-filtered")
                .parse()
                .unwrap_or(0)
        })
}

/// Case-insensitive English month name (exactly a [`MONTHS`] spelling).
/// Returns a zero-based month index for [`nineto5_core::date::day_from_ymd`].
pub(crate) fn month_name_ci<'src, I>() -> impl Parser<'src, I, i32, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    any()
        .filter(|c: &u8| c.is_ascii_alphabetic())
        .repeated()
        .at_least(3)
        .collect::<Vec<u8>>()
        .try_map(|bytes, span| {
            let name = String::from_utf8(bytes).expect("ascii-filtered");
            MONTHS
                .iter()
                .position(|m| m.eq_ignore_ascii_case(&name))
                .map(|i| i as i32)
                .ok_or_else(|| Rich::custom(span, "expected month name"))
        })
}

/// Returns `true` when `s` is a capitalized label name, optionally prefixed with `_`.
pub fn is_label_name(s: &str) -> bool {
    let s = s.strip_prefix('_').unwrap_or(s);
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_uppercase() {
        return false;
    }
    let rest: Vec<char> = chars.collect();
    rest.iter()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '\'' | '_'))
        && rest
            .last()
            .is_none_or(|c| c.is_ascii_alphanumeric() || *c == '\'')
}
