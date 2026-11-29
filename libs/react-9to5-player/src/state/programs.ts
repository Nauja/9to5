import type { CalendarState } from '../calendar';
export { LABEL_MAX } from '../calendar';

/** A saved program's identity, without its calendar. */
export interface ProgramMeta {
  id: string;
  name: string;
  /** Free-text author credit. Absent on records saved before this field existed. */
  author?: string;
  /** Free-text description / blurb. Absent on records saved before this field existed. */
  description?: string;
  createdAt: number;
  updatedAt: number;
  lastOpenedAt?: number;
}

/** A full saved program as stored in IndexedDB. */
export interface ProgramRecord extends ProgramMeta {
  entries: [number, string][];
  /** Named-day labels as [day, name, span?] tuples (span in days, default 1). */
  labels: [number, string, number?][];
  /** The `brief` input tray text. Absent on records saved before this field existed. */
  input?: string;
  /** The program's reference "today" (day index). Absent on records saved before this field existed. */
  today?: number;
  /** Legacy library metadata retained for older saved records. */
  enabledLibraries?: string[];
  /** Legacy field from the retired native-module feature. */
  module?: string;
}

/** Maximum lengths for user-supplied program metadata. */
export const NAME_MAX = 32;
export const AUTHOR_MAX = 32;
export const DESCRIPTION_MAX = 256;

/** Trim and clamp a free-text field to a maximum length. */
export function clamp(s: string, max: number): string {
  return s.trim().slice(0, max);
}

/** Pick a name that doesn't collide: 'Payroll' -> 'Payroll (2)' -> 'Payroll (3)'. */
export function dedupeName(base: string, existing: Iterable<string>): string {
  const taken = new Set([...existing].map((n) => n.toLowerCase()));
  if (!taken.has(base.toLowerCase())) return base;
  for (let n = 2; ; n++) {
    const candidate = `${base} (${n})`;
    if (!taken.has(candidate.toLowerCase())) return candidate;
  }
}

export function toEntries(program: CalendarState): [number, string][] {
  return [...program];
}

export function fromEntries(entries: unknown): CalendarState {
  const program: CalendarState = new Map();
  if (!Array.isArray(entries)) return program;
  for (const entry of entries) {
    if (!Array.isArray(entry)) continue;
    const [slot, title] = entry;
    if (typeof slot === 'number' && typeof title === 'string') program.set(slot, title);
  }
  return program;
}

export function labelsToEntries(
  labels: Map<number, string>,
  spans?: Map<number, number>,
): [number, string, number?][] {
  return [...labels.entries()].map(([day, name]) => {
    const span = spans?.get(day);
    return span !== undefined && span > 1 ? [day, name, span] : [day, name];
  });
}

export function labelsFromEntries(entries: unknown): Map<number, string> {
  const labels = new Map<number, string>();
  if (!Array.isArray(entries)) return labels;
  for (const entry of entries) {
    if (!Array.isArray(entry)) continue;
    const [day, name] = entry;
    if (typeof day === 'number' && typeof name === 'string') labels.set(day, name);
  }
  return labels;
}

/** Build a day → span map from stored label tuples (3rd element; absent entries default to 1). */
export function labelSpansFromEntries(entries: unknown): Map<number, number> {
  const spans = new Map<number, number>();
  if (!Array.isArray(entries)) return spans;
  for (const entry of entries) {
    if (!Array.isArray(entry)) continue;
    const [day, , span] = entry;
    if (typeof day === 'number' && typeof span === 'number' && span > 1) spans.set(day, span);
  }
  return spans;
}

/**
 * Build the resolver's lower-cased name -> day table from day -> name labels.
 */
export function labelTable(labels: Map<number, string>): Map<string, number> {
  const table = new Map<string, number>();
  for (const [day, name] of labels) table.set(name.toLowerCase(), day);
  return table;
}

export function metaOf(record: ProgramRecord): ProgramMeta {
  const { id, name, author, description, createdAt, updatedAt } = record;
  return { id, name, author, description, createdAt, updatedAt };
}

/** Most recently updated first. */
export function sortByUpdated(metas: ProgramMeta[]): ProgramMeta[] {
  return [...metas].sort((a, b) => b.updatedAt - a.updatedAt);
}
