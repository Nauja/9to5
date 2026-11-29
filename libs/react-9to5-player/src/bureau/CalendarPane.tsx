import type { ReactNode } from 'react';
import { CalendarNav } from './CalendarNav';
import { MonthGrid } from './MonthGrid';
import { WeekGrid } from './WeekGrid';
import { YearGrid } from './YearGrid';
import { useApp } from '../state/store';

/**
 * Read-only calendar display with period navigation and week / month / year views.
 */
export function CalendarPane({
  banner,
  leading,
  trailing,
  sourceView = false,
  calendarViewsDisabled = false,
  sourcePanel,
  onSourceClick,
  onCalendarViewClick,
  scheduleName,
  scheduleNames,
  onScheduleSelect,
}: {
  banner?: ReactNode;
  leading?: ReactNode;
  trailing?: ReactNode;
  sourceView?: boolean;
  calendarViewsDisabled?: boolean;
  sourcePanel?: ReactNode;
  onSourceClick?: () => void;
  onCalendarViewClick?: () => void;
  scheduleName?: string;
  scheduleNames?: string[];
  onScheduleSelect?: (name: string) => void;
} = {}) {
  const { viewMode } = useApp();

  return (
    <section className="grid-pane">
      <CalendarNav
        leading={leading}
        trailing={trailing}
        sourceSelected={sourceView}
        calendarViewsDisabled={calendarViewsDisabled}
        onSourceClick={onSourceClick}
        onCalendarViewClick={onCalendarViewClick}
        scheduleName={scheduleName}
        scheduleNames={scheduleNames}
        onScheduleSelect={onScheduleSelect}
      />
      {sourceView ? (
        sourcePanel
      ) : (
        <>
          {banner}
          {viewMode === 'week' ? <WeekGrid /> : viewMode === 'month' ? <MonthGrid /> : <YearGrid />}
        </>
      )}
    </section>
  );
}
