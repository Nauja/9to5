/**
 * Byte encodings shared by runtime `book-*` instructions and sample day-header `= <value>`.
 */

/**
 * Parse an integer literal in one of four forms:
 *   - decimal integer: "65", "-1536"
 *   - hex integer: "0x41", "-0xFF"
 *   - binary integer: "0b01000001", "-0b11"
 *   - single-char ASCII: "'a'" (single quotes, exactly one character)
 */
export function parseByteLiteral(text: string): number | null {
  const t = text.trim();
  if (/^-?\d+$/.test(t)) return Number(t);
  const hex = /^(-?)0x([0-9a-f]+)$/i.exec(t);
  if (hex) return (hex[1] ? -1 : 1) * parseInt(hex[2], 16);
  const bin = /^(-?)0b([01]+)$/i.exec(t);
  if (bin) return (bin[1] ? -1 : 1) * parseInt(bin[2], 2);
  const ch = /^'(.)'$/.exec(t);
  if (ch) return ch[1].charCodeAt(0);
  return null;
}

/** Signed range for an `n`-byte little-endian integer. */
export function signedIntLimits(byteCount: number): { min: number; max: number } {
  const bits = byteCount * 8;
  return { min: -(2 ** (bits - 1)), max: 2 ** (bits - 1) - 1 };
}

/** Unsigned range for an `n`-byte little-endian integer. */
export function unsignedIntLimits(byteCount: number): { min: number; max: number } {
  return { min: 0, max: 2 ** (byteCount * 8) - 1 };
}

/**
 * Allowed integer range for a day-header / label span of `byteCount` bytes.
 * A single day is one unsigned byte (0..255); wider spans use signed LE ranges.
 */
export function spanIntLimits(byteCount: number): { min: number; max: number } {
  if (byteCount === 1) return { min: -128, max: 255 };
  return signedIntLimits(byteCount);
}

/**
 * Encode `v` as exactly `byteCount` little-endian bytes (sign-extended when `byteCount` > 1).
 * Throws RangeError when `v` is outside the allowed range.
 * - `signed === true`  → signed range (two's-complement)
 * - `signed === false` → unsigned range (0..2^(byteCount*8)−1)
 * - `signed === undefined` → legacy `spanIntLimits` range (backward compat for day-header encoding)
 */
export function intToFixedLEBytes(v: number, byteCount: number, signed?: boolean): number[] {
  const { min, max } = signed === undefined
    ? spanIntLimits(byteCount)
    : signed
      ? signedIntLimits(byteCount)
      : unsignedIntLimits(byteCount);
  if (v < min || v > max) {
    throw new RangeError(
      `integer ${v} out of range for ${byteCount} byte(s) (${min}..${max})`,
    );
  }
  if (byteCount === 1) return [v & 0xff];
  let unsigned = v < 0 ? v + 2 ** (byteCount * 8) : v;
  const bytes: number[] = [];
  for (let i = 0; i < byteCount; i++) {
    bytes.push(unsigned & 0xff);
    unsigned = Math.floor(unsigned / 256);
  }
  return bytes;
}

/** True when `val` is a recognized day-header / extended-book literal form. */
export function isRecognizedDayHeaderValue(val: string): boolean {
  const trimmed = val.trim();
  if (!trimmed) return false;
  if (/^true$/i.test(trimmed) || /^false$/i.test(trimmed)) return true;
  if (/^"(.*)"$/.exec(trimmed)) return true;
  if (/^(-?\d+\.\d*|-?\d*\.\d+)$/.test(trimmed)) return true;
  const suffixM = /^(.*?)(i8|u8|i16|u16|i32|u32)$/i.exec(trimmed);
  if (suffixM) {
    const tok = suffixM[1].trim();
    return parseByteLiteral(tok.startsWith('+') ? tok.slice(1) : tok) !== null;
  }
  return parseByteLiteral(trimmed.startsWith('+') ? trimmed.slice(1) : trimmed) !== null;
}

/** Signed little-endian bytes for `book-int` / day-header integers (variable length). */
export function intToLEBytes(v: number): number[] {
  if (v >= 0) {
    const bytes: number[] = [];
    let rem = v;
    do {
      bytes.push(rem & 0xff);
      rem = Math.floor(rem / 256);
    } while (rem > 0);
    return bytes;
  }
  let byteCount = 1;
  while (v < -(Math.pow(2, byteCount * 8 - 1))) byteCount++;
  let unsigned = v + Math.pow(2, byteCount * 8);
  const bytes: number[] = [];
  for (let i = 0; i < byteCount; i++) {
    bytes.push(unsigned & 0xff);
    unsigned = Math.floor(unsigned / 256);
  }
  return bytes;
}

/**
 * Encode a day-header `= <value>` into consecutive `[day, byte]` pairs — same rules as
 * `book` / extended `book`: `"string"` (one char per day), float with a dot (4-byte
 * float32 LE), or an integer literal (signed LE via {@link intToFixedLEBytes} over `byteCount` bytes).
 */
export function encodeDayHeaderValue(
  day: number,
  val: string,
  byteCount = 1,
): [number, number][] {
  const trimmed = val.trim();
  if (/^true$/i.test(trimmed)) return [[day, 1]];
  if (/^false$/i.test(trimmed)) return [[day, 0]];
  const str = /^"(.*)"$/.exec(trimmed);
  if (str) {
    const out: [number, number][] = [];
    for (let i = 0; i < str[1].length; i++)
      out.push([day + i, str[1].charCodeAt(i) & 0xff]);
    return out;
  }
  const floatM = /^(-?\d+\.\d*|-?\d*\.\d+)$/.exec(trimmed);
  if (floatM) {
    const buf = new ArrayBuffer(4);
    new DataView(buf).setFloat32(0, parseFloat(floatM[1]), true);
    const bytes = new Uint8Array(buf);
    return Array.from(bytes, (b, i) => [day + i, b] as [number, number]);
  }
  const suffixM = /^(.*?)(i8|u8|i16|u16|i32|u32)$/i.exec(trimmed);
  if (suffixM) {
    const tok = suffixM[1].trim();
    const n = parseByteLiteral(tok.startsWith('+') ? tok.slice(1) : tok);
    if (n !== null) {
      const suffix = suffixM[2].toLowerCase();
      const signed = suffix[0] === 'i';
      const bytes = parseInt(suffix.slice(1)) / 8;
      return intToFixedLEBytes(n, bytes, signed).map((b, i) => [day + i, b] as [number, number]);
    }
  }
  const hasSign = trimmed[0] === '+' || trimmed[0] === '-';
  const n = parseByteLiteral(hasSign && trimmed[0] === '+' ? trimmed.slice(1) : trimmed);
  if (n === null) return [];
  return intToFixedLEBytes(n, 1, hasSign).map((b, i) => [day + i, b] as [number, number]);
}
