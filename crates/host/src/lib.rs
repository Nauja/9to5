//! Reusable syscall dispatch and host services for 9to5 runtimes.

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

#[cfg(feature = "sck")]
pub mod compiler;
#[cfg(any(
    feature = "sck",
    feature = "png",
    feature = "net",
    feature = "packer",
    feature = "bf"
))]
pub use nineto5_sck as schedule_compiler;
#[cfg(feature = "embedded")]
pub mod spi;
pub mod syscall;
pub mod types;
#[cfg(feature = "source-map")]
pub mod value_format;

#[cfg(feature = "embedded")]
pub use spi::{SdBlockDevice, SdMemory, SpiMemory, SpiZeroMemory, SD_BLOCK_SIZE};
