//! Schedule body parsing (day headers, labels, HH:MM event lines) as chumsky
//! combinators matching `grammar.ebnf`:
//! `schedule-body = comment* (day-block (comment | day-block)*)?`

use nineto5_core::std::format;
use nineto5_core::std::string::{String, ToString};
use nineto5_core::std::vec;
use nineto5_core::std::vec::Vec;

use nineto5_core::date::{day_from_ymd, weekday_of};
use nineto5_core::working_hour_index;

use chumsky::input::{Input, InputRef, ValueInput};
use chumsky::prelude::*;

use crate::parser::error::ParseError;
use crate::{
    DayRef, HeaderValue, Instruction, RecordDecl, RecordFieldDecl, SourceScheduleBody,
    SourceScheduleEntry, SourceScheduleSlot,
};

use super::instructions::{
    bad_instruction_arg_error, instruction_atom_parser, instruction_expected_args,
    peek_first_arg_token,
};
use super::util::{
    ascii_digits, is_label_name, month_name_ci, parse_rewind, rich_to_parse_error, PErr,
};
use super::value::{header_value_parser, typed_header_value_parser};

fn eol<'src, I>() -> impl Parser<'src, I, (), PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    just(b'\r').or_not().ignore_then(just(b'\n')).ignored()
}

/// End of a logical line: `\n` / `\r\n`, or EOF (final line with no trailing newline).
fn line_end<'src, I>() -> impl Parser<'src, I, (), PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    choice((eol(), end()))
}

/// Horizontal whitespace only (not newlines) — used after a day header so
/// `line_end` still sees the `\n`.
fn spaces_ht<'src, I>() -> impl Parser<'src, I, (), PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    any()
        .filter(|c: &u8| *c == b' ' || *c == b'\t')
        .repeated()
        .ignored()
}

fn comment_line<'src, I>() -> impl Parser<'src, I, String, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    // Leading indent is allowed — real schedules put `#` comments between
    // indented event lines in source schedules.
    // Stored form is the trimmed text after `#` (no indent, no `#`).
    any()
        .filter(|c: &u8| *c == b' ' || *c == b'\t')
        .repeated()
        .ignore_then(just(b'#'))
        .ignore_then(none_of(b"\r\n").repeated().collect::<Vec<u8>>())
        .then_ignore(line_end())
        .map(|rest| String::from_utf8_lossy(&rest).trim().to_string())
}

/// Join `#` lines at one attachment point with `\n` (blanks between dropped).
fn append_comment_line(buf: &mut Option<String>, line: String) {
    match buf {
        Some(existing) => {
            existing.push('\n');
            existing.push_str(&line);
        }
        None => *buf = Some(line),
    }
}

fn blank_line<'src, I>() -> impl Parser<'src, I, (), PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    // Require a real newline — `line_end` also matches EOF, which would make
    // an empty blank succeed forever at end-of-input.
    any()
        .filter(|c: &u8| *c == b' ' || *c == b'\t')
        .repeated()
        .then_ignore(eol())
        .ignored()
}

fn weekday_name_ci<'src, I>() -> impl Parser<'src, I, u8, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    any()
        .filter(|c: &u8| c.is_ascii_alphabetic())
        .repeated()
        .at_least(3)
        .collect::<Vec<u8>>()
        .try_map(|bytes, span| {
            let word = String::from_utf8(bytes).expect("ascii-filtered");
            let lower = word.to_ascii_lowercase();
            let prefix = lower.get(..3).unwrap_or("");
            let weekday = match prefix {
                "mon" => 0u8,
                "tue" => 1,
                "wed" => 2,
                "thu" => 3,
                "fri" => 4,
                "sat" => 5,
                "sun" => 6,
                _ => return Err(Rich::custom(span, "expected weekday name")),
            };
            let allowed: &[&str] = match weekday {
                0 => &["mon", "monday"],
                1 => &["tue", "tuesday"],
                2 => &["wed", "wednesday"],
                3 => &["thu", "thursday"],
                4 => &["fri", "friday"],
                5 => &["sat", "saturday"],
                _ => &["sun", "sunday"],
            };
            if allowed.iter().any(|a| lower == *a) {
                Ok(weekday)
            } else {
                Err(Rich::custom(span, "expected weekday name"))
            }
        })
}

fn absolute_header<'src, I>() -> impl Parser<'src, I, i32, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    let gap = any()
        .filter(|c: &u8| *c == b' ' || *c == b'\t')
        .repeated()
        .at_least(1)
        .ignored();

    let optional_weekday_and_day = weekday_name_ci()
        .then_ignore(gap.clone())
        .then(ascii_digits())
        .then_ignore(gap.clone())
        .or_not();

    optional_weekday_and_day
        .then(month_name_ci())
        .then_ignore(gap)
        .then(
            any()
                .filter(|c: &u8| c.is_ascii_digit())
                .repeated()
                .at_least(4)
                .collect::<Vec<u8>>()
                .try_map(|digits, span| {
                    String::from_utf8(digits)
                        .expect("ascii-filtered")
                        .parse::<u32>()
                        .map_err(|_| Rich::custom(span, "invalid year"))
                }),
        )
        .try_map(|((weekday_and_day, month), year), span| {
            if year < 1970 {
                return Err(Rich::custom(
                    span,
                    "source dates before 1970-01-01 are not supported",
                ));
            }
            let day = match weekday_and_day {
                Some((_weekday, day)) => day_from_ymd(year, month as u32, day as u32)
                    .and_then(|day| i32::try_from(day).ok()),
                None => day_from_ymd(year, month as u32, 1).and_then(|first| {
                    let days_until_monday = (7 - weekday_of(first)) % 7;
                    i32::try_from(first + u32::from(days_until_monday)).ok()
                }),
            };
            day.ok_or_else(|| Rich::custom(span, "invalid absolute date or month and year"))
        })
        .labelled("absolute day or month header")
}

fn day_ref_parser<'src, I>() -> impl Parser<'src, I, DayRef, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    choice((
        absolute_header().map(DayRef::Absolute),
        label_only_header_suffix(0).map(|_| DayRef::Next),
    ))
    .labelled("day ref")
}

#[derive(Debug, Clone)]
enum HeaderSuffix {
    Day {
        label: Option<String>,
        declared_kind: Option<String>,
        is_const: bool,
        value: Option<HeaderValue>,
    },
}

