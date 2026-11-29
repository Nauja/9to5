import { ArrowRight } from 'react-bootstrap-icons';
import styles from '../styles/Home.module.css';

const HOURS = [
  '09:00',
  '10:00',
  '11:00',
  '12:00',
  '13:00',
  '14:00',
  '15:00',
  '16:00',
] as const;

/** One day column: 8 chars, `-` empty or a letter for an event (bit 0 = 09:00). */
export type FeatureDay = {
  label: string;
  pattern: string;
  /** Hour index 0–7 (09:00–16:00) marked as the executed PC slot. */
  cursor?: number;
};

function dayByte(pattern: string): number {
  if (pattern.length !== 8) {
    throw new Error(`Calendar pattern must contain 8 hours: ${pattern}`);
  }
  if (pattern[3] !== '-') {
    throw new Error(`Calendar examples cannot schedule an event at 12:00: ${pattern}`);
  }
  return [...pattern].reduce(
    (byte, event, hour) => {
      if (hour === 3 || event === '-') return byte;
      const bit = hour < 3 ? hour : hour - 1;
      return byte | (1 << bit);
    },
    0,
  );
}

function hexByte(n: number): string {
  return `0x${n.toString(16).toUpperCase().padStart(2, '0')}`;
}

function cellClass(
  empty: boolean,
  isCursor: boolean,
): string {
  if (isCursor) return styles.calCursor;
  return empty ? styles.calEmpty : styles.calEvent;
}

/** Instruction-set style hour×day table (same conventions as the opcode reference). */
export function FeatureCalendar({ days }: { days: FeatureDay[] }) {
  return (
    <table className={styles.featureCalendar}>
      <thead>
        <tr>
          <th scope="col">Hour</th>
          {days.map(({ label, pattern }) => (
            <th scope="col" key={label}>
              {label} {hexByte(dayByte(pattern))}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {HOURS.map((hour, i) => (
          <tr key={hour} className={i === 3 ? styles.calLunchRow : undefined}>
            <th scope="row" className={i === 3 ? styles.calDisabled : undefined}>{hour}</th>
            {days.map(({ label, pattern, cursor }) => {
              const event = pattern[i];
              const empty = event === '-';
              const isCursor = cursor === i;
              const disabled = i === 3;
              return (
                <td
                  key={`${label}-${hour}`}
                  className={disabled ? styles.calDisabled : cellClass(empty, isCursor)}
                  title={disabled ? '12:00 is reserved; events are not allowed' : isCursor ? 'Executed slot (PC)' : undefined}
                >
                  {!disabled && (isCursor ? (empty ? '▶' : `▶${event}`) : empty ? '' : event)}
                </td>
              );
            })}
          </tr>
        ))}
      </tbody>
    </table>
  );
}

/** Optional Before / After pair under a feature panel. */
export function FeatureExamplePair({
  before,
  after,
  beforeLabel = 'Before',
  afterLabel = 'After',
}: {
  before: FeatureDay[];
  after: FeatureDay[];
  beforeLabel?: string;
  afterLabel?: string;
}) {
  return (
    <div className={styles.featureExamples} aria-hidden="true">
      <div>
        <h4>{beforeLabel}</h4>
        <FeatureCalendar days={before} />
      </div>
      <div className={styles.featureExampleArrow} title={`${beforeLabel} → ${afterLabel}`}>
        <ArrowRight aria-hidden />
      </div>
      <div>
        <h4>{afterLabel}</h4>
        <FeatureCalendar days={after} />
      </div>
    </div>
  );
}

/** Single labeled calendar under a feature panel. */
export function FeatureExample({
  days,
  caption,
}: {
  days: FeatureDay[];
  caption?: string;
}) {
  return (
    <div className={styles.featureExamples} aria-hidden="true">
      <div>
        {caption ? <h4>{caption}</h4> : null}
        <FeatureCalendar days={days} />
      </div>
    </div>
  );
}
