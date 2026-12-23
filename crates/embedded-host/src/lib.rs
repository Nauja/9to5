//! Embedded hardware adapters and execution helpers for 9to5 hosts.
//!
//! [`nineto5-host`] defines the syscall service traits and builtin dispatcher.
//! This crate implements those traits with `embedded-hal` and `embedded-io`
//! devices, provides embedded memory backends, and handles the runtime's
//! syscall dispatch loop.

#![no_std]

pub mod memory {
    //! Calendar memory backends for embedded SPI and SD-card devices.
    pub use crate::spi::{SdBlockDevice, SdMemory, SpiMemory, SpiZeroMemory, SD_BLOCK_SIZE};
}

pub mod rtc;
mod runner;
pub mod spi;
pub mod syscall;

pub use rtc::{ClockService, Ds3231Clock, RtcStartupStatus};
pub use runner::run_machine;
pub use spi::{SdBlockDevice, SdMemory, SpiMemory, SpiZeroMemory, SD_BLOCK_SIZE};
pub use syscall::{EmbeddedReadService, HalGpioService, HalI2cService, HalSpiService};
