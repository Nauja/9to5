//! Canonical source dumping and formatting for the schedule AST.
//!
//! The dumper preserves the schedule's meaning and attached comments while
//! normalizing whitespace, dates, numeric literals, and record initializer
//! layout. It does not preserve the original YAML layout or blank-line choices.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::{self, Write as _};

use nineto5_core::date::{day_to_date, weekday_of};
use nineto5_core::{F14, MONTHS_SHORT_TITLE};

use crate::{
    AddressExpr, BranchCondition, CombineMode, DayRef, HeaderRecordField, HeaderValue, Instruction,
    LabelExpr, MergeSource, RecordPathStep, Relation, RelativeOffset, ShiftOperand, SourceSchedule,
    SourceScheduleEntry, SourceScheduleHeader, UnshelveAsOperand, ValueExpr,
};

/// An AST construct that cannot be represented as valid 9to5 source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DumpError {
    /// A string containing `"""` cannot be written with the literal string
    /// syntax supported by the language.
    UnrepresentableString,
    /// The AST contains a working-hour slot outside the language's seven slots.
    InvalidHour(u8),
    /// An unknown header key collides with a modeled header field.
    DuplicateHeaderField(String),
    /// A value in the extra YAML header map could not be serialized.
    InvalidHeaderValue,
    /// An AST entry has no source-level day or label header.
    InvalidUndatedEntry,
    /// A day header combines a label, type, and initializer inconsistently.
    InvalidHeaderDeclaration,
    /// A dispatch node does not correspond to a source-level dispatch form.
    InvalidDispatch,
    /// A non-finite compact float has no source literal.
    NonFiniteFloat,
    /// An AST-only expression has no equivalent in the current source grammar.
    UnsupportedExpression(&'static str),
}

impl fmt::Display for DumpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnrepresentableString => {
                f.write_str("string contains a triple quote and cannot be represented")
            }
            Self::InvalidHour(hour) => write!(f, "invalid working-hour slot {hour}"),
            Self::DuplicateHeaderField(name) => {
                write!(f, "extra header field {name:?} duplicates a modeled field")
            }
            Self::InvalidHeaderValue => f.write_str("could not serialize an extra header value"),
            Self::InvalidUndatedEntry => f.write_str("an undated entry must declare a label"),
            Self::InvalidHeaderDeclaration => {
                f.write_str("day header has an invalid label/type/value combination")
            }
            Self::InvalidDispatch => f.write_str("invalid dispatch instruction in the AST"),
            Self::NonFiniteFloat => f.write_str("non-finite floats have no source literal"),
            Self::UnsupportedExpression(expression) => {
                write!(
                    f,
                    "{expression} expressions are not supported by the source grammar"
                )
            }
        }
    }
}

#[cfg(feature = "std")]
impl std::error::Error for DumpError {}

/// Dump a schedule AST as canonical 9to5 source.
pub fn dump_schedule(schedule: &SourceSchedule) -> Result<String, DumpError> {
    let mut output = String::new();
    dump_header(&mut output, &schedule.header)?;
    output.push_str("---\n");
    dump_body(
        &mut output,
        &schedule.body.entries,
        &schedule.body.records,
        schedule.body.leading_comment.as_deref(),
        schedule.body.trailing_comment.as_deref(),
    )?;
    Ok(output)
}

/// Format source text by parsing it into the AST and dumping its canonical form.
#[cfg(all(feature = "parser", feature = "yaml"))]
pub fn format_schedule(source: &str) -> Result<String, FormatError> {
    let schedule = crate::parser::parse_schedule(source.as_bytes()).map_err(FormatError::Parse)?;
    dump_schedule(&schedule).map_err(FormatError::Dump)
}

/// Error returned when parsing or dumping source in [`format_schedule`].
#[cfg(all(feature = "parser", feature = "yaml"))]
#[derive(Debug)]
pub enum FormatError {
    Parse(crate::parser::ParseError),
    Dump(DumpError),
}

#[cfg(all(feature = "parser", feature = "yaml"))]
impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(error) => write!(f, "{error}"),
            Self::Dump(error) => write!(f, "{error}"),
        }
    }
}

