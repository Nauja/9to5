//! Fourteen-bit signed integer conversion helpers.

/// Signed fourteen-bit integer values are represented as Rust `i16` values.
#[allow(non_camel_case_types)]
pub type i14 = i16;

/// Decode the low fourteen bits of a word as a signed two's-complement i14.
pub const fn decode_i14(bits: u16) -> i14 {
    (((bits & 0x3fff) as i16) << 2) >> 2
}

/// Encode an i14 value in the low fourteen bits of a word.
pub const fn encode_i14(value: i14) -> u16 {
    value as u16 & 0x3fff
}
