//! 9to5 bytecode, sparse calendar storage, and compiled schedule images.
//!
//! Foundation types come from [`nineto5_core`]. AST parsing and Instruction →
//! bytecode lowering live in [`nineto5_ast`] / [`nineto5_sck`].

#![cfg_attr(not(feature = "std"), no_std)]

#[cfg(feature = "alloc")]
extern crate alloc;

#[cfg(feature = "alloc")]
pub mod bytecode;
#[cfg(feature = "alloc")]
pub mod calendar;
#[cfg(feature = "alloc")]
pub mod diagnostic;
#[cfg(feature = "alloc")]
pub mod machine;
#[cfg(feature = "alloc")]
pub mod memory;
#[cfg(feature = "alloc")]
pub mod package;
#[cfg(feature = "alloc")]
pub mod return_stack;
#[cfg(feature = "alloc")]
pub mod schedule;
#[cfg(feature = "alloc")]
pub mod source_map;
#[cfg(feature = "embedded")]
pub mod spi;
#[cfg(feature = "alloc")]
pub mod stack;
#[cfg(feature = "alloc")]
pub mod syscall;
#[cfg(feature = "alloc")]
pub mod types;

pub use nineto5_core::date;
pub use nineto5_core::{
    civil_from_days, day_from_iso, day_from_ymd, day_to_date, days_from_civil, f14, monday_of,
    weekday_of, working_hour_at, working_hour_index, CalDate, CalendarDay, DataPointer, SourceDay,
    BITS_PER_DAY, HOURS_PER_DAY, U14_MAX, U7_MAX, WORKING_HOURS, WORK_END, WORK_START,
};

#[cfg(feature = "alloc")]
pub use nineto5_core::day_to_iso;

/// Native Rust alias for a signed seven-bit language integer.
#[allow(non_camel_case_types)]
pub type i7 = nineto5_core::i7;
/// Native Rust alias for an unsigned seven-bit language integer.
#[allow(non_camel_case_types)]
pub type u7 = nineto5_core::u7;
/// Native Rust alias for a signed fourteen-bit language integer.
#[allow(non_camel_case_types)]
pub type i14 = nineto5_core::i14;
/// Native Rust alias for an unsigned fourteen-bit language integer.
#[allow(non_camel_case_types)]
pub type u14 = nineto5_core::u14;

/// Alloc/std shim — re-exported from [`nineto5_core::std`].
#[cfg(feature = "alloc")]
pub use nineto5_core::std;

#[cfg(feature = "alloc")]
pub use bytecode::{
    BranchArgKind, BranchCondition, BranchExpression, Bytecode, ExtendedArgKind, ImmediateArgKind,
    Offset, RecordPathItem, RecordPathStep, BYTECODE_OPCODE_COUNT,
};
#[cfg(feature = "alloc")]
pub use calendar::{
    Calendar, Calendar128, Calendar16k, Calendar1k, Calendar256, Calendar2k, Calendar32k,
    Calendar4k, Calendar512, Calendar8k, CalendarFixedRam, CalendarFixedRom, CalendarMetadata,
    CalendarRam, CalendarRam128, CalendarRam16k, CalendarRam1k, CalendarRam256, CalendarRam2k,
    CalendarRam32k, CalendarRam4k, CalendarRam512, CalendarRam8k, CalendarRecordIndex, CalendarRom,
    CalendarRomRam, CalendarVec, Label,
};
#[cfg(feature = "alloc")]
pub use memory::{Memory, MemoryError};
#[cfg(feature = "alloc")]
pub use package::{MemoryType, Package, PackageDecodeError};
#[cfg(feature = "alloc")]
pub use return_stack::ReturnStack;
#[cfg(feature = "alloc")]
pub use schedule::{InstructionRef, Schedule, ScheduleHeader, ScheduleHeaderValue};
#[cfg(feature = "alloc")]
pub use source_map::SourceMap;
#[cfg(all(feature = "alloc", feature = "source-map"))]
pub use source_map::{
    RecordField, RecordType, SourceMapDay, SourceMapInstruction, SourceMapLabel, SourceMapSlot,
};
#[cfg(feature = "embedded")]
pub use spi::{SdBlockDevice, SdMemory, SpiMemory, SpiZeroMemory, SD_BLOCK_SIZE};
#[cfg(feature = "alloc")]
pub use stack::Stack;
#[cfg(feature = "alloc")]
pub use types::{
    Array, ArrayType, Bcd, BcdType, BoolType, CalendarCustomTypeRegistry, CalendarPrimitiveType,
    CalendarRecordType, CalendarType, CalendarTypeDescriptor, CalendarTypeIndex, CalendarValue,
    CharType, DecodeCalendarValue, EmptyCalendarCustomTypeRegistry, F14Type, GenericRecordType,
    I14Type, I7Type, LabelType, Numeric, NumericType, Ptr, PtrType, Record, TypeType, U14Type,
    U7Type,
};

#[cfg(feature = "alloc")]
pub use diagnostic::{
    report_error, report_machine_error, write_machine_error, write_machine_error_with,
};
#[cfg(feature = "alloc")]
pub use machine::{
    BranchCond, CombineOp, ExecutionContextState, Machine, MachineError, MachineOptions,
    MachineStatus, ReturnFrame, SyscallFlow, RETURN_STACK_CAPACITY,
};
#[cfg(feature = "embedded")]
pub use syscall::EmbeddedReadService;
#[cfg(feature = "embedded")]
pub use syscall::HalGpioService;
#[cfg(feature = "alloc")]
pub use syscall::{
    DefaultPrintService, DefaultReadService, IoReadError, NullPrintService, NullReadService,
    PrintService, ReadService, WritePrintService, WritePrintServiceBuilder,
};
#[cfg(feature = "alloc")]
pub use syscall::{
    DefaultTimeService, GpioService, NullGpioService, NullTimeService, StdTimeService, Syscall,
    SyscallHandler, SyscallHandlerBuilder, TimeService,
};
#[cfg(feature = "std")]
pub use syscall::{StdReadService, StdoutWriter};
