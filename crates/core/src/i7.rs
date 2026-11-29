//! A signed seven-bit integer stored in one byte.

/// Signed seven-bit integer (`-64..=63`) with one-byte storage.
///
/// `from_bits` interprets the low seven bits as two's-complement. This is
/// useful for signed calendar offsets, whose encoded payload remains one byte.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[repr(transparent)]
pub struct I7(u8);

impl I7 {
    pub const MIN: i8 = -64;
    pub const MAX: i8 = 63;

    /// Construct from the low seven bits in two's-complement form.
    pub const fn from_bits(value: u8) -> Self {
        Self(value & 0x7f)
    }

    /// Return the signed value represented by the seven-bit payload.
    pub const fn get(self) -> i8 {
        let value = self.0;
        if value & 0x40 == 0 {
            value as i8
        } else {
            (value | 0x80) as i8
        }
    }

    /// Return the encoded low seven bits.
    pub const fn bits(self) -> u8 {
        self.0
    }
}

impl From<I7> for i8 {
    fn from(value: I7) -> Self {
        value.get()
    }
}

impl TryFrom<i8> for I7 {
    type Error = i8;

    fn try_from(value: i8) -> Result<Self, Self::Error> {
        if (Self::MIN..=Self::MAX).contains(&value) {
            Ok(Self::from_bits(value as u8))
        } else {
            Err(value)
        }
    }
}
