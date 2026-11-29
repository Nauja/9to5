//! Byte-literal parsing shared by the instruction parser and its integer-width checks.

use nineto5_core::std::vec::Vec;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntLimits {
    pub min: i64,
    pub max: i64,
}

pub fn parse_byte_literal(text: &str) -> Option<i64> {
    let text = text.trim();
    let decimal = text.strip_prefix('-').unwrap_or(text);
    if !decimal.is_empty() && decimal.bytes().all(|byte| byte.is_ascii_digit()) {
        return text.parse::<i64>().ok();
    }
    let (negative, digits) = text.strip_prefix('-').map_or((false, text), |v| (true, v));
    let n = if let Some(hex) = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
    {
        i64::from_str_radix(hex, 16).ok()
    } else if let Some(bin) = digits
        .strip_prefix("0b")
        .or_else(|| digits.strip_prefix("0B"))
    {
        i64::from_str_radix(bin, 2).ok()
    } else {
        None
    };
    if let Some(n) = n {
        return Some(if negative { -n } else { n });
    }
    let chars: Vec<char> = text.chars().collect();
    if chars.len() == 3 && chars[0] == '\'' && chars[2] == '\'' {
        Some(chars[1] as i64)
    } else {
        None
    }
}
