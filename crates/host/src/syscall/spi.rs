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

#[cfg(feature = "embedded")]
pub struct HalSpiService<S, const N: usize> {
    devices: core::cell::RefCell<[S; N]>,
}

#[cfg(feature = "embedded")]
impl<S, const N: usize> HalSpiService<S, N> {
    pub const fn new(devices: [S; N]) -> Self {
        Self {
            devices: core::cell::RefCell::new(devices),
        }
    }
}

#[cfg(feature = "embedded")]
impl<S: embedded_hal::spi::SpiDevice<u8>, const N: usize> SpiService for HalSpiService<S, N> {
    fn has_device(&self, device: u14) -> bool {
        self.devices.borrow().get(usize::from(device)).is_some()
    }

    fn transfer(&self, device: u14, bytes: &mut [u8]) -> Result<(), SpiServiceError> {
        self.devices
            .borrow_mut()
            .get_mut(usize::from(device))
            .ok_or(SpiServiceError::DeviceUnavailable)?
            .transfer_in_place(bytes)
            .map_err(|_| SpiServiceError::BusError)
    }
}
