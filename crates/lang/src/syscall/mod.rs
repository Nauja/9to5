//! Builtin syscall dispatch and host I/O services.

pub mod gpio;
pub mod print;
pub mod read;
mod syscall;
pub mod time;

#[cfg(feature = "gpio")]
pub use gpio::HalGpioService;
pub use gpio::{GpioService, NullGpioService};
#[cfg(feature = "std")]
pub use print::StdoutWriter;
pub use print::{
    DefaultPrintService, NullPrintService, PrintService, WritePrintService,
    WritePrintServiceBuilder,
};
#[cfg(feature = "uart")]
pub use read::EmbeddedReadService;
#[cfg(feature = "std")]
pub use read::StdReadService;
pub use read::{DefaultReadService, IoReadError, NullReadService, ReadService};
pub(crate) use syscall::f14_to_f64;
pub use syscall::{Syscall, SyscallHandler, SyscallHandlerBuilder, SyscallInput, SyscallSignature};
pub use time::{DefaultTimeService, NullTimeService, StdTimeService, TimeService};
