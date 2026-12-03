import type { CalendarPackage, Schedule } from '9to5-sck';
import type { CalendarState } from './types';
import { advanceWeekdays, hostToUnixDay, slotAt, WORKING_HOURS } from './time';
import { writeByteToDay } from './writeByte';

export type ProjectedCalendar = {
  program: CalendarState;
  labels: Map<number, string>;
  labelSpans: Map<number, number>;
  /** Earliest unix day among entry labels/events, if any. */
  firstDay?: number;
};

function typeCapacity(calendar: CalendarPackage): number {
  return calendar.calendar_type === 'Calendar4k' ? 64 : 128;
}

function labelTargets(calendar: CalendarPackage) {
  const capacity = typeCapacity(calendar);
  const labelsStart = 2 + 2 * capacity;
  const romEnd = calendar.calendar[1] ?? 0;
  return calendar.source_map.labels
    ? Object.entries(calendar.source_map.labels).flatMap(([index, label]) => {
        const labelIndex = Number(index);
        const day = calendar.calendar[labelsStart + labelIndex];
        // The source map is authoritative for displaying a label. The target
        // table is only needed to recover its storage span, and may not be
        // addressable by this source-map index in packages whose label indices
        // include the preceding type arena.
        const kind =
          day === undefined || day < romEnd
            ? undefined
            : (calendar.calendar[day] ?? 0) >>> 7;
        const span = kind === undefined ? 1 : (calendar.calendar[2 + capacity + kind] ?? 1);
        return [{
          span,
          dataAddress: day !== undefined && day >= romEnd ? day : null,
          label,
        }];
      })
    : [];
}

function containsDay(schedule: Schedule, day: number): boolean {
  return day >= schedule.start && day < schedule.start + schedule.span;
}

/**
 * Shift the entry schedule's authored dates for a floating preview. Runtime
 * addresses stay fixed; only the source map's address-to-date projection moves.
 */
export function shiftEntryCalendar(calendar: CalendarPackage, delta: number): CalendarPackage {
  if (delta === 0) return calendar;
  const entry = calendar.source_map.entry;
  const schedule = calendar.source_map.schedules[entry];
  if (!schedule) return calendar;

  const compiledToSourceDay = { ...calendar.source_map.compiled_to_source_day };
  for (const [compiledKey, sourceDay] of Object.entries(compiledToSourceDay)) {
    const compiledDay = Number(compiledKey);
    const shifted = containsDay(schedule, compiledDay) ? sourceDay + delta : sourceDay;
    compiledToSourceDay[compiledKey] = shifted;
  }

  const labels = Object.fromEntries(
    Object.entries(calendar.source_map.labels).map(([index, label]) => [
      index,
      label.schedule === entry ? { ...label, source_day: label.source_day + delta } : label,
    ]),
  );
  const schedules = calendar.source_map.schedules.map((item, index) =>
    index === entry ? { ...item, source_start_day: item.source_start_day + delta } : item,
  );
  const days = Object.fromEntries(
    Object.entries(calendar.source_map.days).map(([compiledKey, day]) => {
      const compiledDay = Number(compiledKey);
      if (!containsDay(schedule, compiledDay)) return [compiledKey, day];
      return [compiledKey, {
        ...day,
        slots: day.slots.map((slot) => ({
          ...slot,
          source: { ...slot.source, source_day: slot.source.source_day + delta },
        })),
      }];
    }),
  );

  return {
    ...calendar,
    source_map: {
      ...calendar.source_map,
      labels,
      schedules,
      days,
      compiled_to_source_day: compiledToSourceDay,
    },
  };
}

/** Project SCK's compact runtime image and source map into the player calendar. */
export function projectCalendar(calendar: CalendarPackage): ProjectedCalendar {
  const { source_map: sourceMap } = calendar;
  const entry = sourceMap.entry;
  const program: CalendarState = new Map();
  const labels = new Map<number, string>();
  const labelSpans = new Map<number, number>();
  const schedule = sourceMap.schedules[entry];
  if (!schedule) return { program, labels, labelSpans };

  for (const [compiledDayKey, byte] of Object.entries(sourceMap.event_bytes ?? {})) {
    const compiledDay = Number(compiledDayKey);
    if (!containsDay(schedule, compiledDay)) continue;
    const slots = sourceMap.days[compiledDayKey]?.slots ?? [];
    const sourceDay =
      sourceMap.compiled_to_source_day[compiledDayKey] ??
      slots.find((slot) => slot.source.source_day !== undefined)?.source.source_day ??
      compiledDay;
    const unixDay = hostToUnixDay(sourceDay);
    if (byte) writeByteToDay(program, unixDay, byte);

    slots.forEach((slot, hourIndex) => {
      if (!(byte & (1 << hourIndex)) || !slot.source.raw.trim()) return;
      const hour = WORKING_HOURS[hourIndex];
      if (hour !== undefined) program.set(slotAt(unixDay, hour), slot.source.raw.trim());
    });
  }

  for (const { span, dataAddress, label } of labelTargets(calendar)) {
    if (label.schedule !== entry) continue;
    const unixDay = advanceWeekdays(hostToUnixDay(label.source_day), 0);
    const dot = label.name.indexOf('.');
    labels.set(unixDay, dot >= 0 ? label.name.slice(dot + 1) : label.name);
    if (span > 1) labelSpans.set(unixDay, span);
    if (dataAddress !== null) {
      for (let offset = 0; offset < span; offset++) {
        const byte = calendar.calendar[dataAddress + offset];
        if (byte !== undefined) {
          writeByteToDay(program, advanceWeekdays(unixDay, offset), byte & 0x7f);
        }
      }
    }
  }

  const allDays = [...[...program.keys()].map((slot) => Math.floor(slot / 24)), ...labels.keys()];
  return {
    program,
    labels,
    labelSpans,
    firstDay: allDays.length ? Math.min(...allDays) : undefined,
  };
}
