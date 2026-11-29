import { useMemo, useState } from 'react';
import { byteOfDay } from '../calendar';
import { dayLabelSegsInRange } from '../state/labels';
import {
  dayFromYMD,
  dayOf,
  dayToDate,
  monthOfWeek,
  slotAt,
  weekdayOf,
  WORKING_HOURS,
} from '../calendar';
import { displayCalendar, mondayOf, useApp, useDispatch } from '../state/store';
import { DayPopup } from './DayPopup';

const MONTH_FMT = new Intl.DateTimeFormat('en-GB', { timeZone: 'UTC', month: 'long' });
const DOW_FMT = new Intl.DateTimeFormat('en-GB', { timeZone: 'UTC', weekday: 'narrow' });

/** Number of set bits in a day's byte — how many working hours hold an event. */
function popcount(byte: number): number {
  let n = 0;
  for (let b = byte; b; b >>= 1) n += b & 1;
  return n;
}

export function YearGrid() {
  const state = useApp();
  const dispatch = useDispatch();
  const calendar = displayCalendar(state);
  const { weekStart, mode, machine } = state;
  const today = state.today;

  // While running, mark the day the program counter is on, like the month view.
  const cursor = mode === 'run' && machine && machine.status !== 'halted' ? machine.cursor : null;
  const cursorDay = cursor !== null ? dayOf(cursor) : null;

  const { year } = monthOfWeek(weekStart);

  // The day whose detail popup is shown, plus the cursor position anchoring it.
  const [hover, setHover] = useState<{ day: number; x: number; y: number } | null>(null);

  // One mini-month per calendar month: whole Mon-first weeks covering each month.
  const months = useMemo(
    () =>
      Array.from({ length: 12 }, (_, month) => {
        const firstDay = dayFromYMD(year, month, 1);
        const lastDay = dayFromYMD(year, month + 1, 0);
        const start = mondayOf(firstDay);
        const weeks = Math.ceil((lastDay - start + 1) / 7);
        return {
          month,
          name: MONTH_FMT.format(dayToDate(firstDay)),
          days: Array.from({ length: weeks * 7 }, (_, i) => start + i)
            .filter((day) => weekdayOf(day) < 5),
        };
      }),
    [year],
  );

  // Monday-first weekday initials, shared across all months.
  const monday = mondayOf(today);
  const dows = Array.from({ length: 5 }, (_, i) => DOW_FMT.format(dayToDate(monday + i)));

  const openWeek = (day: number) => {
    dispatch({ type: 'week', weekStart: mondayOf(day) });
    dispatch({ type: 'view', viewMode: 'week' });
  };

  // Detail of the hovered day, mirroring the Month view's cell content.
  let popup = null;
  if (hover) {
    const events: { hour: number; title: string }[] = [];
    for (const hour of WORKING_HOURS) {
      const title = calendar.get(slotAt(hover.day, hour));
      if (title !== undefined) events.push({ hour, title });
    }
    const labelSeg = dayLabelSegsInRange(
      [{ labels: state.labels, spans: state.labelSpans }],
      hover.day,
      hover.day,
    ).get(hover.day);
    popup = (
      <DayPopup
        x={hover.x}
        y={hover.y}
        date={dayToDate(hover.day)}
        labelSeg={labelSeg}
        byte={byteOfDay(calendar, hover.day)}
        events={events}
        isToday={hover.day === today}
        isCursor={hover.day === cursorDay}
      />
    );
  }

  return (
    <>
      <div className="year-grid">
      {months.map(({ month, name, days }) => (
        <div className="yg-month" key={month}>
          <div className="yg-title">{name}</div>
          <div className="yg-dow">
            {dows.map((d, i) => (
              <span key={i}>{d}</span>
            ))}
          </div>
          <div className="yg-days">
            {days.map((day) => {
              const date = dayToDate(day);
              const inMonth = date.getUTCMonth() === month;
              const count = inMonth ? popcount(byteOfDay(calendar, day)) : 0;

              const classes = ['yg-cell', `yg-d${count}`];
              if (!inMonth) classes.push('out-of-month');
              if (day === today) classes.push('today');
              if (day === cursorDay) classes.push('cursor');

              return (
                <button
                  type="button"
                  className={classes.join(' ')}
                  key={day}
                  onClick={() => openWeek(day)}
                  onMouseEnter={
                    inMonth ? (e) => setHover({ day, x: e.clientX, y: e.clientY }) : undefined
                  }
                  onMouseMove={
                    inMonth ? (e) => setHover({ day, x: e.clientX, y: e.clientY }) : undefined
                  }
                  onMouseLeave={
                    inMonth ? () => setHover((h) => (h?.day === day ? null : h)) : undefined
                  }
                >
                  {inMonth ? date.getUTCDate() : ''}
                </button>
              );
            })}
          </div>
        </div>
      ))}
      </div>
      {popup}
    </>
  );
}