impl HeaderSuffix {
    fn has_value(&self) -> bool {
        matches!(self, Self::Day { value: Some(_), .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PeeledLabelName {
    name: String,
    /// True when a trailing `Nd` / `Nw` / `Ny` was present (now illegal).
    had_authored_span: bool,
}

/// Strip illegal trailing span tokens for a clear error; the remainder is the name.
fn peel_label_name(text: &str) -> PeeledLabelName {
    let mut rest = text.trim().to_string();
    let mut had_authored_span = false;

    loop {
        let end = rest.len();
        let unit_start = rest
            .char_indices()
            .last()
            .and_then(|(i, c)| matches!(c, 'd' | 'w' | 'y').then_some(i));
        let Some(unit_index) = unit_start else {
            break;
        };
        if unit_index + 1 != end {
            break;
        }
        let digits_start = rest[..unit_index]
            .char_indices()
            .rev()
            .find(|(_, c)| !c.is_ascii_digit())
            .map(|(i, c)| i + c.len_utf8())
            .unwrap_or(0);
        if digits_start == unit_index || (digits_start > 0 && !rest[..digits_start].ends_with(' '))
        {
            break;
        }
        had_authored_span = true;
        rest = rest[..digits_start].trim_end().to_string();
    }

    PeeledLabelName {
        name: rest.trim().to_string(),
        had_authored_span,
    }
}

/// Parse the optional declaration prefix before a day-header label. The
/// accepted forms are `Label` and `U7 Label`.
fn parse_header_declaration(
    text: &str,
) -> Result<(Option<String>, Option<String>, bool), &'static str> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok((None, None, false));
    }
    let mut words = trimmed.split_ascii_whitespace();
    let Some(first) = words.next() else {
        return Err("expected label name after modifier");
    };
    let is_const = first == "const";
    let first_type = if is_const { words.next() } else { Some(first) };
    let label = words.next();
    if words.next().is_some() {
        return Err("expected a type followed by one label name");
    }
    let (declared_kind, label) = match label {
        Some(label) => {
            if !first_type.is_some_and(is_record_field_type_name) {
                return Err("expected a valid type before the label name");
            }
            (first_type.map(str::to_string), label)
        }
        None if !is_const => (None, first),
        None => return Err("expected a type and label name after `const`"),
    };
    let peeled = peel_label_name(label);
    if peeled.had_authored_span || !is_label_name(&peeled.name) {
        return Err("invalid label name");
    }
    Ok((Some(peeled.name), declared_kind, is_const))
}

/// Match the type-name portion of `record-field-type`. Keeping this check in
/// the header recognizer prevents ordinary two-word instructions such as
/// `on DrwPlt` from being mistaken for typed data headers.
pub fn is_record_field_type_name(text: &str) -> bool {
    let text = text.trim_end_matches('*');
    let base = if let Some((base, length)) = text.split_once('[') {
        if !length.ends_with(']') {
            return false;
        }
        let length = &length[..length.len() - 1];
        if !length.bytes().all(|byte| byte.is_ascii_digit()) {
            return false;
        }
        base
    } else {
        text
    };

    matches!(
        base,
        "bool" | "char" | "label" | "type" | "u7" | "i7" | "u14" | "i14" | "f14"
    ) || super::util::is_label_name(base)
}

fn value_after_eq<'src, I>(
    header_start: usize,
    allow_suffix: bool,
) -> impl Parser<'src, I, HeaderValue, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    // `custom` so a missing closing `"""` does not fall through `choice` into
    // `header_value_parser` (which would report a span at EOF).
    custom(move |inp| {
        parse_rewind(inp, spaces_ht())?;
        if parse_rewind(inp, just(b"\"\"\"".as_slice())).is_ok() {
            let mut bytes = Vec::new();
            loop {
                let before = inp.save();
                // Closing `"""`?
                if parse_rewind(inp, just(b"\"\"\"".as_slice())).is_ok() {
                    let raw = String::from_utf8(bytes)
                        .unwrap_or_else(|e| String::from_utf8_lossy(&e.into_bytes()).into_owned());
                    // Keep source text as-authored; C-string unescaping is a
                    // compile/layout concern (see `nineto5_sck`).
                    return Ok(HeaderValue::String(raw));
                }
                inp.rewind(before);
                match inp.next() {
                    Some(b) => bytes.push(b),
                    None => {
                        return Err(Rich::custom(
                            SimpleSpan::from(header_start..header_start.saturating_add(1)),
                            "unterminated triple-quoted string",
                        ));
                    }
                }
            }
        } else {
            if allow_suffix {
                parse_rewind(inp, header_value_parser())
            } else {
                parse_rewind(inp, typed_header_value_parser())
            }
        }
    })
}

fn header_suffix<'src, I>(
    _day_ref: DayRef,
    header_start: usize,
) -> impl Parser<'src, I, HeaderSuffix, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    custom(move |inp| {
        parse_rewind(inp, spaces_ht())?;
        let mut header_text = Vec::new();
        let delimiter = loop {
            let before = inp.save();
            match inp.next() {
                Some(b @ (b'=' | b':')) => break b,
                Some(b) if b == b'\n' || b == b'\r' => {
                    inp.rewind(before);
                    break b'\n';
                }
                Some(b) => header_text.push(b),
                None => {
                    break b'\n';
                }
            }
        };
        let raw = String::from_utf8_lossy(&header_text);
        let trimmed = raw.trim();
        let (label, declared_kind, is_const) =
            parse_header_declaration(trimmed).map_err(|message| {
                Rich::custom(SimpleSpan::from(header_start..header_start + 1), message)
            })?;
        let value = if delimiter == b'=' {
            if declared_kind.is_none() {
                return Err(Rich::custom(
                    SimpleSpan::from(header_start..header_start.saturating_add(1)),
                    "a value header requires a type before its label",
                ));
            }
            Some(parse_rewind(inp, value_after_eq(header_start, false))?)
        } else {
            if is_const {
                return Err(Rich::custom(
                    SimpleSpan::from(header_start..header_start.saturating_add(1)),
                    "a const value label requires an initializer",
                ));
            }
            if delimiter == b'\n' && declared_kind.is_none() {
                return Err(Rich::custom(
                    SimpleSpan::from(header_start..header_start.saturating_add(1)),
                    "an untyped code label must end with `:`",
                ));
            }
            None
        };
        if is_const && value.is_none() {
            return Err(Rich::custom(
                SimpleSpan::from(header_start..header_start + 1),
                "a const value label requires an initializer",
            ));
        }
        Ok(HeaderSuffix::Day {
            label,
            declared_kind,
            is_const,
            value,
        })
    })
}

/// Parse a routine or data label header that advances to the next available day.
fn label_only_header_suffix<'src, I>(
    header_start: usize,
) -> impl Parser<'src, I, HeaderSuffix, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    custom(move |inp| {
        let mut declaration = Vec::new();
        let delimiter = loop {
            let before = inp.save();
            match inp.next() {
                Some(b @ (b'=' | b':')) => break b,
                Some(b) if b == b'\n' || b == b'\r' => {
                    inp.rewind(before);
                    break b'\n';
                }
                Some(b) => declaration.push(b),
                None => {
                    break b'\n';
                }
            }
        };
        let declaration = String::from_utf8_lossy(&declaration);
        let (label, declared_kind, is_const) = parse_header_declaration(declaration.trim())
            .map_err(|message| {
                Rich::custom(SimpleSpan::from(header_start..header_start + 1), message)
            })?;
        if label.is_none() {
            return Err(Rich::custom(
                SimpleSpan::from(header_start..header_start + 1),
                "expected a label declaration",
            ));
        }
        let value = if delimiter == b'=' {
            if declared_kind.is_none() {
                return Err(Rich::custom(
                    SimpleSpan::from(header_start..header_start.saturating_add(1)),
                    "a value header requires a type before its label",
                ));
            }
            Some(parse_rewind(inp, value_after_eq(header_start, false))?)
        } else {
            if delimiter == b'\n' && declared_kind.is_none() {
                return Err(Rich::custom(
                    SimpleSpan::from(header_start..header_start.saturating_add(1)),
                    "an untyped code label must end with `:`",
                ));
            }
            None
        };
        if is_const && value.is_none() {
            return Err(Rich::custom(
                SimpleSpan::from(header_start..header_start + 1),
                "a const value label requires an initializer",
            ));
        }
        Ok(HeaderSuffix::Day {
            label,
            declared_kind,
            is_const,
            value,
        })
    })
}

