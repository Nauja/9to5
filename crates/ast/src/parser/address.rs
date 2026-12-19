//! Address expression parsing (recursive chumsky combinators).

use nineto5_core::std::boxed::Box;
use nineto5_core::std::string::String;
use nineto5_core::std::vec::Vec;

use chumsky::input::{Input, ValueInput};
use chumsky::prelude::*;

use crate::{AddressExpr, LabelExpr, OffsetUnit, RecordPathStep, RelativeOffset, ValueExpr};

use super::util::{is_label_name, ws_opt, PErr};
use super::value::byte_digits_parser;

/// Parse a data [`address`](crate::AddressExpr) with an optional bracketed index.
pub fn parse_address<'src, I>(input: I) -> Option<AddressExpr>
where
    I: Input<'src, Token = u8> + ValueInput<'src>,
{
    address_parser().parse(input).into_output()
}

fn ascii_bytes_to_string(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).expect("ascii alphabetic bytes")
}

pub(crate) fn label_parts_parser<'src, I>(
) -> impl Parser<'src, I, (Option<String>, String), PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8> + 'src,
{
    let ident = any()
        .filter(|c: &u8| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'\'')
        .repeated()
        .at_least(1)
        .collect::<Vec<u8>>()
        .map(ascii_bytes_to_string)
        .try_map(|s, span| {
            if is_label_name(&s) {
                Ok(s)
            } else {
                Err(Rich::custom(span, "expected label name"))
            }
        });

    let lib = any()
        .filter(|c: &u8| c.is_ascii_uppercase())
        .then(
            any()
                .filter(|c: &u8| c.is_ascii_alphanumeric() || *c == b'_')
                .repeated()
                .collect::<Vec<u8>>(),
        )
        .map(|(first, rest)| {
            let mut bytes = Vec::with_capacity(rest.len() + 1);
            bytes.push(first);
            bytes.extend(rest);
            ascii_bytes_to_string(bytes)
        })
        // A lowercase name after `.` is a record field (`Food.x`), not a
        // schedule-qualified label (`Library.Label`).
        .then_ignore(just(b'.').then(ident.clone()).rewind())
        .then_ignore(just(b'.'));

    lib.or_not().then(ident)
}

/// Parse an index value inside `BaseLabel[...]`.
///
/// Numeric indices are unsigned seven-bit values; a label index reads the
/// value stored at the referenced label. The value is scaled by the base
/// label's span at runtime.
fn index_offset_parser<'src, I>(
    units: impl Parser<'src, I, OffsetUnit, PErr<'src, I>> + Clone + 'src,
) -> impl Parser<'src, I, RelativeOffset, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8> + 'src,
{
    let label_expr = label_parts_parser().map(|(lib, name)| LabelExpr { lib, name });
    let numeric = byte_digits_parser()
        .try_map(|value, span| {
            let ValueExpr::Int(magnitude) = value else {
                return Err(Rich::custom(span, "expected an unsigned seven-bit index"));
            };
            if magnitude > 127 {
                return Err(Rich::custom(
                    span,
                    "numeric index must fit in seven bits (0..127)",
                ));
            }
            Ok(ValueExpr::Int(magnitude))
        })
        .then_ignore(ws_opt())
        .then(units.clone());
    let label_mag = label_expr
        .clone()
        .map(|base| ValueExpr::AddrValue {
            addr: AddressExpr::Label { base, offset: None },
        })
        .then_ignore(ws_opt())
        .then(units.clone());

    choice((numeric, label_mag)).map(|(value, unit)| RelativeOffset {
        value: Box::new(value),
        unit,
    })
}

