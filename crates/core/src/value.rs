//! Seven-bit digit encoding for values stored across calendar days.

/// Number of seven-bit calendar cells needed to store an integer width.
pub const fn cells_for_width(width: u8) -> u8 {
    width.div_ceil(7)
}

/// Mask to the low `width` bits (up to 28).
pub const fn mask_for_width(width: u8) -> u32 {
    if width >= 32 {
        u32::MAX
    } else if width == 0 {
        0
    } else {
        (1u32 << width) - 1
    }
}

/// Split a value into little-endian seven-bit digits. Unused output cells are 0.
pub const fn pack_u32_7(value: u32) -> [u8; 4] {
    [
        (value & 0x7f) as u8,
        ((value >> 7) & 0x7f) as u8,
        ((value >> 14) & 0x7f) as u8,
        ((value >> 21) & 0x7f) as u8,
    ]
}

/// Join little-endian seven-bit digits into a `u32`.
pub fn unpack_u32_7(digits: &[u8]) -> u32 {
    digits
        .iter()
        .take(4)
        .enumerate()
        .fold(0, |value, (index, digit)| {
            value | (u32::from(*digit & 0x7f) << (index * 7))
        })
}
