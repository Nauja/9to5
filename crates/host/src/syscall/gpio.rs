//! Host GPIO access for the `gpioget` and `gpioset` builtins.

use nineto5_core::u7;

pub trait GpioService {
    fn get(&self, pin: u7) -> bool;
    fn set(&self, pin: u7, high: bool);

    /// Stop driving a pin and return it to input mode, when supported.
    fn release(&self, _pin: u7) {}
}
/// Default GPIO service for hosts without GPIO support.
#[derive(Debug, Default, Clone, Copy)]
pub struct NullGpioService;

impl GpioService for NullGpioService {
    fn get(&self, _pin: u7) -> bool {
        false
    }

    fn set(&self, _pin: u7, _high: bool) {}
}
