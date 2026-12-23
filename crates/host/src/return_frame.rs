//! Host-specific execution state retained across nested calls.

use nineto5_core::{u14, u7};
use nineto5_lang::types::CalendarTypeDescriptor;
use nineto5_lang::{DataPointer, DefaultReturnFrame, Numeric, ReturnFrame};

/// Return frame used by hosts that keep I²C and SPI selections across syscalls.
///
/// Device selections are cloned into nested calls and restored by `return`,
/// along with the language execution state.
#[derive(Debug, Clone, Copy, Default)]
pub struct HostReturnFrame {
    inner: DefaultReturnFrame,
    i2c_bus: Option<u14>,
    i2c_device_address: Option<u7>,
    spi_device: Option<u14>,
}

impl HostReturnFrame {
    /// Currently selected I²C bus, if `select_i2c_device` has been called.
    pub const fn i2c_bus(&self) -> Option<u14> {
        self.i2c_bus
    }

    /// Currently selected seven-bit I²C device address, if selected.
    pub const fn i2c_device_address(&self) -> Option<u7> {
        self.i2c_device_address
    }

    /// Select an I²C bus and device for subsequent host syscalls.
    pub fn select_i2c_device(&mut self, bus: u14, device_address: u7) {
        self.i2c_bus = Some(bus);
        self.i2c_device_address = Some(device_address);
    }

    /// Clear the current I²C bus and device selection.
    pub fn clear_i2c_device(&mut self) {
        self.i2c_bus = None;
        self.i2c_device_address = None;
    }

    pub const fn spi_device(&self) -> Option<u14> {
        self.spi_device
    }

    pub fn select_spi_device(&mut self, device: u14) {
        self.spi_device = Some(device);
    }
}

impl ReturnFrame for HostReturnFrame {
    fn instruction_pointer(&self) -> u14 {
        self.inner.instruction_pointer()
    }

    fn set_instruction_pointer(&mut self, value: u14) {
        self.inner.set_instruction_pointer(value);
    }

    fn next_instruction_pointer(&self) -> u14 {
        self.inner.next_instruction_pointer()
    }

    fn set_next_instruction_pointer(&mut self, value: u14) {
        self.inner.set_next_instruction_pointer(value);
    }

    fn call_site(&self) -> u14 {
        self.inner.call_site()
    }

    fn set_call_site(&mut self, value: u14) {
        self.inner.set_call_site(value);
    }

    fn compare_value(&self) -> Numeric {
        self.inner.compare_value()
    }

    fn set_compare_value(&mut self, value: Numeric) {
        self.inner.set_compare_value(value);
    }

    fn data_pointer(&self) -> DataPointer {
        self.inner.data_pointer()
    }

    fn set_data_pointer(&mut self, value: DataPointer) {
        self.inner.set_data_pointer(value);
    }

    fn data_pointer_type(&self) -> CalendarTypeDescriptor {
        self.inner.data_pointer_type()
    }

    fn set_data_pointer_type(&mut self, value: CalendarTypeDescriptor) {
        self.inner.set_data_pointer_type(value);
    }
}
