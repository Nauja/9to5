use crate::{ArenaIndex, CalendarValueType, IoReadError, IoService, MachineError, Memory, U14};
use core::cell::Cell;
use core::fmt::{self, Write as FmtWrite};
use embedded_io::{Read, ReadReady, Write};

/// Character I/O adapter for an embedded UART implementing `embedded-io`.
///
/// `rp2040-hal`'s enabled UART implements these traits. Reads check readiness
/// first so the interpreter can yield with `NoInput` instead of blocking when
/// the UART receive FIFO is empty.
pub struct UartIoService<U> {
    uart: core::cell::RefCell<U>,
    unread: Cell<Option<char>>,
}

impl<U> UartIoService<U> {
    pub const fn new(uart: U) -> Self {
        Self {
            uart: core::cell::RefCell::new(uart),
            unread: Cell::new(None),
        }
    }

    pub fn into_uart(self) -> U {
        self.uart.into_inner()
    }
}

struct UartTextWriter<'a, U>(&'a mut U);

impl<U: Write> FmtWrite for UartTextWriter<'_, U> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.0.write_all(text.as_bytes()).map_err(|_| fmt::Error)
    }
}

fn uart_format_error() -> MachineError {
    MachineError::Runtime
}

fn read_value_bits(
    memory: &dyn Memory,
    address: U14,
    width: u8,
    first_payload_high: bool,
) -> Result<u32, MachineError> {
    let count = usize::from(width.div_ceil(7));
    let mut value = 0u32;
    for offset in 0..count {
        let index = usize::from(address)
            .checked_add(offset)
            .and_then(|index| U14::try_from(index).ok())
            .ok_or_else(|| MachineError::Runtime)?;
        let _ = first_payload_high;
        let byte = memory
            .read_ram_byte(index)
            .map_err(|_| MachineError::Runtime)?;
        value |= u32::from(byte & 0x7f) << (offset * 7);
    }
    Ok(value & ((1u32 << width) - 1))
}

fn write_uart_value<U: Write>(
    writer: &mut UartTextWriter<'_, U>,
    memory: &dyn Memory,
    address: U14,
    type_index: ArenaIndex,
    depth: usize,
    first_payload_high: bool,
) -> Result<(), MachineError> {
    if depth > 32 {
        return writer.write_str("…").map_err(|_| uart_format_error());
    }
    let kind = memory
        .get_type(type_index)
        .map_err(|_| MachineError::Runtime)?;

    if let Some(target_index) = kind.pointer_target() {
        let pointer = read_value_bits(memory, address, 14, first_payload_high)? as U14;
        let actual_index = ArenaIndex::from(target_index);
        let actual_kind = memory
            .get_type(actual_index)
            .map_err(|_| MachineError::Runtime)?;
        if actual_kind.is_pointer() || actual_kind == CalendarValueType::Label {
            return write!(writer, "{pointer}").map_err(|_| uart_format_error());
        }
        return write_uart_value(writer, memory, pointer, actual_index, depth + 1, false);
    }

    if let Some(element_index) = kind.array_element() {
        let element_index = ArenaIndex::from(element_index);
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
            for offset in 0..count {
                let index = usize::from(address)
                    .checked_add(offset)
                    .and_then(|index| U14::try_from(index).ok())
                    .ok_or_else(|| MachineError::Runtime)?;
                let byte = memory
                    .read_ram_byte(index)
                    .map_err(|_| MachineError::Runtime)?;
                if byte == 0 {
                    break;
                }
                writer
                    .write_char(char::from(byte))
                    .map_err(|_| uart_format_error())?;
            }
            return Ok(());
        }
        writer.write_char('[').map_err(|_| uart_format_error())?;
        for item in 0..count {
            if item != 0 {
                writer.write_str(", ").map_err(|_| uart_format_error())?;
            }
            let item_address = usize::from(address)
                .checked_add(item.saturating_mul(stride))
                .and_then(|index| U14::try_from(index).ok())
                .ok_or_else(|| MachineError::Runtime)?;
            write_uart_value(
                writer,
                memory,
                item_address,
                element_index,
                depth + 1,
                first_payload_high && item == 0,
            )?;
        }
        return writer.write_char(']').map_err(|_| uart_format_error());
    }

    if kind.is_record() {
        return writer.write_str("record").map_err(|_| uart_format_error());
    }

    let width = kind.width_bits().unwrap_or(14);
    let value = read_value_bits(memory, address, width, first_payload_high)?;
    match kind {
        CalendarValueType::Bool => writer
            .write_str(if value == 0 { "False" } else { "True" })
            .map_err(|_| uart_format_error()),
        CalendarValueType::Char => writer
            .write_char(char::from(value as u8))
            .map_err(|_| uart_format_error()),
        CalendarValueType::I7 | CalendarValueType::I14 => {
            let shift = 32 - u32::from(width);
            let signed = ((value << shift) as i32) >> shift;
            write!(writer, "{signed:+}").map_err(|_| uart_format_error())
        }
        CalendarValueType::F14 => {
            let half = (value as u16) << 2;
            write!(writer, "{}", f16_to_f32(half)).map_err(|_| uart_format_error())
        }
        CalendarValueType::Type => write!(writer, "type#{value}").map_err(|_| uart_format_error()),
        _ => write!(writer, "{value}").map_err(|_| uart_format_error()),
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

impl<U> IoService for UartIoService<U>
where
    U: ReadReady + Read + Write,
{
    fn print_trace(&self, instruction_pointers: &[ArenaIndex]) {
        let mut uart = self.uart.borrow_mut();
        let mut writer = UartTextWriter(&mut *uart);
        let _ = writer.write_str("Traceback (most recent call last):");
        for instruction_pointer in instruction_pointers {
            let _ = write!(writer, "\n  at 0x{instruction_pointer:04X}");
        }
        let _ = writer.write_char('\n');
    }

    fn report_machine_error(&self, instruction_pointers: &[ArenaIndex], error: MachineError) {
        let mut uart = self.uart.borrow_mut();
        let mut writer = UartTextWriter(&mut *uart);
        let _ = writer.write_str("Traceback (most recent call last):");
        for instruction_pointer in instruction_pointers {
            let _ = write!(writer, "\n  at 0x{instruction_pointer:04X}");
        }
        let _ = write!(writer, "\n\nError: {}\n", error.message());
    }

    fn print_value(
        &self,
        day_index: U14,
        type_index: ArenaIndex,
        memory: &dyn Memory,
        newline: bool,
    ) -> Result<(), MachineError> {
        let mut uart = self.uart.borrow_mut();
        let mut writer = UartTextWriter(&mut *uart);
        write_uart_value(
            &mut writer,
            memory,
            day_index.checked_add(1).ok_or_else(uart_format_error)?,
            type_index,
            0,
            false,
        )?;
        if newline {
            writer.write_char('\n').map_err(|_| uart_format_error())?;
        }
        Ok(())
    }

    fn read(&self) -> Result<char, IoReadError> {
        if let Some(character) = self.unread.take() {
            return Ok(character);
        }
        let mut uart = self.uart.borrow_mut();
        if !uart.read_ready().unwrap_or(false) {
            return Err(IoReadError::NoInput);
        }

        let mut byte = [0; 1];
        match uart.read(&mut byte) {
            Ok(0) => Err(IoReadError::NoInput),
            Ok(_) => Ok(char::from(byte[0])),
            Err(_) => Err(IoReadError::Eof),
        }
    }

    fn unread(&self, character: char) {
        self.unread.set(Some(character));
    }

    fn flush(&self) {
        let _ = self.uart.borrow_mut().flush();
    }
}
