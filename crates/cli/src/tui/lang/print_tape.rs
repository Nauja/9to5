//! Printer tape accumulation. Port of the JS `appendPrintText` (`lang/src/types.ts`
//! in the main app): characters accumulate on the current (last) line; a newline
//! starts a new line; form feed clears the tape. Mutates in place (Rust idiom —
//! avoids reallocating the whole tape on every printed chunk).

/// Unescape C-style backslash sequences (`\n`, `\t`, `\r`, `\0`, `\\`, `\xHH`) — used to decode a
/// `.out` fixture's expected-output pattern (`selftest.rs`). Any unrecognized backslash
/// sequence (or a trailing lone backslash) is passed through unchanged.
pub fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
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
                let hex: String = [chars.next(), chars.next()].into_iter().flatten().collect();
                match u8::from_str_radix(&hex, 16) {
                    Ok(byte) => out.push(byte as char),
                    Err(_) => {
                        out.push('\\');
                        out.push('x');
                        out.push_str(&hex);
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

/// Fold one raw printed chunk (as passed to `printHook`) into a tape of lines.
pub fn append_print_text(lines: &mut Vec<String>, text: &str) {
    if text == "\u{000C}" {
        lines.clear();
        return;
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    let mut parts = text.split('\n');
    if let Some(first) = parts.next() {
        lines.last_mut().unwrap().push_str(first);
    }
    for part in parts {
        lines.push(part.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accumulates_on_last_line() {
        let mut lines = vec![];
        append_print_text(&mut lines, "AB");
        append_print_text(&mut lines, "CD");
        assert_eq!(lines, vec!["ABCD"]);
    }

    #[test]
    fn newline_starts_a_new_line() {
        let mut lines = vec![];
        append_print_text(&mut lines, "A");
        append_print_text(&mut lines, "\nB");
        assert_eq!(lines, vec!["A", "B"]);
    }

    #[test]
    fn form_feed_clears_the_tape() {
        let mut lines = vec![];
        append_print_text(&mut lines, "AB");
        append_print_text(&mut lines, "\u{000C}");
        append_print_text(&mut lines, "C");
        assert_eq!(lines, vec!["C"]);
    }

    #[test]
    fn unescape_handles_common_c_sequences() {
        assert_eq!(unescape("line1\\nline2"), "line1\nline2");
        assert_eq!(unescape("a\\tb"), "a\tb");
        assert_eq!(unescape("a\\rb"), "a\rb");
        assert_eq!(unescape("a\\0b"), "a\0b");
        assert_eq!(unescape("a\\\\b"), "a\\b");
        assert_eq!(unescape("a\\x41b"), "aAb");
    }

    #[test]
    fn unescape_passes_through_unrecognized_or_trailing_backslashes() {
        assert_eq!(unescape("a\\qb"), "a\\qb");
        assert_eq!(unescape("a\\"), "a\\");
        assert_eq!(unescape("a\\xZZb"), "a\\xZZb");
    }
}
