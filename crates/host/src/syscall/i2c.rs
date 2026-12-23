//! Host I²C access for the `i2cselect`, `i2cread`, and `i2cwrite` syscalls.

use nineto5_core::{u14, u7};
use nineto5_lang::HostError;

/// Failure reported by an I²C host service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum I2cServiceError {
    /// The selected bus does not exist on this host.
    BusUnavailable,
    /// The bus reported an I/O failure.
    BusError,
}
impl HostError for I2cServiceError {}

/// I²C operations used by the host syscall handler.
pub trait I2cService {
    /// Check that a bus index is available before storing it in the return frame.
    fn has_bus(&self, bus: u14) -> bool;

    /// Read one byte from the selected device.
    fn read_byte(&self, bus: u14, device_address: u7) -> Result<u8, I2cServiceError>;

    /// Write one byte to the selected device.
    fn write_byte(&self, bus: u14, device_address: u7, value: u8) -> Result<(), I2cServiceError>;
}

/// I²C service used by hosts that do not provide I²C hardware.
#[derive(Debug, Default, Clone, Copy)]
pub struct NullI2cService;

impl I2cService for NullI2cService {
    fn has_bus(&self, _bus: u14) -> bool {
        false
    }

    fn read_byte(&self, _bus: u14, _device_address: u7) -> Result<u8, I2cServiceError> {
        Err(I2cServiceError::BusUnavailable)
    }

    fn write_byte(
        &self,
        _bus: u14,
        _device_address: u7,
        _value: u8,
    ) -> Result<(), I2cServiceError> {
        Err(I2cServiceError::BusUnavailable)
    }
}