fn instruction_in_event_line<'src, I>() -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    // `try_map` unwraps the atom `Result` so semantic/`Rich::custom` errors from
    // `instruction_atom_parser` surface (see also `event_line_hard_error` for
    // span-correct rebuild after chumsky merge).
    instruction_atom_parser().try_map(|res, _| match res {
        Ok(instr) => Ok(instr),
        Err(e) => Err(e),
    })
}

/// Instruction text through end-of-line (newline left for [`line_end`]).
///
/// Returns the parsed instruction and its trimmed authored text.
fn instruction_with_raw<'src, I>(
) -> impl Parser<'src, I, (Instruction, String), PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    custom(move |inp| {
        let start = I::cursor_location(inp.cursor().inner());
        let mut bytes = Vec::new();
        loop {
            let t = inp.save();
            match inp.next() {
                Some(b) => {
                    let b: u8 = b;
                    if b == b'\n' || b == b'\r' {
                        inp.rewind(t);
                        break;
                    }
                    bytes.push(b);
                }
                None => break,
            }
        }
        let end = I::cursor_location(inp.cursor().inner());
        let span = SimpleSpan::from(start..end.max(start.saturating_add(1)));
        // Trim trailing horizontal space for both parse and stored raw.
        while bytes.last().is_some_and(|b| *b == b' ' || *b == b'\t') {
            bytes.pop();
        }
        let instruction = match instruction_in_event_line()
            .parse(bytes.as_slice())
            .into_output()
        {
            Some(instruction) => instruction,
            None => return Err(Rich::custom(span, "expected instruction")),
        };
        let raw = String::from_utf8(bytes)
            .unwrap_or_else(|e| String::from_utf8_lossy(&e.into_bytes()).into_owned());
        Ok((instruction, raw))
    })
}

fn event_time_parser<'src, I>() -> impl Parser<'src, I, u8, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    let digits = any()
        .filter(|c: &u8| c.is_ascii_digit())
        .repeated()
        .at_least(1)
        .collect::<Vec<u8>>()
        .map(|bytes| {
            String::from_utf8(bytes)
                .expect("ascii-filtered")
                .parse::<u32>()
                .unwrap_or(0)
        });

    digits
        .then_ignore(just(b':'))
        .then(digits)
        .try_map(|(hour, minute), span| {
            if minute != 0 {
                return Err(Rich::custom(span, "event time must use :00 minutes"));
            }
            let Some(index) = working_hour_index(hour) else {
                return Err(Rich::custom(
                    span,
                    format!(
                        "event time must be a working hour (09:00–11:00 or 13:00–16:00; 12:00 is lunch)"
                    ),
                ));
            };
            Ok(index as u8)
        })
        .labelled("event time")
}

/// Horizontal whitespace only — `ws`/`ws_opt` would eat the trailing `\n`
/// and then `line_end` would fail on the next line's first byte.
fn event_hspace<'src, I>() -> impl Parser<'src, I, (), PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    any()
        .filter(|c: &u8| *c == b' ' || *c == b'\t')
        .repeated()
        .at_least(1)
        .ignored()
}

fn event_line_parser<'src, I>() -> impl Parser<'src, I, SourceScheduleSlot, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    spaces_ht()
        .ignore_then(event_time_parser().then_ignore(event_hspace()).or_not())
        .then(instruction_with_raw())
        .then_ignore(line_end())
        .map(|(hour, (instruction, raw))| SourceScheduleSlot {
            leading_comment: None,
            hour,
            instruction,
            raw,
            line_no: 0,
        })
        .labelled("event line")
}

fn entry_from_parts(
    day: DayRef,
    suffix: HeaderSuffix,
    slots: Vec<SourceScheduleSlot>,
    trailing_comment: Option<String>,
) -> SourceScheduleEntry {
    let HeaderSuffix::Day {
        label,
        declared_kind,
        is_const,
        value,
    } = suffix;
    SourceScheduleEntry {
        leading_comment: None,
        day,
        label,
        declared_kind,
        is_const,
        slots,
        value,
        trailing_comment,
    }
}

/// One day-block. Uses a small `custom` so the suffix parser can close over
/// the parsed [`DayRef`] (label day).
/// [`InputRef::parse`] does not rewind on failure — wrap so `choice` / retries
/// see a consistent cursor.
fn looks_like_day_header_line<'src, 'parse, I>(
    inp: &mut InputRef<'src, 'parse, I, PErr<'src, I>>,
) -> bool
where
    I: Input<'src, Token = u8, Span = SimpleSpan> + ValueInput<'src>,
{
    let before = inp.save();
    let ok = parse_rewind(inp, absolute_header()).is_ok()
        || parse_rewind(
            inp,
            label_only_header_suffix(I::cursor_location(inp.cursor().inner())),
        )
        .is_ok();
    inp.rewind(before);
    ok
}

fn looks_like_event_line<'src, 'parse, I>(
    inp: &mut InputRef<'src, 'parse, I, PErr<'src, I>>,
) -> bool
where
    I: Input<'src, Token = u8, Span = SimpleSpan> + ValueInput<'src>,
{
    let before = inp.save();
    // Explicit times start with a digit. Omitted-time events are instructions;
    // anything else is checked as a possible day header, then rejected.
    // (Do not require a well-formed `H+:M+` — `0a:00` must still count.)
    let ok = {
        if parse_rewind(inp, spaces_ht()).is_err() {
            false
        } else {
            match inp.next() {
                Some(c) if (c as u8).is_ascii_digit() => true,
                Some(_) => {
                    inp.rewind(before.clone());
                    let _ = parse_rewind(inp, spaces_ht());
                    !looks_like_day_header_line(inp)
                        && inp.peek().is_some_and(|c| {
                            let c = c as u8;
                            c != b'\n' && c != b'\r'
                        })
                }
                None => false,
            }
        }
    };
    inp.rewind(before);
    ok
}

