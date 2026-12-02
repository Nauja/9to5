//! UTC time read from a DS3231-compatible I2C RTC.

use core::cell::RefCell;
use embedded_hal::i2c::I2c;

const ADDRESS: u8 = 0x68;

pub struct Ds3231Clock<I> {
    i2c: RefCell<I>,
}

impl<I: I2c> Ds3231Clock<I> {
    pub const fn new(i2c: I) -> Self {
        Self {
            i2c: RefCell::new(i2c),
        }
    }

    /// Read and validate the RTC's current time. An unset/stopped RTC or I2C
    /// failure is reported as unavailable to the language runtime.
    pub fn utc_seconds_since_midnight(&self) -> Option<u32> {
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
