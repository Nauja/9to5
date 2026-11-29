import type { CalendarState, SlotAddress, TimeOfDay, Weekday } from './types';

export const HOURS_PER_DAY = 24;
/** First writable hour of a day (inclusive). */
export const WORK_START = 9;
/** End of writable hours (exclusive). */
export const WORK_END = 17;
/** Writable wall-clock hours; noon is intentionally omitted. */
export const WORKING_HOURS = [9, 10, 11, 13, 14, 15, 16] as const;
export const BITS_PER_DAY = WORKING_HOURS.length;

const MS_PER_HOUR = 3_600_000;
const MS_PER_DAY = 86_400_000;

/**
 * Host (year-1) day index of 1970-01-01 — `nineto5_core::UNIX_EPOCH_DAY_INDEX`.
 * WASM snapshots report host days; the bureau calendar uses Unix days (0 = 1970-01-01).
 */
export const HOST_UNIX_EPOCH = 719_162;

/** Convert a WASM host day index to a Unix day index. */
export function hostToUnixDay(hostDay: number): number {
  return hostDay - HOST_UNIX_EPOCH;
}

/** Convert a Unix day index to a WASM host day index. */
export function unixToHostDay(unixDay: number): number {
  return unixDay + HOST_UNIX_EPOCH;
}

export function dayOf(slot: SlotAddress): number {
  return Math.floor(slot / HOURS_PER_DAY);
}

export function hourOf(slot: SlotAddress): number {
  return ((slot % HOURS_PER_DAY) + HOURS_PER_DAY) % HOURS_PER_DAY;
}

export function slotAt(day: number, hour: number): SlotAddress {
  return day * HOURS_PER_DAY + hour;
}

/** The next writable slot after `slot`; 16:00 wraps to 09:00 the next day. */
export function nextWritableSlot(slot: SlotAddress): SlotAddress {
  const day = dayOf(slot);
  const hour = hourOf(slot);
  const nextHour = WORKING_HOURS.find((workingHour) => workingHour > hour);
  return nextHour === undefined
    ? slotAt(day + 1, WORK_START)
    : slotAt(day, nextHour);
}

/**
 * Fold a slot whose hour fell outside working hours back into the working window,
 * carrying whole days. Noon maps forward to 13:00. Overflow past 16:00 wraps forward
 * (17:00 → 09:00 next day), and underflow before 09:00 wraps backward through the
 * seven working slots. Used by in-place `postpone`/
 * `advance` shifts so an event spilling off the end of a day reappears on the next
 * (or previous) day instead of faulting. A whole-day term keeps the same hour, so
 * an already-writable slot is returned unchanged.
 */
export function wrapToWorking(slot: SlotAddress): SlotAddress {
  let day = dayOf(slot);
  let hour = hourOf(slot);
  if (hour === 12) return slotAt(day, 13);
  if (hour >= WORK_END) {
    let offset = hour - WORK_END;
    day += 1;
    while (offset >= BITS_PER_DAY) {
      offset -= BITS_PER_DAY;
      day += 1;
    }
    return slotAt(day, WORKING_HOURS[offset]);
  }
  if (hour < WORK_START) {
    let offset = WORK_START - hour;
    let index = 0;
    while (offset > 0) {
      index -= 1;
      if (index < 0) {
        index = BITS_PER_DAY - 1;
        day -= 1;
      }
      offset -= 1;
    }
    return slotAt(day, WORKING_HOURS[index]);
  }
  return slotAt(day, hour);
}

/** 0 = Monday … 6 = Sunday. Day 0 (1970-01-01) was a Thursday. */
export function weekdayOf(day: number): Weekday {
  return (((day + 3) % 7) + 7) % 7;
}

/** Advance across visible weekdays, omitting Saturday and Sunday. */
export function advanceWeekdays(day: number, offset: number): number {
  let current = day;
  while (weekdayOf(current) >= 5) current++;
  for (let index = 0; index < offset; index++) {
    current++;
    while (weekdayOf(current) >= 5) current++;
  }
  return current;
}

