//! Read/write a payload inside a PNG file.
//!
//! Port of `lang/src/png.ts` — embeds data in a `tEXt` chunk (PICO-8 calendar
//! style). Payloads are base64-encoded so arbitrary bytes survive the Latin-1
//! value field.
//!
//! A serialized `.9t5c` Calendar32k is stored under the `9to5` keyword.

use super::error::{EmbedError, LoadError};
use nineto5_lang::Package;
use std::io::{BufRead, Read};
use std::path::Path;

/// The `tEXt` keyword under which a `.9t5c` Calendar32k is stored.
const CALENDAR_CHUNK_KEYWORD: &str = "9to5";

const PNG_SIGNATURE: [u8; 8] = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];

// CRC-32 (ISO 3309), as required by PNG.
fn crc32(data: &[u8]) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (n, entry) in t.iter_mut().enumerate() {
            let mut c = n as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    0xedb88320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
            *entry = c;
        }
        t
    });
    let mut c = 0xffffffff_u32;
    for &b in data {
        c = table[((c ^ b as u32) & 0xff) as usize] ^ (c >> 8);
    }
    c ^ 0xffffffff
}

/// Build a complete PNG chunk (4-byte length + 4-byte type + data + 4-byte CRC).
fn make_chunk(chunk_type: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let len = data.len() as u32;
    let mut body = Vec::with_capacity(4 + data.len());
    body.extend_from_slice(chunk_type);
    body.extend_from_slice(data);
    let crc = crc32(&body);

    let mut out = Vec::with_capacity(4 + body.len() + 4);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc.to_be_bytes());
    out
}

struct PngChunk {
    chunk_type: [u8; 4],
    data_start: usize,
    data_len: usize,
    /// Byte offset of the first byte of this chunk's length field.
    start: usize,
    #[allow(dead_code)]
    end: usize,
}

/// Iterate PNG chunks in `png` (after the 8-byte signature).
fn iter_chunks(png: &[u8]) -> Vec<PngChunk> {
    let mut chunks = Vec::new();
    let mut pos = PNG_SIGNATURE.len();
    while pos + 12 <= png.len() {
        let len = u32::from_be_bytes([png[pos], png[pos + 1], png[pos + 2], png[pos + 3]]) as usize;
        let type_bytes = [png[pos + 4], png[pos + 5], png[pos + 6], png[pos + 7]];
        let data_start = pos + 8;
        let end = pos + 12 + len;
        if end > png.len() {
            break;
        }
        chunks.push(PngChunk {
            chunk_type: type_bytes,
            data_start,
            data_len: len,
            start: pos,
            end,
        });
        pos = end;
    }
    chunks
}

/// Insert a `tEXt` chunk carrying `payload` (base64-encoded) under `keyword`,
/// immediately before the `IEND` chunk. Returns a new byte vector; input is not mutated.
///
/// # Errors
/// Returns an error if `png` does not contain an `IEND` chunk.
fn embed_bytes(png: &[u8], keyword: &str, payload: &[u8]) -> Result<Vec<u8>, EmbedError> {
    let chunks = iter_chunks(png);
    let iend = chunks
        .iter()
        .find(|c| &c.chunk_type == b"IEND")
        .ok_or(EmbedError::NotAPng)?;
    let iend_start = iend.start;

    // Encode: keyword NUL base64(payload)
    let b64 = base64_encode(payload);
    let mut value_bytes = Vec::new();
    value_bytes.extend_from_slice(keyword.as_bytes());
    value_bytes.push(0); // NUL separator
    value_bytes.extend_from_slice(b64.as_bytes());

    let chunk = make_chunk(b"tEXt", &value_bytes);

    let mut out = Vec::with_capacity(png.len() + chunk.len());
    out.extend_from_slice(&png[..iend_start]);
    out.extend_from_slice(&chunk);
    out.extend_from_slice(&png[iend_start..]);
    Ok(out)
}

/// Decode the base64 payload under `keyword`, or `None` if absent / invalid.
fn load_embedded_bytes(png: &[u8], keyword: &str) -> Result<Option<Vec<u8>>, std::io::Error> {
    let Some(b64) = find_embedded_base64(png, keyword) else {
        return Ok(None);
    };
    let mut decoded = Vec::new();
    Base64Reader::new(b64).read_to_end(&mut decoded)?;
    Ok(Some(decoded))
}

