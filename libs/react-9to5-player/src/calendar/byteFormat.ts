/** How a day's byte is displayed in the grids: as hex, decimal, or an ASCII char. */
export type ByteFormat = 'hex' | 'dec' | 'ascii';

const hex2 = (b: number) => b.toString(16).padStart(2, '0').toUpperCase();

/** Render a 0–255 byte as hex (`0x4F`), decimal (`79`), or an ASCII char (`O`). */
export function formatByte(byte: number, format: ByteFormat): string {
  switch (format) {
    case 'dec':
      return String(byte);
    case 'ascii':
      if (byte === 32) return '␣';
      if (byte >= 33 && byte <= 126) return String.fromCharCode(byte);
      return `\\x${hex2(byte)}`; // non-printable: 0–31, 127–255
    default:
      return `0x${hex2(byte)}`;
  }
}
