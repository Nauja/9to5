import type { MachineSnapshot, VmStatus } from '9to5-sck';
import type { CalendarState, Effect, LabelTable, SlotAddress } from './types';
import { BITS_PER_DAY, slotAt, weekdayOf, WORKING_HOURS, WORK_START } from './time';
import { writeByteToDay } from './writeByte';

export type MachineStatus = VmStatus;
/** Marker for an occupied slot without a corresponding source instruction. */
export const BUSY_EVENT = '\u0000busy';

/**
 * Thin run-state DTO for the editor UI. Execution lives in WASM; this only
 * mirrors snapshot fields the bureau needs to render.
 */
export type EditorMachine = {
  calendar: CalendarState;
  labels: LabelTable;
  /** Unix day → span from compiled label targets (kind/span on Calendar). */
  labelSpans: Map<number, number>;
  status: MachineStatus;
  steps: number;
  cursor: SlotAddress | null;
  output: string[];
  waitingForInput: boolean;
  blocked: boolean;
  error?: { message: string; at: SlotAddress };
  effects: Effect[];
  input: string;
  /** Read cursor into `input` (legacy JS brief); WASM host tracks this internally. */
  inputPos: number;
};

/** Idle shell used when starting a run before the first WASM snapshot arrives. */
export function createEditorMachine(
  calendar: CalendarState,
  labels: LabelTable = new Map(),
  input = '',
): EditorMachine {
  return {
    calendar: new Map(calendar),
    labels,
    labelSpans: new Map(),
    status: 'running',
    steps: 0,
    cursor: null,
    output: [],
    waitingForInput: false,
    blocked: false,
    effects: [],
    input,
    inputPos: 0,
  };
}

/** Overlay a WASM snapshot onto the previous editor machine (keeps authored calendar). */
export function applySnapshot(
  previous: EditorMachine,
  snap: MachineSnapshot,
  sourceDays?: Record<string, { slots: { source?: { raw: string } }[] }>,
  compiledToSourceDay?: Record<string, number>,
  schedules?: { start: number; span: number; source_start_day: number }[],
  labelValueBytes?: Record<string, number>,
): EditorMachine {
  // WASM `cursor.hour` is a working-hour index (0 = 09:00 … 7 = 16:00), not a clock hour.
  // WASM cursor days are compiled addresses. Resolve them to authored source days.
  let cursor = previous.cursor;
  if (snap.cursor) {
    const hourIndex = snap.cursor.hour ?? 0;
    const hour = hourIndex < BITS_PER_DAY ? WORKING_HOURS[hourIndex] : WORK_START;
    const sourceDay =
      compiledToSourceDay?.[String(snap.cursor.day)] ?? snap.cursor.day;
    cursor = slotAt(sourceDay, hour);
  }
  const status: MachineStatus =
    snap.status === 'running' ||
    snap.status === 'paused' ||
    snap.status === 'halted' ||
    snap.status === 'error'
      ? snap.status
      : previous.status;
  const sourceDayByCompiledDay = { ...(compiledToSourceDay ?? {}) };
  for (const schedule of schedules ?? []) {
    let sourceDay = schedule.source_start_day;
    for (let offset = 0; offset < schedule.span; offset++) {
      const compiledDay = schedule.start + offset;
      // Program-day and RAM-offset maps share numeric keys. The schedule's
      // mapping is authoritative for compiled program days.
      sourceDayByCompiledDay[String(compiledDay)] = sourceDay;
      do {
        sourceDay++;
      } while (weekdayOf(sourceDay) >= 5);
    }
  }
  const calendar = new Map(previous.calendar);
  for (const [compiledDayText, byte] of Object.entries(snap.dayBytes ?? {})) {
    const sourceDay = sourceDayByCompiledDay[compiledDayText] ?? Number(compiledDayText);
    const day = sourceDay;
    const slots = sourceDays?.[compiledDayText]?.slots;
    for (let index = 0; index < BITS_PER_DAY; index++) {
      const slot = slotAt(day, WORKING_HOURS[index]);
      if ((byte & (1 << index)) === 0) {
        calendar.delete(slot);
      } else {
        calendar.set(slot, slots?.[index]?.source?.raw || BUSY_EVENT);
      }
    }
  }
  for (const [sourceDayText, byte] of Object.entries(labelValueBytes ?? {})) {
    writeByteToDay(calendar, Number(sourceDayText), byte);
  }
  return {
    ...previous,
    calendar,
    cursor,
    status,
    steps: snap.steps,
    output: snap.output ? [snap.output] : [],
    waitingForInput: snap.waitingForInput,
    blocked: false,
    effects: [],
    // Runtime target spans describe the value's memory allocation, not how
    // many calendar days its source label should occupy. Keep authored label
    // spans unchanged while applying execution snapshots.
    labelSpans: previous.labelSpans,
    error: snap.error
      ? { message: snap.error, at: cursor ?? previous.cursor ?? 0 }
      : undefined,
  };
}
