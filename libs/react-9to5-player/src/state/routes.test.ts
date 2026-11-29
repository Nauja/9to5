import { describe, expect, it } from 'vitest';
import {
  canonicalHref,
  decodeShared,
  encodeProgram,
  encodeShared,
  mondayOf,
  parsePeriod,
  parseRoute,
  periodSegment,
  programSlug,
} from './store';
import type { CalendarState } from '../calendar';
import { dayFromYMD, monthOfWeek } from '../calendar';

describe('program slug', () => {
  it('slugifies a name: lowercase, whitespace runs to dashes, trimmed', () => {
    expect(programSlug('My Memo')).toBe('my-memo');
    expect(programSlug('  Payroll   Report ')).toBe('payroll-report');
    expect(programSlug('Untitled')).toBe('untitled');
  });
});

describe('parseRoute', () => {
  it('parses an example path with a trailing slash', () => {
    expect(parseRoute('/examples/brief/')).toMatchObject({ kind: 'example', slug: 'brief', periodSeg: null });
  });

  it('reads a saved program from the ?program= query on /editor', () => {
    expect(parseRoute('/editor?program=my-memo')).toMatchObject({ kind: 'program', slug: 'my-memo' });
    expect(parseRoute('/editor/?program=my-memo')).toMatchObject({ kind: 'program', slug: 'my-memo' });
  });

  it('treats bare /editor as a program route with no slug', () => {
    expect(parseRoute('/editor')).toMatchObject({ kind: 'program', slug: null, shared: null });
    expect(parseRoute('/editor/')).toMatchObject({ kind: 'program', slug: null, shared: null });
  });

  it('still accepts legacy /?program= links', () => {
    expect(parseRoute('/?program=my-memo')).toMatchObject({ kind: 'program', slug: 'my-memo' });
  });

  it('reads a shared memo from the ?p= query', () => {
    expect(parseRoute('/editor?p=abc123')).toMatchObject({ kind: 'program', slug: null, shared: 'abc123' });
  });

  it('carries the period alongside a program', () => {
    expect(parseRoute('/editor?program=my-memo&d=2026-07-06')).toMatchObject({
      kind: 'program',
      slug: 'my-memo',
      periodSeg: '2026-07-06',
    });
  });
});

describe('canonicalHref', () => {
  it('round-trips each route shape (so URLs compare equal regardless of format)', () => {
    for (const path of [
      '/examples/brief/',
      '/editor?program=my-memo',
      '/editor',
    ]) {
      expect(canonicalHref(parseRoute(path))).toBe(canonicalHref(parseRoute(canonicalHref(parseRoute(path)))));
    }
  });

  it('emits the expected canonical hrefs', () => {
    expect(canonicalHref(parseRoute('/examples/brief/'))).toBe('/examples/brief/');
    expect(canonicalHref(parseRoute('/editor?program=my-memo&d=2026-07'))).toBe(
      '/editor?program=my-memo&d=2026-07',
    );
    expect(canonicalHref(parseRoute('/editor'))).toBe('/editor');
    // Legacy home query still canonicalizes onto /editor.
    expect(canonicalHref(parseRoute('/?program=my-memo'))).toBe('/editor?program=my-memo');
  });
});

describe('shared program codec', () => {
  const program: CalendarState = new Map([
    [1000, 'Busy'],
    [1001, 'halt'],
  ]);

  it('round-trips name, author, description, and the calendar', () => {
    const encoded = encodeShared({
      name: 'Payroll',
      author: 'Jeremy',
      description: 'computes pay',
      program,
    });
    expect(decodeShared(encoded)).toEqual({
      name: 'Payroll',
      author: 'Jeremy',
      description: 'computes pay',
      program,
    });
  });

  it('round-trips enabled libraries and the module URL', () => {
    const encoded = encodeShared({
      name: 'Native',
      program,
      enabledLibraries: ['Arithmetic'],
      module: 'https://cdn.example.com/a.js',
    });
    const decoded = decodeShared(encoded);
    expect(decoded?.enabledLibraries).toEqual(['Arithmetic']);
    expect(decoded?.module).toBe('https://cdn.example.com/a.js');
  });

  it('omits author/description when empty', () => {
    const decoded = decodeShared(encodeShared({ name: 'Bare', program }));
    expect(decoded).toEqual({
      name: 'Bare',
      author: undefined,
      description: undefined,
      program,
    });
  });

  it('decodes legacy bare-array links with no identity', () => {
    expect(decodeShared(encodeProgram(program))).toEqual({
      name: undefined,
      author: undefined,
      description: undefined,
      program,
    });
  });

  it('returns null for garbage', () => {
    expect(decodeShared('!!!not-base64!!!')).toBeNull();
  });
});

describe('calendar period segment', () => {
  const today = dayFromYMD(2026, 5, 17); // 2026-06-17 (a Wednesday)
  const thisWeek = mondayOf(today); // 2026-06-15

  it('omits the segment for week view on today’s week', () => {
    expect(periodSegment('week', thisWeek, today)).toBe('');
  });

  it('uses the week’s Monday for another week', () => {
    const other = mondayOf(dayFromYMD(2026, 6, 9)); // week of 2026-07-09
    expect(periodSegment('week', other, today)).toBe('2026-07-06');
  });

  it('always shows year-month in month view and year in year view', () => {
    const wk = mondayOf(dayFromYMD(2026, 5, 17));
    expect(periodSegment('month', wk, today)).toBe('2026-06');
    expect(periodSegment('year', wk, today)).toBe('2026');
  });

  it('parses each shape back to the matching view and period', () => {
    const wk = parsePeriod('2026-07-06');
    expect(wk).toEqual({ viewMode: 'week', weekStart: mondayOf(dayFromYMD(2026, 6, 6)) });

    const mo = parsePeriod('2026-07')!;
    expect(mo.viewMode).toBe('month');
    expect(monthOfWeek(mo.weekStart)).toEqual({ year: 2026, month: 6 });

    const yr = parsePeriod('2026')!;
    expect(yr.viewMode).toBe('year');
    expect(monthOfWeek(yr.weekStart).year).toBe(2026);
  });

  it('rejects malformed periods', () => {
    expect(parsePeriod('2026-13')).toBeNull();
    expect(parsePeriod('2026-02-31')).toBeNull();
    expect(parsePeriod('nope')).toBeNull();
    expect(parsePeriod('2026-7')).toBeNull();
  });

  it('round-trips view + period through segment and parse', () => {
    const other = mondayOf(dayFromYMD(2026, 6, 9));
    for (const [view, wk] of [
      ['week', other],
      ['month', other],
      ['year', other],
    ] as const) {
      const seg = periodSegment(view, wk, today);
      const back = parsePeriod(seg)!;
      expect(back.viewMode).toBe(view);
    }
  });
});
