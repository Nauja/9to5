import { useMemo, useState } from 'react';
import { byteOfDay } from '../calendar';
import { reminderTarget, type Resolved } from '../calendar';
import { dayOf, dayToDate, slotAt, WORK_START } from '../calendar';
import type { SlotAddress } from '../calendar';
import { displayCalendar, useApp } from '../state/store';
import { labelTable } from '../state/programs';
import { dayLabelSegsInRange } from '../state/labels';
import { ByteReadout } from './ByteReadout';
import { EventTitle } from './EventTitle';
import { LabelSegBar } from './LabelSegBar';
import { kindOf } from './kind';
import { BUSY_EVENT } from '../calendar';

const DISPLAY_HOURS = [9, 10, 11, 12, 13, 14, 15, 16] as const;

const DAY_FMT = new Intl.DateTimeFormat('en-GB', {
  timeZone: 'UTC',
  weekday: 'short',
});
const DATE_FMT = new Intl.DateTimeFormat('en-GB', {
  timeZone: 'UTC',
  day: '2-digit',
  month: 'short',
});

export function WeekGrid() {
  const state = useApp();
  const calendar = displayCalendar(state);
  const { weekStart, mode, machine } = state;

  const dayCount = 5;
  const days = useMemo(
    () => Array.from({ length: dayCount }, (_, i) => weekStart + i),
    [dayCount, weekStart],
  );
  const today = state.today;

  const fx = useMemo(() => {
    const map = new Map<SlotAddress, 'fx-set' | 'fx-clear'>();
    if (mode === 'run' && machine) {
      for (const e of machine.effects) map.set(e.slot, e.type === 'set' ? 'fx-set' : 'fx-clear');
    }
    return map;
  }, [mode, machine]);

  const cursor = mode === 'run' && machine?.status !== 'halted' ? machine?.cursor : null;
  const faultAt = mode === 'run' ? machine?.error?.at : null;

  // Where a hovered reminder event points (chasing indirection); a date-only
  // reminder highlights the whole day, a dated-and-timed one a single cell.
  const [pointed, setPointed] = useState<Resolved | null>(null);
  const labels = useMemo(() => labelTable(state.labels), [state.labels]);

  const userLabelSegs = useMemo(
    () =>
      dayLabelSegsInRange(
        [{ labels: state.labels, spans: state.labelSpans }],
        weekStart,
        weekStart + dayCount - 1,
      ),
    [state.labels, state.labelSpans, weekStart, dayCount],
  );
  const isPointed = (slot: SlotAddress) =>
    pointed !== null &&
    (pointed.wholeDay ? dayOf(slot) === dayOf(pointed.slot) : slot === pointed.slot);
  const pinSlot =
    pointed === null
      ? null
      : pointed.wholeDay
        ? slotAt(dayOf(pointed.slot), WORK_START)
        : pointed.slot;

  return (
    <>
      <div className="week-grid">
        <div className="wg-corner" />
        {days.map((day) => {
          const byte = byteOfDay(calendar, day);
          const userSeg = userLabelSegs.get(day);
          return (
            <div
              className="wg-dayhead"
              key={day}
            >
              <div className="dh-top">
                <span className="dh-name">
                  {DAY_FMT.format(dayToDate(day))}
                  <ByteReadout byte={byte} />
                </span>
                {day === today && <span className="dh-today">●today</span>}
              </div>
              <span className="dh-date">{DATE_FMT.format(dayToDate(day))}</span>
              {userSeg && <LabelSegBar seg={userSeg} />}
            </div>
          );
        })}

        {DISPLAY_HOURS.map((hour) => {
          const lunch = hour === 12;
          return [
            <div
              className={`wg-hour${lunch ? ' lunch-hour' : ''}`}
              key={`h${hour}`}
              title={lunch ? '12:00 is reserved; events are not allowed' : undefined}
            >
              {String(hour).padStart(2, '0')}:00
            </div>,
            ...days.map((day) => {
              const slot = slotAt(day, hour);
              const title = lunch ? undefined : calendar.get(slot);
              const classes = ['wg-cell'];
              if (lunch) classes.push('lunch-hour');
              if (mode === 'run') classes.push('run-mode');
              if (slot === cursor) classes.push('cursor');
              if (slot === faultAt) classes.push('fault');
              if (isPointed(slot)) classes.push('pointed');
              const effect = fx.get(slot);
              if (effect) classes.push(effect);
              return (
                <div
                  key={`${slot}:${effect ? machine?.steps : ''}`}
                  className={classes.join(' ')}
                  aria-disabled={lunch || undefined}
                  title={lunch ? '12:00 is reserved; events are not allowed' : undefined}
                  onMouseEnter={() => setPointed(!lunch && title !== undefined && title !== BUSY_EVENT ? reminderTarget(slot, calendar, labels) : null)}
                  onMouseLeave={() => setPointed(null)}
                >
                  {!lunch && slot === cursor && <span className="cursor-pin">▶ PC</span>}
                  {!lunch && slot === pinSlot && <span className="pointed-pin">↳ target</span>}
                  {title !== undefined && (
                    <div
                      className={`evt ${kindOf(title)}`}
                    >
                      <EventTitle title={title} />
                    </div>
                  )}
                </div>
              );
            }),
          ];
        })}

        <div className="wg-closed">17:00 · office closed · non-writable memory</div>
      </div>
    </>
  );
}