/// Find the base64-encoded payload stored under `keyword`'s `tEXt` chunk (see
/// [`embed_bytes`]), if present — the bytes right after the `keyword\0` prefix.
fn find_embedded_base64<'a>(png: &'a [u8], keyword: &str) -> Option<&'a [u8]> {
    let prefix_len = keyword.len() + 1; // + NUL separator
    for chunk in iter_chunks(png) {
        if &chunk.chunk_type != b"tEXt" {
            continue;
        }
        let data = &png[chunk.data_start..chunk.data_start + chunk.data_len];
        if data.starts_with(keyword.as_bytes()) && data.get(keyword.len()) == Some(&0) {
            return Some(&data[prefix_len..]);
        }
    }
    None
}

/// Lazily base64-decodes a `tEXt` chunk's payload as it's read, implementing [`BufRead`]
/// directly. [`load_calendar_reader`] drains it via `read_to_end` into an owned buffer.
struct Base64Reader<'a> {
    /// Remaining, not-yet-decoded base64 source bytes.
    remaining: &'a [u8],
    /// Bytes decoded from the most recent 4-char base64 group, not yet consumed.
    decoded: [u8; 3],
    decoded_len: usize,
    decoded_pos: usize,
}

impl<'a> Base64Reader<'a> {
    fn new(b64: &'a [u8]) -> Self {
        Self {
            remaining: b64,
            decoded: [0; 3],
            decoded_len: 0,
            decoded_pos: 0,
        }
    }

    /// Decode the next base64 group (up to 4 chars, skipping `=` padding) into `decoded`.
    fn refill(&mut self) -> std::io::Result<()> {
        self.decoded_pos = 0;
        self.decoded_len = 0;

        let mut group = [0u8; 4];
        let mut group_len = 0;
        while group_len < 4 {
            let Some((&b, rest)) = self.remaining.split_first() else {
                break;
            };
            self.remaining = rest;
            if b == b'=' {
                continue;
            }
            group[group_len] = b;
            group_len += 1;
        }
        if group_len == 0 {
            return Ok(());
        }
        let invalid = |what: &str| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("invalid base64 {what}"),
            )
        };
        if group_len == 1 {
            return Err(invalid("(dangling character)"));
        }

        let a = b64_value(group[0]).ok_or_else(|| invalid("character"))?;
        let b = b64_value(group[1]).ok_or_else(|| invalid("character"))?;
        self.decoded[0] = (a << 2) | (b >> 4);
        self.decoded_len = 1;
        if group_len > 2 {
            let c = b64_value(group[2]).ok_or_else(|| invalid("character"))?;
            self.decoded[1] = (b << 4) | (c >> 2);
            self.decoded_len = 2;
            if group_len > 3 {
                let d = b64_value(group[3]).ok_or_else(|| invalid("character"))?;
                self.decoded[2] = (c << 6) | d;
                self.decoded_len = 3;
            }
        }
        Ok(())
    }
}

impl Read for Base64Reader<'_> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let buf = self.fill_buf()?;
        let n = buf.len().min(out.len());
        out[..n].copy_from_slice(&buf[..n]);
        self.consume(n);
        Ok(n)
    }
}

impl BufRead for Base64Reader<'_> {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        if self.decoded_pos >= self.decoded_len {
            self.refill()?;
        }
        Ok(&self.decoded[self.decoded_pos..self.decoded_len])
    }

    fn consume(&mut self, amt: usize) {
        self.decoded_pos = (self.decoded_pos + amt).min(self.decoded_len);
    }
}

/// Embed serialized `.9t5c` Calendar32k bytes into `png`'s `tEXt` chunk
/// under [`CALENDAR_CHUNK_KEYWORD`].
pub fn embed_calendar_buffer(png: &[u8], package: &Package) -> Result<Vec<u8>, EmbedError> {
    let calendar_bytes = package
        .to_bytes()
        .map_err(|error| EmbedError::Serialize(error.to_string()))?;
    embed_bytes(png, CALENDAR_CHUNK_KEYWORD, &calendar_bytes)
}

/// Read a `.9t5c` bytecode calendar from `calendar_path` and embed it in `png`.
pub fn embed_calendar_file(
    png: &[u8],
    calendar_path: impl AsRef<Path>,
) -> Result<Vec<u8>, EmbedError> {
    let calendar_bytes = std::fs::read(calendar_path)?;
    let package = Package::from_bytes(&calendar_bytes)
        .map_err(|error| EmbedError::Serialize(error.to_string()))?;
    embed_calendar_buffer(png, &package)
}

