//! SPI-backed calendar memory implementations.

pub mod sd_memory;
pub mod spi_memory;

pub use sd_memory::{SdBlockDevice, SdMemory, SD_BLOCK_SIZE};
pub use spi_memory::{SpiMemory, SpiZeroMemory};
