//! Host-side text output services.

use super::bcd::BcdCustomTypeRegistry;
use core::cell::RefCell;
use core::fmt::{self, Write as FmtWrite};
use nineto5_lang::{
    u14, CalendarCustomTypeRegistry, CalendarType, CalendarTypeDescriptor,
    EmptyCalendarCustomTypeRegistry, MachineError, Memory, SourceMap,
};

/// Host I/O used by the builtin text syscalls.
pub trait PrintService {
    /// Print the typed value payload beginning at `value_address`.
    fn print_value(
        &self,
        _value_address: u14,
        _memory: &dyn Memory,
        _calendar_type: CalendarTypeDescriptor,
        _newline: bool,
    ) -> Result<(), MachineError>;
    /// Registry used to format host-defined record types.
    fn custom_type_registry(&self) -> &dyn CalendarCustomTypeRegistry {
        static EMPTY: EmptyCalendarCustomTypeRegistry = EmptyCalendarCustomTypeRegistry;
        &EMPTY
    }
    fn print_trace(&self, instruction_pointers: &[u14]);
    fn print_space(&self) -> Result<(), MachineError>;
    fn print_newline(&self) -> Result<(), MachineError>;
    fn flush(&self);
}

impl<T: PrintService + ?Sized> PrintService for &T {
    fn print_value(
        &self,
        d: u14,
        m: &dyn Memory,
        c: CalendarTypeDescriptor,
        n: bool,
    ) -> Result<(), MachineError> {
        (**self).print_value(d, m, c, n)
    }
    fn custom_type_registry(&self) -> &dyn CalendarCustomTypeRegistry {
        (**self).custom_type_registry()
    }
    fn print_trace(&self, trace: &[u14]) {
        (**self).print_trace(trace);
    }
    fn print_space(&self) -> Result<(), MachineError> {
        (**self).print_space()
    }
    fn print_newline(&self) -> Result<(), MachineError> {
        (**self).print_newline()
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
        _value_address: u14,
        _memory: &dyn Memory,
        _calendar_type: CalendarTypeDescriptor,
        _newline: bool,
    ) -> Result<(), MachineError> {
        Ok(())
    }
    fn print_trace(&self, _instruction_pointers: &[u14]) {}
    fn print_space(&self) -> Result<(), MachineError> {
        Ok(())
    }
    fn print_newline(&self) -> Result<(), MachineError> {
        Ok(())
    }
    fn flush(&self) {}
}
/// Print service backed by any formatter writer.
#[derive(Debug, derive_builder::Builder)]
#[builder(pattern = "owned", no_std)]
pub struct WritePrintService<W, C = BcdCustomTypeRegistry> {
    #[builder(setter(into))]
    writer: RefCell<W>,
    custom_type_registry: C,
    #[builder(default)]
    source_map: Option<SourceMap>,
}

impl<W: FmtWrite, C: CalendarCustomTypeRegistry> PrintService for WritePrintService<W, C> {
    fn print_value(
        &self,
        value_address: u14,
        memory: &dyn Memory,
        calendar_type: CalendarTypeDescriptor,
        newline: bool,
    ) -> Result<(), MachineError> {
        let mut output = self.writer.borrow_mut();
        calendar_type
            .print_value_to(
                &mut *output,
                memory,
                value_address,
                self.source_map_ref(),
                &self.custom_type_registry,
            )
            .map_err(|_| {
                MachineError::Execution(nineto5_lang::ExecutionError::InvalidExecutionState)
            })?;
        if newline {
            output.write_char('\n').map_err(|_| {
                MachineError::Execution(nineto5_lang::ExecutionError::InvalidExecutionState)
            })?;
        }
        Ok(())
    }

    fn flush(&self) {}

    fn custom_type_registry(&self) -> &dyn CalendarCustomTypeRegistry {
        &self.custom_type_registry
    }

    fn print_trace(&self, instruction_pointers: &[u14]) {
        let mut output = self.writer.borrow_mut();
        let _ = write_trace(&mut *output, instruction_pointers, self.source_map_ref());
    }

    fn print_space(&self) -> Result<(), MachineError> {
        self.writer
            .borrow_mut()
            .write_char(' ')
            .map_err(|_| MachineError::Execution(nineto5_lang::ExecutionError::InvalidExecutionState))
    }

    fn print_newline(&self) -> Result<(), MachineError> {
        self.writer
            .borrow_mut()
            .write_char('\n')
            .map_err(|_| MachineError::Execution(nineto5_lang::ExecutionError::InvalidExecutionState))
    }
}

impl<W: FmtWrite, C> fmt::Write for &WritePrintService<W, C> {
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

impl<W: FmtWrite, C> WritePrintService<W, C> {
    fn source_map_ref(&self) -> Option<&SourceMap> {
        self.source_map.as_ref()
    }
}

fn write_trace<W: FmtWrite>(
    output: &mut W,
    instruction_pointers: &[u14],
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
    instruction_pointer: u14,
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
                    .find(|schedule| schedule.contains_day(day))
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
    #[cfg(not(feature = "source-map"))]
    let _ = source_map;
    write!(output, "0x{instruction_pointer:04X}")
}

#[cfg(feature = "std")]
pub type DefaultPrintService = WritePrintService<StdoutWriter>;
#[cfg(not(feature = "std"))]
pub type DefaultPrintService = NullPrintService;
