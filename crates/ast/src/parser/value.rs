//! Value and comparison expression parsing.

use nineto5_core::std::format;
use nineto5_core::std::string::String;
use nineto5_core::std::vec::Vec;
use nineto5_core::working_hour_index;
use nineto5_core::{f14, i14};

use chumsky::input::{Input, ValueInput};
use chumsky::prelude::*;

use crate::{
    CompareOp, HeaderRecordField, HeaderValue, IdOfTarget, IntRadix, TimeOfDay, ValueExpr,
};

use super::book_encoding::{parse_byte_literal, IntLimits};

use super::time::time_parser;
use super::util::{comma, keyword, ws_opt, PErr};

/// Parse a value expression (see [`ValueExpr`]). Mirrors [`super::address::parse_address`].
pub fn parse_value<'src, I>(input: I) -> Option<ValueExpr>
where
    I: Input<'src, Token = u8, Span = SimpleSpan> + ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    value_parser().parse(input).into_output()
}

/// Parse an integer / bool / char / time-list literal as a [`ValueExpr`] atom.
pub fn parse_int_literal<'src, I>(input: I) -> Option<ValueExpr>
where
    I: Input<'src, Token = u8, Span = SimpleSpan> + ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    int_lit_parser().parse(input).into_output()
}

/// Parse a day-header `= header-value` value (see [`HeaderValue`]) standalone.
pub fn parse_header_value<'src, I>(input: I) -> Option<HeaderValue>
where
    I: Input<'src, Token = u8, Span = SimpleSpan> + ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    header_value_parser().parse(input).into_output()
}

fn mask_of_times(times: &[TimeOfDay]) -> u8 {
    let mut mask: u32 = 0;
    for &t in times {
        if let Some(index) = working_hour_index(t) {
            mask |= 1 << index;
        }
    }
    mask as u8
}

/// Shared `0x`/`0b`/decimal digit-body parser for integer
/// literals — must start with a digit so bare words like `friday` fail.
fn digit_body_parser<'src, I>(
    hex_max: usize,
    bin_max: usize,
) -> impl Parser<'src, I, (IntRadix, String), PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    choice((
        just(b'0')
            .then(one_of(b"xX".as_slice()))
            .then(
                any()
                    .filter(|c: &u8| c.is_ascii_hexdigit())
                    .repeated()
                    .at_least(1)
                    .at_most(hex_max)
                    .collect::<Vec<u8>>()
                    .map(|bytes| {
                        String::from_utf8(bytes).expect("ascii-filtered by is_ascii_hexdigit")
                    }),
            )
            .map(|((z, p), digits)| (IntRadix::Hex, format!("{}{}{digits}", z as char, p as char))),
        just(b'0')
            .then(one_of(b"bB".as_slice()))
            .then(
                any()
                    .filter(|c: &u8| c.is_ascii_hexdigit())
                    .repeated()
                    .at_least(1)
                    .at_most(bin_max)
                    .collect::<Vec<u8>>()
                    .map(|bytes| {
                        String::from_utf8(bytes).expect("ascii-filtered by is_ascii_hexdigit")
                    }),
            )
            .map(|((z, p), digits)| {
                (
                    IntRadix::Binary,
                    format!("{}{}{digits}", z as char, p as char),
                )
            }),
        any()
            .filter(|c: &u8| c.is_ascii_digit())
            .repeated()
            .at_least(1)
            .collect::<Vec<u8>>()
            .map(|bytes| {
                (
                    IntRadix::Decimal,
                    String::from_utf8(bytes).expect("ascii-filtered by is_ascii_digit"),
                )
            }),
    ))
}

fn times_mask_parser<'src, I>() -> impl Parser<'src, I, u8, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    time_parser()
        .try_map(|t, span| {
            if working_hour_index(t).is_none() {
                Err(Rich::custom(
                    span,
                    format!("a time list must use 9am–11am or 1pm–4pm (12pm is lunch): \"{t}\""),
                ))
            } else {
                Ok(t)
            }
        })
        .separated_by(comma())
        .at_least(1)
        .at_most(7)
        .collect::<Vec<_>>()
        .map(|times| mask_of_times(&times))
}

