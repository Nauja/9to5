//! Host-side formatting for values printed from calendar memory.

use nineto5_core::{ArenaIndex, U14};
use nineto5_lang::{day_to_iso, CalendarValueType, MachineError, Memory, RecordType};

pub fn format_value_at(
    day: U14,
    type_index: ArenaIndex,
    memory: &dyn Memory,
    records: &[RecordType],
) -> Result<String, MachineError> {
    get_kind(type_index, memory).ok_or_else(|| MachineError::Runtime)?;
    let span = memory
        .get_type_span(type_index)
        .map_err(|_| MachineError::Runtime)?;
    let bytes = read_bytes(day, span, memory)?;
    Ok(format_value(type_index, &bytes, memory, records, 0))
}

fn get_kind(index: ArenaIndex, memory: &dyn Memory) -> Option<CalendarValueType> {
    CalendarValueType::from_table(index, &mut |type_index| memory.get_type(type_index).ok())
}

fn read_bytes(day: U14, span: U14, memory: &dyn Memory) -> Result<Vec<u8>, MachineError> {
    let mut bytes = Vec::with_capacity(usize::from(span));
    for offset in 0..usize::from(span) {
        let address = usize::from(day) + offset;
        let address = U14::try_from(address).map_err(|_| MachineError::Runtime)?;
        bytes.push(
            memory
                .read_low_byte(address)
                .map_err(|_| MachineError::Runtime)?,
        );
    }
    Ok(bytes)
}

fn format_value(
    type_index: ArenaIndex,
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
        let day = decode_unsigned(bytes, 14) as U14;
        let Ok(stored_type) = memory.read_high_byte(day) else {
            return day_to_iso(i32::from(day));
        };
        let stored_type = stored_type as ArenaIndex;
        let actual_type = memory
            .get_type(stored_type)
            .ok()
            .filter(|kind| *kind != CalendarValueType::Label)
            .map(|_| stored_type)
            .unwrap_or_else(|| ArenaIndex::from(target_type));
        let Some(target_kind) = get_kind(actual_type, memory) else {
            return day_to_iso(i32::from(day));
        };
        let Ok(target_span) = memory.get_type_span(actual_type) else {
            return day_to_iso(i32::from(day));
        };
        let Ok(target_bytes) = read_bytes(day, target_span, memory) else {
            return day_to_iso(i32::from(day));
        };
        if target_kind.is_pointer() {
            return format_pointer(&target_bytes);
        }
        return format_value(actual_type, &target_bytes, memory, records, depth + 1);
    }
    if kind == CalendarValueType::Type {
        return format_type_name(decode_unsigned(bytes, 14) as ArenaIndex, memory, records, 0);
    }
    if let Some(element_type) = kind.array_element() {
        let element_type = ArenaIndex::from(element_type);
        let Some(element_kind) = get_kind(element_type, memory) else {
            return "[]".to_owned();
        };
        let total = memory.get_type_span(type_index).unwrap_or(0);
        let stride = memory.get_type_span(element_type).unwrap_or(0).max(1);
        let count = usize::from(total / stride as U14);
        if element_kind == CalendarValueType::Char {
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
    if let Some(record_id) = kind.record_index() {
        return format_record(
            ArenaIndex::from(record_id),
            bytes,
            memory,
            records,
            depth + 1,
        );
    }
    format_scalar(kind, bytes)
}

fn format_type_name(
    type_index: ArenaIndex,
    memory: &dyn Memory,
    records: &[RecordType],
    depth: usize,
) -> String {
    if depth > 32 {
        return "…".to_owned();
    }
    match get_kind(type_index, memory) {
        Some(CalendarValueType::Label) => "label".to_owned(),
        Some(CalendarValueType::Bool) => "bool".to_owned(),
        Some(CalendarValueType::Char) => "char".to_owned(),
        Some(CalendarValueType::U7) => "u7".to_owned(),
        Some(CalendarValueType::I7) => "i7".to_owned(),
        Some(CalendarValueType::U14) => "u14".to_owned(),
        Some(CalendarValueType::I14) => "i14".to_owned(),
        Some(CalendarValueType::F14) => "f14".to_owned(),
        Some(CalendarValueType::Type) => "type".to_owned(),
        Some(kind) if kind.is_array() => {
            let element = kind.array_element().unwrap_or_default();
            format!(
                "{}[{length}]",
                format_type_name(ArenaIndex::from(element), memory, records, depth + 1),
                length = {
                    let total = memory.get_type_span(type_index).unwrap_or(0);
                    let stride = memory
                        .get_type_span(ArenaIndex::from(element))
                        .unwrap_or(0)
                        .max(1);
                    total / stride
                }
            )
        }
        Some(kind) if kind.is_pointer() => {
            let target = kind.pointer_target().unwrap_or_default();
            format!(
                "{}*",
                format_type_name(ArenaIndex::from(target), memory, records, depth + 1)
            )
        }
        Some(kind) if kind.is_record() => records
            .get(usize::from(kind.record_index().unwrap_or_default()))
            .map(|record| record.name.clone())
            .unwrap_or_else(|| "<?>".to_owned()),
        Some(_) | None => "<?>".to_owned(),
    }
}

fn format_record(
    record_id: ArenaIndex,
    bytes: &[u8],
    memory: &dyn Memory,
    records: &[RecordType],
    depth: usize,
) -> String {
    let Some(record) = records.get(usize::from(record_id)) else {
        return "<?>".to_owned();
    };
    let fields = record
        .fields
        .iter()
        .map(|field| {
            let start = usize::from(field.offset);
            let length = memory
                .get_type_span(field.kind)
                .map(usize::from)
                .unwrap_or(1);
            let end = start.saturating_add(length).min(bytes.len());
            let field_bytes = bytes.get(start..end).unwrap_or_default();
            format!(
                "{}={}",
                field.name,
                format_value(field.kind, field_bytes, memory, records, depth + 1)
            )
        })
        .collect::<Vec<_>>();
    format!("{}({})", record.name, fields.join(", "))
}

fn format_scalar(kind: CalendarValueType, bytes: &[u8]) -> String {
    let bits = kind.width_bits().unwrap_or(14);
    let raw = decode_unsigned(bytes, bits);
    match kind {
        CalendarValueType::Bool => if raw != 0 { "True" } else { "False" }.to_owned(),
        CalendarValueType::Char => char::from(raw as u8).to_string(),
        CalendarValueType::F14 => format!("{:+}", f14_to_f32(raw as U14)),
        CalendarValueType::I7 | CalendarValueType::I14 => format!("{:+}", sign_extend(raw, bits)),
        CalendarValueType::Label | CalendarValueType::U7 | CalendarValueType::U14 => {
            raw.to_string()
        }
        CalendarValueType::Type => "type".to_owned(),
        _ => "<?>".to_owned(),
    }
}

fn format_pointer(bytes: &[u8]) -> String {
    day_to_iso(decode_unsigned(bytes, 14) as i32)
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

fn f14_to_f32(value: U14) -> f32 {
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
