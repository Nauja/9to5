//! Host-side formatting for values printed from calendar memory.

use nineto5_core::u14;
use nineto5_lang::{
    CalendarType, CalendarTypeDescriptor, CalendarTypeIndex, MachineError, Memory, RecordType,
    day_to_iso,
};

pub fn format_value_at(
    day: u14,
    type_index: CalendarTypeIndex,
    memory: &dyn Memory,
    records: &[RecordType],
) -> Result<String, MachineError> {
    let kind = get_kind(type_index, memory).ok_or_else(|| MachineError::Runtime)?;
    let span = kind.type_span();
    let payload_start = day.checked_add(1).ok_or_else(|| MachineError::Runtime)?;
    let bytes = read_bytes(payload_start, span, memory)?;
    Ok(format_value(type_index, &bytes, memory, records, 0))
}

fn get_kind(index: CalendarTypeIndex, memory: &dyn Memory) -> Option<CalendarTypeDescriptor> {
    memory.get_type(index).ok().copied()
}

fn read_bytes(day: u14, span: u14, memory: &dyn Memory) -> Result<Vec<u8>, MachineError> {
    let mut bytes = vec![0; usize::from(span)];
    memory
        .read_ram_bytes(day, &mut bytes)
        .map_err(|_| MachineError::Runtime)?;
    Ok(bytes)
}

fn format_value(
    type_index: CalendarTypeIndex,
    bytes: &[u8],
    memory: &dyn Memory,
    records: &[RecordType],
    depth: usize,
) -> String {
    if depth > 32 {
        return "…".to_owned();
    }
    let Some(kind) = get_kind(type_index, memory) else {
        return "<?>".to_owned();
    };
    if let Some(target_type) = kind.pointer_target() {
        let day = decode_unsigned(bytes, 14) as u14;
        let actual_type = target_type;
        let Some(target_kind) = get_kind(actual_type, memory) else {
            return day_to_iso(u32::from(day));
        };
        if target_kind == CalendarTypeDescriptor::Label {
            return day_to_iso(u32::from(day));
        }
        let target_span = target_kind.type_span();
        if target_span == 0 {
            return day_to_iso(u32::from(day));
        }
        let Ok(target_bytes) = read_bytes(day, target_span, memory) else {
            return day_to_iso(u32::from(day));
        };
        if target_kind.is_pointer() {
            return format_pointer(&target_bytes);
        }
        return format_value(actual_type, &target_bytes, memory, records, depth + 1);
    }
    if kind == CalendarTypeDescriptor::Type {
        let type_index = CalendarTypeIndex::try_from(decode_unsigned(bytes, 14) as u14).ok();
        return type_index
            .map(|index| format_type_name(index, memory, records, 0))
            .unwrap_or_else(|| "<?>".to_owned());
    }
    if let Some(element_type) = kind.array_element() {
        let element_type = element_type;
        let Some(element_kind) = get_kind(element_type, memory) else {
            return "[]".to_owned();
        };
        let total = kind.type_span();
        let stride = element_kind.type_span().max(1);
        let count = usize::from(total / stride as u14);
        if element_kind == CalendarTypeDescriptor::Char {
            let length = count.min(bytes.len());
            let end = bytes[..length]
                .iter()
                .position(|byte| *byte == 0)
                .unwrap_or(length);
            return bytes[..end].iter().map(|byte| char::from(*byte)).collect();
        }
        let stride = usize::from(stride);
        let values = (0..count)
            .map(|index| {
                let start = index.saturating_mul(stride);
                let end = start.saturating_add(stride).min(bytes.len());
                let value = bytes.get(start..end).unwrap_or_default();
                format_value(element_type, value, memory, records, depth + 1)
            })
            .collect::<Vec<_>>();
        return format!("[{}]", values.join(", "));
    }
    if let Some(record) = record_for_kind(type_index, kind, records) {
        return format_record(record, bytes, memory, records, depth + 1);
    }
    format_scalar(kind, bytes)
}