fn char_lit_parser<'src, I>() -> impl Parser<'src, I, u8, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    let hex_digit = any().filter(|byte: &u8| byte.is_ascii_hexdigit());
    let hex_escape = just(b'x')
        .ignore_then(hex_digit.clone().then(hex_digit))
        .map(|(high, low)| (hex_nibble(high) << 4) | hex_nibble(low));
    let escaped = just(b'\\').ignore_then(
        just(b'n')
            .to(b'\n')
            .or(just(b'r').to(b'\r'))
            .or(just(b't').to(b'\t'))
            .or(just(b'0').to(0))
            .or(just(b'\\').to(b'\\'))
            .or(just(b'\'').to(b'\''))
            .or(hex_escape),
    );
    let literal = any().filter(|byte: &u8| !matches!(*byte, b'\'' | b'\\' | b'\n' | b'\r'));
    just(b'\'')
        .ignore_then(escaped.or(literal))
        .try_map(|byte, span| {
            if byte <= 0x7f {
                Ok(byte)
            } else {
                Err(Rich::custom(
                    span,
                    "character literals must fit in one 7-bit cell",
                ))
            }
        })
        .then_ignore(just(b'\''))
}

fn hex_nibble(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte - b'0',
        b'a'..=b'f' => byte - b'a' + 10,
        b'A'..=b'F' => byte - b'A' + 10,
        _ => unreachable!("hex_digit parser only yields hexadecimal digits"),
    }
}

/// `byte-digits` — unsigned hex/bin/decimal body (no leading sign).
/// Used for the unsigned digit body of integer literals.
pub(crate) fn byte_digits_parser<'src, I>() -> impl Parser<'src, I, ValueExpr, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    // Unsuffixed integer literals are unsigned seven-bit values.
    digit_body_parser(4, 14).try_map(|(_radix, text), span| {
        let Some(value) = parse_byte_literal(&text) else {
            return Err(Rich::custom(span, "invalid integer literal"));
        };
        let lims = IntLimits { min: 0, max: 0x7f };
        if value < lims.min || value > lims.max {
            return Err(Rich::custom(
                span,
                format!(
                    "integer {value} out of range for unsigned int ({}..{})",
                    lims.min, lims.max
                ),
            ));
        }
        Ok(ValueExpr::Int(value as u16 & nineto5_core::U14_MAX))
    })
}

/// Instruction `value`: char/bool/comma-time-list/numeric literal. Numeric
/// immediates use the full 14-bit operand width: signs select i14, an unsigned
/// token selects u14, and decimal fractions select F14.
pub(crate) fn byte_lit_parser<'src, I>() -> impl Parser<'src, I, ValueExpr, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    let bool_lit =
        choice((keyword("true").to(true), keyword("false").to(false))).map(ValueExpr::Bool);

    let times_mask = times_mask_parser().map(|mask| ValueExpr::Int(u16::from(mask)));

    let char_lit = char_lit_parser().map(|value| ValueExpr::Char(value & nineto5_core::U7_MAX));

    let body = digit_body_parser(4, 14);
    let sign = just(b'+').or(just(b'-'));
    let signed = sign
        .clone()
        .then(body.clone())
        .try_map(|(sign, (_radix, text)), span| {
            let literal = if sign == b'-' {
                format!("-{text}")
            } else {
                text
            };
            let value = parse_byte_literal(&literal)
                .filter(|value| (-0x2000..=0x1fff).contains(value))
                .ok_or_else(|| {
                    Rich::custom(span, "signed immediate must fit in i14 (-8192..8191)")
                })?;
            Ok(ValueExpr::SignedInt(
                i14::try_from(value as i16).expect("range was checked above"),
            ))
        });
    let unsigned = body.try_map(|(_radix, text), span| {
        let value = parse_byte_literal(&text)
            .filter(|value| (0..=0x3fff).contains(value))
            .ok_or_else(|| Rich::custom(span, "unsigned immediate must fit in u14 (0..16383)"))?;
        Ok(ValueExpr::Int(value as u16 & nineto5_core::U14_MAX))
    });

    let decimal_digits = any()
        .filter(|c: &u8| c.is_ascii_digit())
        .repeated()
        .at_least(1)
        .collect::<Vec<u8>>()
        .map(|bytes| String::from_utf8(bytes).expect("ascii-filtered"));
    let float_body = decimal_digits
        .clone()
        .then(just(b'.').ignore_then(decimal_digits))
        .map(|(whole, fraction)| format!("{whole}.{fraction}"));
    let float = sign
        .or_not()
        .then(float_body)
        .try_map(|(sign, body), span| {
            let text = if sign == Some(b'-') {
                format!("-{body}")
            } else {
                body
            };
            let value = text
                .parse::<f32>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| Rich::custom(span, "invalid floating-point literal"))?;
            Ok(ValueExpr::Float(f14::from(value)))
        });

    choice((bool_lit, char_lit, times_mask, float, signed, unsigned))
}