/// Data `address`: label with an optional day offset scaled by its label span.
pub(crate) fn address_parser<'src, I>() -> impl Parser<'src, I, AddressExpr, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8> + 'src,
{
    let units = empty().to(OffsetUnit::Days);
    let field = any()
        .filter(|c: &u8| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_')
        .repeated()
        .at_least(1)
        .collect::<Vec<u8>>()
        .map(ascii_bytes_to_string)
        .try_map(|name, span| {
            if name.as_bytes()[0].is_ascii_lowercase() {
                Ok(name)
            } else {
                Err(Rich::custom(
                    span,
                    "record field names must start with a lowercase letter",
                ))
            }
        });
    let index = just(b'[')
        .ignore_then(ws_opt())
        .ignore_then(index_offset_parser(units))
        .then_ignore(ws_opt())
        .then_ignore(just(b']'))
        .map(RecordPathStep::Index);
    let field_step = just(b'.')
        .ignore_then(field.clone())
        .map(|field| vec![RecordPathStep::Field(field)]);
    let pointer_field_step = just(b"->".as_slice())
        .ignore_then(field.or_not())
        .map(|field| {
            let mut steps = vec![RecordPathStep::Dereference];
            if let Some(field) = field {
                steps.push(RecordPathStep::Field(field));
            }
            steps
        });
    let path_step = choice((pointer_field_step, index.map(|step| vec![step]), field_step));
    let type_name = any()
        .filter(|c: &u8| c.is_ascii_alphanumeric() || *c == b'_')
        .repeated()
        .at_least(1)
        .collect::<Vec<u8>>()
        .map(ascii_bytes_to_string);
    let array_suffix = just(b'[')
        .then(
            any()
                .filter(|c: &u8| c.is_ascii_digit())
                .repeated()
                .collect::<Vec<u8>>(),
        )
        .then(just(b']'))
        .or_not();
    let cast_type = type_name
        .then(array_suffix)
        .then(just(b'*').repeated().collect::<Vec<u8>>())
        .try_map(|((name, array), pointers), span| {
            if !matches!(
                name.as_str(),
                "bool" | "char" | "label" | "type" | "u7" | "i7" | "u14" | "i14" | "f14"
            ) && !is_label_name(&name)
            {
                return Err(Rich::custom(span, "expected a record-field-type"));
            }
            let mut result = name;
            if let Some(((_, digits), _)) = array {
                result.push('[');
                result.push_str(&ascii_bytes_to_string(digits));
                result.push(']');
            }
            result.push_str(&ascii_bytes_to_string(pointers));
            Ok(result)
        });
    let cast = any()
        .filter(|c: &u8| *c == b' ' || *c == b'\t')
        .repeated()
        .at_least(1)
        .ignore_then(just(b"as".as_slice()))
        .ignore_then(
            any()
                .filter(|c: &u8| *c == b' ' || *c == b'\t')
                .repeated()
                .at_least(1),
        )
        .ignore_then(cast_type)
        .or_not();
    recursive(|address| {
        let label = label_parts_parser().map(|(lib, name)| AddressExpr::Label {
            base: LabelExpr { lib, name },
            offset: None,
        });
        let grouped = just(b'(')
            .ignore_then(ws_opt())
            .ignore_then(address)
            .then_ignore(ws_opt())
            .then_ignore(just(b')'));
        let base = choice((grouped, label));
        let path = base
            .then(path_step.clone().repeated().collect::<Vec<_>>())
            .map(|(mut base, chunks)| {
                let extra: Vec<_> = chunks.into_iter().flatten().collect();
                if !extra.is_empty() {
                    match &mut base {
                        AddressExpr::Label { base: label, .. } => {
                            base = AddressExpr::RecordPath {
                                base: label.clone(),
                                steps: extra,
                            }
                        }
                        AddressExpr::RecordPath { steps, .. } => steps.extend(extra),
                    }
                }
                base
            });
        just(b'*')
            .or_not()
            .then(path)
            .map(|(dereference, mut address)| {
                if dereference.is_some() {
                    match &mut address {
                        AddressExpr::Label { base, .. } => {
                            address = AddressExpr::RecordPath {
                                base: base.clone(),
                                steps: vec![RecordPathStep::Dereference],
                            };
                        }
                        AddressExpr::RecordPath { steps, .. } => {
                            steps.push(RecordPathStep::Dereference);
                        }
                    }
                }
                address
            })
            .then(cast)
            .try_map(|(mut address, cast), span| {
                if let Some(kind) = cast {
                    match &mut address {
                        AddressExpr::RecordPath { steps, .. } => {
                            steps.push(RecordPathStep::AsType(kind))
                        }
                        _ => {
                            return Err(Rich::custom(span, "type override requires a record path"))
                        }
                    }
                }
                if let AddressExpr::RecordPath { steps, .. } = &address {
                    let type_segment_count = steps
                        .iter()
                        .filter(|step| matches!(step, RecordPathStep::AsType(_)))
                        .count();
                    let ends_with_type_segment =
                        matches!(steps.last(), Some(RecordPathStep::AsType(_)));
                    if type_segment_count > 1
                        || (type_segment_count == 1 && !ends_with_type_segment)
                    {
                        return Err(Rich::custom(
                            span,
                            "record path type override must appear once at the end",
                        ));
                    }
                }
                Ok(address)
            })
            .labelled("address")
    })
    .boxed()
}
