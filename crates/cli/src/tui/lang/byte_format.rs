//! How a day's byte is displayed in the grid. Port of `lang/src/byteFormat.ts`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByteFormat {
    Hex,
    Dec,
    Ascii,
}

impl ByteFormat {
    /// Cycle through the three formats (for a Display toggle key).
    pub fn next(self) -> ByteFormat {
        match self {
            ByteFormat::Hex => ByteFormat::Dec,
            ByteFormat::Dec => ByteFormat::Ascii,
            ByteFormat::Ascii => ByteFormat::Hex,
        }
    }
}

/// Render a 0–255 byte as hex (`0x4F`), decimal (`79`), or an ASCII char (`O`).
pub fn format_byte(byte: u8, format: ByteFormat) -> String {
    match format {
        ByteFormat::Dec => byte.to_string(),
        ByteFormat::Ascii => {
            if byte == 32 {
                "␣".to_string()
            } else if (33..=126).contains(&byte) {
                (byte as char).to_string()
            } else {
                format!("\\x{:02X}", byte) // non-printable: 0–31, 127–255
            }
        }
        ByteFormat::Hex => format!("0x{:02X}", byte),
    }
}
