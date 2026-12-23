//! Host SPI access for the `spiselect` and `spitransfer` syscalls.

use nineto5_core::u14;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpiServiceError {
    DeviceUnavailable,
    BusError,
}
/// SPI operations used by the host syscall handler. `transfer` represents one
/// full-duplex transaction, keeping chip select asserted for the whole slice.
pub trait SpiService {
    fn has_device(&self, device: u14) -> bool;
    fn transfer(&self, device: u14, bytes: &mut [u8]) -> Result<(), SpiServiceError>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct NullSpiService;

impl SpiService for NullSpiService {
    fn has_device(&self, _device: u14) -> bool {
        false
    }
    fn transfer(&self, _device: u14, _bytes: &mut [u8]) -> Result<(), SpiServiceError> {
        Err(SpiServiceError::DeviceUnavailable)
    }
}
