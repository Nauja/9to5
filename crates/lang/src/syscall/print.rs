//! Host-side text output services.

use crate::machine::MachineError;
use crate::{Memory, SourceMap, U14};
use core::cell::RefCell;
use core::fmt::{self, Write as FmtWrite};

/// Host I/O used by the language's text syscalls.
pub trait PrintService {
    /// Print the typed value beginning at `day_index` using host-side display metadata.
    fn print_value(
        &self,
        _day_index: U14,
        _type_index: U14,
        _memory: &dyn Memory,
        _newline: bool,
    ) -> Result<(), MachineError>;
    fn print_trace(&self, instruction_pointers: &[U14]);
    fn flush(&self);
}

impl<T: PrintService + ?Sized> PrintService for &T {
    fn print_value(&self, d: U14, t: U14, m: &dyn Memory, n: bool) -> Result<(), MachineError> {
        (**self).print_value(d, t, m, n)
    }
    fn print_trace(&self, trace: &[U14]) {
        (**self).print_trace(trace);
    }
    fn flush(&self) {
        (**self).flush();
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct NullPrintService;

impl PrintService for NullPrintService {
    fn print_value(
        &self,
        _day_index: U14,
        _type_index: U14,
        _memory: &dyn Memory,
        _newline: bool,
    ) -> Result<(), MachineError> {
        Ok(())
    }
    fn print_trace(&self, _instruction_pointers: &[U14]) {}
    fn flush(&self) {}
}
/// Print service backed by any formatter writer.
#[derive(Debug, derive_builder::Builder)]
#[builder(pattern = "owned", no_std)]
pub struct WritePrintService<W> {
    #[builder(setter(into))]
    writer: RefCell<W>,
    #[cfg(feature = "source-map")]
    #[builder(default)]
    source_map: Option<SourceMap>,
}

impl<W: FmtWrite> PrintService for WritePrintService<W> {
    fn print_value(
        &self,
        day_index: U14,
        type_index: U14,
        memory: &dyn Memory,
        newline: bool,
    ) -> Result<(), MachineError> {
        let address = day_index.checked_add(1).ok_or(MachineError::Runtime)?;
        let mut output = self.writer.borrow_mut();
        write_typed_value(&mut *output, memory, address, type_index, 0, false)?;
        if newline {
            output.write_char('\n').map_err(|_| MachineError::Runtime)?;
        }
        Ok(())
    }

    fn flush(&self) {}

    fn print_trace(&self, instruction_pointers: &[U14]) {
        let mut output = self.writer.borrow_mut();
        let _ = write_trace(&mut *output, instruction_pointers, self.source_map_ref());
    }
}

impl<W: FmtWrite> fmt::Write for &WritePrintService<W> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.writer.borrow_mut().write_str(text)
    }
}

#[cfg(feature = "std")]
#[derive(Debug, Default)]
pub struct StdoutWriter;

#[cfg(feature = "std")]
impl FmtWrite for StdoutWriter {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        use std::io::Write;
        std::io::stdout()
            .write_all(text.as_bytes())
            .map_err(|_| fmt::Error)?;
        std::io::stdout().flush().map_err(|_| fmt::Error)
    }
}

fn read_value_bits(
    memory: &dyn Memory,
    address: U14,
    width: u8,
    _first_payload_high: bool,
) -> Result<u32, MachineError> {
    let count = usize::from(width.div_ceil(7));
    let mut value = 0u32;
    for offset in 0..count {
        let index = usize::from(address)
            .checked_add(offset)
            .and_then(|index| U14::try_from(index).ok())
            .ok_or(MachineError::Runtime)?;
        let byte = memory
            .read_ram_byte(index)
            .map_err(|_| MachineError::Runtime)?;
        value |= u32::from(byte & 0x7f) << (offset * 7);
    }
    Ok(value & ((1u32 << width) - 1))
}

