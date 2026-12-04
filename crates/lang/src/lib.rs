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
pub mod immediate;
#[cfg(feature = "alloc")]
pub mod machine;
#[cfg(feature = "alloc")]
pub mod memory;
#[cfg(feature = "alloc")]
pub mod package;
#[cfg(feature = "alloc")]
pub mod schedule;
#[cfg(feature = "alloc")]
pub mod source_map;
#[cfg(feature = "spi")]
pub mod spi;
#[cfg(feature = "alloc")]
pub mod syscall;

#[cfg(feature = "alloc")]
pub use immediate::ImmediateValue;
pub use nineto5_core::date;
pub use nineto5_core::{
    civil_from_days, day_from_iso, day_from_ymd, day_to_date, days_from_civil, monday_of,
    weekday_of, working_hour_at, working_hour_index, CalDate, CalendarDay, DataPointer,
    BITS_PER_DAY, F14, HOURS_PER_DAY, I14, U14, U14_MAX, U7, U7_MAX, WORKING_HOURS, WORK_END,
    WORK_START,
};

#[cfg(feature = "alloc")]
pub use nineto5_core::day_to_iso;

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
    Calendar4k, Calendar512, Calendar64, Calendar8k, CalendarFixedRam, CalendarFixedRom,
    CalendarMetadata, CalendarRam, CalendarRam128, CalendarRam16k, CalendarRam1k, CalendarRam256,
    CalendarRam2k, CalendarRam4k, CalendarRam512, CalendarRam8k, CalendarRom, CalendarRom128,
    CalendarRom16k, CalendarRom1k, CalendarRom256, CalendarRom2k, CalendarRom4k, CalendarRom512,
    CalendarRom8k, CalendarRomRam, CalendarTypeIndex, CalendarValueType, CalendarVec, Label,
};
#[cfg(feature = "alloc")]
pub use memory::{Memory, MemoryError};
#[cfg(feature = "alloc")]
pub use package::{CalendarType, Package, PackageDecodeError};
#[cfg(feature = "alloc")]
pub use schedule::{InstructionRef, Schedule, ScheduleHeader, ScheduleHeaderValue};
#[cfg(feature = "alloc")]
pub use source_map::SourceMap;
#[cfg(all(feature = "alloc", feature = "source-map"))]
pub use source_map::{
    RecordField, RecordType, SourceMapDay, SourceMapInstruction, SourceMapLabel, SourceMapSlot,
};
#[cfg(feature = "spi")]
pub use spi::{SdBlockDevice, SdMemory, SpiMemory, SpiZeroMemory, SD_BLOCK_SIZE};

#[cfg(feature = "alloc")]
pub use diagnostic::{
    report_error, report_machine_error, write_machine_error, write_machine_error_with,
};
#[cfg(feature = "alloc")]
pub use machine::{
    BranchCond, CombineOp, ExecutionContextState, Machine, MachineError, MachineOptions,
    MachineStatus, ReturnFrame, SyscallFlow, RETURN_STACK_CAPACITY,
};
#[cfg(feature = "uart")]
pub use syscall::EmbeddedReadService;
#[cfg(all(feature = "alloc", feature = "gpio"))]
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