fn event_line_hard_error<'src, 'parse, I>(
    inp: &mut InputRef<'src, 'parse, I, PErr<'src, I>>,
) -> Rich<'src, u8, SimpleSpan>
where
    I: Input<'src, Token = u8, Span = SimpleSpan> + ValueInput<'src>,
{
    let line_start = I::cursor_location(inp.cursor().inner());
    let _ = parse_rewind(inp, spaces_ht());
    let time_start = I::cursor_location(inp.cursor().inner());
    let mut time_bytes = Vec::new();
    loop {
        let t = inp.save();
        match inp.next() {
            Some(b) => {
                let b: u8 = b;
                if b.is_ascii_whitespace() {
                    inp.rewind(t);
                    break;
                }
                time_bytes.push(b);
            }
            None => break,
        }
    }
    let time_end = I::cursor_location(inp.cursor().inner());
    let time_txt = String::from_utf8_lossy(&time_bytes);
    let looks_like_time = time_txt.contains(':');
    let time_ok = (|| {
        let (h, rest) = time_txt.split_once(':')?;
        let hour: u32 = h.parse().ok()?;
        let minute: u32 = rest.parse().ok()?;
        (minute == 0 && working_hour_index(hour).is_some()).then_some(())
    })()
    .is_some();
    if looks_like_time && !time_ok {
        let span = if time_bytes.is_empty() {
            SimpleSpan::from(line_start..line_start.saturating_add(1))
        } else {
            SimpleSpan::from(time_start..time_end)
        };
        while let Some(c) = inp.next() {
            let c: u8 = c;
            if c == b'\n' {
                break;
            }
        }
        return Rich::custom(span, format!("invalid event time `{time_txt}`"));
    }
    // Omitted time: the first token is the instruction.
    let (instr_start, word) = if time_ok {
        let _ = parse_rewind(inp, spaces_ht());
        let instr_start = I::cursor_location(inp.cursor().inner());
        let mut word = Vec::new();
        loop {
            let t = inp.save();
            match inp.next() {
                Some(c) => {
                    let c: u8 = c;
                    if c.is_ascii_whitespace() {
                        inp.rewind(t);
                        break;
                    }
                    word.push(c);
                }
                None => break,
            }
        }
        (instr_start, word)
    } else {
        (time_start, time_bytes)
    };
    let instr_end = I::cursor_location(inp.cursor().inner());
    if word.is_empty() {
        while let Some(c) = inp.next() {
            let c: u8 = c;
            if c == b'\n' {
                break;
            }
        }
        return Rich::custom(
            SimpleSpan::from(instr_start..instr_start.saturating_add(1)),
            "expected instruction",
        );
    }
    let w = String::from_utf8_lossy(&word).into_owned();
    // Known instruction with bad args: prefer its expected-argument hint.
    // over a bare "unrecognized instruction".
    if instruction_expected_args(&w).is_some() {
        let (token, span) = peek_first_arg_token(inp);
        while let Some(c) = inp.next() {
            let c: u8 = c;
            if c == b'\n' {
                break;
            }
        }
        return bad_instruction_arg_error(&w, &token, span);
    }
    while let Some(c) = inp.next() {
        let c: u8 = c;
        if c == b'\n' {
            break;
        }
    }
    Rich::custom(
        SimpleSpan::from(instr_start..instr_end),
        format!("unrecognized instruction `{w}`"),
    )
}

fn collect_day_slots<'src, 'parse, I>(
    inp: &mut InputRef<'src, 'parse, I, PErr<'src, I>>,
) -> Result<Vec<SourceScheduleSlot>, Rich<'src, u8, SimpleSpan>>
where
    I: Input<'src, Token = u8, Span = SimpleSpan> + ValueInput<'src>,
{
    let mut slots = Vec::new();
    loop {
        // Blanks may sit between a day header and its events (and between
        // events). Comments that are followed by another event attach to that
        // slot; comments that are not (between days / trailing) stay in the
        // input for the rest loop so they land on the next entry's leading or
        // the body's trailing.
        let before_trivia = inp.save();
        let mut pending_comment = None;
        loop {
            if parse_rewind(inp, blank_line()).is_ok() {
                continue;
            }
            if let Ok(c) = parse_rewind(inp, comment_line()) {
                append_comment_line(&mut pending_comment, c);
                continue;
            }
            break;
        }
        // Drop blanks after the last comment so looks_like_event_line sees the
        // next real line.
        while parse_rewind(inp, blank_line()).is_ok() {}

        if !looks_like_event_line(inp) {
            // Rewind comments (not blanks) so between-day / trailing comments
            // remain available to `parse_rest_item`.
            inp.rewind(before_trivia);
            // Re-skip only blanks that preceded those comments so the rest
            // loop starts at the first comment (or the next day header).
            while parse_rewind(inp, blank_line()).is_ok() {}
            break;
        }
        match parse_rewind(inp, event_line_parser()) {
            Ok(mut slot) => {
                slot.leading_comment = pending_comment;
                slots.push(slot);
            }
            Err(e) => {
                let _ = e;
                return Err(event_line_hard_error(inp));
            }
        }
    }
    Ok(slots)
}

/// Day-block (absolute date or label-only/next-day header).
fn calendar_block<'src, I>(
) -> impl Parser<'src, I, Result<SourceScheduleEntry, ParseError>, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    custom(move |inp| {
        let before = inp.save();
        let result = (|| {
            let header_start = I::cursor_location(inp.cursor().inner());
            let (day, suffix) = if let Ok(d) = parse_rewind(inp, absolute_header()) {
                let day = DayRef::Absolute(d);
                parse_rewind(inp, spaces_ht())?;
                let suffix = if inp
                    .peek()
                    .is_some_and(|byte| byte == b'\n' || byte == b'\r')
                {
                    parse_rewind(inp, line_end())?;
                    // A dated header may put its declaration on a later line
                    // with blank lines for visual separation. These are part
                    // of the header and are discarded by the formatter.
                    parse_rewind(inp, blank_line().repeated().ignored())?;
                    let suffix_start = I::cursor_location(inp.cursor().inner());
                    parse_rewind(inp, spaces_ht())?;
                    parse_rewind(inp, label_only_header_suffix(suffix_start))?
                } else {
                    parse_rewind(inp, header_suffix(day.clone(), header_start))?
                };
                (day, suffix)
            } else {
                (
                    DayRef::Next,
                    parse_rewind(inp, label_only_header_suffix(header_start))?,
                )
            };
            parse_rewind(inp, spaces_ht())?;
            parse_rewind(inp, spaces_ht().then_ignore(line_end()))?;
            let slots = if suffix.has_value() {
                Vec::new()
            } else {
                collect_day_slots(inp)?
            };
            Ok(entry_from_parts(day, suffix, slots, None))
        })();
        if result.is_err() {
            inp.rewind(before);
        }
        Ok(result.map_err(rich_to_parse_error))
    })
}

#[derive(Debug, Clone)]
enum RestItem {
    /// Comment text at this attachment point (`#` lines joined with `\n`).
    Comments(String),
    /// Soft skip with no comment progress (caller detects stuck cursor).
    Skip,
    Entry(SourceScheduleEntry),
    OrphanEvent,
}

