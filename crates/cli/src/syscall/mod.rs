//! Builtin syscall dispatch and host I/O services.

pub mod bcd;
pub mod gpio;
mod handler;
mod id;
pub mod print;
pub mod read;
pub mod time;

pub use bcd::{Bcd, BcdType, CliCustomTypeRegistry, BCD_TAG};
pub use gpio::{GpioService, NullGpioService};
pub use handler::{BuiltinSyscallHandler, BuiltinSyscallHandlerBuilder};
pub use id::Syscall;
#[cfg(feature = "std")]
pub use print::StdoutWriter;
pub use print::{
    DefaultPrintService, NullPrintService, PrintService, WritePrintService,
    WritePrintServiceBuilder,
};
#[cfg(feature = "embedded")]
pub use read::EmbeddedReadService;
#[cfg(feature = "std")]
pub use read::StdReadService;
pub use read::{DefaultReadService, IoReadError, NullReadService, ReadService};
pub use time::{DefaultTimeService, NullTimeService, StdTimeService, TimeService};
