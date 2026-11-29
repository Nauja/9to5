import { useMemo } from 'react';
import { byteOfDay } from '../calendar';
import { dayLabelSegsInRange } from '../state/labels';
import {
  dayFromYMD,
  dayOf,
  dayToDate,
  hourOf,
  monthOfWeek,
  slotAt,
  WORKING_HOURS,
} from '../calendar';
import { displayCalendar, mondayOf, useApp, useDispatch } from '../state/store';
import { ByteReadout } from './ByteReadout';
import { EventTitle } from './EventTitle';
import { LabelSegBar } from './LabelSegBar';
import { kindOf } from './kind';

const DOW_FMT = new Intl.DateTimeFormat('en-GB', { timeZone: 'UTC', weekday: 'short' });

export function MonthGrid() {
  const state = useApp();
  const dispatch = useDispatch();
  const calendar = displayCalendar(state);
  const { weekStart, mode, machine } = state;
  const today = state.today;

  // While running, mark the day (and event line) the program counter is on,
  // mirroring the week view's cursor highlight at day granularity.
  const cursor = mode === 'run' && machine && machine.status !== 'halted' ? machine.cursor : null;
  const cursorDay = cursor !== null ? dayOf(cursor) : null;
  const cursorHour = cursor !== null ? hourOf(cursor) : null;

  const { year, month } = monthOfWeek(weekStart);

  // Whole weeks (Mon-first) covering the target month.
  const { gridStart, days } = useMemo(() => {
    const firstDay = dayFromYMD(year, month, 1);
    const lastDay = dayFromYMD(year, month + 1, 0);
    const start = mondayOf(firstDay);
    const span = lastDay - start + 1;
    const weeks = Math.ceil(span / 7);
    return {
      gridStart: start,
      days: Array.from({ length: weeks * 7 }, (_, i) => start + i).filter((day) => {
        const weekday = dayToDate(day).getUTCDay();
        return weekday !== 0 && weekday !== 6;
      }),
    };
  }, [year, month]);

  const userLabelSegs = useMemo(() => {
    if (days.length === 0) return new Map();
    return dayLabelSegsInRange(
      [{ labels: state.labels, spans: state.labelSpans }],
      days[0],
      days[days.length - 1],
    );
  }, [state.labels, state.labelSpans, days]);

  // Weekday header labels, taken from the first rendered row.
  const dows = Array.from({ length: 5 }, (_, i) => DOW_FMT.format(dayToDate(gridStart + i)));

  const openWeek = (day: number) => {
    dispatch({ type: 'week', weekStart: mondayOf(day) });
    dispatch({ type: 'view', viewMode: 'week' });
  };

  return (
    <div className="month-grid">
      {dows.map((name, i) => (
        <div className="mg-dow" key={`dow${i}`}>
          {name}
        </div>
      ))}

      {days.map((day) => {
        const date = dayToDate(day);
        const inMonth = date.getUTCMonth() === month && date.getUTCFullYear() === year;
        const userSeg = userLabelSegs.get(day);
        const events: { hour: number; title: string }[] = [];
        for (const hour of WORKING_HOURS) {
          const title = calendar.get(slotAt(day, hour));
          if (title !== undefined) events.push({ hour, title });
        }

        const classes = ['month-cell'];
        if (!inMonth) classes.push('out-of-month');
        if (day === today) classes.push('today');
        if (day === cursorDay) classes.push('cursor');

        return (
          <div
            className={classes.join(' ')}
            key={day}
            onClick={() => openWeek(day)}
            title="open this week"
          >
            <div className="mc-head">
              <span className="mc-date-row">
                <span className="mc-date">{String(date.getUTCDate()).padStart(2, '0')}</span>
                <ByteReadout byte={byteOfDay(calendar, day)} />
              </span>
              <span className="mc-marks">
                {day === cursorDay && <span className="mc-pc">▶ PC</span>}
                {day === today && <span className="dh-today">●today</span>}
              </span>
            </div>

            {userSeg && <LabelSegBar seg={userSeg} />}

            {events.length > 0 && (
              <ul className="mc-events">
                {events.map((e) => (
                  <li
                    key={e.hour}
                    className={`mc-event ${kindOf(e.title)}${
                      day === cursorDay && e.hour === cursorHour ? ' cursor' : ''
                    }`}
                  >
                    <span className="mc-time">{String(e.hour).padStart(2, '0')}</span>
                    <EventTitle title={e.title} className="mc-title" />
                  </li>
                ))}
              </ul>
            )}
          </div>
        );
      })}
    </div>
  );
}