/// Full schedule-body parser. Always succeeds at the chumsky layer with
/// `Ok(Result<…>)` so semantic [`ParseError`]s are not lost under secondary
/// expected-token alts (same pattern as [`super::schedule::schedule_parser`]).
pub(crate) fn schedule_body_parser<'src, I>(
) -> impl Parser<'src, I, Result<SourceScheduleBody, ParseError>, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    custom(move |inp| {
        let result = parse_schedule_body_from_input(inp);
        // Chumsky's `.parse()` requires full consumption; semantic errors are
        // carried in `Result`, so drain any unread bytes (same idea as
        // [`super::schedule::parse_schedule_from_input`]).
        while inp.next().is_some() {}
        Ok(result)
    })
}

fn parse_schedule_body_from_input<'src, 'parse, I>(
    inp: &mut InputRef<'src, 'parse, I, PErr<'src, I>>,
) -> Result<SourceScheduleBody, ParseError>
where
    I: Input<'src, Token = u8, Span = SimpleSpan> + ValueInput<'src>,
{
    let mut leading_comment = None;
    loop {
        if parse_rewind(inp, blank_line()).is_ok() {
            continue;
        }
        if let Ok(c) = parse_rewind(inp, comment_line()) {
            append_comment_line(&mut leading_comment, c);
            continue;
        }
        break;
    }

    let records = parse_record_declarations(inp)?;
    loop {
        if parse_rewind(inp, blank_line()).is_ok() {
            continue;
        }
        if let Ok(c) = parse_rewind(inp, comment_line()) {
            append_comment_line(&mut leading_comment, c);
            continue;
        }
        break;
    }

    if inp.peek().is_none() {
        return Ok(SourceScheduleBody {
            leading_comment,
            entries: Vec::new(),
            records,
            trailing_comment: None,
        });
    }

    let like_ev = looks_like_event_line(inp);
    if looks_like_day_header(inp) {
        let first = match inp.parse(calendar_block()) {
            Ok(Ok(entry)) => entry,
            Ok(Err(e)) => return Err(e),
            Err(e) => return Err(rich_to_parse_error(e)),
        };
        let mut entries = vec![first];
        let mut pending_comment = None;
        loop {
            if inp.peek().is_none() {
                break;
            }
            let before_loc = I::cursor_location(inp.cursor().inner());
            match parse_rest_item(inp) {
                Ok(RestItem::Comments(text)) => {
                    append_comment_line(&mut pending_comment, text);
                }
                Ok(RestItem::Skip) => {
                    // No progress with input left: not comment/blank/event/day —
                    // hard-error so leftover junk is not drained into a silent
                    // empty-slots success (e.g. unrecognized indented lines).
                    // Trailing horizontal whitespace at EOF is ignored.
                    if I::cursor_location(inp.cursor().inner()) == before_loc {
                        if inp.peek().is_none() {
                            break;
                        }
                        let ws_before = inp.save();
                        let _ = parse_rewind(inp, spaces_ht());
                        if inp.peek().is_none() {
                            break;
                        }
                        inp.rewind(ws_before);
                        let start = before_loc;
                        let mut line = Vec::new();
                        while let Some(c) = inp.next() {
                            let c: u8 = c;
                            if c == b'\n' {
                                break;
                            }
                            line.push(c);
                        }
                        let end = I::cursor_location(inp.cursor().inner());
                        return Err(rich_to_parse_error(Rich::custom(
                            SimpleSpan::from(start..end),
                            format!(
                                "unrecognized line: `{}`",
                                String::from_utf8_lossy(&line).trim()
                            ),
                        )));
                    }
                }
                Ok(RestItem::Entry(mut entry)) => {
                    entry.leading_comment = core::mem::take(&mut pending_comment);
                    entries.push(entry);
                }
                Ok(RestItem::OrphanEvent) => {
                    let has_header_value =
                        entries.last().is_some_and(|entry| entry.value.is_some());
                    let start = I::cursor_location(inp.cursor().inner());
                    while let Some(c) = inp.next() {
                        let c: u8 = c;
                        if c == b'\n' {
                            break;
                        }
                    }
                    let end = I::cursor_location(inp.cursor().inner());
                    return Err(rich_to_parse_error(Rich::custom(
                        SimpleSpan::from(start..end),
                        if has_header_value {
                            "a day header with a value cannot have day content"
                        } else {
                            "event line must follow a day header"
                        },
                    )));
                }
                Err(e) => return Err(e),
            }
        }
        return Ok(SourceScheduleBody {
            leading_comment,
            entries,
            records,
            trailing_comment: pending_comment,
        });
    }

    if like_ev {
        let start = I::cursor_location(inp.cursor().inner());
        while let Some(c) = inp.next() {
            let c: u8 = c;
            if c == b'\n' {
                break;
            }
        }
        let end = I::cursor_location(inp.cursor().inner());
        return Err(rich_to_parse_error(Rich::custom(
            SimpleSpan::from(start..end),
            "event line must follow a day header",
        )));
    }

    let before_loc = I::cursor_location(inp.cursor().inner());
    match parse_rewind(inp, day_ref_parser()) {
        Ok(day) => {
            let end = I::cursor_location(inp.cursor().inner());
            Err(rich_to_parse_error(Rich::custom(
                SimpleSpan::from(before_loc..end),
                if matches!(day, DayRef::Absolute(_)) {
                    "expected day header suffix"
                } else {
                    "expected a day header"
                },
            )))
        }
        Err(e) => Err(rich_to_parse_error(e)),
    }
}

