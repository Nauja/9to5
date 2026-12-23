//! Runtime diagnostic formatting helpers.

use crate::{
    u14, CalendarTypeDescriptor, DecodeError, ExecutionError, Machine, MachineError, MachineStatus,
    Memory, ReturnFrame, ReturnStack, StackError, TypeError, RETURN_STACK_CAPACITY,
};
use core::fmt;

/// Write a runtime error without allocating.
pub fn write_machine_error<W: fmt::Write, C>(
    output: &mut W,
    error: MachineError<C>,
) -> fmt::Result {
    write_machine_error_with(output, error, |out, descriptor| {
        write!(out, "{descriptor:?}")
    })
}

/// Write a runtime error, allowing callers with source metadata to name types.
pub fn write_machine_error_with<W, F, C>(
    output: &mut W,
    error: MachineError<C>,
    mut type_name: F,
) -> fmt::Result
where
    W: fmt::Write,
    F: FnMut(&mut W, CalendarTypeDescriptor) -> fmt::Result,
{
    use MachineError::*;
    match error {
        Decode(DecodeError::InstructionMemoryEnded) => {
            output.write_str("instruction memory ended before a return")
        }
        Decode(DecodeError::InstructionAddressOverflow) => {
            output.write_str("instruction address overflow")
        }
        Stack(error @ StackError::Overflow) => write!(output, "{error}"),
        ReturnStack(crate::ReturnStackError::Overflow) => output.write_str("return stack overflow"),
        Stack(StackError::Underflow(Some(expected_type))) => {
            output.write_str("stack underflow while expecting ")?;
            type_name(output, expected_type)
        }
        Stack(error @ StackError::Underflow(None)) => write!(output, "{error}"),
        Execution(ExecutionError::Syscall { id }) => write!(output, "syscall {id} failed"),
        Execution(ExecutionError::UnknownSyscall { id }) => {
            write!(output, "unknown syscall {id}")
        }
        Execution(ExecutionError::InvalidSyscallArgument { syscall_id, value }) => {
            write!(
                output,
                "syscall {syscall_id} received invalid argument value {value}"
            )
        }
        Execution(ExecutionError::ExpectedTypeOnStack {
            syscall_id,
            expected_type,
            actual_type,
        }) => {
            write!(output, "syscall {syscall_id} expects ")?;
            type_name(output, expected_type)?;
            output.write_str(" on the stack, got ")?;
            type_name(output, actual_type)
        }
        Type(error) => write_type_error(output, error, &mut type_name),
        Memory(crate::MemoryError::Unavailable) => {
            output.write_str("memory backend is unavailable")
        }
        Memory(crate::MemoryError::OutOfRange { address }) => {
            write!(
                output,
                "memory access at address 0x{address:04X} is out of range"
            )
        }
        Memory(crate::MemoryError::Type(error)) => write_type_error(output, error, &mut type_name),
        Stack(StackError::Type(error)) => write_type_error(output, error, &mut type_name),
        Stack(error) => write!(output, "{error}"),
        Execution(ExecutionError::UnknownLabelIndex { index }) => {
            write!(output, "unknown label index {index}")
        }
        Decode(DecodeError::InvalidInstructionEncoding) => {
            output.write_str("invalid instruction encoding")
        }
        Decode(DecodeError::InvalidRecordPath) => output.write_str("invalid record path"),
        Decode(DecodeError::ArrayIndexOutOfBounds { index, length }) => {
            write!(output, "array index {index} is outside 0..{length}")
        }
        Decode(DecodeError::RecordPathAddressOverflow) => {
            output.write_str("record path address overflow")
        }
        Decode(DecodeError::RecordPathArrayOffsetOverflow) => {
            output.write_str("record path array offset overflow")
        }
        Decode(DecodeError::RecordPathAddressOutsideMemory) => {
            output.write_str("record path address is outside memory")
        }
        Execution(ExecutionError::InvalidControlTransferTarget) => {
            output.write_str("control transfer target is not an instruction label")
        }
        Execution(ExecutionError::InvalidDataPointerTarget) => {
            output.write_str("on cannot target a label with instructions")
        }
        Execution(ExecutionError::InvalidExecutionState) => {
            output.write_str("invalid machine execution state")
        }
        Host(_) => output.write_str("host-specific runtime error"),
    }
}

fn write_type_error<W, F>(output: &mut W, error: TypeError, type_name: &mut F) -> fmt::Result
where
    W: fmt::Write,
    F: FnMut(&mut W, CalendarTypeDescriptor) -> fmt::Result,
{
    match error {
        TypeError::Mismatch {
            expected_type,
            actual_type,
        } => {
            output.write_str("expected ")?;
            type_name(output, expected_type)?;
            output.write_str(", got ")?;
            type_name(output, actual_type)
        }
        TypeError::ExpectedTag {
            expected,
            actual_type,
        } => {
            write!(output, "expected type tag {expected}, got ")?;
            type_name(output, actual_type)
        }
        TypeError::InvalidPrimitiveValue { type_tag } => {
            write!(output, "invalid {} value encoding", type_tag.name())
        }
        TypeError::InvalidCast {
            source_type,
            destination_type,
        } => {
            output.write_str("cannot cast ")?;
            type_name(output, source_type)?;
            output.write_str(" to ")?;
            type_name(output, destination_type)
        }
        TypeError::InvalidIndex(index) => write!(output, "unknown calendar type index {index}"),
    }
}

/// Write an address-only traceback and the retained machine error.
pub fn report_machine_error<W: fmt::Write, C>(
    output: &mut W,
    trace: &[u14],
    error: MachineError<C>,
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
pub fn report_error<
    W: fmt::Write,
    M: Memory,
    F: ReturnFrame,
    S: ReturnStack<F> + Default,
    E: crate::HostError,
>(
    output: &mut W,
    machine: &Machine<M, F, S, E>,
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
