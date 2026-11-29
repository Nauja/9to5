//! Signed fourteen-bit integer stored in two seven-bit calendar cells.

use crate::U14;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[repr(transparent)]
pub struct I14(U14);

impl I14 {
    pub const MIN: i16 = -0x2000;
    pub const MAX: i16 = 0x1fff;

    pub const fn from_bits(bits: U14) -> Self {
        Self(bits & 0x3fff)
    }
    pub const fn bits(self) -> U14 {
        self.0
    }
    pub const fn get(self) -> i16 {
        let value = self.0 & 0x3fff;
        if value & 0x2000 == 0 {
            value as i16
        } else {
            (value | 0xc000) as i16
        }
    }
}

impl From<I14> for i16 {
    fn from(value: I14) -> Self {
        value.get()
    }
}
impl TryFrom<i16> for I14 {
    type Error = i16;
    fn try_from(value: i16) -> Result<Self, Self::Error> {
        if (Self::MIN..=Self::MAX).contains(&value) {
            Ok(Self(value as u16 & 0x3fff))
        } else {
            Err(value)
        }
    }
}
