import type { CalendarState, Effect } from './types';
import { BITS_PER_DAY, slotAt, WORKING_HOURS } from './time';

/**
 * Write a byte into a day's working-hour bits (clears the other slots). Each
 * set bit is titled `Busy`.
 */
export function writeByteToDay(
  calendar: CalendarState,
  day: number,
  value: number,
  fx: Effect[] = [],
): void {
  for (let i = 0; i < BITS_PER_DAY; i++) {
    const slot = slotAt(day, WORKING_HOURS[i]);
    const bit = (value >> i) & 1;
    const had = calendar.has(slot);
    if (bit) {
      calendar.set(slot, 'Busy');
      if (!had) fx.push({ type: 'set', slot });
    } else {
      calendar.delete(slot);
      if (had) fx.push({ type: 'clear', slot });
    }
  }
}
