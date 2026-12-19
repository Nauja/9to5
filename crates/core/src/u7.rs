//! Native storage type for unsigned seven-bit values.

/// Largest value representable in seven bits.
pub const U7_MAX: u8 = 0x7f;

/// A 7-bit value stored in a native 8-bit integer.
#[allow(non_camel_case_types)]
pub type u7 = u8;

/// A seven-bit ASCII character stored in one calendar cell.
#[allow(non_camel_case_types)]
pub type asciichar = u7;