/// Read all of `reader`, then [`embed_calendar_buffer`].
pub fn embed_calendar_reader<R: BufRead>(
    mut reader: R,
    package: &Package,
) -> Result<Vec<u8>, EmbedError> {
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes)?;
    embed_calendar_buffer(&bytes, package)
}

/// Read the PNG calendar at `path`, embed `calendar_bytes`, and write back.
pub fn embed_calendar_path(path: impl AsRef<Path>, package: &Package) -> Result<(), EmbedError> {
    let path = path.as_ref();
    let png = std::fs::read(path)?;
    let embedded = embed_calendar_buffer(&png, package)?;
    std::fs::write(path, embedded)?;
    Ok(())
}

/// Extract the `.9t5c` / Calendar32k bytes embedded in a PNG calendar.
pub fn load_calendar_reader<R: BufRead>(mut reader: R) -> Result<Package, LoadError> {
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes)?;
    load_calendar_buffer(&bytes)
}

/// Extract the `.9t5c` / Calendar32k bytes embedded in PNG `bytes`.
pub fn load_calendar_buffer(bytes: &[u8]) -> Result<Package, LoadError> {
    let calendar_bytes =
        load_embedded_bytes(bytes, CALENDAR_CHUNK_KEYWORD)?.ok_or(LoadError::NoEmbeddedCalendar)?;
    Package::from_bytes(&calendar_bytes).map_err(|error| LoadError::Deserialize(error.to_string()))
}

/// Read the PNG calendar at `path`, then [`load_calendar_reader`].
pub fn load_calendar_path(path: impl AsRef<Path>) -> Result<Package, LoadError> {
    let file = std::fs::File::open(path)?;
    load_calendar_reader(std::io::BufReader::new(file))
}

// â”€â”€ minimal base64 implementation (avoids external dep) â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

const B64_CHARS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0];
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        out.push(B64_CHARS[(b0 >> 2) as usize] as char);
        out.push(B64_CHARS[((b0 & 3) << 4 | b1 >> 4) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_CHARS[((b1 & 0xf) << 2 | b2 >> 6) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64_CHARS[(b2 & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn b64_value(c: u8) -> Option<u8> {
    match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nineto5_lang::{Calendar, Calendar32k, SourceMap};

    fn minimal_png() -> Vec<u8> {
        // 1Ã—1 transparent PNG (valid PNG with IHDR, IDAT, IEND)
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&PNG_SIGNATURE);
        // IHDR: 1x1, 8-bit RGBA
        let ihdr_data: &[u8] = &[
            0, 0, 0, 1, // width=1
            0, 0, 0, 1, // height=1
            8, // bit depth
            2, // color type (RGB)
            0, 0, 0, // compression, filter, interlace
        ];
        bytes.extend_from_slice(&make_chunk(b"IHDR", ihdr_data));
        // minimal IDAT
        bytes.extend_from_slice(&make_chunk(
            b"IDAT",
            &[120, 1, 98, 96, 96, 96, 0, 0, 0, 2, 0, 1],
        ));
        bytes.extend_from_slice(&make_chunk(b"IEND", b""));
        bytes
    }

    #[test]
    fn embed_no_iend_returns_error() {
        let png = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
        assert!(embed_calendar_buffer(
            &png,
            &Package::new(
                nineto5_lang::CalendarType::Calendar32k,
                Calendar32k::default().as_u14_words().to_vec(),
                SourceMap::default()
            )
        )
        .is_err());
    }

    #[test]
    fn embed_calendar_buffer_roundtrips_calendar_bytes() {
        let png = minimal_png();
        let package = Package::new(
            nineto5_lang::CalendarType::Calendar32k,
            Calendar32k::default().as_u14_words().to_vec(),
            SourceMap::default(),
        );
        let embedded = embed_calendar_buffer(&png, &package).unwrap();
        let recovered = load_calendar_buffer(&embedded).unwrap();
        assert_eq!(recovered.to_bytes().unwrap(), package.to_bytes().unwrap());
    }

    #[test]
    fn load_calendar_buffer_errors_when_absent() {
        let png = minimal_png();
        assert!(matches!(
            load_calendar_buffer(&png),
            Err(LoadError::NoEmbeddedCalendar)
        ));
    }
}
