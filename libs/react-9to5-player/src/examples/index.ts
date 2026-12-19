import type { CalendarPackage } from '9to5-sck';
import { parse as parseYaml } from 'yaml';
import { assetURL } from '../assetURL';
import type { CalendarState } from '../calendar';
import {
  dayFromYMD,
  dayOf,
  weekdayOf,
} from '../calendar';
import { projectCalendar, shiftEntryCalendar } from '../calendar/projectCalendar';
import { compileSource } from '../runtime/compileSource';

function mondayOf(day: number): number {
  return day - weekdayOf(day);
}

/** Error raised when a schedule source or its website-specific metadata is invalid. */
export class ParseScheduleError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'ParseScheduleError';
  }
}

/** A schedule loaded from `.9t5` via the SCK compiler (single layout source of truth). */
export interface ParsedSchedule {
  slug: string;
  name: string;
  blurb: string;
  author?: string;
  input: string;
  today?: number;
  order?: number;
  steps?: number;
  test?: boolean;
  firstDay?: number;
  libraries?: string[];
  module?: string;
  labels?: [number, string, number?][];
  events?: { day: number; hour: number; title: string }[];
  hasEvents?: boolean;
  dayBytes?: [number, number][];
  /** Compiled image used for display projection and play. */
  calendar: CalendarPackage;
  build: (monday: number) => CalendarState;
  buildExplicit: (monday: number) => CalendarState;
  /** Compiled entry calendar shifted so its first week starts on `monday`. */
  buildCalendar: (monday: number) => CalendarPackage;
}

const MONTHS = ['jan', 'feb', 'mar', 'apr', 'may', 'jun', 'jul', 'aug', 'sep', 'oct', 'nov', 'dec'];

function splitFrontMatter(text: string): { header: string; body: string } {
  const lines = text.replace(/^\uFEFF/, '').split('\n').map((line) => line.replace(/\r$/, ''));
  const separator = lines.findIndex((line) => line.trim() === '---');
  if (separator < 0) return { header: '', body: text };
  return {
    header: lines.slice(0, separator).join('\n'),
    body: lines.slice(separator + 1).join('\n'),
  };
}

function toList(value: unknown): string[] {
  const items = Array.isArray(value)
    ? value
    : typeof value === 'string'
      ? value.split(',')
      : [];
  return items.map((item) => String(item).trim()).filter(Boolean);
}

function parseToday(value: unknown): number | undefined {
  if (value == null) return undefined;
  const match = /^(?:mon|tue|wed|thu|fri|sat|sun)\s+(\d{1,2})\s+(\w{3})\s+(-?\d{4,})$/i.exec(String(value).trim());
  if (!match) throw new ParseScheduleError(`invalid today: header: ${String(value)}`);
  const month = MONTHS.indexOf(match[2].toLowerCase());
  if (month < 0) throw new ParseScheduleError(`invalid today: header: ${String(value)}`);
  const day = dayFromYMD(Number(match[3]), month, Number(match[1]));
  if (day < 0) {
    throw new ParseScheduleError('today must be on or after 1970-01-01');
  }
  return day;
}

function labelsToEntries(
  labels: Map<number, string>,
  labelSpans: Map<number, number>,
): [number, string, number?][] {
  return [...labels.entries()]
    .sort((a, b) => a[0] - b[0])
    .map(([day, name]) => {
      const span = labelSpans.get(day) ?? 1;
      return (span > 1 ? [day, name, span] : [day, name]) as [number, string, number?];
    });
}

function eventsFromProgram(program: CalendarState): { day: number; hour: number; title: string }[] {
  return [...program.entries()]
    .map(([slot, title]) => ({
      day: dayOf(slot),
      hour: ((slot % 24) + 24) % 24,
      title,
    }))
    .sort((a, b) => a.day - b.day || a.hour - b.hour);
}

function entryName(calendar: CalendarPackage): string {
  const label = Object.values(calendar.source_map.labels).find(
    (item) => item.schedule === calendar.source_map.entry,
  );
  return label?.name.split('.')[0] ?? '';
}

function dayBytesFromCalendar(calendar: CalendarPackage): [number, number][] {
  const schedule = calendar.source_map.schedules[calendar.source_map.entry];
  if (!schedule) return [];
  const out: [number, number][] = [];
  for (const [compiledDayKey, byte] of Object.entries(calendar.source_map.event_bytes ?? {})) {
    const compiledDay = Number(compiledDayKey);
    if (compiledDay < schedule.start || compiledDay >= schedule.start + schedule.span) continue;
    const sourceDay = calendar.source_map.days[compiledDayKey]?.slots
      .find((slot) => slot.instruction !== 0)?.source.source_day ??
      calendar.source_map.compiled_to_source_day[compiledDayKey] ?? compiledDay;
    if (byte !== 0) out.push([sourceDay, byte]);
  }
  return out;
}

/**
 * Compile `.9t5` with SCK (the same image the host runs) and project it for the
 * website player. Website-only metadata still comes from the YAML front matter.
 */