fn write_typed_value<W: FmtWrite>(
    writer: &mut W,
    memory: &dyn Memory,
    address: U14,
    type_index: U14,
    depth: usize,
    first_payload_high: bool,
) -> Result<(), MachineError> {
    use crate::CalendarValueType;

    if depth > 32 {
        return writer.write_str("…").map_err(|_| MachineError::Runtime);
    }
    let kind = memory
        .get_type(type_index)
        .map_err(|_| MachineError::Runtime)?;
    if let Some(target_index) = kind.pointer_target() {
        let pointer = read_value_bits(memory, address, 14, first_payload_high)? as U14;
        let target_index = U14::from(target_index);
        let target_kind = memory
            .get_type(target_index)
            .map_err(|_| MachineError::Runtime)?;
        if target_kind.is_pointer() || target_kind == CalendarValueType::Label {
            return write!(writer, "{pointer}").map_err(|_| MachineError::Runtime);
        }
        return write_typed_value(writer, memory, pointer, target_index, depth + 1, false);
    }
    if let Some(element_index) = kind.array_element() {
        let element_index = U14::from(element_index);
        let element_kind = memory
            .get_type(element_index)
            .map_err(|_| MachineError::Runtime)?;
        let total_span = usize::from(
            memory
                .get_type_span(type_index)
                .map_err(|_| MachineError::Runtime)?,
        );
        let stride = usize::from(
            memory
                .get_type_span(element_index)
                .map_err(|_| MachineError::Runtime)?
                .max(1),
        );
        let count = total_span / stride;
        if element_kind == CalendarValueType::Char {
            const CHUNK_SIZE: usize = 32;
            let mut chunk = [0; CHUNK_SIZE];
            let start = usize::from(address);
            for offset in (0..count).step_by(CHUNK_SIZE) {
                let chunk_len = (count - offset).min(CHUNK_SIZE);
                let chunk_start = start
                    .checked_add(offset)
                    .and_then(|index| U14::try_from(index).ok())
                    .ok_or(MachineError::Runtime)?;
                match memory.read_ram_bytes(chunk_start, &mut chunk[..chunk_len]) {
                    Ok(()) => {
                        let text_len = chunk[..chunk_len]
                            .iter()
                            .position(|&byte| byte == 0)
                            .unwrap_or(chunk_len);
                        if text_len != 0 {
                            let text = core::str::from_utf8(&chunk[..text_len])
                                .map_err(|_| MachineError::Runtime)?;
                            writer.write_str(text).map_err(|_| MachineError::Runtime)?;
                        }
                        if text_len != chunk_len {
                            return Ok(());
                        }
                    }
                    Err(_) => {
                        // Preserve the early-terminator behavior even when a
                        // later byte in this chunk lies beyond the RAM range.
                        for inner in 0..chunk_len {
                            let index = start
                                .checked_add(offset + inner)
                                .and_then(|index| U14::try_from(index).ok())
                                .ok_or(MachineError::Runtime)?;
                            let byte = memory
                                .read_ram_byte(index)
                                .map_err(|_| MachineError::Runtime)?;
                            if byte == 0 {
                                return Ok(());
                            }
                            writer
                                .write_char(char::from(byte))
                                .map_err(|_| MachineError::Runtime)?;
                        }
                    }
                }
            }
            return Ok(());
        }
        writer.write_char('[').map_err(|_| MachineError::Runtime)?;
        for item in 0..count {
            if item != 0 {
                writer.write_str(", ").map_err(|_| MachineError::Runtime)?;
            }
            let item_address = usize::from(address)
                .checked_add(item.saturating_mul(stride))
                .and_then(|index| U14::try_from(index).ok())
                .ok_or(MachineError::Runtime)?;
            write_typed_value(
                writer,
                memory,
                item_address,
                element_index,
                depth + 1,
                first_payload_high && item == 0,
            )?;
        }
        return writer.write_char(']').map_err(|_| MachineError::Runtime);
    }
    if kind.is_record() {
        return writer
            .write_str("record")
            .map_err(|_| MachineError::Runtime);
    }
    let width = kind.width_bits().unwrap_or(14);
    let value = read_value_bits(memory, address, width, first_payload_high)?;
    match kind {
        CalendarValueType::Bool => writer
            .write_str(if value == 0 { "False" } else { "True" })
            .map_err(|_| MachineError::Runtime),
        CalendarValueType::Char => writer
            .write_char(char::from(value as u8))
            .map_err(|_| MachineError::Runtime),
        CalendarValueType::I7 | CalendarValueType::I14 => {
            let shift = 32 - u32::from(width);
            let signed = ((value << shift) as i32) >> shift;
            write!(writer, "{signed:+}").map_err(|_| MachineError::Runtime)
        }
        CalendarValueType::F14 => {
            let half = (value as u16) << 2;
            write!(writer, "{}", f16_to_f32(half)).map_err(|_| MachineError::Runtime)
        }
        CalendarValueType::Type => {
            write!(writer, "type#{value}").map_err(|_| MachineError::Runtime)
        }
        _ => write!(writer, "{value}").map_err(|_| MachineError::Runtime),
    }
}

