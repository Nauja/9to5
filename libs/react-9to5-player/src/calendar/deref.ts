import type { CalendarState, LabelTable, SlotAddress } from './types';
import { dayOf, slotAt, WORK_START } from './time';

/** A resolved address: the target slot plus whether it denotes a whole day. */
export interface Resolved {
  slot: SlotAddress;
  wholeDay: boolean;
  labelDay?: number;
}

/**
 * Best-effort reminder chase for UI hover highlighting. Full address resolution
 * lives in Rust; this only handles simple `remind <label|today|…>` forms.
 */
export function reminderTarget(
  slot: SlotAddress,
  calendar: CalendarState,
  labels: LabelTable,
): Resolved | null {
  const title = calendar.get(slot);
  if (title === undefined) return null;
  const m = /^remind\s+(.+)$/i.exec(title.trim());
  if (!m) return null;
  const of = m[1].trim();
  const labelDay = labels.get(of.toLowerCase());
  if (labelDay !== undefined) {
    return { slot: slotAt(labelDay, WORK_START), wholeDay: true, labelDay };
  }
  if (/^today$/i.test(of)) return { slot: slotAt(dayOf(slot), WORK_START), wholeDay: true };
  if (/^tomorrow$/i.test(of)) return { slot: slotAt(dayOf(slot) + 1, WORK_START), wholeDay: true };
  if (/^yesterday$/i.test(of)) return { slot: slotAt(dayOf(slot) - 1, WORK_START), wholeDay: true };
  return null;
}
