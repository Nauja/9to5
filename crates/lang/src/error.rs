//! Error types shared across the language runtime and package APIs.

use crate::{CalendarTypeDescriptor, CalendarTypeIndex, CalendarTypeTag};
use nineto5_core::u14;
use thiserror::Error;

/// A memory access rejected because the address is outside the calendar range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MemoryError {
    #[error("memory backend is unavailable")]
    Unavailable,
    #[error("memory access at address {address:#06X} is out of range")]
    OutOfRange { address: u32 },
    #[error(transparent)]
    Type(#[from] TypeError),
}

impl MemoryError {
    /// Build an out-of-range error for the first inaccessible logical address.
    pub fn out_of_range(address: usize) -> Self {
        Self::OutOfRange {
            address: u32::try_from(address).unwrap_or(u32::MAX),
        }
    }
}

/// Requirements for a host-specific error carried by [`MachineError`].
pub trait HostError: Copy + core::fmt::Debug + PartialEq + Eq {}

impl HostError for core::convert::Infallible {}

/// Errors shared by machine execution and value-stack operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum TypeError {
    #[error("expected {expected_type:?}, got {actual_type:?}")]
    Mismatch {
        expected_type: CalendarTypeDescriptor,
        actual_type: CalendarTypeDescriptor,
    },
    #[error("expected type tag {expected}, got {actual_type:?}")]
    ExpectedTag {
        expected: CalendarTypeTag,
        actual_type: CalendarTypeDescriptor,
    },
    #[error("invalid {type_tag} value encoding")]
    InvalidPrimitiveValue { type_tag: CalendarTypeTag },
    #[error("cannot cast {source_type:?} to {destination_type:?}")]
    InvalidCast {
        source_type: CalendarTypeDescriptor,
        destination_type: CalendarTypeDescriptor,
    },
    #[error("unknown calendar type index {0}")]
    InvalidIndex(CalendarTypeIndex),
}

/// Failures produced by operations on the language value stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum StackError {
    #[error("stack overflow")]
    Overflow,
    #[error("stack underflow")]
    Underflow(Option<CalendarTypeDescriptor>),
    #[error(transparent)]
    Memory(#[from] MemoryError),
    #[error(transparent)]
    Type(#[from] TypeError),
}

/// Failures produced by operations on the nested return stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ReturnStackError {
    #[error("return stack overflow")]
    Overflow,
}

/// Failures produced while reading or decoding instruction memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum DecodeError {
    #[error("instruction memory ended before a return")]
    InstructionMemoryEnded,
    #[error("instruction address overflow")]
    InstructionAddressOverflow,
    #[error("invalid instruction encoding")]
    InvalidInstructionEncoding,
    #[error("invalid record path")]
    InvalidRecordPath,
    #[error("record path address overflow")]
    RecordPathAddressOverflow,
    #[error("record path array offset overflow")]
    RecordPathArrayOffsetOverflow,
    #[error("record path address is outside memory")]
    RecordPathAddressOutsideMemory,
    #[error("array index {index} is outside 0..{length}")]
    ArrayIndexOutOfBounds { index: i32, length: u14 },
}

/// Failures produced while dispatching or validating machine execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ExecutionError {
    #[error("syscall {id} failed")]
    Syscall { id: u14 },
    #[error("unknown syscall {id}")]
    UnknownSyscall { id: u14 },
    #[error("syscall {syscall_id} received invalid argument value {value}")]
    InvalidSyscallArgument { syscall_id: u14, value: u14 },
    #[error("syscall {syscall_id} expected {expected_type:?} on the stack, got {actual_type:?}")]
    ExpectedTypeOnStack {
        syscall_id: u14,
        expected_type: CalendarTypeDescriptor,
        actual_type: CalendarTypeDescriptor,
    },
    #[error("unknown label index {index}")]
    UnknownLabelIndex { index: u14 },
    #[error("control transfer target is not an instruction label")]
    InvalidControlTransferTarget,
    #[error("on cannot target a label with instructions")]
    InvalidDataPointerTarget,
    #[error("invalid machine execution state")]
    InvalidExecutionState,
}

/// Stable, allocation-free errors retained by the machine after execution fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MachineError<E = core::convert::Infallible> {
    #[error("host-specific runtime error")]
    Host(E),
    #[error(transparent)]
    Decode(#[from] DecodeError),
    #[error(transparent)]
    ReturnStack(#[from] ReturnStackError),
    #[error(transparent)]
    Stack(#[from] StackError),
    #[error(transparent)]
    Type(#[from] TypeError),
    #[error(transparent)]
    Memory(#[from] MemoryError),
    #[error(transparent)]
    Execution(#[from] ExecutionError),
}

impl<E> MachineError<E> {
    /// Lift a language-only error into the configured machine error type.
    pub fn from_standard(error: MachineError<core::convert::Infallible>) -> Self {
        match error {
            MachineError::Decode(error) => Self::Decode(error),
            MachineError::Execution(error) => Self::Execution(error),
            MachineError::ReturnStack(error) => Self::ReturnStack(error),
            MachineError::Stack(error) => Self::Stack(error),
            MachineError::Type(error) => Self::Type(error),
            MachineError::Memory(error) => Self::Memory(error),
            MachineError::Host(never) => match never {},
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineStatus<E = core::convert::Infallible> {
    Running,
    DispatchRequired(u14),
    TaskRootReturnRequired,
    Paused,
    WaitingForInput,
    Halted,
    Error(MachineError<E>),
}

impl<E: Copy> MachineStatus<E> {
    pub const fn error(self) -> Option<MachineError<E>> {
        match self {
            Self::Error(error) => Some(error),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PackageDecodeError {
    #[error("package magic is missing or invalid (expected `9T5C`)")]
    MissingOrInvalidMagic,
    #[error("invalid package: {0}")]
    InvalidPackage(#[from] postcard::Error),
}
