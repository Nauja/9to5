import { useEffect, useRef, useState, type ReactNode } from "react";
import { Button } from "react-bootstrap";
import { ChevronDown, ChevronLeft, ChevronRight } from "react-bootstrap-icons";
import { dayFromYMD, dayToDate, monthOfWeek } from "../calendar";
import { mondayOf, useApp, useDispatch } from "../state/store";

const WEEK_FMT = new Intl.DateTimeFormat("en-GB", {
  timeZone: "UTC",
  day: "numeric",
  month: "long",
  year: "numeric",
});
const MONTH_FMT = new Intl.DateTimeFormat("en-GB", {
  timeZone: "UTC",
  month: "long",
  year: "numeric",
});

export function CalendarNav({
  leading,
  trailing,
  sourceSelected = false,
  calendarViewsDisabled = false,
  onSourceClick,
  onCalendarViewClick,
  scheduleName,
  scheduleNames = [],
  onScheduleSelect,
}: {
  leading?: ReactNode;
  trailing?: ReactNode;
  sourceSelected?: boolean;
  calendarViewsDisabled?: boolean;
  onSourceClick?: () => void;
  onCalendarViewClick?: () => void;
  scheduleName?: string;
  scheduleNames?: string[];
  onScheduleSelect?: (name: string) => void;
} = {}) {
  const { weekStart, viewMode, today, draft, programs, currentProgramId } =
    useApp();
  const dispatch = useDispatch();
  const [scheduleMenuOpen, setScheduleMenuOpen] = useState(false);
  const scheduleMenuRef = useRef<HTMLDivElement>(null);
  const month = viewMode === "month";
  const year = viewMode === "year";

  const { year: y, month: m } = monthOfWeek(weekStart);

  // Step by year, month or week, keeping `weekStart` the source of truth. The 15th is
  // always solidly inside the target month, so its Monday anchors month and year jumps.
  const step = (dir: -1 | 1) => {
    if (year) {
      dispatch({
        type: "week",
        weekStart: mondayOf(dayFromYMD(y + dir, m, 15)),
      });
    } else if (month) {
      dispatch({
        type: "week",
        weekStart: mondayOf(dayFromYMD(y, m + dir, 15)),
      });
    } else {
      dispatch({ type: "week", weekStart: weekStart + dir * 7 });
    }
  };

  const label = year
    ? String(y)
    : month
      ? MONTH_FMT.format(dayToDate(dayFromYMD(y, m, 15)))
      : `Week of ${WEEK_FMT.format(dayToDate(weekStart))}`;

  // The open program (or sample preview) shown as the primary line: "[kind: ]name - author".
  const openMeta = programs.find((p) => p.id === currentProgramId);
  const openName = openMeta?.name ?? draft?.name ?? "";
  const openAuthor = openMeta?.author ?? "";
  const subject = `${openName}${openAuthor ? ` - ${openAuthor}` : ""}`;
  const displayedName = scheduleName ?? subject;

  useEffect(() => {
    if (!scheduleMenuOpen) return;
    const onPointerDown = (event: PointerEvent) => {
      if (!scheduleMenuRef.current?.contains(event.target as Node)) {
        setScheduleMenuOpen(false);
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") setScheduleMenuOpen(false);
    };
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [scheduleMenuOpen]);

  return (
    <div className="week-nav">
      <div className="program-label">
        {scheduleName && scheduleNames.length > 1 ? (
          <div className="program-name-picker" ref={scheduleMenuRef}>
            <button
              type="button"
              className="program-name-button"
              aria-haspopup="listbox"
              aria-expanded={scheduleMenuOpen}
              aria-label={`Choose schedule, current: ${scheduleName}`}
              onClick={() => setScheduleMenuOpen((open) => !open)}
            >
              <span>{displayedName}</span>
              <ChevronDown aria-hidden />
            </button>
            {scheduleMenuOpen ? (
              <div className="program-name-menu" role="listbox" aria-label="Schedules">
                {scheduleNames.map((name) => (
                  <button
                    type="button"
                    className="program-name-option"
                    role="option"
                    aria-selected={name === scheduleName}
                    key={name}
                    onClick={() => {
                      onScheduleSelect?.(name);
                      setScheduleMenuOpen(false);
                    }}
                  >
                    {name}
                  </button>
                ))}
              </div>
            ) : null}
          </div>
        ) : displayedName}
        <span className="week-note">{label}</span>
      </div>

      {leading}

      <div className="cal-view-toggle" role="group" aria-label="calendar view">
        {onSourceClick ? (
          <Button
            className={`btn-bureau sm${sourceSelected ? " active" : ""}`}
            aria-pressed={sourceSelected}
            onClick={onSourceClick}
          >
            Source
          </Button>
        ) : null}
        <Button
          className={`btn-bureau sm${!sourceSelected && !month && !year ? " active" : ""}`}
          aria-label="Week"
          title="Week"
            disabled={calendarViewsDisabled}
          onClick={() => {
            onCalendarViewClick?.();
            dispatch({ type: "view", viewMode: "week" });
          }}
        >
          W
        </Button>
        <Button
          className={`btn-bureau sm${!sourceSelected && month ? " active" : ""}`}
          aria-label="Month"
          title="Month"
            disabled={calendarViewsDisabled}
          onClick={() => {
            onCalendarViewClick?.();
            dispatch({ type: "view", viewMode: "month" });
          }}
        >
          M
        </Button>
        <Button
          className={`btn-bureau sm${!sourceSelected && year ? " active" : ""}`}
          aria-label="Year"
          title="Year"
            disabled={calendarViewsDisabled}
          onClick={() => {
            onCalendarViewClick?.();
            dispatch({ type: "view", viewMode: "year" });
          }}
        >
          Y
        </Button>
      </div>

      <div className="cal-period-nav" role="group" aria-label="period">
        <Button
          className="btn-bureau sm"
          aria-label="Previous"
          title="Previous"
          disabled={sourceSelected}
          onClick={() => step(-1)}
        >
          <ChevronLeft aria-hidden />
        </Button>
        <Button
          className="btn-bureau sm"
          disabled={sourceSelected}
          onClick={() => dispatch({ type: "week", weekStart: mondayOf(today) })}
        >
          today
        </Button>
        <Button
          className="btn-bureau sm"
          aria-label="Next"
          title="Next"
          disabled={sourceSelected}
          onClick={() => step(1)}
        >
          <ChevronRight aria-hidden />
        </Button>
      </div>
      {trailing}
    </div>
  );
}