#[cfg(all(feature = "parser", feature = "yaml", feature = "std"))]
impl std::error::Error for FormatError {}

fn dump_header(output: &mut String, header: &SourceScheduleHeader) -> Result<(), DumpError> {
    yaml_pair(output, "name", &header.name);
    if let Some(author) = &header.author {
        yaml_pair(output, "author", author);
    }
    if !header.blurb.is_empty() {
        yaml_pair(output, "blurb", &header.blurb);
    }
    if let Some(schedules) = &header.schedules {
        if schedules.is_empty() {
            output.push_str("schedules: []\n");
        } else {
            output.push_str("schedules:\n");
            for schedule in schedules {
                output.push_str("  - ");
                output.push_str(&yaml_string(schedule));
                output.push('\n');
            }
        }
    }

    let mut extra: Vec<_> = header.extra.iter().collect();
    extra.sort_by(|(left, _), (right, _)| left.cmp(right));
    for (name, value) in extra {
        if matches!(name.as_str(), "name" | "author" | "blurb" | "schedules") {
            return Err(DumpError::DuplicateHeaderField(name.clone()));
        }
        output.push_str(&yaml_string(name));
        output.push_str(": ");
        // JSON values are valid YAML values. This also preserves nested
        // unknown header data without needing the optional YAML dependency.
        let value = serde_json::to_string(value).map_err(|_| DumpError::InvalidHeaderValue)?;
        output.push_str(&value);
        output.push('\n');
    }
    Ok(())
}

fn yaml_pair(output: &mut String, name: &str, value: &str) {
    output.push_str(name);
    output.push_str(": ");
    output.push_str(&yaml_string(value));
    output.push('\n');
}

fn yaml_string(value: &str) -> String {
    serde_json::to_string(value).expect("serializing a string to JSON cannot fail")
}

fn dump_body(
    output: &mut String,
    entries: &[SourceScheduleEntry],
    records: &[crate::RecordDecl],
    leading_comment: Option<&str>,
    trailing_comment: Option<&str>,
) -> Result<(), DumpError> {
    if let Some(comment) = leading_comment {
        dump_comment(output, comment, "");
    }
    for record in records {
        writeln!(output, "record {}:", record.name).unwrap();
        for field in &record.fields {
            writeln!(output, "  {} {}", field.kind, field.name).unwrap();
        }
    }

    for (entry_index, entry) in entries.iter().enumerate() {
        let consecutive_value_headers = entry_index > 0
            && entries[entry_index - 1].declared_kind.is_some()
            && entry.declared_kind.is_some();
        if !consecutive_value_headers
            && (entry_index != 0 || (!records.is_empty() && output.ends_with('\n')))
        {
            if !output.ends_with("\n\n") {
                output.push('\n');
            }
        }
        if let Some(comment) = entry.leading_comment.as_deref() {
            dump_comment(output, comment, "");
        }
        dump_entry_header(output, entry)?;
        if !output.ends_with('\n') {
            output.push('\n');
        }
        for slot in &entry.slots {
            if let Some(comment) = slot.leading_comment.as_deref() {
                dump_comment(output, comment, "  ");
            }
            output.push_str("  ");
            if let Some(hour) = slot.hour {
                let wall_hour = nineto5_core::working_hour_at(u32::from(hour))
                    .ok_or(DumpError::InvalidHour(hour))?;
                write!(output, "{wall_hour:02}:00 ").unwrap();
            }
            output.push_str(&dump_instruction(&slot.instruction)?);
            output.push('\n');
        }
        if let Some(comment) = entry.trailing_comment.as_deref() {
            dump_comment(output, comment, "");
        }
    }
    if let Some(comment) = trailing_comment {
        if !entries.is_empty() || !records.is_empty() {
            output.push('\n');
        }
        dump_comment(output, comment, "");
    }
    Ok(())
}

fn dump_comment(output: &mut String, comment: &str, indent: &str) {
    for line in comment.split('\n') {
        output.push_str(indent);
        output.push('#');
        if !line.is_empty() {
            output.push(' ');
            output.push_str(line);
        }
        output.push('\n');
    }
}