/** Writable memory is restricted to working hours. */
export function isWritable(slot: SlotAddress): boolean {
  return WORKING_HOURS.includes(hourOf(slot) as (typeof WORKING_HOURS)[number]);
}

/**
 * Days since epoch for an ISO date string (YYYY-MM-DD), or null if invalid. The year may
 * be signed and longer than four digits (e.g. `-009999-01-01`, `+012345-06-30`) so dates
 * far outside 1970 — the library region before 1970-01-01 — round-trip.
 */
export function dayFromISO(iso: string): number | null {
  const m = /^([+-]?\d{4,})-(\d{2})-(\d{2})$/.exec(iso);
  if (!m) return null;
  const ms = Date.UTC(Number(m[1]), Number(m[2]) - 1, Number(m[3]));
  const date = new Date(ms);
  // Reject overflowed dates like 2026-02-31.
  if (
    date.getUTCFullYear() !== Number(m[1]) ||
    date.getUTCMonth() !== Number(m[2]) - 1 ||
    date.getUTCDate() !== Number(m[3])
  ) {
    return null;
  }
  return ms / MS_PER_DAY;
}

/** Days since epoch for a UTC calendar date. `month` is 0-based (0 = January). */
export function dayFromYMD(year: number, month: number, dayOfMonth: number): number {
  return Math.floor(Date.UTC(year, month, dayOfMonth) / MS_PER_DAY);
}

/**
 * The calendar month a given week belongs to (ISO rule: a week belongs to the
 * month of its Thursday). `weekStart` is the Monday's day index; returns the
 * 0-based month and full year.
 */
export function monthOfWeek(weekStart: number): { year: number; month: number } {
  const thursday = dayToDate(weekStart + 3);
  return { year: thursday.getUTCFullYear(), month: thursday.getUTCMonth() };
}

/** Bit mask for a set of working-hour times within a day's byte. */
export function maskOfTimes(times: TimeOfDay[]): number {
  let mask = 0;
  for (const t of times) {
    const index = WORKING_HOURS.indexOf(t as (typeof WORKING_HOURS)[number]);
    if (index >= 0) mask |= 1 << index;
  }
  return mask;
}

/** Read a day as a byte: working hours are bits, 16:00 is the most significant. */
export function byteOfDay(calendar: CalendarState, day: number): number {
  let value = 0;
  for (let index = 0; index < BITS_PER_DAY; index++) {
    if (calendar.has(slotAt(day, WORKING_HOURS[index]))) value |= 1 << index;
  }
  return value;
}

/** All calendar math is done in UTC so slots are deterministic across timezones/DST. */
export function slotToDate(slot: SlotAddress): Date {
  return new Date(slot * MS_PER_HOUR);
}

export function dayToDate(day: number): Date {
  return new Date(day * MS_PER_DAY);
}

/**
 * A day index as an ISO `YYYY-MM-DD` date. Built from the UTC fields (not
 * `toISOString().slice(0,10)`, which mis-slices the signed six-digit extended year that
 * `Date` uses outside 0000–9999) so days in the pre-1970 library region format correctly.
 * The year keeps its sign and is zero-padded to at least four digits.
 */
export function dayToISO(day: number): string {
  const d = dayToDate(day);
  const year = d.getUTCFullYear();
  const sign = year < 0 ? '-' : '';
  const yyyy = String(Math.abs(year)).padStart(4, '0');
  const mm = String(d.getUTCMonth() + 1).padStart(2, '0');
  const dd = String(d.getUTCDate()).padStart(2, '0');
  return `${sign}${yyyy}-${mm}-${dd}`;
}

export function formatSlot(slot: SlotAddress): string {
  return `${dayToISO(dayOf(slot))} ${String(hourOf(slot)).padStart(2, '0')}:00`;
}

/** Format a slot as an absolute address expression that parseAddress accepts. */
export function formatSlotAsAddress(slot: SlotAddress): string {
  return `${dayToISO(dayOf(slot))} at ${String(hourOf(slot)).padStart(2, '0')}:00`;
}
