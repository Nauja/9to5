//! Builtin syscall dispatch and host I/O services.

/// JSON documentation for the standard syscall set, used by tooling such as
/// language servers to present syscall descriptions.
pub const BUILTIN_SYSCALL_DOCUMENTATION: &str = include_str!("builtin_syscalls.json");

pub mod bcd;
pub mod gpio;
mod handler;
pub mod i2c;
mod id;
pub mod print;
pub mod read;
mod service_error;
pub mod spi;
pub mod time;

pub use bcd::BcdCustomTypeRegistry;
pub use bcd::{Bcd, BcdType, BCD_TAG};
pub use gpio::{GpioService, NullGpioService};
pub use handler::{HostSyscallHandler, HostSyscallHandlerBuilder};
#[cfg(feature = "embedded")]
pub use i2c::HalI2cService;
pub use i2c::{I2cService, I2cServiceError, NullI2cService};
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
pub use service_error::HostServiceError;
#[cfg(feature = "embedded")]
pub use spi::HalSpiService;
pub use spi::{NullSpiService, SpiService, SpiServiceError};
pub use time::{DefaultTimeService, NullTimeService, StdTimeService, TimeService};
