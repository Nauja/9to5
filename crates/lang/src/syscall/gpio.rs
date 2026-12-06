//! Host GPIO access for the `gpioget` and `gpioset` builtins.

#[cfg(feature = "embedded")]
use core::cell::RefCell;
#[cfg(feature = "embedded")]
use embedded_hal::digital::{InputPin, OutputPin};
use nineto5_core::U7;

pub trait GpioService {
    fn get(&self, pin: U7) -> bool;
    fn set(&self, pin: U7, high: bool);

    /// Stop driving a pin and return it to input mode, when supported.
    fn release(&self, _pin: U7) {}
}

/// Default GPIO service for hosts without GPIO support.
#[derive(Debug, Default, Clone, Copy)]
pub struct NullGpioService;

impl GpioService for NullGpioService {
    fn get(&self, _pin: U7) -> bool {
        false
    }

    fn set(&self, _pin: U7, _high: bool) {}
}

/// GPIO service backed by a fixed-size array of host-provided pins.
///
/// The array is interior-mutable because [`GpioService`] uses shared references
/// during syscall dispatch. Pins outside the array read low and ignore writes.
#[cfg(feature = "embedded")]
pub struct HalGpioService<P, const N: usize> {
    pins: RefCell<[P; N]>,
}

#[cfg(feature = "embedded")]
impl<P, const N: usize> HalGpioService<P, N> {
    pub const fn new(pins: [P; N]) -> Self {
        Self {
            pins: RefCell::new(pins),
        }
    }
}

#[cfg(feature = "embedded")]
impl<P: InputPin + OutputPin, const N: usize> GpioService for HalGpioService<P, N> {
    fn get(&self, pin: U7) -> bool {
        self.pins
            .borrow_mut()
            .get_mut(usize::from(pin))
            .is_some_and(|pin| pin.is_high().unwrap_or(false))
    }

    fn set(&self, pin: U7, high: bool) {
        if let Some(pin) = self.pins.borrow_mut().get_mut(usize::from(pin)) {
            if high {
                let _ = pin.set_high();
            } else {
                let _ = pin.set_low();
            }
        }
    }
}
