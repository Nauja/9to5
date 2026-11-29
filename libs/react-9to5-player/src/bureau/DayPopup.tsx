import { useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { ByteReadout } from './ByteReadout';
import { EventTitle } from './EventTitle';
import { LabelSegBar } from './LabelSegBar';
import { kindOf } from './kind';
import type { LabelSeg } from '../state/labels';

const DATE_FMT = new Intl.DateTimeFormat('en-GB', {
  timeZone: 'UTC',
  weekday: 'short',
  day: '2-digit',
  month: 'short',
  year: 'numeric',
});

/** Gap kept between the cursor and the card, and between the card and the viewport edge. */
const OFFSET = 14;
const MARGIN = 8;

interface DayPopupProps {
  x: number;
  y: number;
  date: Date;
  /** User label bar inside a day. */
  labelSeg?: LabelSeg;
  byte: number;
  events: { hour: number; title: string }[];
  isToday: boolean;
  isCursor: boolean;
}

/**
 * A compact floating card mirroring the Month view's day cell. Rendered into
 * document.body so it escapes the grid's overflow, follows the cursor, and flips
 * away from whichever viewport edge it would otherwise spill over.
 */
export function DayPopup({ x, y, date, labelSeg, byte, events, isToday, isCursor }: DayPopupProps) {
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const { width, height } = el.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    // Prefer below-right of the cursor; flip when that would overflow.
    let left = x + OFFSET + width > vw - MARGIN ? x - OFFSET - width : x + OFFSET;
    let top = y + OFFSET + height > vh - MARGIN ? y - OFFSET - height : y + OFFSET;
    // Clamp so a corner cursor can never push the card outside the viewport.
    left = Math.max(MARGIN, Math.min(left, vw - MARGIN - width));
    top = Math.max(MARGIN, Math.min(top, vh - MARGIN - height));
    setPos({ left, top });
  }, [x, y, byte, events, labelSeg]);

  return createPortal(
    <div
      ref={ref}
      className="yg-popup"
      style={{
        left: pos?.left ?? x + OFFSET,
        top: pos?.top ?? y + OFFSET,
        visibility: pos ? 'visible' : 'hidden',
      }}
    >
      <div className="month-cell">
        <div className="mc-head">
          <span className="mc-date">{DATE_FMT.format(date)}</span>
          <span className="mc-marks">
            {isCursor && <span className="mc-pc">▶ PC</span>}
            {isToday && <span className="dh-today">●today</span>}
          </span>
        </div>

        <ByteReadout byte={byte} />

        {labelSeg && <LabelSegBar seg={labelSeg} />}

        {events.length > 0 ? (
          <ul className="mc-events">
            {events.map((e) => (
              <li key={e.hour} className={`mc-event ${kindOf(e.title)}`}>
                <span className="mc-time">{String(e.hour).padStart(2, '0')}</span>
                <EventTitle title={e.title} className="mc-title" />
              </li>
            ))}
          </ul>
        ) : (
          <span className="yg-popup-empty">no events</span>
        )}
      </div>
    </div>,
    document.body,
  );
}