fn f16_to_f32(half: u16) -> f32 {
    let sign = u32::from(half & 0x8000) << 16;
    let exponent = (half >> 10) & 0x1f;
    let fraction = u32::from(half & 0x03ff);
    let bits = match exponent {
        0 if fraction == 0 => sign,
        0 => {
            let leading = 31 - fraction.leading_zeros();
            let unbiased = leading as i32 - 24;
            let normalized = (fraction - (1 << leading)) << (23 - leading);
            sign | (((unbiased + 127) as u32) << 23) | normalized
        }
        0x1f => sign | (0xff << 23) | (fraction << 13),
        _ => sign | ((u32::from(exponent) + 112) << 23) | (fraction << 13),
    };
    f32::from_bits(bits)
}

impl<W: FmtWrite> WritePrintService<W> {
    fn source_map_ref(&self) -> Option<&SourceMap> {
        #[cfg(feature = "source-map")]
        {
            self.source_map.as_ref()
        }
        #[cfg(not(feature = "source-map"))]
        {
            None
        }
    }
}

fn write_trace<W: FmtWrite>(
    output: &mut W,
    instruction_pointers: &[U14],
    #[allow(unused_variables)] source_map: Option<&SourceMap>,
) -> fmt::Result {
    output.write_str("Traceback (most recent call last):")?;
    for &instruction_pointer in instruction_pointers {
        output.write_str("\n  at ")?;
        write_frame(output, instruction_pointer, source_map)?;
    }
    output.write_char('\n')
}

fn write_frame<W: FmtWrite>(
    output: &mut W,
    instruction_pointer: U14,
    #[allow(unused_variables)] source_map: Option<&SourceMap>,
) -> fmt::Result {
    #[cfg(feature = "source-map")]
    if let Some(source_map) = source_map {
        if let Some(day) = source_map.compiled_day_for_instruction(instruction_pointer) {
            if let Some(slot) = source_map.days.get(&day).and_then(|day| {
                day.slots
                    .iter()
                    .find(|slot| slot.instruction == instruction_pointer)
            }) {
                let schedule = source_map
                    .schedules
                    .iter()
                    .find(|schedule| schedule.contains_day(i32::from(day)))
                    .and_then(|schedule| schedule.header.name.as_deref())
                    .unwrap_or("schedule");
                if !slot.source.raw.is_empty() {
                    if slot.source.column != 0 {
                        return write!(
                            output,
                            "{schedule}:{}:{}: {}",
                            slot.source.line_no, slot.source.column, slot.source.raw
                        );
                    }
                    return write!(
                        output,
                        "{schedule}:{}: {}",
                        slot.source.line_no, slot.source.raw
                    );
                }
                return write!(output, "{schedule}:{}", slot.source.line_no);
            }
        }
    }
    write!(output, "0x{instruction_pointer:04X}")
}

#[cfg(feature = "std")]
pub type DefaultPrintService = WritePrintService<StdoutWriter>;
#[cfg(not(feature = "std"))]
pub type DefaultPrintService = NullPrintService;
