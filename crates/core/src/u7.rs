//! Native storage type for unsigned seven-bit values.

/// Largest value representable in seven bits.
pub const U7_MAX: u8 = 0x7f;

/// A 7-bit value stored in a native 8-bit integer.
pub type U7 = u8;
/// A 7-bit character value stored in one calendar cell.
pub type Char = U7;