/// Parse a syscall name without resolving it. SCK owns name-to-ID mapping.
pub(crate) fn syscall_parser<'src, I>() -> impl Parser<'src, I, String, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    custom(move |inp| {
        let start = I::cursor_location(inp.cursor().inner());
        let before = inp.save();
        let mut name = Vec::new();
        loop {
            let token = inp.save();
            match inp.next() {
                Some(byte) => {
                    let byte = byte as u8;
                    if byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-' {
                        name.push(byte);
                    } else {
                        inp.rewind(token);
                        break;
                    }
                }
                None => break,
            }
        }
        let end = I::cursor_location(inp.cursor().inner());
        if name.is_empty() || !name[0].is_ascii_lowercase() {
            inp.rewind(before);
            Err(Rich::custom(
                SimpleSpan::from(start..end.max(start + 1)),
                "expected syscall name",
            ))
        } else {
            Ok(String::from_utf8_lossy(&name).into_owned())
        }
    })
    .labelled("syscall")
}

/// Alias for [`byte_lit_parser`] (instruction `value` atoms).
pub(crate) fn int_lit_parser<'src, I>() -> impl Parser<'src, I, ValueExpr, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    byte_lit_parser()
}

/// A day-header string value: `"""..."""` or plain `"..."`.
fn quoted_string_parser<'src, I>() -> impl Parser<'src, I, String, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    let triple = just(b"\"\"\"".as_slice())
        .ignore_then(
            any()
                .and_is(just(b"\"\"\"".as_slice()).not())
                .repeated()
                .collect::<Vec<u8>>(),
        )
        .then_ignore(just(b"\"\"\"".as_slice()));

    let single = just(b'"')
        .ignore_then(none_of(b'"').repeated().collect::<Vec<u8>>())
        .then_ignore(just(b'"'));

    choice((triple, single)).map(|bytes| {
        String::from_utf8(bytes)
            .unwrap_or_else(|e| String::from_utf8_lossy(&e.into_bytes()).into_owned())
    })
}

#[derive(Clone, Copy)]
enum HeaderIntSuffix {
    U7,
    I7,
    U14,
    I14,
}

impl HeaderIntSuffix {
    fn as_str(self) -> &'static str {
        match self {
            Self::U7 => "u7",
            Self::I7 => "i7",
            Self::U14 => "u14",
            Self::I14 => "i14",
        }
    }

    fn byte_count(self) -> usize {
        match self {
            Self::U7 | Self::I7 => 1,
            Self::U14 | Self::I14 => 2,
        }
    }

    fn bit_count(self) -> u32 {
        (self.byte_count() * 7) as u32
    }

    fn is_signed(self) -> bool {
        matches!(self, Self::I7 | Self::I14)
    }
}

fn header_int_finish<'a>(
    signed_token: bool,
    negative: bool,
    digits: &str,
    suffix: Option<HeaderIntSuffix>,
    span: SimpleSpan,
) -> Result<HeaderValue, Rich<'a, u8, SimpleSpan>> {
    let lit = if negative {
        format!("-{digits}")
    } else {
        digits.to_string()
    };
    let Some(value) = parse_byte_literal(&lit) else {
        return Err(Rich::custom(span, "invalid header integer literal"));
    };

    let kind = match suffix {
        Some(s) => s,
        None if signed_token => HeaderIntSuffix::I14,
        None => HeaderIntSuffix::U14,
    };

    if !kind.is_signed() && negative {
        return Err(Rich::custom(
            span,
            "unsigned header integer cannot be negative",
        ));
    }

    let bits = kind.bit_count();
    let lims = if kind.is_signed() {
        IntLimits {
            min: -(1_i64 << (bits - 1)),
            max: (1_i64 << (bits - 1)) - 1,
        }
    } else {
        IntLimits {
            min: 0,
            max: (1_i64 << bits) - 1,
        }
    };
    if value < lims.min || value > lims.max {
        return Err(Rich::custom(
            span,
            format!(
                "integer {value} out of range for {} ({}..{})",
                kind.as_str(),
                lims.min,
                lims.max
            ),
        ));
    }

    Ok(match kind {
        HeaderIntSuffix::U7 => HeaderValue::U7(value as u8),
        HeaderIntSuffix::I7 => HeaderValue::I7(value as i8),
        HeaderIntSuffix::U14 => HeaderValue::U14(value as u16),
        HeaderIntSuffix::I14 => HeaderValue::I14(value as i16),
    })
}

