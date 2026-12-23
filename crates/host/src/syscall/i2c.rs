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

/// I²C service backed by a fixed-size array of embedded-hal buses.
///
/// The bus index passed to `i2cselect` indexes this array. Interior mutability
/// lets the shared syscall handler perform transactions through `&self`.
#[cfg(feature = "embedded")]
pub struct HalI2cService<I, const N: usize> {
    buses: core::cell::RefCell<[I; N]>,
}

#[cfg(feature = "embedded")]
impl<I, const N: usize> HalI2cService<I, N> {
    pub const fn new(buses: [I; N]) -> Self {
        Self {
            buses: core::cell::RefCell::new(buses),
        }
    }
}

#[cfg(feature = "embedded")]
impl<I, const N: usize> I2cService for HalI2cService<I, N>
where
    I: embedded_hal::i2c::I2c,
{
    fn has_bus(&self, bus: u14) -> bool {
        self.buses.borrow().get(usize::from(bus)).is_some()
    }

    fn read_byte(&self, bus: u14, device_address: u7) -> Result<u8, I2cServiceError> {
        let mut value = [0];
        self.buses
            .borrow_mut()
            .get_mut(usize::from(bus))
            .ok_or(I2cServiceError::BusUnavailable)?
            .read(u8::from(device_address), &mut value)
            .map_err(|_| I2cServiceError::BusError)?;
        Ok(value[0])
    }

    fn write_byte(&self, bus: u14, device_address: u7, value: u8) -> Result<(), I2cServiceError> {
        self.buses
            .borrow_mut()
            .get_mut(usize::from(bus))
            .ok_or(I2cServiceError::BusUnavailable)?
            .write(u8::from(device_address), &[value])
            .map_err(|_| I2cServiceError::BusError)
    }
}