fn format_type_name(
    type_index: CalendarTypeIndex,
    memory: &dyn Memory,
    records: &[RecordType],
    depth: usize,
) -> String {
    if depth > 32 {
        return "…".to_owned();
    }
    match get_kind(type_index, memory) {
        Some(CalendarTypeDescriptor::Label) => "label".to_owned(),
        Some(CalendarTypeDescriptor::Bool) => "bool".to_owned(),
        Some(CalendarTypeDescriptor::Char) => "char".to_owned(),
        Some(CalendarTypeDescriptor::U7) => "u7".to_owned(),
        Some(CalendarTypeDescriptor::I7) => "i7".to_owned(),
        Some(CalendarTypeDescriptor::U14) => "u14".to_owned(),
        Some(CalendarTypeDescriptor::I14) => "i14".to_owned(),
        Some(CalendarTypeDescriptor::F14) => "f14".to_owned(),
        Some(CalendarTypeDescriptor::Type) => "type".to_owned(),
        Some(kind) if kind.is_array() => {
            let element = kind.array_element().unwrap_or_default();
            format!(
                "{}[{length}]",
                format_type_name(element, memory, records, depth + 1),
                length = {
                    let total = kind.type_span();
                    let stride = get_kind(element, memory)
                        .map(|kind| kind.type_span())
                        .unwrap_or(0)
                        .max(1);
                    total / stride
                }
            )
        }
        Some(kind) if kind.is_pointer() => {
            let target = kind.pointer_target().unwrap_or_default();
            format!("{}*", format_type_name(target, memory, records, depth + 1))
        }
        Some(kind) if kind.is_record() => record_for_kind(type_index, kind, records)
            .map(|record| record.name.clone())
            .unwrap_or_else(|| "<?>".to_owned()),
        Some(_) | None => "<?>".to_owned(),
    }
}

fn record_for_kind<'a>(
    type_index: CalendarTypeIndex,
    kind: CalendarTypeDescriptor,
    records: &'a [RecordType],
) -> Option<&'a RecordType> {
    if kind.is_generic_record() {
        records.get(usize::from(type_index))
    } else {
        records
            .iter()
            .find(|record| record.host_tag == Some(kind.tag().into()))
    }
}

fn format_record(
    record: &RecordType,
    bytes: &[u8],
    memory: &dyn Memory,
    records: &[RecordType],
    depth: usize,
) -> String {
    let fields = record
        .fields
        .iter()
        .map(|field| {
            let start = usize::from(field.offset);
            let length = CalendarTypeIndex::try_from(field.kind)
                .ok()
                .and_then(|kind| get_kind(kind, memory))
                .map(|kind| usize::from(kind.type_span()))
                .unwrap_or(1);
            let end = start.saturating_add(length).min(bytes.len());
            let field_bytes = bytes.get(start..end).unwrap_or_default();
            format!(
                "{}={}",
                field.name,
                CalendarTypeIndex::try_from(field.kind)
                    .ok()
                    .map(|kind| format_value(kind, field_bytes, memory, records, depth + 1))
                    .unwrap_or_else(|| "<?>".to_owned())
            )
        })
        .collect::<Vec<_>>();
    format!("{}({})", record.name, fields.join(", "))
}

fn format_scalar(kind: CalendarTypeDescriptor, bytes: &[u8]) -> String {
    let bits = kind.width_bits().unwrap_or(14);
    let raw = decode_unsigned(bytes, bits);
    match kind {
        CalendarTypeDescriptor::Bool => if raw != 0 { "True" } else { "False" }.to_owned(),
        CalendarTypeDescriptor::Char => char::from(raw as u8).to_string(),
        CalendarTypeDescriptor::F14 => format!("{:+}", f14_to_f32(raw as u14)),
        CalendarTypeDescriptor::I7 | CalendarTypeDescriptor::I14 => {
            format!("{:+}", sign_extend(raw, bits))
        }
        CalendarTypeDescriptor::Label
        | CalendarTypeDescriptor::U7
        | CalendarTypeDescriptor::U14 => raw.to_string(),
        CalendarTypeDescriptor::Type => "type".to_owned(),
        _ => "<?>".to_owned(),
    }
}

fn format_pointer(bytes: &[u8]) -> String {
    day_to_iso(decode_unsigned(bytes, 14))
}

fn decode_unsigned(bytes: &[u8], bits: u8) -> u32 {
    let count = usize::from(bits.div_ceil(7)).min(bytes.len());
    let value = bytes
        .iter()
        .take(count)
        .enumerate()
        .fold(0u32, |value, (index, byte)| {
            value | (u32::from(*byte & 0x7f) << (index * 7))
        });
    value & ((1u32 << bits) - 1)
}

fn sign_extend(value: u32, bits: u8) -> i32 {
    let shift = 32 - u32::from(bits);
    ((value << shift) as i32) >> shift
}

fn f14_to_f32(value: u14) -> f32 {
    let half = u16::from(value) << 2;
    f32::from_bits(half_to_f32_bits(half))
}

fn half_to_f32_bits(half: u16) -> u32 {
    let sign = u32::from(half & 0x8000) << 16;
    let exponent = (half >> 10) & 0x1f;
    let fraction = u32::from(half & 0x03ff);
    match exponent {
        0 if fraction == 0 => sign,
        0 => {
            let leading = 31 - fraction.leading_zeros();
            let unbiased = leading as i32 - 24;
            let normalized = (fraction - (1 << leading)) << (23 - leading);
            sign | (((unbiased + 127) as u32) << 23) | normalized
        }
        0x1f => sign | (0xff << 23) | (fraction << 13),
        _ => sign | ((u32::from(exponent) + 112) << 23) | (fraction << 13),
    }
}
