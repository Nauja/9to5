//! C-style string unescaping for day-header labeled values at layout time.

/// Expand C-style escapes (`\n`, `\t`, `\r`, `\0`, `\\`, `\xHH`) in `s`.
///
/// Unrecognized escapes and a trailing `\` are kept as-is (backslash preserved).
pub(crate) fn unescape_print_string(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('0') => out.push('\0'),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some('x') => {
                let a = chars.next();
                let b = chars.next();
                match (a, b) {
                    (Some(a), Some(b)) if a.is_ascii_hexdigit() && b.is_ascii_hexdigit() => {
                        let hex = format!("{a}{b}");
                        out.push(char::from(u8::from_str_radix(&hex, 16).unwrap()));
                    }
                    (a, b) => {
                        out.push_str("\\x");
                        if let Some(a) = a {
                            out.push(a);
                        }
                        if let Some(b) = b {
                            out.push(b);
                        }
                    }
                }
            }
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unescapes_common_sequences() {
        assert_eq!(unescape_print_string(r"a\nb\t"), "a\nb\t");
        assert_eq!(unescape_print_string(r"\0"), "\0");
        assert_eq!(unescape_print_string(r"\\"), "\\");
        assert_eq!(unescape_print_string(r"\x41"), "A");
    }

    #[test]
    fn preserves_unrecognized_and_trailing() {
        assert_eq!(unescape_print_string(r"\q"), "\\q");
        assert_eq!(unescape_print_string("trail\\"), "trail\\");
        assert_eq!(unescape_print_string(r"\xZ"), "\\xZ");
    }
}
