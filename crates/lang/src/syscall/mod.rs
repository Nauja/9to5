//! Builtin syscall dispatch and host I/O services.

pub mod gpio;
pub mod io;
mod syscall;
pub mod time;
#[cfg(feature = "uart")]
pub mod uart;

#[cfg(feature = "gpio")]
pub use gpio::HalGpioService;
pub use gpio::{GpioService, NullGpioService};
#[cfg(feature = "std")]
pub use io::StdIoService;
pub use io::{DefaultIoService, IoReadError, IoService, NullIoService};
pub(crate) use syscall::f14_to_f64;
pub use syscall::{Syscall, SyscallHandler, SyscallHandlerBuilder, SyscallInput, SyscallSignature};
pub use time::{DefaultTimeService, NullTimeService, StdTimeService, TimeService};
#[cfg(feature = "uart")]
pub use uart::UartIoService;
