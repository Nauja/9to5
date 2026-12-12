//! Conversion helpers for the compact 14-bit binary16 representation.

use crate::{i14, i7, u14, u7};
use core::ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Rem, RemAssign, Sub, SubAssign};

/// Fourteen-bit compact float payload (binary16 with its two low mantissa bits removed).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[repr(transparent)]
#[allow(non_camel_case_types)]
pub struct f14(u14);

impl f14 {
    pub const fn from_bits(bits: u14) -> Self {
        Self(bits & 0x3fff)
    }

    pub const fn bits(self) -> u14 {
        self.0
    }

    pub const fn is_zero(self) -> bool {
        self.0 & 0x1fff == 0
    }

    pub fn sqrt(self) -> Self {
        let value = f64::from(self);
        if value < 0.0 || value.is_nan() || value == 0.0 || value.is_infinite() {
            return Self::from(if value < 0.0 { f64::NAN } else { value });
        }
        let mut estimate = f64::from_bits((value.to_bits() >> 1) + 0x1ff8_0000_0000_0000);
        for _ in 0..8 {
            estimate = 0.5 * (estimate + value / estimate);
        }
        Self::from(estimate)
    }

    pub fn floor(self) -> Self {
        let value = f64::from(self);
        if !value.is_finite() || value == 0.0 {
            return self;
        }
        let truncated = f64::from(value as i32);
        Self::from(if truncated > value {
            truncated - 1.0
        } else {
            truncated
        })
    }

    pub fn ceil(self) -> Self {
        let value = f64::from(self);
        if !value.is_finite() || value == 0.0 {
            return self;
        }
        let truncated = f64::from(value as i32);
        Self::from(if truncated < value {
            truncated + 1.0
        } else {
            truncated
        })
    }
}

impl From<f32> for f14 {
    fn from(value: f32) -> Self {
        Self(encode_f14(value))
    }
}

impl From<f64> for f14 {
    fn from(value: f64) -> Self {
        let bits = value.to_bits();
        let sign = ((bits >> 48) & 0x8000) as u16;
        let exponent = ((bits >> 52) & 0x7ff) as i32;
        let fraction = bits & 0x000f_ffff_ffff_ffff;
        let half = if exponent == 0x7ff {
            let payload = if fraction == 0 {
                0
            } else {
                ((fraction >> 42) as u16).max(1)
            };
            sign | 0x7c00 | payload
        } else if exponent == 0 {
            sign
        } else {
            let unbiased = exponent - 1023;
            let significand = (1u64 << 52) | fraction;
            if unbiased > 15 {
                sign | 0x7c00
            } else if unbiased >= -14 {
                let truncated = significand >> 42;
                sign | (((unbiased + 15) as u16) << 10) | ((truncated as u16) & 0x03ff)
            } else if unbiased < -24 {
                sign
            } else {
                sign | (significand >> (28 - unbiased)) as u16
            }
        };
        Self::from_bits(u14::from(half >> 2))
    }
}

impl From<u7> for f14 {
    fn from(value: u7) -> Self {
        Self::from(value as f32)
    }
}

impl From<i7> for f14 {
    fn from(value: i7) -> Self {
        Self::from(value as f32)
    }
}

impl From<u14> for f14 {
    fn from(value: u14) -> Self {
        Self::from(value as f32)
    }
}

impl From<i14> for f14 {
    fn from(value: i14) -> Self {
        Self::from(value as f32)
    }
}

impl From<f14> for f64 {
    fn from(value: f14) -> Self {
        let half = (u32::from(value.bits()) << 2) as u16;
        let sign = u32::from(half & 0x8000) << 16;
        let exponent = (half >> 10) & 0x1f;
        let fraction = u32::from(half & 0x03ff);
        let result = match exponent {
            0 if fraction == 0 => sign,
            0 => {
                let leading = 31 - fraction.leading_zeros();
                let unbiased = leading as i32 - 24;
                let normalized = (fraction - (1 << leading)) << (23 - leading);
                sign | (((unbiased + 127) as u32) << 23) | normalized
            }
            0x1f => sign | (0xff << 23) | (fraction << 13),
            _ => {
                let exponent = u32::from(exponent) + (127 - 15);
                sign | (exponent << 23) | (fraction << 13)
            }
        };
        f64::from(f32::from_bits(result))
    }
}

impl From<f14> for u7 {
    fn from(value: f14) -> Self {
        f64::from(value) as Self
    }
}

impl From<f14> for i7 {
    fn from(value: f14) -> Self {
        f64::from(value) as Self
    }
}

impl From<f14> for u14 {
    fn from(value: f14) -> Self {
        f64::from(value) as Self
    }
}

impl From<f14> for i14 {
    fn from(value: f14) -> Self {
        f64::from(value) as Self
    }
}

impl core::fmt::Display for f14 {
    fn fmt(&self, output: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(output, "{}", f64::from(*self))
    }
}

macro_rules! impl_f14_op {
    ($trait:ident, $method:ident, $op:tt) => {
        impl $trait for f14 {
            type Output = Self;

            fn $method(self, right: Self) -> Self::Output {
                Self::from(f64::from(self) $op f64::from(right))
            }
        }
    };
}

impl_f14_op!(Add, add, +);
impl_f14_op!(Sub, sub, -);
impl_f14_op!(Mul, mul, *);
impl_f14_op!(Div, div, /);
impl_f14_op!(Rem, rem, %);

macro_rules! impl_f14_assign_op {
    ($trait:ident, $method:ident, $op:tt) => {
        impl $trait for f14 {
            fn $method(&mut self, right: Self) {
                *self = *self $op right;
            }
        }
    };
}

impl_f14_assign_op!(AddAssign, add_assign, +);
impl_f14_assign_op!(SubAssign, sub_assign, -);
impl_f14_assign_op!(MulAssign, mul_assign, *);
impl_f14_assign_op!(DivAssign, div_assign, /);
impl_f14_assign_op!(RemAssign, rem_assign, %);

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