/// Day-header numeric / char / time-list atoms ([`HeaderValue`]).
///
/// Integers may have a width suffix; decimal floats infer F14 and may include
/// the legacy `f14` suffix when no declaration type is available.
fn header_value_byte_parser_with_suffix<'src, I>(
    allow_suffix: bool,
) -> impl Parser<'src, I, HeaderValue, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    let times_mask = times_mask_parser().map(HeaderValue::U7);
    let char_lit = char_lit_parser().map(HeaderValue::Char);
    // Allow up to 14-bit digit bodies; range is enforced per suffix.
    let body = digit_body_parser(4, 14);

    let decimal_digits = any()
        .filter(|c: &u8| c.is_ascii_digit())
        .repeated()
        .at_least(1)
        .collect::<Vec<u8>>()
        .map(|bytes| String::from_utf8(bytes).expect("ascii-filtered"));
    let float_body = decimal_digits
        .clone()
        .then(just(b'.').ignore_then(decimal_digits))
        .map(|(whole, fraction)| format!("{whole}.{fraction}"));
    let float = just(b'+')
        .or(just(b'-'))
        .or_not()
        .then(float_body)
        .then(keyword("f14").or_not())
        .try_map(move |((sign, body), suffix), span| {
            if suffix.is_some() && !allow_suffix {
                return Err(Rich::custom(
                    span,
                    "initializer type is declared before the label",
                ));
            }
            let literal = if sign == Some(b'-') {
                format!("-{body}")
            } else {
                body
            };
            let value = literal
                .parse::<f32>()
                .ok()
                .filter(|value| value.is_finite())
                .ok_or_else(|| Rich::custom(span, "invalid f14 header literal"))?;
            Ok(HeaderValue::F14(value))
        });

    let suffix = choice((
        keyword("u14").to(HeaderIntSuffix::U14),
        keyword("i14").to(HeaderIntSuffix::I14),
        keyword("u7").to(HeaderIntSuffix::U7),
        keyword("i7").to(HeaderIntSuffix::I7),
    ))
    .or_not()
    .try_map(move |suffix, span| {
        if suffix.is_some() && !allow_suffix {
            Err(Rich::custom(
                span,
                "initializer type is declared before the label",
            ))
        } else {
            Ok(suffix)
        }
    });

    let signed = just(b'+')
        .or(just(b'-'))
        .then(body.clone())
        .then(suffix.clone())
        .try_map(|((sign, (_radix, text)), suf), span| {
            header_int_finish(true, sign == b'-', &text, suf, span)
        });

    let unsigned = body
        .then(suffix)
        .try_map(|((_radix, text), suf), span| header_int_finish(false, false, &text, suf, span));

    choice((char_lit, times_mask, float, signed, unsigned))
}

/// A day-header's `= header-value` suffix.
pub(crate) fn header_value_parser<'src, I>(
) -> impl Parser<'src, I, HeaderValue, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    header_value_parser_with_suffix(true)
}

pub(crate) fn typed_header_value_parser<'src, I>(
) -> impl Parser<'src, I, HeaderValue, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    header_value_parser_with_suffix(false)
}

