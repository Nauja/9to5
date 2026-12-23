//! Runtime diagnostic formatting helpers.

use crate::{
    u14, CalendarTypeDescriptor, Machine, MachineError, MachineStatus, Memory, ReturnFrame,
    ReturnStack, RETURN_STACK_CAPACITY,
};
use core::fmt;

/// Write a runtime error without allocating.
pub fn write_machine_error<W: fmt::Write>(output: &mut W, error: MachineError) -> fmt::Result {
    write_machine_error_with(output, error, |out, descriptor| {
        write!(out, "{descriptor:?}")
    })
}

/// Write a runtime error, allowing callers with source metadata to name types.
pub fn write_machine_error_with<W, F>(
    output: &mut W,
    error: MachineError,
    mut type_name: F,
) -> fmt::Result
where
    W: fmt::Write,
    F: FnMut(&mut W, CalendarTypeDescriptor) -> fmt::Result,
{
    use MachineError::*;
    match error {
        InstructionMemoryEnded => output.write_str("instruction memory ended before a return"),
        InstructionAddressOverflow => output.write_str("instruction address overflow"),
        StackOverflow => output.write_str("stack overflow"),
        ReturnStackOverflow => output.write_str("return stack overflow"),
        StackUnderflow => output.write_str("stack underflow"),
        UnshelveAsTypeTooLargeForStack { type_index } => {
            write!(output, "type index {type_index}")?;
            output.write_str(" is too large for the available stack in unshelve as")
        }
        Syscall { id } => write!(output, "syscall {id} failed"),
        InvalidSyscallArgument { syscall_id, value } => {
            write!(
                output,
                "syscall {syscall_id} received invalid argument value {value}"
            )
        }
        UnknownSyscall { id } => write!(output, "unknown syscall {id}"),
        ExpectedTypeOnStack {
            syscall_id,
            expected_type,
            actual_type,
        } => {
            write!(output, "syscall {syscall_id} expects ")?;
            type_name(output, expected_type)?;
            output.write_str(" on the stack, got ")?;
            type_name(output, actual_type)
        }
        TypeMismatch {
            expected_type,
            actual_type,
        } => {
            output.write_str("expected ")?;
            type_name(output, expected_type)?;
            output.write_str(", got ")?;
            type_name(output, actual_type)
        }
        ExpectedTypeCategory {
            expected,
            actual_type,
        } => {
            write!(output, "expected {expected}, got ")?;
            type_name(output, actual_type)
        }
        InvalidPrimitiveValue { type_tag } => {
            write!(output, "invalid {} value encoding", type_tag.name())
        }
        InvalidTypeCast {
            source_type,
            destination_type,
        } => {
            output.write_str("cannot cast ")?;
            type_name(output, source_type)?;
            output.write_str(" to ")?;
            type_name(output, destination_type)
        }
        Memory(crate::MemoryError::Unavailable) => {
            output.write_str("memory backend is unavailable")
        }
        Memory(crate::MemoryError::OutOfRange { address }) => {
            write!(
                output,
                "memory access at address 0x{address:04X} is out of range"
            )
        }
        InvalidValueSize => output.write_str("typed value has an invalid size"),
        InvalidTypeIndex(index) => write!(output, "unknown calendar type index {index}"),
        UnknownLabelIndex { index } => write!(output, "unknown label index {index}"),
        InvalidInstructionEncoding => output.write_str("invalid instruction encoding"),
        InvalidRecordPath => output.write_str("invalid record path"),
        ArrayIndexOutOfBounds { index, length } => {
            write!(output, "array index {index} is outside 0..{length}")
        }
        RecordPathAddressOverflow => output.write_str("record path address overflow"),
        RecordPathArrayOffsetOverflow => output.write_str("record path array offset overflow"),
        RecordPathAddressOutsideMemory => output.write_str("record path address is outside memory"),
        InvalidControlTransferTarget => {
            output.write_str("control transfer target is not an instruction label")
        }
        InvalidDataPointerTarget => output.write_str("on cannot target a label with instructions"),
        InvalidExecutionState => output.write_str("invalid machine execution state"),
        Runtime => output.write_str("runtime error"),
    }
}

/// Write an address-only traceback and the retained machine error.
pub fn report_machine_error<W: fmt::Write>(
    output: &mut W,
    trace: &[u14],
    error: MachineError,
) -> fmt::Result {
    output.write_str("Traceback (most recent call last):")?;
    for instruction_pointer in trace {
        write!(output, "\n  at 0x{instruction_pointer:04X}")?;
    }
    output.write_str("\n\nError: ")?;
    write_machine_error(output, error)?;
    output.write_char('\n')
}

/// Write the retained machine error and its address-only traceback.
pub fn report_error<W: fmt::Write, M: Memory, F: ReturnFrame, S: ReturnStack<F> + Default>(
    output: &mut W,
    machine: &Machine<M, F, S>,
) -> fmt::Result {
    let MachineStatus::Error(error) = machine.status else {
        return Ok(());
    };
    let mut trace = [0; RETURN_STACK_CAPACITY + 1];
    let mut len = 0;
    let stack_len = machine.size().min(RETURN_STACK_CAPACITY);
    for frame in machine.frames()[..stack_len].iter().rev() {
        trace[len] = frame.call_site();
        len += 1;
    }
    trace[len] = machine.frame.instruction_pointer();
    len += 1;
    report_machine_error(output, &trace[..len], error)
}
