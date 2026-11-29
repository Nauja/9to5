import { formatByte } from '../calendar';
import { useApp } from '../state/store';

/**
 * A day's "byte", shown per the app-wide `byteFormat` setting: its value as
 * hex, decimal, or ASCII char.
 */
export function ByteReadout({ byte }: { byte: number }) {
  const { byteFormat } = useApp();
  return (
    <span className="dh-byte" title={`this day as a byte: ${byte}`}>
      <span className="dh-val">
        <strong>{formatByte(byte, byteFormat)}</strong>
      </span>
    </span>
  );
}