fn header_value_parser_with_suffix<'src, I>(
    allow_suffix: bool,
) -> impl Parser<'src, I, HeaderValue, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    recursive(|header_value| {
        let ws = crate::parser::util::ws_opt();
        let bool_lit =
            choice((keyword("true").to(true), keyword("false").to(false))).map(HeaderValue::Bool);

        let array_value =
            header_value_byte_parser_with_suffix(allow_suffix).try_map(|value, span| match value {
                HeaderValue::U7(_)
                | HeaderValue::I7(_)
                | HeaderValue::U14(_)
                | HeaderValue::I14(_) => Ok(value),
                _ => Err(Rich::custom(span, "array element must be an integer")),
            });
        let array_len = any()
            .filter(|c: &u8| c.is_ascii_digit())
            .repeated()
            .at_least(1)
            .collect::<Vec<u8>>()
            .try_map(|bytes, span| {
                let text = String::from_utf8(bytes).expect("ascii-filtered");
                text.parse::<u32>()
                    .map_err(|_| Rich::custom(span, "array length is too large"))
            });
        let array_list = just(b'[')
            .ignore_then(ws.clone())
            .ignore_then(
                array_value
                    .clone()
                    .separated_by(comma())
                    .at_least(1)
                    .collect::<Vec<_>>()
                    .try_map(|values, span| {
                        let kind = array_element_kind(&values[0]);
                        if values.iter().any(|value| array_element_kind(value) != kind) {
                            return Err(Rich::custom(
                                span,
                                "array list elements must all have the same integer type",
                            ));
                        }
                        Ok(HeaderValue::ArrayValues(values))
                    }),
            )
            .then_ignore(ws.clone())
            .then_ignore(just(b']'));
        let array_repeat = just(b'[')
            .ignore_then(ws.clone())
            .ignore_then(array_value)
            .then_ignore(ws.clone())
            .then_ignore(just(b';'))
            .then_ignore(ws.clone())
            .then(array_len)
            .then_ignore(ws.clone())
            .then_ignore(just(b']'))
            .map(|(value, len)| HeaderValue::Array {
                value: Box::new(value),
                len,
            });

        let record_name = any()
            .filter(|c: &u8| c.is_ascii_uppercase())
            .then(
                any()
                    .filter(|c: &u8| c.is_ascii_alphanumeric() || *c == b'_')
                    .repeated()
                    .collect::<Vec<u8>>(),
            )
            .map(|(first, mut tail)| {
                tail.insert(0, first);
                String::from_utf8(tail).expect("ascii record name")
            });
        let record_field_name = any()
            .filter(|c: &u8| c.is_ascii_lowercase())
            .then(
                any()
                    .filter(|c: &u8| c.is_ascii_alphanumeric() || *c == b'_')
                    .repeated()
                    .collect::<Vec<u8>>(),
            )
            .map(|(first, mut tail)| {
                tail.insert(0, first);
                String::from_utf8(tail).expect("ascii field name")
            });
        let named_field = record_field_name
            .clone()
            .then_ignore(ws.clone())
            .then_ignore(just(b'='))
            .then_ignore(ws.clone())
            .then(header_value.clone())
            .map(|(name, value)| HeaderRecordField {
                name: Some(name),
                value,
            });
        let positional_field = header_value
            .clone()
            .map(|value| HeaderRecordField { name: None, value });
        let initializer = record_name
            .then_ignore(ws.clone())
            .then_ignore(just(b'('))
            .then_ignore(ws.clone())
            .then(
                choice((named_field, positional_field))
                    .separated_by(comma())
                    .collect::<Vec<_>>(),
            )
            .then_ignore(ws.clone())
            .then_ignore(just(b')'))
            .map(|(name, fields)| HeaderValue::Record { name, fields });

        let array_record = just(b'[')
            .ignore_then(ws.clone())
            .ignore_then(record_name)
            .then_ignore(ws.clone())
            .then_ignore(just(b';'))
            .then_ignore(ws.clone())
            .then(array_len)
            .then_ignore(ws.clone())
            .then_ignore(just(b']'))
            .map(|(name, len)| HeaderValue::ArrayRecord { name, len });

        // A bare type name initializes a `type` label directly, e.g.
        // `type MyLabel = u14`. Other instruction values still use the
        // `type(...)` expression form.
        let bare_type_value = any()
            .filter(|c: &u8| c.is_ascii_alphanumeric() || *c == b'_')
            .repeated()
            .at_least(1)
            .collect::<Vec<u8>>()
            .try_map(|bytes, span| {
                let name = String::from_utf8(bytes).expect("type names are ASCII");
                if !matches!(
                    name.as_str(),
                    "bool" | "char" | "label" | "type" | "u7" | "i7" | "u14" | "i14" | "f14"
                ) && !super::util::is_label_name(&name)
                {
                    return Err(Rich::custom(span, "expected a record-field-type"));
                }
                Ok(HeaderValue::Expression(ValueExpr::TypeOf(name)))
            });

        choice((
            bool_lit,
            quoted_string_parser().map(HeaderValue::String),
            initializer,
            array_record,
            array_list,
            array_repeat,
            header_value_byte_parser_with_suffix(allow_suffix),
            value_parser().map(HeaderValue::Expression),
            super::address::address_parser()
                .map(|addr| HeaderValue::Expression(ValueExpr::AddrValue { addr })),
            bare_type_value,
        ))
    })
}

fn array_element_kind(value: &HeaderValue) -> u8 {
    match value {
        HeaderValue::U7(_) => 0,
        HeaderValue::I7(_) => 1,
        HeaderValue::U14(_) => 2,
        HeaderValue::I14(_) => 3,
        _ => 255,
    }
}