/// Read the leading `record Name:` blocks. A small line parser is clearer here
/// than composing indentation and nested block combinators with day-content.
fn parse_record_declarations<'src, 'parse, I>(
    inp: &mut InputRef<'src, 'parse, I, PErr<'src, I>>,
) -> Result<Vec<RecordDecl>, ParseError>
where
    I: Input<'src, Token = u8, Span = SimpleSpan> + ValueInput<'src>,
{
    fn line<'src, 'parse, I>(inp: &mut InputRef<'src, 'parse, I, PErr<'src, I>>) -> Option<Vec<u8>>
    where
        I: Input<'src, Token = u8, Span = SimpleSpan> + ValueInput<'src>,
    {
        let mut out = Vec::new();
        loop {
            match inp.next() {
                Some(b'\n') => break,
                Some(b) => out.push(b),
                None if out.is_empty() => return None,
                None => break,
            }
        }
        if out.last() == Some(&b'\r') {
            out.pop();
        }
        Some(out)
    }
    let mut records = Vec::new();
    loop {
        let start = inp.save();
        let Some(raw) = line(inp) else { break };
        let text = String::from_utf8_lossy(&raw).trim().to_string();
        let Some(rest) = text.strip_prefix("record ") else {
            inp.rewind(start);
            break;
        };
        let Some(name) = rest.strip_suffix(':') else {
            return Err(ParseError::Message(
                "record declaration must end with `:`".into(),
            ));
        };
        if !is_label_name(name) || !name.as_bytes()[0].is_ascii_uppercase() {
            return Err(ParseError::Message(
                "record names must start with an uppercase letter".into(),
            ));
        }
        let mut fields = Vec::new();
        loop {
            let field_start = inp.save();
            let Some(raw) = line(inp) else { break };
            if raw.iter().all(u8::is_ascii_whitespace) {
                // Blank lines are allowed between fields and are normalized
                // away by the source formatter.
                continue;
            }
            if raw.iter().skip_while(|b| b.is_ascii_whitespace()).next() == Some(&b'#') {
                if raw.first().is_some_and(u8::is_ascii_whitespace) {
                    // Indented comments are allowed between record fields.
                    continue;
                }
                inp.rewind(field_start);
                break;
            }
            let indent = raw.first().is_some_and(u8::is_ascii_whitespace);
            if !indent {
                inp.rewind(field_start);
                break;
            }
            let field_line = String::from_utf8_lossy(&raw);
            let field_text = field_line.trim();
            let (field_declaration, default_text) = match field_text.split_once('=') {
                Some((declaration, value)) => (declaration.trim(), Some(value.trim())),
                None => (field_text, None),
            };
            let mut parts = field_declaration.split_ascii_whitespace();
            let kind = parts.next().unwrap_or_default();
            let field = parts.next().unwrap_or_default();
            if parts.next().is_some()
                || field.is_empty()
                || !field.as_bytes()[0].is_ascii_lowercase()
                || kind.is_empty()
            {
                return Err(ParseError::Message(format!(
                    "invalid field declaration in record {name}"
                )));
            }
            let default_value = default_text
                .map(|value| {
                    if value.is_empty() {
                        return Err(ParseError::Message(format!(
                            "missing default value for field {name}.{field}"
                        )));
                    }
                    typed_header_value_parser()
                        .parse(value.as_bytes())
                        .into_output()
                        .ok_or_else(|| {
                            ParseError::Message(format!(
                                "invalid default value for field {name}.{field}"
                            ))
                        })
                })
                .transpose()?;
            fields.push(RecordFieldDecl {
                name: field.into(),
                kind: kind.into(),
                default_value,
            });
        }
        if fields.is_empty() {
            return Err(ParseError::Message(format!(
                "record {name} must declare at least one field"
            )));
        }
        records.push(RecordDecl {
            name: name.into(),
            fields,
        });
    }
    Ok(records)
}

fn looks_like_day_header<'src, 'parse, I>(
    inp: &mut InputRef<'src, 'parse, I, PErr<'src, I>>,
) -> bool
where
    I: Input<'src, Token = u8, Span = SimpleSpan> + ValueInput<'src>,
{
    let before = inp.save();
    let ok = match inp.next() {
        Some(b'*') => true, // Recognized only so the parser can reject it clearly.
        Some(c) => (c as u8).is_ascii_alphabetic() || c == b'_',
        None => false,
    };
    inp.rewind(before);
    ok
}

fn parse_rest_item<'src, 'parse, I>(
    inp: &mut InputRef<'src, 'parse, I, PErr<'src, I>>,
) -> Result<RestItem, ParseError>
where
    I: Input<'src, Token = u8, Span = SimpleSpan> + ValueInput<'src>,
{
    // Drop blanks; gather `#` lines into one comment (`\n`-joined).
    let mut comment = None;
    loop {
        if parse_rewind(inp, blank_line()).is_ok() {
            continue;
        }
        if let Ok(c) = parse_rewind(inp, comment_line()) {
            append_comment_line(&mut comment, c);
            continue;
        }
        break;
    }
    if let Some(text) = comment {
        return Ok(RestItem::Comments(text));
    }
    if looks_like_event_line(inp) {
        return Ok(RestItem::OrphanEvent);
    }
    if !looks_like_day_header(inp) {
        return Ok(RestItem::Skip); // soft: caller sees no progress / end
    }
    match inp.parse(calendar_block()) {
        Ok(Ok(entry)) => Ok(RestItem::Entry(entry)),
        Ok(Err(e)) => Err(e),
        Err(e) => Err(rich_to_parse_error(e)),
    }
}

/// Nest the body parser on a mid-stream [`InputRef`] (e.g. after `---` in
/// [`super::schedule`]).
pub(crate) fn parse_body_from_input<'src, 'parse, I>(
    inp: &mut InputRef<'src, 'parse, I, PErr<'src, I>>,
) -> Result<SourceScheduleBody, ParseError>
where
    I: Input<'src, Token = u8, Span = SimpleSpan> + ValueInput<'src>,
{
    match inp.parse(schedule_body_parser()) {
        Ok(result) => result,
        Err(e) => Err(rich_to_parse_error(e)),
    }
}

/// Parse a schedule body from a chumsky `Input` (may be `&[u8]`, or — for
/// [`crate::AstNode::from_reader`] — chumsky's own lazily-buffered
/// `IoInput<R>`). See [`crate::SourceScheduleBody`] for the grammar.
pub fn parse_schedule_body<'src, I>(input: I) -> Result<SourceScheduleBody, ParseError>
where
    I: Input<'src, Token = u8, Span = SimpleSpan> + ValueInput<'src>,
{
    schedule_body_parser()
        .parse(input)
        .into_output()
        .unwrap_or_else(|| Err(ParseError::Internal))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_lines_between_record_fields_parse() {
        let source =
            "name: Records\n---\nrecord Point:\n  U7 x\n\n  \n  U7 y\n\nMon 13 Apr 1970 Start:\n  halt\n";
        let body = parse_schedule_body(source.split_once("---\n").unwrap().1.as_bytes()).unwrap();
        assert_eq!(body.records.len(), 1);
        assert_eq!(body.records[0].fields.len(), 2);
        assert_eq!(body.records[0].fields[0].name, "x");
        assert_eq!(body.records[0].fields[1].name, "y");
        assert_eq!(body.entries.len(), 1);

        let formatted = crate::dump::format_schedule(source).unwrap();
        assert!(formatted.contains("record Point:\n  U7 x\n  U7 y\n"));
        assert!(!formatted.contains("U7 x\n\n"));
    }

    #[test]
    fn parses_tiny_body() {
        let body = parse_schedule_body("Mon 13 Apr 1970:\n  09:00 halt\n".as_bytes()).unwrap();
        assert_eq!(body.entries.len(), 1);
        assert_eq!(
            body.entries[0].slots[0].instruction,
            Instruction::Halt { cond: None }
        );
        assert_eq!(body.entries[0].slots[0].hour, Some(0));
        assert_eq!(body.entries[0].slots[0].raw, "halt");
    }

    #[test]
    fn parses_event_line_without_time() {
        let body = parse_schedule_body("Mon 13 Apr 1970:\n  halt\n  return\n".as_bytes()).unwrap();
        assert_eq!(body.entries[0].slots.len(), 2);
        assert_eq!(body.entries[0].slots[0].hour, None);
        assert_eq!(body.entries[0].slots[0].raw, "halt");
        assert_eq!(body.entries[0].slots[1].hour, None);
        assert_eq!(body.entries[0].slots[1].raw, "return");
        assert_eq!(
            crate::assign_slot_hours(&body.entries[0].slots).unwrap(),
            vec![0, 1]
        );
    }

    #[test]
    fn omitted_time_then_explicit_does_not_reuse_inferred_hour() {
        let body =
            parse_schedule_body("Mon 13 Apr 1970:\n  halt\n  09:00 return\n".as_bytes()).unwrap();
        assert_eq!(body.entries[0].slots[0].hour, None);
        assert_eq!(body.entries[0].slots[1].hour, Some(0));
        assert_eq!(
            crate::assign_slot_positions(&body.entries[0].slots).unwrap(),
            vec![(0, 0), (1, 0)]
        );
    }

    #[test]
    fn explicit_time_then_omitted_continues_after_explicit() {
        let body =
            parse_schedule_body("Mon 13 Apr 1970:\n  halt\n  11:00 return\n  halt\n".as_bytes())
                .unwrap();
        assert_eq!(
            crate::assign_slot_positions(&body.entries[0].slots).unwrap(),
            vec![(0, 0), (0, 2), (0, 3)]
        );

        let body =
            parse_schedule_body("Mon 13 Apr 1970:\n  11:00 halt\n  return\n".as_bytes()).unwrap();
        assert_eq!(
            crate::assign_slot_positions(&body.entries[0].slots).unwrap(),
            vec![(0, 2), (0, 3)]
        );
    }

    #[test]
    fn omitted_time_events_stop_before_next_day_header() {
        let body =
            parse_schedule_body("Mon 13 Apr 1970:\n  halt\nNext:\n  return\n".as_bytes()).unwrap();
        assert_eq!(body.entries.len(), 2);
        assert_eq!(body.entries[0].slots.len(), 1);
        assert_eq!(body.entries[1].slots.len(), 1);
        assert_eq!(body.entries[0].slots[0].hour, None);
        assert_eq!(body.entries[1].slots[0].hour, None);
    }

    #[test]
    fn parses_day_header_byte() {
        let body = parse_schedule_body("Mon 13 Apr 1970 u7 Value = 65".as_bytes()).unwrap();
        assert!(matches!(&body.entries[0].value, Some(HeaderValue::U14(65))));
    }

    #[test]
    fn parses_day_header_bool_and_times_mask_values() {
        let body = parse_schedule_body("Mon 13 Apr 1970 bool Value = true".as_bytes()).unwrap();
        assert_eq!(body.entries[0].value, Some(HeaderValue::Bool(true)));

        let body = parse_schedule_body("Mon 13 Apr 1970 u7 Value = 9am, 11am".as_bytes()).unwrap();
        assert_eq!(body.entries[0].value, Some(HeaderValue::U7(0b0000_0101)));
    }

    #[test]
    fn parses_day_header_triple_quoted_string_value() {
        let body = parse_schedule_body(
            "Mon 13 Apr 1970 char[32] Value = \"\"\"a \"quoted\" word\"\"\"".as_bytes(),
        )
        .unwrap();
        assert_eq!(
            body.entries[0].value,
            Some(HeaderValue::String("a \"quoted\" word".into()))
        );
    }

    #[test]
    fn rejects_authored_label_span_tokens() {
        assert!(
            parse_schedule_body("Mon 13 Apr 1970 Msg 4d = 0".as_bytes()).is_err(),
            "Nd after label name must be rejected"
        );
        let peeled = peel_label_name("  Project 2w 3d  ");
        assert_eq!(peeled.name, "Project");
        assert!(peeled.had_authored_span);
        assert!(!peel_label_name("Math 2D").had_authored_span);
    }

    #[test]
    fn no_trailing_newline_still_parses_the_last_line() {
        let body = parse_schedule_body("Mon 13 Apr 1970:\n  09:00 halt".as_bytes()).unwrap();
        assert_eq!(
            body.entries[0].slots[0].instruction,
            Instruction::Halt { cond: None }
        );
    }

    #[test]
    fn crlf_line_endings_are_tolerated() {
        let body = parse_schedule_body("Mon 13 Apr 1970:\r\n  09:00 halt\r\n".as_bytes()).unwrap();
        assert_eq!(
            body.entries[0].slots[0].instruction,
            Instruction::Halt { cond: None }
        );
    }

    #[test]
    fn non_instruction_event_lines_are_rejected() {
        let lf = "Mon 13 Jul 2026:\n  09:00 Meeting A\n  10:00 Meeting B\n";
        let crlf = "Mon 13 Jul 2026\r\n  09:00 Meeting A\r\n  10:00 Meeting B\r\n";
        for src in [lf, crlf] {
            assert!(parse_schedule_body(src.as_bytes()).is_err(), "src={src:?}");
        }
    }

    #[test]
    fn consecutive_blank_lines_are_skipped() {
        let body = parse_schedule_body("Mon 13 Apr 1970:\n\n\n  09:00 halt\n".as_bytes()).unwrap();
        assert_eq!(
            body.entries[0].slots[0].instruction,
            Instruction::Halt { cond: None }
        );
    }

    #[test]
    fn newline_only_input_is_an_empty_body() {
        assert_eq!(
            parse_schedule_body(b"\n".as_slice()).unwrap().entries.len(),
            0
        );
    }

    #[test]
    fn empty_input_is_an_empty_body() {
        assert_eq!(
            parse_schedule_body(b"".as_slice()).unwrap().entries.len(),
            0
        );
    }

    #[test]
    fn unterminated_triple_quote_reports_the_header_line_not_the_last_continuation_line() {
        let src = "Mon 13 Apr 1970 char[32] Greet = \"\"\"line one\nline two\nline three\n";
        let err = parse_schedule_body(src.as_bytes()).unwrap_err();
        let ParseError::Chumsky(rich) = err else {
            panic!("expected a Chumsky error, got: {err:?}");
        };
        let span = rich.span().into_range();
        assert_eq!(span.start, 0);
        assert!(
            span.end <= src.find('\n').unwrap() + 1,
            "must report the header's own line, not the last continuation line read"
        );
        assert!(rich
            .to_string()
            .contains("unterminated triple-quoted string"));
    }

    #[test]
    fn bad_book_argument_uses_argument_hint() {
        let src = "Mon 13 Apr 1970:\n  09:00 book !!!\n";
        let err = parse_schedule_body(src.as_bytes()).unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("invalid book argument"),
            "expected book argument hint, got: {msg}"
        );
        assert!(
            msg.contains("address") || msg.contains("expected"),
            "expected book forms blurb, got: {msg}"
        );
    }

    #[test]
    fn unrecognized_instruction_is_not_swallowed_by_trailing_input() {
        let src = "Mon 13 Apr 1970:\n  09:00 prient 9am, 3pm\n  10:00 halt\n";
        let err = parse_schedule_body(src.as_bytes()).unwrap_err();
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
            snippet.contains("prient") || src[span.start..].starts_with("prient"),
            "span should point at the bad instruction, got {:?}: {:?}",
            span,
            snippet
        );
        assert!(
            !rich.to_string().is_empty(),
            "expected a concrete instruction error"
        );
    }

    #[test]
    fn indented_comment_before_bad_instruction_is_not_swallowed() {
        // Regression: indented `#` was not a comment-line, so slot collection
        // stopped and the body drain silently yielded an empty-slots day.
        let src = "Mon 13 Apr 1970:\n  # note\n  09:00 prient 9am, 3pm\n";
        let err = parse_schedule_body(src.as_bytes()).unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("prient") || msg.contains("unrecognized instruction"),
            "expected instruction error, got: {msg}"
        );
    }

    #[test]
    fn indented_comments_between_events_parse() {
        let body = parse_schedule_body(
            "Mon 13 Apr 1970:\n  # first\n  09:00 halt\n  # second\n  10:00 halt\n".as_bytes(),
        )
        .unwrap();
        assert_eq!(body.entries[0].slots.len(), 2);
        assert_eq!(
            body.entries[0].slots[0].leading_comment,
            Some("first".to_string())
        );
        assert_eq!(
            body.entries[0].slots[1].leading_comment,
            Some("second".to_string())
        );
    }

    #[test]
    fn trailing_comment_after_last_event_stays_on_body() {
        let body =
            parse_schedule_body("Mon 13 Apr 1970:\n  09:00 halt\n  # after\n".as_bytes()).unwrap();
        assert!(body.entries[0].trailing_comment.is_none());
        assert_eq!(body.trailing_comment, Some("after".to_string()));
    }

    #[test]
    fn blank_lines_between_comments_are_still_dropped() {
        let body =
            parse_schedule_body("# a\n\n# b\nMon 13 Apr 1970:\n  09:00 halt\n".as_bytes()).unwrap();
        assert_eq!(body.leading_comment, Some("a\nb".to_string()));
    }

    #[test]
    fn successive_comments_merge_with_newlines() {
        let body = parse_schedule_body(
            "# a\n# b\nMon 13 Apr 1970:\n  # c\n  # d\n  09:00 halt\n# e\n# f\n".as_bytes(),
        )
        .unwrap();
        assert_eq!(body.leading_comment, Some("a\nb".to_string()));
        assert_eq!(
            body.entries[0].slots[0].leading_comment,
            Some("c\nd".to_string())
        );
        assert_eq!(body.trailing_comment, Some("e\nf".to_string()));
    }

    #[test]
    fn malformed_event_time_is_chumsky_not_unrecognized_line() {
        let src = "Mon 13 Apr 1970:\n  0a:00 halt\n";
        let err = parse_schedule_body(src.as_bytes()).unwrap_err();
        let msg = err.to_string();
        assert!(
            !msg.contains("unrecognized line"),
            "expected a time parse error, got: {msg}"
        );
        let ParseError::Chumsky(rich) = err else {
            panic!("expected Chumsky, got: {err:?}");
        };
        let span = rich.span().into_range();
        let snippet = &src[span.clone()];
        assert!(
            snippet.contains('a') || snippet.contains("0a"),
            "span should cover the bad time, got {:?} {:?}",
            span,
            snippet
        );
    }

    #[test]
    fn indented_comment_before_bad_time_is_not_swallowed() {
        let src = "Mon 13 Apr 1970:\n  # note\n  0a:00 halt\n";
        let err = parse_schedule_body(src.as_bytes()).unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("0a") || msg.contains("invalid event time"),
            "expected time error, got: {msg}"
        );
    }

    #[test]
    fn star_as_first_header_is_a_grammar_error() {
        let err = parse_schedule_body("*\n  09:00 halt\n".as_bytes()).unwrap_err();
        assert!(!err.to_string().is_empty(), "got: {err}");
    }

    #[test]
    fn weekday_only_header_is_rejected() {
        let err = parse_schedule_body("Mon\n  09:00 halt\n".as_bytes()).unwrap_err();
        assert!(!err.to_string().is_empty());
    }

    #[test]
    fn label_only_header_after_absolute_parses() {
        let body =
            parse_schedule_body("Mon 13 Apr 1970:\n  09:00 halt\nNext:\n  11:00 halt\n".as_bytes())
                .unwrap();
        assert!(matches!(body.entries[1].day, DayRef::Next));
    }

    #[test]
    fn blank_lines_between_date_and_header_label_parse() {
        let body =
            parse_schedule_body("Mon 13 Apr 1970\n\n  \nStart:\n  halt\n".as_bytes()).unwrap();
        assert_eq!(body.entries.len(), 1);
        assert_eq!(body.entries[0].label.as_deref(), Some("Start"));
        assert!(matches!(body.entries[0].day, DayRef::Absolute(_)));
        assert_eq!(body.entries[0].slots.len(), 1);
    }

    #[test]
    fn header_value_cannot_have_day_content() {
        let err = parse_schedule_body("Mon 13 Apr 1970 u14 Count = 0\n  on Count\n".as_bytes())
            .unwrap_err();
        assert!(err.to_string().contains("cannot have day content"));
    }

    #[test]
    fn schedule_directive_is_rejected_as_invalid_label() {
        let err =
            parse_schedule_body("Mon 13 Apr 1970 schedule heading:\n".as_bytes()).unwrap_err();
        assert!(
            err.to_string().contains("invalid label name") || err.to_string().contains("expected"),
            "got: {err}"
        );
    }

    #[test]
    fn star_schedule_as_first_is_a_grammar_error() {
        let err = parse_schedule_body("*: schedule heading\n".as_bytes()).unwrap_err();
        assert!(!err.to_string().is_empty(), "got: {err}");
    }

    #[test]
    fn leading_event_is_a_grammar_error() {
        let err = parse_schedule_body("  09:00 halt\n".as_bytes()).unwrap_err();
        assert!(
            err.to_string()
                .contains("event line must follow a day header"),
            "got: {err}"
        );
    }

    #[test]
    fn two_word_instruction_is_not_mistaken_for_a_typed_header() {
        let body =
            parse_schedule_body("Mon 01 Jan 2024:\nBoot:\n  on DrwPlt\n  book 1\n".as_bytes())
                .unwrap();
        assert_eq!(body.entries.len(), 2);
        assert_eq!(body.entries[1].slots.len(), 2);
    }
}

