//! SPI-backed memory implementations for embedded 9to5 hosts.

mod sd_memory;
mod spi_memory;

pub use sd_memory::{SdBlockDevice, SdMemory, SD_BLOCK_SIZE};
pub use spi_memory::{SpiMemory, SpiZeroMemory};