/// `is`/`has` — used both embedded in [`value_parser`] and standalone via
/// [`parse_compare_op`].
pub(crate) fn compare_op_parser<'src, I>() -> impl Parser<'src, I, CompareOp, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    choice((
        keyword("is").to(CompareOp::Is),
        keyword("has").to(CompareOp::Has),
    ))
}

/// Parse a [`CompareOp`] standalone (see [`compare_op_parser`]).
pub fn parse_compare_op<'src, I>(input: I) -> Option<CompareOp>
where
    I: Input<'src, Token = u8> + ValueInput<'src>,
{
    compare_op_parser().parse(input).into_output()
}

/// Parse an instruction `value` expression.
pub(crate) fn value_parser<'src, I>() -> impl Parser<'src, I, ValueExpr, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    let address_length = just(b'#')
        .ignore_then(super::address::address_parser())
        .map(|addr| ValueExpr::AddressLength { addr });
    let label_reference = just(b'&')
        .ignore_then(super::address::address_parser())
        .map(|addr| ValueExpr::LabelReference { addr });
    let type_name = any()
        .filter(|c: &u8| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'\'')
        .repeated()
        .at_least(1)
        .collect::<Vec<u8>>()
        .map(|bytes| String::from_utf8(bytes).expect("type names are ASCII"));
    let type_suffix = just(b'[')
        .ignore_then(
            any()
                .filter(|c: &u8| c.is_ascii_digit())
                .repeated()
                .collect::<Vec<u8>>(),
        )
        .then_ignore(just(b']'))
        .map(|digits| format!("[{}]", String::from_utf8(digits).expect("digits are ASCII")))
        .or_not();
    let qualifier = just(b'.').ignore_then(type_name.clone());
    let pointer_suffix = just(b'*')
        .repeated()
        .collect::<Vec<u8>>()
        .map(|bytes| String::from_utf8(bytes).expect("pointer suffix is ASCII"));
    let record_field_type = type_name
        .then(type_suffix)
        .then(pointer_suffix)
        .then(qualifier.or_not())
        .try_map(|(((name, suffix), pointer), qualified), span| {
            if let Some(qualified) = qualified {
                if suffix.is_some()
                    || !pointer.is_empty()
                    || !super::util::is_label_name(&name)
                    || !super::util::is_label_name(&qualified)
                {
                    return Err(Rich::custom(span, "expected a label name after the type"));
                }
                return Ok(format!("{name}.{qualified}"));
            }
            let base = name.as_str();
            if !matches!(
                base,
                "bool" | "char" | "label" | "type" | "u7" | "i7" | "u14" | "i14" | "f14"
            ) && !super::util::is_label_name(base)
            {
                return Err(Rich::custom(span, "expected a record-field-type"));
            }
            let mut result = name;
            if let Some(suffix) = suffix {
                result.push_str(&suffix);
            }
            result.push_str(&pointer);
            Ok(result)
        });
    let type_value = keyword("type")
        .ignore_then(ws_opt())
        .ignore_then(just(b'('))
        .ignore_then(ws_opt())
        .ignore_then(record_field_type.clone())
        .then_ignore(ws_opt())
        .then_ignore(just(b')'))
        .map(ValueExpr::TypeOf);
    let span_value = keyword("span")
        .ignore_then(ws_opt())
        .ignore_then(just(b'('))
        .ignore_then(ws_opt())
        .ignore_then(record_field_type.clone())
        .then_ignore(ws_opt())
        .then_ignore(just(b')'))
        .map(ValueExpr::SpanOf);
    let length_value = keyword("length")
        .ignore_then(ws_opt())
        .ignore_then(just(b'('))
        .ignore_then(ws_opt())
        .ignore_then(record_field_type)
        .then_ignore(ws_opt())
        .then_ignore(just(b')'))
        .map(ValueExpr::LengthOf);
    let id_value = keyword("id")
        .ignore_then(ws_opt())
        .ignore_then(just(b'('))
        .ignore_then(ws_opt())
        .ignore_then(choice((
            record_field_type.clone().map(IdOfTarget::TypeOrLabel),
            syscall_parser().map(IdOfTarget::Syscall),
        )))
        .then_ignore(ws_opt())
        .then_ignore(just(b')'))
        .map(ValueExpr::IdOf);
    choice((
        address_length,
        label_reference,
        type_value,
        span_value,
        length_value,
        id_value,
        byte_lit_parser(),
    ))
    .labelled("value")
}