fn dump_entry_header(output: &mut String, entry: &SourceScheduleEntry) -> Result<(), DumpError> {
    if matches!(entry.day, DayRef::Next) && entry.label.is_none() {
        return Err(DumpError::InvalidUndatedEntry);
    }
    if entry.value.is_some() && (entry.label.is_none() || entry.declared_kind.is_none()) {
        return Err(DumpError::InvalidHeaderDeclaration);
    }
    if entry.label.is_none() && entry.declared_kind.is_some() {
        return Err(DumpError::InvalidHeaderDeclaration);
    }
    let declaration = dump_declaration(entry);
    match entry.day {
        DayRef::Absolute(day) => {
            output.push_str(&absolute_header(day));
            if !declaration.is_empty() {
                output.push('\n');
            }
        }
        DayRef::Next => {}
    }
    if matches!(entry.day, DayRef::Next) && declaration.is_empty() {
        return Err(DumpError::InvalidUndatedEntry);
    }
    output.push_str(&declaration);

    if let Some(value) = &entry.value {
        output.push_str(" = ");
        output.push_str(&dump_header_value(value, 0)?);
    } else if entry.label.is_none() || entry.declared_kind.is_none() {
        output.push(':');
    }
    Ok(())
}

fn dump_declaration(entry: &SourceScheduleEntry) -> String {
    let mut declaration = String::new();
    if let Some(kind) = &entry.declared_kind {
        declaration.push_str(kind);
        declaration.push(' ');
    }
    if let Some(label) = &entry.label {
        declaration.push_str(label);
    }
    declaration
}

fn absolute_header(day: i32) -> String {
    const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    let date = day_to_date(day);
    let year = i64::from(date.year);
    let year_text = if year < 0 {
        format!("-{:04}", -year)
    } else {
        format!("{:04}", year)
    };
    format!(
        "{} {:02} {} {}",
        WEEKDAYS[weekday_of(day) as usize],
        date.day,
        MONTHS_SHORT_TITLE[date.month],
        year_text
    )
}

