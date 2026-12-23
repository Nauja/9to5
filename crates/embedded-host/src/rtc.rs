//! Wall-clock service for a DS3231-compatible I2C RTC.

use core::cell::RefCell;
use embedded_hal::i2c::{Error as I2cError, ErrorKind, I2c};

const ADDRESS: u8 = 0x68;
const DEFAULT_TIME_REGISTERS: [u8; 8] = [0x00, 0x00, 0x00, 0x17, 0x07, 0x01, 0x01, 0x00];

/// A wall-clock source that can provide the configured time of day.
pub trait ClockService {
    fn seconds_since_midnight(&self) -> Option<u32>;
}

impl ClockService for () {
    fn seconds_since_midnight(&self) -> Option<u32> {
        None
    }
}

/// Startup result from checking or initializing a DS3231-compatible RTC.
pub enum RtcStartupStatus {
    AlreadyValid,
    Initialized,
    Failed(&'static str, Option<ErrorKind>),
}

pub struct Ds3231Clock<I> {
    i2c: RefCell<I>,
}

impl<I: I2c> Ds3231Clock<I> {
    pub const fn new(i2c: I) -> Self {
        Self {
            i2c: RefCell::new(i2c),
        }
    }

    /// Keep a valid RTC time, or seed an unset clock to 2000-01-01 17:00:00 UTC.
    pub fn ensure_valid(&self) -> RtcStartupStatus {
        if self.seconds_since_midnight().is_some() {
            return RtcStartupStatus::AlreadyValid;
        }

        let initialized = (|| {
            let mut i2c = self.i2c.borrow_mut();
            let mut control = [0u8; 1];
            i2c.write_read(ADDRESS, &[0x0e], &mut control)
                .map_err(|error| ("reading the control register", error.kind()))?;
            i2c.write(ADDRESS, &[0x0e, control[0] & !0x80])
                .map_err(|error| ("starting the RTC oscillator", error.kind()))?;
            i2c.write(ADDRESS, &DEFAULT_TIME_REGISTERS)
                .map_err(|error| ("writing the fallback time", error.kind()))?;
            let mut status = [0u8; 1];
            i2c.write_read(ADDRESS, &[0x0f], &mut status)
                .map_err(|error| ("reading the status register", error.kind()))?;
            i2c.write(ADDRESS, &[0x0f, status[0] & !0x80])
                .map_err(|error| ("clearing the oscillator-stop flag", error.kind()))?;
            Ok::<(), (&'static str, ErrorKind)>(())
        })();

        if let Err((stage, kind)) = initialized {
            return RtcStartupStatus::Failed(stage, Some(kind));
        }
        if self.seconds_since_midnight().is_some() {
            RtcStartupStatus::Initialized
        } else {
            RtcStartupStatus::Failed("verifying the fallback time", None)
        }
    }

    /// Scan the I2C bus using read-only address probes.
    pub fn scan_i2c_addresses(&self) -> ([u8; 112], usize) {
        let mut i2c = self.i2c.borrow_mut();
        let mut addresses = [0; 112];
        let mut count = 0;
        for address in 0x08..0x78u8 {
            let mut byte = [0u8; 1];
            if i2c.read(address, &mut byte).is_ok() {
                addresses[count] = address;
                count += 1;
            }
        }
        (addresses, count)
    }

    /// Read the RTC's configured clock time. An unset/stopped RTC or I2C
    /// failure is reported as unavailable to the language runtime. The RTC
    /// does not apply or store a timezone.
    pub fn seconds_since_midnight(&self) -> Option<u32> {
        let mut i2c = self.i2c.borrow_mut();
        let mut time = [0u8; 3];
        i2c.write_read(ADDRESS, &[0x00], &mut time).ok()?;
        let mut status = [0u8; 1];
        i2c.write_read(ADDRESS, &[0x0f], &mut status).ok()?;
        if status[0] & 0x80 != 0 {
            return None; // Oscillator stop flag: time may be invalid.
        }

        let seconds = bcd(time[0] & 0x7f)?;
        let minutes = bcd(time[1] & 0x7f)?;
        let hours = if time[2] & 0x40 != 0 {
            let hour12 = bcd(time[2] & 0x1f)?;
            if !(1..=12).contains(&hour12) {
                return None;
            }
            (hour12 % 12) + if time[2] & 0x20 != 0 { 12 } else { 0 }
        } else {
            bcd(time[2] & 0x3f)?
        };
        if seconds >= 60 || minutes >= 60 || hours >= 24 {
            return None;
        }
        Some(hours * 3600 + minutes * 60 + seconds)
    }
}

impl<I: I2c> ClockService for Ds3231Clock<I> {
    fn seconds_since_midnight(&self) -> Option<u32> {
        Ds3231Clock::seconds_since_midnight(self)
    }
}

fn bcd(value: u8) -> Option<u32> {
    let tens = u32::from(value >> 4);
    let ones = u32::from(value & 0x0f);
    if tens > 9 || ones > 9 {
        return None;
    }
    Some(tens * 10 + ones)
}

#[cfg(test)]
mod tests {
    use super::bcd;

    #[test]
    fn decodes_valid_bcd_and_rejects_invalid_nibbles() {
        assert_eq!(bcd(0x00), Some(0));
        assert_eq!(bcd(0x59), Some(59));
        assert_eq!(bcd(0x6a), None);
        assert_eq!(bcd(0xa0), None);
    }
}
