import { advanceWeekdays } from '../calendar/time';

export type LabelSegRole = 'start' | 'mid' | 'end' | 'single';

export interface LabelSeg {
  name: string;
  role: LabelSegRole;
}

export interface LabelSegSource {
  labels: Map<number, string>;
  spans: Map<number, number>;
}

/** Build the visible segments for labels that span days in a calendar range. */
export function dayLabelSegsInRange(
  sources: LabelSegSource[],
  firstVisible: number,
  lastVisible: number,
): Map<number, LabelSeg> {
  const segs = new Map<number, LabelSeg>();
  for (const { labels, spans } of sources) {
    for (const [labelDay, name] of labels) {
      const span = spans.get(labelDay) ?? 1;
      const first = advanceWeekdays(labelDay, 0);
      const last = advanceWeekdays(first, span - 1);
      if (last < firstVisible || first > lastVisible) continue;
      for (let offset = 0; offset < span; offset++) {
        const day = advanceWeekdays(first, offset);
        if (day < firstVisible || day > lastVisible) continue;
        const isStart = offset === 0;
        const isEnd = day === last;
        const role: LabelSegRole =
          isStart && isEnd ? 'single' : isStart ? 'start' : isEnd ? 'end' : 'mid';
        segs.set(day, { name, role });
      }
    }
  }
  return segs;
}

/** Find the name of a label that starts on or spans the given day. */
export function getLabelForDay(
  day: number,
  labels: Map<number, string>,
  spans: Map<number, number>,
): string | undefined {
  const exact = labels.get(day);
  if (exact !== undefined) return exact;
  for (const [labelDay, name] of labels) {
    const first = advanceWeekdays(labelDay, 0);
    const last = advanceWeekdays(first, (spans.get(labelDay) ?? 1) - 1);
    if (day > first && day <= last) return name;
  }
  return undefined;
}
