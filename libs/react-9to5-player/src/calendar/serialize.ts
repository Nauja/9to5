import { stringify as stringifyYaml } from 'yaml';
import type { CalendarState } from './types';
import { dayOf, dayToDate, hourOf, weekdayOf } from './time';

const WEEKDAY3 = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
const MONTH3 = [
  'Jan',
  'Feb',
  'Mar',
  'Apr',
  'May',
  'Jun',
  'Jul',
  'Aug',
  'Sep',
  'Oct',
  'Nov',
  'Dec',
];

/** A day index as a human date header, e.g. `Mon 08 Jun 2026`. UTC, like all slot math. */
function formatDayHeader(day: number): string {
  const d = dayToDate(day);
  return `${WEEKDAY3[weekdayOf(day)]} ${String(d.getUTCDate()).padStart(2, '0')} ${MONTH3[d.getUTCMonth()]} ${d.getUTCFullYear()}`;
}

/**
 * Emit a day-header `= value` that occupies `span` days so SCK can restore
 * array type / span when the player recompiles a bureau schedule.
 */
function spanValueSuffix(span: number): string {
  if (span <= 1) return '';
  if (span === 2) return ' = 0u16';
  if (span === 3) return ' = 0u24';
  if (span === 4) return ' = 0u32';
  return ` = [0; ${span}]`;
}

/**
 * Render a schedule as a downloadable `.9t5`: `name`/`author`/`blurb`/`today`/`input` headers,
 * then events grouped under a full-date header per day with each event listed by time. A named-day
 * label is appended to its day's header; a labeled day with no events still gets a header line.
 * Multi-day label spans are written as typed `= value` suffixes so compile keeps kind/span.
 */
export function serializeSchedule(
  name: string,
  schedule: CalendarState,
  labels: Map<number, string>,
  input: string,
  today: number,
  author = '',
  description = '',
  labelSpans: Map<number, number> = new Map(),
  libraries: readonly string[] = [],
): string {
  // The header is a YAML front-matter document; fields are emitted in this fixed order, empties
  // omitted. `schedules:` lists coworker deps so SCK can rebuild the same image on play/export.
  const meta: Record<string, unknown> = { name };
  if (author) meta.author = author;
  if (description) meta.blurb = description;
  if (libraries.length) meta.schedules = [...libraries];
  meta.today = formatDayHeader(today);
  if (input) meta.input = input;

  const lines: string[] = [stringifyYaml(meta).trimEnd(), '', '---', ''];

  const byDay = new Map<number, [number, string][]>();
  for (const [slot, title] of schedule) {
    const day = dayOf(slot);
    const list = byDay.get(day) ?? [];
    list.push([hourOf(slot), title]);
    byDay.set(day, list);
  }

  const days = [...new Set([...byDay.keys(), ...labels.keys()])].sort((a, b) => a - b);
  for (const day of days) {
    const label = labels.get(day);
    if (label) {
      const span = labelSpans.get(day) ?? 1;
      lines.push(`${formatDayHeader(day)}: ${label}${spanValueSuffix(span)}`);
    } else {
      lines.push(formatDayHeader(day));
    }
    for (const [hour, title] of (byDay.get(day) ?? []).sort((a, b) => a[0] - b[0])) {
      lines.push(`  ${String(hour).padStart(2, '0')}:00 ${title}`);
    }
    lines.push('');
  }

  return lines.join('\n').trimEnd() + '\n';
}