/// Dump one instruction in canonical source spelling.
pub fn dump_instruction(instruction: &Instruction) -> Result<String, DumpError> {
    let mut output = String::new();
    match instruction {
        Instruction::On { at } => write!(output, "on {}", dump_address(at)?).unwrap(),
        Instruction::OnRecordField {
            base,
            offset,
            field,
        } => {
            write!(output, "on {}", dump_label(base)).unwrap();
            if let Some(offset) = offset {
                write!(output, "[{}]", dump_offset(offset)?).unwrap();
            }
            write!(output, ".{field}").unwrap();
        }
        Instruction::Book => output.push_str("book"),
        Instruction::BookValue { value } => write!(output, "book {}", dump_value(value)?).unwrap(),
        Instruction::BookAddress { at } => write!(output, "book {}", dump_address(at)?).unwrap(),
        Instruction::BookNot => output.push_str("book not"),
        Instruction::BookNotValue { value } => {
            write!(output, "book not {}", dump_value(value)?).unwrap()
        }
        Instruction::BookNotAddress { at } => {
            write!(output, "book not {}", dump_address(at)?).unwrap()
        }
        Instruction::BookFlip => output.push_str("book flip"),
        Instruction::BookFlipValue { value } => {
            write!(output, "book flip {}", dump_value(value)?).unwrap()
        }
        Instruction::BookFlipAddress { at } => {
            write!(output, "book flip {}", dump_address(at)?).unwrap()
        }
        Instruction::Overbook => output.push_str("overbook"),
        Instruction::OverbookValue { value } => {
            write!(output, "overbook {}", dump_value(value)?).unwrap()
        }
        Instruction::OverbookAddress { at } => {
            write!(output, "overbook {}", dump_address(at)?).unwrap()
        }
        Instruction::Underbook => output.push_str("underbook"),
        Instruction::UnderbookValue { value } => {
            write!(output, "underbook {}", dump_value(value)?).unwrap()
        }
        Instruction::UnderbookAddress { at } => {
            write!(output, "underbook {}", dump_address(at)?).unwrap()
        }
        Instruction::RecurValue { value } => {
            write!(output, "recur {}", dump_value(value)?).unwrap()
        }
        Instruction::RecurAddress { at } => write!(output, "recur {}", dump_address(at)?).unwrap(),
        Instruction::Settle { at } => {
            output.push_str("settle");
            if let Some(at) = at {
                write!(output, " {}", dump_address(at)?).unwrap();
            }
        }
        Instruction::AllotValue { value } => {
            write!(output, "allot {}", dump_value(value)?).unwrap()
        }
        Instruction::AllotAddress { at } => write!(output, "allot {}", dump_address(at)?).unwrap(),
        Instruction::Inc { at } => write!(output, "inc {}", dump_address(at)?).unwrap(),
        Instruction::Dec { at } => write!(output, "dec {}", dump_address(at)?).unwrap(),
        Instruction::CompareValue { value } => {
            write!(output, "compare {}", dump_value(value)?).unwrap()
        }
        Instruction::CompareAddress { at } => {
            write!(output, "compare {}", dump_address(at)?).unwrap()
        }
        Instruction::Dispatch {
            syscall: Some(id),
            at: None,
        } => {
            output.push_str(id);
        }
        Instruction::Dispatch {
            syscall: None,
            at: Some(at),
        } => {
            write!(output, "dispatch {}", dump_address(at)?).unwrap();
        }
        Instruction::Dispatch { .. } => return Err(DumpError::InvalidDispatch),
        Instruction::Free => output.push_str("free"),
        Instruction::FreeValue { value } => write!(output, "free {}", dump_value(value)?).unwrap(),
        Instruction::FreeAddress { at } => write!(output, "free {}", dump_address(at)?).unwrap(),
        Instruction::Merge { mode, source } => {
            output.push_str("merge");
            match mode {
                CombineMode::Union => {}
                CombineMode::Xor => output.push_str(" only-or"),
                CombineMode::Intersect => output.push_str(" only-and"),
            }
            output.push(' ');
            output.push_str(&dump_merge_source(source)?);
        }
        Instruction::Shift { by, roll } => {
            output.push_str("shift");
            if *roll {
                output.push_str(" roll");
            }
            if let Some(by) = by {
                output.push_str(" by ");
                output.push_str(&dump_shift_operand(by)?);
            }
        }
        Instruction::Swap { first } => write!(output, "swap {}", dump_address(first)?).unwrap(),
        Instruction::Halt { cond } => dump_control(&mut output, "halt", cond.as_ref())?,
        Instruction::Handoff { to, cond } => {
            write!(output, "handoff {}", dump_address(to)?).unwrap();
            dump_condition(&mut output, cond.as_ref())?;
        }
        Instruction::Consult { to, cond } => {
            write!(output, "consult {}", dump_address(to)?).unwrap();
            dump_condition(&mut output, cond.as_ref())?;
        }
        Instruction::Return { cond } => dump_control(&mut output, "return", cond.as_ref())?,
        Instruction::ShelveData => output.push_str("shelve"),
        Instruction::ShelveValue { value } => {
            write!(output, "shelve {}", dump_value(value)?).unwrap()
        }
        Instruction::ShelveAddress { at } => {
            write!(output, "shelve {}", dump_address(at)?).unwrap()
        }
        Instruction::UnshelveData => output.push_str("unshelve"),
        Instruction::UnshelveAt { at } => write!(output, "unshelve {}", dump_address(at)?).unwrap(),
        Instruction::UnshelveAs { operand } => {
            output.push_str("unshelve as ");
            match operand {
                UnshelveAsOperand::StackTag => {}
                UnshelveAsOperand::Type(kind) => output.push_str(kind),
                UnshelveAsOperand::Value(value) => output.push_str(&dump_value(value)?),
                UnshelveAsOperand::Address(address) => output.push_str(&dump_address(address)?),
            }
        }
        Instruction::UnshelveDiscard => output.push_str("unshelve discard"),
    }
    Ok(output)
}

fn dump_control(
    output: &mut String,
    keyword: &str,
    condition: Option<&BranchCondition>,
) -> Result<(), DumpError> {
    output.push_str(keyword);
    dump_condition(output, condition)
}