#[cfg(test)]
mod data_label_tests {
    use crate::SourceScheduleBody;

    #[test]
    fn initialized_label_only_headers_select_core_data() {
        for header in ["Count:"] {
            let body: SourceScheduleBody = format!("Mon 01 Jan 2024 {header}\n").parse().unwrap();
            assert!(!body.entries[0].is_data());
        }
        assert!("Mon 01 Jan 2024 const Count:\n"
            .parse::<SourceScheduleBody>()
            .is_err());
        for header in ["u7 Count = 3", "u14 Count = 0"] {
            let body: SourceScheduleBody = format!("Mon 01 Jan 2024 {header}\n").parse().unwrap();
            assert!(!body.entries[0].is_data());
            assert!(body.entries[0].declared_kind.is_some());
            let body: SourceScheduleBody = format!("{header}\n").parse().unwrap();
            assert!(body.entries[0].is_data());
        }
        for header in ["= 3", "Count = 0u14"] {
            assert!(format!("Mon 01 Jan 2024 {header}\n")
                .parse::<SourceScheduleBody>()
                .is_err());
        }
        for modifier in ["data", "low data", "data low", "low low"] {
            assert!(
                format!("Mon 01 Jan 2024 {modifier} Count = 0u14\n")
                    .parse::<SourceScheduleBody>()
                    .is_err(),
                "{modifier}"
            );
        }
    }
}
