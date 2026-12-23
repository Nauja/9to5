//! `embedded-hal` and `embedded-io` implementations of host services.

use core::cell::{Cell, RefCell};
use embedded_hal::{
    digital::{InputPin, OutputPin},
    i2c::I2c,
    spi::SpiDevice,
};
use nineto5_core::{u14, u7};
use nineto5_host::syscall::{
    GpioService, I2cService, I2cServiceError, IoReadError, ReadService, SpiService, SpiServiceError,
};

/// Character reader for any `embedded-io` byte reader.
///
/// A zero-byte read or I/O error is treated as end-of-input. Non-ASCII bytes
/// are returned as the replacement character, matching the runtime's ASCII
/// input behavior.
pub struct EmbeddedReadService<R> {
    reader: RefCell<R>,
    unread: Cell<Option<char>>,
}

impl<R> EmbeddedReadService<R> {
    pub const fn new(reader: R) -> Self {
        Self {
            reader: RefCell::new(reader),
            unread: Cell::new(None),
        }
    }

    pub fn into_reader(self) -> R {
        self.reader.into_inner()
    }
}

impl<R: embedded_io::Read> ReadService for EmbeddedReadService<R> {
    fn read(&self) -> Result<char, IoReadError> {
        if let Some(character) = self.unread.take() {
            return Ok(character);
        }
        let mut byte = [0; 1];
        match self.reader.borrow_mut().read(&mut byte) {
            Ok(0) | Err(_) => Err(IoReadError::Eof),
            Ok(_) if byte[0].is_ascii() => Ok(char::from(byte[0])),
            Ok(_) => Ok('\u{fffd}'),
        }
    }

    fn unread(&self, character: char) {
        self.unread.set(Some(character));
    }
}

/// GPIO service backed by a fixed-size array of embedded-hal pins.
///
/// Pins outside the array read low and ignore writes.
pub struct HalGpioService<P, const N: usize> {
    pins: RefCell<[P; N]>,
}

impl<P, const N: usize> HalGpioService<P, N> {
    pub const fn new(pins: [P; N]) -> Self {
        Self {
            pins: RefCell::new(pins),
        }
    }
}

impl<P: InputPin + OutputPin, const N: usize> GpioService for HalGpioService<P, N> {
    fn get(&self, pin: u7) -> bool {
        self.pins
            .borrow_mut()
            .get_mut(usize::from(pin))
            .is_some_and(|pin| pin.is_high().unwrap_or(false))
    }

    fn set(&self, pin: u7, high: bool) {
        if let Some(pin) = self.pins.borrow_mut().get_mut(usize::from(pin)) {
            if high {
                let _ = pin.set_high();
            } else {
                let _ = pin.set_low();
            }
        }
    }
}

/// I²C service backed by a fixed-size array of embedded-hal buses.
pub struct HalI2cService<I, const N: usize> {
    buses: RefCell<[I; N]>,
}

impl<I, const N: usize> HalI2cService<I, N> {
    pub const fn new(buses: [I; N]) -> Self {
        Self {
            buses: RefCell::new(buses),
        }
    }
}

impl<I: I2c, const N: usize> I2cService for HalI2cService<I, N> {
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

/// SPI service backed by a fixed-size array of embedded-hal SPI devices.
pub struct HalSpiService<S, const N: usize> {
    devices: RefCell<[S; N]>,
}

impl<S, const N: usize> HalSpiService<S, N> {
    pub const fn new(devices: [S; N]) -> Self {
        Self {
            devices: RefCell::new(devices),
        }
    }
}

impl<S: SpiDevice<u8>, const N: usize> SpiService for HalSpiService<S, N> {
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
