import { LABEL_MAX } from './types';

/**
 * A label name: ASCII words, each Capitalized (digits allowed after the first letter),
 * joined by single spaces — mirrors `nineto5_ast::is_label_name` for UI validation.
 */
export function isLabelName(s: string): boolean {
  return /^[A-Z][A-Za-z0-9']*(?:\s+[A-Z][A-Za-z0-9']*)*$/.test(s);
}

/** Capitalize the first letter of each whitespace-separated word (rest untouched). */
export function capitalizeLabel(s: string): string {
  return s
    .trim()
    .split(/\s+/)
    .map((w) => w.charAt(0).toUpperCase() + w.slice(1))
    .join(' ');
}

/** Build day → name from the resolver's name → day table (user labels only). */
export function userLabelsByDay(labels: Map<string, number>): Map<number, string> {
  const byDay = new Map<number, string>();
  for (const [lower, d] of labels) {
    if (d < 0) continue;
    byDay.set(d, lower);
  }
  return byDay;
}

/**
 * Return a conflict message when placing a label at `day` spanning `span` days,
 * or null when the placement is valid. `skipDay` skips one anchor (the day being
 * edited in the UI).
 */
export function labelPlacementConflict(
  day: number,
  span: number,
  labelsByDay: Map<number, string>,
  labelSpans: Map<number, number>,
  skipDay?: number,
): string | null {
  for (const [d, n] of labelsByDay) {
    if (d === skipDay) continue;
    const s = labelSpans.get(d) ?? 1;
    if (day > d && day < d + s) {
      return `This day is already covered by "${n}".`;
    }
    if (d > day && d < day + span) {
      return `Span would cover "${n}" (day +${d - day}).`;
    }
  }
  return null;
}

export { LABEL_MAX };
