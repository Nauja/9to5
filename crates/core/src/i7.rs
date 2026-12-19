//! Seven-bit signed integer conversion helpers.

/// Signed seven-bit integer values are represented as Rust `i8` values.
#[allow(non_camel_case_types)]
pub type i7 = i8;

/// Decode the low seven bits of a byte as a signed two's-complement i7 value.
pub const fn decode_i7(bits: u8) -> i7 {
    (((bits & 0x7f) as i8) << 1) >> 1
}

/// Encode an i7 value in the low seven bits of a byte.
pub const fn encode_i7(value: i7) -> u8 {
    value as u8 & 0x7f
}
