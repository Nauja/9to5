/**
 * Parse trailing span terms from a label string: `\d+[dwy]` tokens (lowercase units only,
 * so "Math 2D" is not confused with a span). d=1 day, w=7 days, y=365 days. Terms sum.
 * Span tokens are stripped from the **right** only; the remainder is the label name.
 */
export function parseLabelSpan(text: string): { name: string; span: number } {
  let rest = text.trim();
  let days = 0;
  while (rest.length > 0) {
    const m = /(\d+)([dwy])$/.exec(rest);
    if (!m || (m.index > 0 && rest[m.index - 1] !== ' ')) break;
    const unit = m[2];
    days += Number(m[1]) * (unit === 'w' ? 7 : unit === 'y' ? 365 : 1);
    rest = rest.slice(0, m.index).trimEnd();
  }
  return { name: rest.trim(), span: days || 1 };
}