fn dump_condition(
    output: &mut String,
    condition: Option<&BranchCondition>,
) -> Result<(), DumpError> {
    let Some(condition) = condition else {
        return Ok(());
    };
    output.push_str(" if ");
    match condition {
        BranchCondition::Relation(relation) => output.push_str(relation_text(*relation)),
        BranchCondition::CompareTrue => output.push_str("true"),
        BranchCondition::CompareFalse => output.push_str("false"),
        BranchCondition::Expression { relation, value } => {
            output.push_str(relation_text(*relation));
            output.push(' ');
            output.push_str(&dump_value(value)?);
        }
    }
    Ok(())
}

fn relation_text(relation: Relation) -> &'static str {
    match relation {
        Relation::Eq => "==",
        Relation::Ne => "!=",
        Relation::Lt => "<",
        Relation::Gt => ">",
        Relation::Le => "<=",
        Relation::Ge => ">=",
    }
}

fn dump_merge_source(source: &MergeSource) -> Result<String, DumpError> {
    match source {
        MergeSource::Value(value) => dump_value(value),
        MergeSource::Address(address) => dump_address(address),
    }
}

fn dump_shift_operand(operand: &ShiftOperand) -> Result<String, DumpError> {
    match operand {
        ShiftOperand::Value(value) => dump_value(value),
        ShiftOperand::Address(address) => dump_address(address),
    }
}

fn dump_character(value: u8) -> String {
    let escaped = match value {
        b'\n' => "\\n".to_string(),
        b'\r' => "\\r".to_string(),
        b'\t' => "\\t".to_string(),
        0 => "\\0".to_string(),
        b'\\' => "\\\\".to_string(),
        b'\'' => "\\'".to_string(),
        0x20..=0x7e => (value as char).to_string(),
        other => format!("\\x{other:02X}"),
    };
    format!("'{escaped}'")
}

fn dump_value(value: &ValueExpr) -> Result<String, DumpError> {
    Ok(match value {
        ValueExpr::Bool(value) => value.to_string(),
        ValueExpr::Char(value) => dump_character(*value),
        ValueExpr::Int(value) => value.to_string(),
        ValueExpr::SignedInt(value) => signed_literal(i64::from(value.get())),
        ValueExpr::Float(value) => float_literal(decode_f14(*value)?)?,
        ValueExpr::Syscall(name) => name.clone(),
        ValueExpr::TypeOf(kind) => format!("typeof({kind})"),
        ValueExpr::SpanOf(kind) => format!("spanof({kind})"),
        ValueExpr::LengthOf(kind) => format!("lengthof({kind})"),
        ValueExpr::AddrValue { addr } => dump_address(addr)?,
        ValueExpr::LabelReference { addr } => format!("&{}", dump_address(addr)?),
        ValueExpr::AddressLength { addr } => format!("#{}", dump_address(addr)?),
        ValueExpr::Not(_) => return Err(DumpError::UnsupportedExpression("logical not")),
        ValueExpr::BitNot(_) => return Err(DumpError::UnsupportedExpression("bitwise not")),
        ValueExpr::Compare { .. } => return Err(DumpError::UnsupportedExpression("comparison")),
    })
}

fn signed_literal(value: i64) -> String {
    if value >= 0 {
        format!("+{value}")
    } else {
        value.to_string()
    }
}

fn decode_f14(value: F14) -> Result<f32, DumpError> {
    let half = value.bits() << 2;
    let sign = u32::from(half & 0x8000) << 16;
    let exponent = (half >> 10) & 0x1f;
    let fraction = u32::from(half & 0x03ff);
    if exponent == 0x1f {
        return Err(DumpError::NonFiniteFloat);
    }
    if exponent == 0 {
        let value = (fraction as f32) * (1.0 / 16_777_216.0);
        return Ok(if sign == 0 { value } else { -value });
    }
    let bits = sign | (u32::from(exponent + 112) << 23) | (fraction << 13);
    Ok(f32::from_bits(bits))
}

fn float_literal(value: f32) -> Result<String, DumpError> {
    if !value.is_finite() {
        return Err(DumpError::NonFiniteFloat);
    }
    let mut text = value.to_string();
    if !text.contains('.') {
        text.push_str(".0");
    }
    Ok(text)
}

