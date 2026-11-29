/**
 * Lightweight calendar projection for the read-only grid. Schedule syntax is parsed by
 * `9to5-ast`; this module only adapts the parsed schedule to the grid's view model.
 */

import { dayToDate, HOST_UNIX_EPOCH, hostToUnixDay, weekdayOf } from '../calendar';
import { parseSchedule } from '../examples';

export { HOST_UNIX_EPOCH, hostToUnixDay };

export const WEEKDAYS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'] as const;
export const HOURS = [9, 10, 11, 13, 14, 15, 16] as const;
const MS_PER_DAY = 86_400_000;

export type OutlineEvent = {
  /** Unix day index (UTC, days since 1970-01-01). */
  day: number;
  /** 0 = Mon … 6 = Sun. */
  weekday: number;
  hour: number;
  title: string;
};

export type OutlineLabel = {
  /** Unix day index of the label start. */
  day: number;
  name: string;
  /** Span in days (1 = single-day). */
  span: number;
};

export type ScheduleOutline = {
  name: string;
  events: OutlineEvent[];
  labels: OutlineLabel[];
  /** Monday (unix day) of the week containing the first absolute header, or null. */
  week0Monday: number | null;
};

const DATE_FMT = new Intl.DateTimeFormat('en-GB', {
  timeZone: 'UTC',
  day: 'numeric',
  month: 'short',
});

/** Host weekday for a WASM day index (year-1 epoch: day 0 = Monday). */
export function hostWeekday(day: number): number {
  return ((day % 7) + 7) % 7;
}

export function mondayOf(day: number): number {
  return day - (((day + 3) % 7) + 7) % 7;
}

export function todayUTC(): number {
  return Math.floor(Date.now() / MS_PER_DAY);
}

/** Calendar dates (UTC) for Mon…Sun starting at `weekStart`. */
export function weekDates(weekStart: number): Date[] {
  return Array.from({ length: 7 }, (_, i) => dayToDate(weekStart + i));
}

/** e.g. `29 Oct` for a UTC calendar day. */
export function formatDayDate(date: Date): string {
  return DATE_FMT.format(date);
}

/** Day → name / day → span maps for {@link dayLabelSegsInRange}. */
export function outlineLabelMaps(outline: ScheduleOutline): {
  labels: Map<number, string>;
  spans: Map<number, number>;
} {
  const labels = new Map<number, string>();
  const spans = new Map<number, number>();
  for (const { day, name, span } of outline.labels) {
    labels.set(day, name);
    if (span > 1) spans.set(day, span);
  }
  return { labels, spans };
}

export async function outlineSchedule(source: string): Promise<ScheduleOutline> {
  const parsed = await parseSchedule(source);
  const labels: OutlineLabel[] = (parsed.labels ?? []).map(([day, name, span]) => ({
    day,
    name,
    span: span ?? 1,
  }));
  const events: OutlineEvent[] = (parsed.events ?? []).map((event) => ({
    ...event,
    weekday: weekdayOf(event.day),
  }));
  const firstDay = parsed.firstDay ?? (labels.length ? Math.min(...labels.map((label) => label.day)) : undefined);

  return {
    name: parsed.name || 'Schedule',
    events,
    labels,
    week0Monday: firstDay === undefined ? null : mondayOf(firstDay),
  };
}

/** Slot title lookup: `${unixDay}-${HH}` → title. */
export function eventSlotMap(outline: ScheduleOutline): Map<string, string> {
  const map = new Map<string, string>();
  for (const e of outline.events) {
    map.set(`${e.day}-${String(e.hour).padStart(2, '0')}`, e.title);
  }
  return map;
}

/** Events on a single unix day, sorted by hour. */
export function eventsOnDay(
  slots: Map<string, string>,
  day: number,
): { hour: number; title: string }[] {
  const out: { hour: number; title: string }[] = [];
  for (const hour of HOURS) {
    const title = slots.get(`${day}-${String(hour).padStart(2, '0')}`);
    if (title !== undefined) out.push({ hour, title });
  }
  return out;
}
