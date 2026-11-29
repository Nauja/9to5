//! Conversion helpers for the compact 14-bit binary16 representation.

use crate::U14;

/// Fourteen-bit compact float payload (binary16 with its two low mantissa bits removed).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[repr(transparent)]
pub struct F14(U14);

impl F14 {
    pub const fn from_bits(bits: U14) -> Self {
        Self(bits & 0x3fff)
    }

    pub const fn bits(self) -> U14 {
        self.0
    }

    pub fn from_f32(value: f32) -> Self {
        Self(encode_f14(value))
    }
}

/// Encode an `f32` as a binary16 value rounded toward zero, dropping the two
/// least significant mantissa bits to fit in fourteen payload bits.
pub fn encode_f14(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xff) as i32;
    let fraction = bits & 0x007f_ffff;
    let half = if exponent == 0xff {
        let payload = if fraction == 0 {
            0
        } else {
            ((fraction >> 13) as u16).max(1)
        };
        sign | 0x7c00 | payload
    } else if exponent == 0 {
        sign
    } else {
        let unbiased = exponent - 127;
        let significand = (1_u32 << 23) | fraction;
        if unbiased > 15 {
            sign | 0x7c00
        } else if unbiased >= -14 {
            sign | (((unbiased + 15) as u16) << 10) | ((significand >> 13) as u16 & 0x03ff)
        } else if unbiased < -24 {
            sign
        } else {
            sign | (significand >> (-unbiased - 1)) as u16
        }
    };
    half >> 2
}