fn dump_address(address: &AddressExpr) -> Result<String, DumpError> {
    Ok(match address {
        AddressExpr::Label { base, offset } => {
            let mut text = dump_label(base);
            if let Some(offset) = offset {
                write!(text, "[{}]", dump_offset(offset)?).unwrap();
            }
            text
        }
        AddressExpr::RecordPath { base, steps } => {
            let mut text = dump_label(base);
            for (index, step) in steps.iter().enumerate() {
                match step {
                    RecordPathStep::Field(field) => {
                        if text.ends_with("->") {
                            write!(text, "{field}").unwrap();
                        } else {
                            write!(text, ".{field}").unwrap();
                        }
                    }
                    RecordPathStep::Index(offset) => {
                        write!(text, "[{}]", dump_offset(offset)?).unwrap();
                    }
                    RecordPathStep::Dereference => match steps.get(index + 1) {
                        Some(RecordPathStep::Field(_)) => text.push_str("->"),
                        Some(RecordPathStep::Index(_)) => text = format!("(*{text})"),
                        _ => text = format!("*{text}"),
                    },
                    RecordPathStep::AsType(kind) => {
                        write!(text, " as {kind}").unwrap();
                        if index + 1 < steps.len() {
                            text = format!("({text})");
                        }
                    }
                }
            }
            text
        }
    })
}

fn dump_label(label: &LabelExpr) -> String {
    match &label.lib {
        Some(lib) => format!("{lib}.{}", label.name),
        None => label.name.clone(),
    }
}

fn dump_offset(offset: &RelativeOffset) -> Result<String, DumpError> {
    match offset.value.as_ref() {
        ValueExpr::AddrValue {
            addr: AddressExpr::Label { base, offset: None },
        } => Ok(dump_label(base)),
        value => dump_value(value),
    }
}

fn dump_header_value(value: &HeaderValue, indent: usize) -> Result<String, DumpError> {
    Ok(match value {
        HeaderValue::Bool(value) => value.to_string(),
        HeaderValue::String(value) => string_literal(value)?,
        HeaderValue::Char(value) => dump_character(*value),
        HeaderValue::Byte(value) => value.to_string(),
        HeaderValue::SignedByte(value) => signed_literal(i64::from(*value)),
        HeaderValue::U14(value) => value.to_string(),
        HeaderValue::I14(value) => signed_literal(i64::from(*value)),
        HeaderValue::F14(value) => float_literal(*value)?,
        HeaderValue::Expression(value) => dump_value(value)?,
        HeaderValue::Array { value, len } => {
            format!("[{}; {len}]", dump_header_value(value, indent)?)
        }
        HeaderValue::ArrayValues(values) => {
            let mut text = String::from("[");
            for (index, value) in values.iter().enumerate() {
                if index != 0 {
                    text.push_str(", ");
                }
                text.push_str(&dump_header_value(value, indent)?);
            }
            text.push(']');
            text
        }
        HeaderValue::ArrayRecord { name, len } => format!("[{name}; {len}]"),
        HeaderValue::Record { name, fields } => dump_record_initializer(name, fields, indent)?,
    })
}

fn dump_record_initializer(
    name: &str,
    fields: &[HeaderRecordField],
    indent: usize,
) -> Result<String, DumpError> {
    if fields.is_empty() {
        return Ok(format!("{name}()"));
    }
    let mut text = format!("{name}(\n");
    for (index, field) in fields.iter().enumerate() {
        text.push_str(&" ".repeat(indent + 2));
        if let Some(name) = &field.name {
            write!(text, "{name} = ").unwrap();
        }
        text.push_str(&dump_header_value(&field.value, indent + 2)?);
        if index + 1 != fields.len() {
            text.push(',');
        }
        text.push('\n');
    }
    text.push_str(&" ".repeat(indent));
    text.push(')');
    Ok(text)
}

fn string_literal(value: &str) -> Result<String, DumpError> {
    if value.contains("\"\"\"") {
        return Err(DumpError::UnrepresentableString);
    }
    if value.contains('\n') || value.contains('\r') || value.contains('"') {
        Ok(format!("\"\"\"{value}\"\"\""))
    } else {
        Ok(format!("\"{value}\""))
    }
}