export async function parseSchedule(
  text: string,
  slug = '',
  schedules: Record<string, string> = {},
): Promise<ParsedSchedule> {
  const { header } = splitFrontMatter(text);
  let metadata: Record<string, unknown>;
  try {
    metadata = (header.trim() ? parseYaml(header) : null) ?? {};
  } catch (error) {
    throw new ParseScheduleError(`invalid YAML header: ${error instanceof Error ? error.message : String(error)}`);
  }
  const meta = metadata as Record<string, unknown>;

  let calendar: CalendarPackage;
  try {
    calendar = await compileSource(text, schedules);
  } catch (error) {
    throw new ParseScheduleError(error instanceof Error ? error.message : String(error));
  }

  const projected = projectCalendar(calendar);
  const labels = labelsToEntries(projected.labels, projected.labelSpans);
  const events = eventsFromProgram(projected.program);
  const dayBytes = dayBytesFromCalendar(calendar);
  const firstDay = projected.firstDay;
  const today = parseToday(meta.today);
  const test = meta.test === false || (typeof meta.test === 'string' && meta.test.toLowerCase() === 'false')
    ? false
    : undefined;
  const order = typeof meta.order === 'number' ? meta.order : Number(meta.order) || undefined;
  const steps = typeof meta.steps === 'number' ? meta.steps : Number(meta.steps) || undefined;
  const libraries = Array.isArray(meta.libraries)
    ? meta.libraries.map(String)
    : typeof meta.libraries === 'string'
      ? meta.libraries.split(',').map((item) => item.trim()).filter(Boolean)
      : toList(meta.schedules);
  const module = meta.module == null ? undefined : String(meta.module);
  const name = String(meta.name ?? entryName(calendar));
  const entrySchedule = calendar.source_map.schedules[calendar.source_map.entry];
  const blurb = String(meta.blurb ?? entrySchedule?.header.blurb ?? '');
  const author = String(meta.author ?? entrySchedule?.header.author ?? '');

  const buildCalendar = (monday: number): CalendarPackage => {
    const shift = monday - mondayOf(firstDay ?? 0);
    return shiftEntryCalendar(calendar, shift);
  };

  const build = (monday: number): CalendarState => projectCalendar(buildCalendar(monday)).program;

  return {
    slug,
    name,
    blurb,
    author: author || undefined,
    input: String(meta.input ?? ''),
    today,
    order,
    steps,
    test,
    firstDay,
    libraries,
    module,
    labels,
    events,
    hasEvents: events.length > 0,
    dayBytes,
    calendar,
    build,
    buildExplicit: build,
    buildCalendar,
  };
}

/**
 * Load `schedules:` dependencies from a directory URL, like the CLI's
 * `$NINETO5_HOME/schedules` lookup. Explicitly supplied sources take priority.
 */
export async function loadScheduleDependencies(
  source: string,
  schedulesBaseUrl?: string,
  supplied: Record<string, string> = {},
): Promise<Record<string, string>> {
  const resolved = { ...supplied };
  const visited = new Set<string>();

  const visit = async (scheduleSource: string): Promise<void> => {
    const { header } = splitFrontMatter(scheduleSource);
    let metadata: Record<string, unknown>;
    try {
      metadata = ((header.trim() ? parseYaml(header) : null) ?? {}) as Record<string, unknown>;
    } catch (error) {
      throw new ParseScheduleError(
        `invalid YAML header: ${error instanceof Error ? error.message : String(error)}`,
      );
    }
    const libraryHeader = metadata.libraries;
    const dependencies = toList(
      Array.isArray(libraryHeader) || typeof libraryHeader === 'string'
        ? libraryHeader
        : metadata.schedules,
    );
    for (const name of dependencies) {
      if (visited.has(name)) continue;
      visited.add(name);
      let dependencySource = resolved[name];
      if (dependencySource === undefined && schedulesBaseUrl) {
        const segments = name.trim().replace(/^\/+/, '').split('/');
        if (
          !name.trim() ||
          name.includes('\\') ||
          segments.some((segment) => !segment || segment === '.' || segment === '..')
        ) {
          throw new ParseScheduleError(`invalid dependency schedule name: ${name}`);
        }
        const url = `${schedulesBaseUrl.replace(/\/+$/, '')}/${segments
          .map(encodeURIComponent)
          .join('/')}.9t5`;
        const response = await fetch(url);
        if (!response.ok) {
          throw new ParseScheduleError(
            `failed to load dependency schedule "${name}" (${response.status}) from ${url}`,
          );
        }
        dependencySource = await response.text();
        resolved[name] = dependencySource;
      }
      if (dependencySource !== undefined) await visit(dependencySource);
    }
  };

  await visit(source);
  return resolved;
}

/** True when the sample has not opted out of fixture execution. */
export function isSampleTestable(sample: Pick<ParsedSchedule, 'test'>): boolean {
  return sample.test !== false;
}

function exampleURL(slug: string): string | null {
  const parts = slug.split('/');
  if (!slug || parts.some((part) => !part || part === '.' || part === '..')) return null;
  return assetURL(`examples/${parts.map(encodeURIComponent).join('/')}.9t5`);
}

/** Fetch and parse a single example schedule by path slug. */
export async function loadExample(
  slug: string,
  schedules: Record<string, string> = {},
): Promise<ParsedSchedule | null> {
  const url = exampleURL(slug);
  if (!url) return null;
  const response = await fetch(url);
  if (response.status === 404) return null;
  if (!response.ok) throw new Error(`Failed to load example (${response.status})`);
  return parseSchedule(await response.text(), slug, schedules);
}

/** Like `loadExample`, but return a parse error message instead of throwing. */
export async function tryLoadExample(
  slug: string,
  schedules: Record<string, string> = {},
): Promise<{ ok: true; schedule: ParsedSchedule } | { ok: false; error: string }> {
  const url = exampleURL(slug);
  if (!url) return { ok: false, error: `Invalid example slug: ${slug}` };
  try {
    const response = await fetch(url);
    if (!response.ok) throw new Error(`Failed to load example (${response.status})`);
    return { ok: true, schedule: await parseSchedule(await response.text(), slug, schedules) };
  } catch (error) {
    return { ok: false, error: error instanceof Error ? error.message : String(error) };
  }
}
