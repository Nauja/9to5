import { describe, expect, it } from "vitest";
import {
  byteOfDay,
  dayFromISO,
  dayOf,
  slotAt,
  weekdayOf,
} from "../calendar";
import type { CalendarState } from "../calendar";
import { serializeSchedule } from "../calendar/serialize";
import {
  isSampleTestable,
  parseSchedule,
  ParseScheduleError,
} from "./index";

// Day 102 (1970-04-13) is a Monday.
const MON = 102;

describe("day-byte headers", () => {
  it("generates random events so a `= <value>` day reads back as that byte", () => {
    const ex = parseSchedule("name: X\n---\nSat 13 Jun 2026 = 42\n");
    const cal = ex.build(MON);
    expect(cal.size).toBe(3); // 42 = 0b101010 -> three set bits
    // The set hours hold note titles (membership encodes the byte; titles are random).
    for (const title of cal.values()) expect(title).toBeTruthy();
    const placedDay = dayOf([...cal.keys()][0]);
    expect(byteOfDay(cal, placedDay)).toBe(42);
  });

  it("lets explicit events override the generated notes on the same day", () => {
    const ex = parseSchedule(
      "name: X\n---\nSat 13 Jun 2026 = 42\n  09:00 Notify hi\n",
    );
    const cal = ex.build(MON);
    const placedDay = dayOf([...cal.keys()][0]);
    // 09:00 is bit 0; 42 has it clear, but the explicit event sets it -> byte 43.
    expect(byteOfDay(cal, placedDay)).toBe(43);
    expect(cal.get(slotAt(placedDay, 9))).toBe("Notify hi");
  });

  it("anchors a bare-weekday relative header to a Monday-aligned week", () => {
    const ex = parseSchedule("name: X\n---\nMon\n  09:00 Busy\nTue = 5\n");
    // firstDay falls on a Monday in the synthetic reference week.
    expect(weekdayOf(ex.firstDay!)).toBe(0);
    const cal = ex.build(MON);
    expect(cal.get(slotAt(MON, 9))).toBe("Busy");
    expect(byteOfDay(cal, MON + 1)).toBe(5); // Tue
  });

  it("matches the absolute header it abbreviates", () => {
    const rel = parseSchedule("name: X\n---\nMon\n  09:00 Busy\nWed = 7\n");
    const abs = parseSchedule(
      "name: X\n---\nMon 08 Jun 2026\n  09:00 Busy\nWed 10 Jun 2026 = 7\n",
    );
    // Both float onto the same week: same event, same day byte, same occupied slots. (The byte's
    // generated note titles are random, so compare structure, not titles.)
    const relCal = rel.build(MON);
    const absCal = abs.build(MON);
    expect(relCal.get(slotAt(MON, 9))).toBe("Busy");
    expect(absCal.get(slotAt(MON, 9))).toBe("Busy");
    expect(byteOfDay(relCal, MON + 2)).toBe(byteOfDay(absCal, MON + 2)); // Wed
    expect([...relCal.keys()].sort()).toEqual([...absCal.keys()].sort());
  });

  it("maps a bare weekday after an absolute date to the next such day", () => {
    // Mon 08 Jun 2026 is a Monday; `Thu` is the next Thursday (+3), `Mon` after that is +7.
    const ex = parseSchedule(
      "name: X\n---\nMon 08 Jun 2026 = 0x01\nThu = 0x02\nMon = 0x03\n",
    );
    const [d0, d1, d2] = (ex.dayBytes ?? []).map(([d]) => d);
    expect(ex.dayBytes?.map(([, b]) => b)).toEqual([1, 2, 3]);
    expect(d1 - d0).toBe(3); // Mon → next Thu
    expect(weekdayOf(d1)).toBe(3); // Thursday
    expect(d2 - d1).toBe(4); // Thu → next Mon (strictly after)
    expect(weekdayOf(d2)).toBe(0); // Monday
  });

  it("keeps relative-only bare weekdays anchored to the reference week (no absolute date)", () => {
    // Non-monotonic order: with no absolute date, each anchors to the reference week, so a
    // later-but-earlier weekday lands before the previous one (not the next occurrence).
    const ex = parseSchedule("name: X\n---\nFri = 0x01\nMon = 0x02\n");
    const [dFri, dMon] = (ex.dayBytes ?? []).map(([d]) => d);
    expect(weekdayOf(dFri)).toBe(4); // Friday
    expect(weekdayOf(dMon)).toBe(0); // Monday
    expect(dMon).toBeLessThan(dFri); // Mon is earlier in the same reference week
  });

  it("supports `<date>: label = value` (a label and a byte on one day)", () => {
    const ex = parseSchedule("name: X\n---\nMon 08 Jun 2026: Reg = 0x0f\n");
    expect(ex.labels?.length).toBe(1);
    expect(ex.labels?.[0][1]).toBe("Reg");
    // The label and the byte land on the same authored day.
    expect(ex.labels?.[0][0]).toBe(ex.dayBytes?.[0][0]);
    const cal = ex.build(MON);
    expect(byteOfDay(cal, dayOf([...cal.keys()][0]))).toBe(0x0f);
  });

  it('spreads a `= "string"` one char-byte per consecutive day', () => {
    const ex = parseSchedule('name: X\n---\nMon 08 Jun 2026 = "hi"\n');
    const cal = ex.build(MON);
    const d0 = Math.min(...[...cal.keys()].map(dayOf));
    expect(byteOfDay(cal, d0)).toBe("h".charCodeAt(0)); // 104
    expect(byteOfDay(cal, d0 + 1)).toBe("i".charCodeAt(0)); // 105
    // 104 = 0b1101000 (3 bits), 105 = 0b1101001 (4 bits) -> 7 generated events.
    expect(cal.size).toBe(7);
  });

  it("spreads a `= <float>` as little-endian float32 across four consecutive days", () => {
    const ex = parseSchedule("name: X\n---\nTue: A 4d = 1.25\n");
    expect(ex.labels).toEqual([[MON + 1, "A", 4]]);
    expect(ex.dayBytes?.map(([, b]) => b)).toEqual([0x00, 0x00, 0xa0, 0x3f]);
    const cal = ex.build(MON);
    for (let i = 0; i < 4; i++)
      expect(byteOfDay(cal, MON + 1 + i)).toBe(ex.dayBytes![i][1]);
  });

  it("spreads multi-byte integers via type suffix (mathf-cast pattern)", () => {
    const ex = parseSchedule(
      "name: X\n---\nThu: A 4d = 1021u32\nMon: B 4d = -2013i32\n",
    );
    expect(ex.labels).toEqual([
      [MON + 3, "A", 4],
      [MON, "B", 4],
    ]);
    expect(ex.dayBytes?.map(([, b]) => b)).toEqual([
      0xfd, 0x03, 0x00, 0x00, 0x23, 0xf8, 0xff, 0xff,
    ]);
    const cal = ex.build(MON);
    expect(byteOfDay(cal, MON + 3)).toBe(0xff); // B high byte; overlaps A day 0
    expect(byteOfDay(cal, MON + 4)).toBe(0x03);
    expect(byteOfDay(cal, MON + 5)).toBe(0x00);
    expect(byteOfDay(cal, MON + 6)).toBe(0x00);
    expect(byteOfDay(cal, MON)).toBe(0x23);
    expect(byteOfDay(cal, MON + 1)).toBe(0xf8);
    expect(byteOfDay(cal, MON + 2)).toBe(0xff);
  });

  it("rejects integer literals that do not fit the implicit span of 1", () => {
    expect(() => parseSchedule("name: X\n---\nMon = 1021\n")).toThrow(
      /out of range/,
    );
    expect(() => parseSchedule("name: X\n---\nMon = -1536\n")).toThrow(
      /out of range/,
    );
  });

  it("accepts single-byte integer literal forms on day headers", () => {
    expect(parseSchedule("name: X\n---\nMon = 0x41\n").dayBytes).toEqual([
      [MON, 0x41],
    ]);
    expect(parseSchedule("name: X\n---\nMon = 0xff\n").dayBytes).toEqual([
      [MON, 0xff],
    ]);
    expect(parseSchedule("name: X\n---\nMon = 'A'\n").dayBytes).toEqual([
      [MON, 65],
    ]);
    expect(parseSchedule("name: X\n---\nMon = 42\n").dayBytes).toEqual([
      [MON, 42],
    ]);
  });

  it("advances a repeated bare weekday to the next week (mathf-add pattern)", () => {
    const ex = parseSchedule(
      [
        "name: X",
        "---",
        "Mon",
        "  09:00 Busy",
        "Tue",
        "  09:00 Busy",
        "Wed",
        "  09:00 Busy",
        "Tue: A 4d = 1.25",
        "Sat: B 4d = 2.31",
      ].join("\n"),
    );
    expect(ex.labels).toEqual([
      [MON + 8, "A", 4],
      [MON + 12, "B", 4],
    ]);
    expect(ex.dayBytes?.[0][0]).toBe(MON + 8); // A on week-2 Tue
    expect(ex.dayBytes?.[4][0]).toBe(MON + 12); // B on Sat after A's Tue
    const cal = ex.build(MON);
    expect(cal.get(slotAt(MON, 9))).toBe("Busy");
    expect(cal.get(slotAt(MON + 1, 9))).toBe("Busy");
    expect(cal.get(slotAt(MON + 2, 9))).toBe("Busy");
  });

  it("skips days covered by a prior label span", () => {
    const ex = parseSchedule("name: X\n---\nTue: A 4d\nWed: B\n");
    expect(ex.labels).toEqual([
      [MON + 1, "A", 4],
      [MON + 9, "B"],
    ]);
  });
});

describe("auto day headers (`*` / `*`:`)", () => {
  const feb1 = dayFromISO("2025-02-01")!;
  const feb5 = dayFromISO("2025-02-05")!;
  const feb9 = dayFromISO("2025-02-09")!;

  it("places *: labels after prior label spans", () => {
    const ex = parseSchedule(
      "name: X\n---\nSat 1 Feb 2025: MathX 4d\n*: MathY 4d\n",
    );
    expect(ex.labels).toEqual([
      [feb1, "MathX", 4],
      [feb5, "MathY", 4],
    ]);
  });

  it("chains single-day *: labels", () => {
    const ex = parseSchedule(
      [
        "name: X",
        "---",
        "Sat 1 Feb 2025: MathX 4d",
        "*: MathY 4d",
        "*: MathZ",
        "*: MathN",
      ].join("\n"),
    );
    expect(ex.labels).toEqual([
      [feb1, "MathX", 4],
      [feb5, "MathY", 4],
      [feb9, "MathZ"],
      [feb9 + 1, "MathN"],
    ]);
  });

  it("advances bare * after a bare weekday with events", () => {
    const ex = parseSchedule(
      ["name: X", "---", "Mon", "  09:00 halt", "*", "  10:00 halt"].join("\n"),
    );
    const cal = ex.build(MON);
    expect(cal.get(slotAt(MON, 9))).toBe("halt");
    expect(cal.get(slotAt(MON + 1, 10))).toBe("halt");
  });

  it("advances bare * after a label span", () => {
    const ex = parseSchedule(
      ["name: X", "---", "Mon: A 4d", "*", "  09:00 halt"].join("\n"),
    );
    const cal = ex.build(MON);
    expect(cal.get(slotAt(MON + 4, 9))).toBe("halt");
  });

  it("places *: B after Tue: A 4d", () => {
    const ex = parseSchedule("name: X\n---\nTue: A 4d\n*: B\n");
    expect(ex.labels).toEqual([
      [MON + 1, "A", 4],
      [MON + 5, "B"],
    ]);
  });

  it("rejects * as the first day header", () => {
    expect(() => parseSchedule("name: X\n---\n*\n")).toThrow(/prior day header/);
    expect(() => parseSchedule("name: X\n---\n*: Foo\n")).toThrow(
      /prior day header/,
    );
  });
});

describe("sample fixture metadata", () => {
  it("reads a steps header (a run cap for non-halting samples)", () => {
    expect(parseSchedule("name: X\nsteps: 279\n---\n").steps).toBe(279);
    expect(parseSchedule("name: X\n---\n").steps).toBeUndefined();
  });

  it("reads a test header to opt out of fixture runs", () => {
    expect(parseSchedule("name: X\ntest: false\n---\n").test).toBe(false);
    expect(parseSchedule("name: X\n---\n").test).toBeUndefined();
    expect(isSampleTestable(parseSchedule("name: X\ntest: false\n---\n"))).toBe(
      false,
    );
  });
});

describe("today / labels round-trip", () => {
  const mon = dayFromISO("2026-06-08")!; // a Monday
  const tue = dayFromISO("2026-06-09")!;

  it("extracts today, firstDay and labels, and recovers absolute slots", () => {
    const program: CalendarState = new Map([
      [slotAt(mon, 9), "Busy"],
      [slotAt(tue, 10), "Notify hi"],
    ]);
    const labels = new Map([[mon, "Payday"]]);
    const ex = parseSchedule(
      serializeSchedule("Round Trip", program, labels, "xy", mon),
    );

    expect(ex.name).toBe("Round Trip");
    expect(ex.input).toBe("xy");
    expect(ex.today).toBe(mon);
    expect(ex.firstDay).toBe(mon);
    expect(ex.labels).toEqual([[mon, "Payday"]]);
    // Build at the earliest week's own Monday ⇒ events keep their literal file dates.
    expect(ex.build(ex.firstDay! - weekdayOf(ex.firstDay!))).toEqual(program);
  });

  it("leaves today undefined when there is no today header (samples float)", () => {
    const ex = parseSchedule("name: X\n---\nMon 08 Jun 2026\n  09:00 Busy\n");
    expect(ex.today).toBeUndefined();
    expect(ex.firstDay).toBe(mon);
  });
});

describe("parseSchedule errors", () => {
  const expectParseError = (text: string, snippet: string) => {
    expect(() => parseSchedule(text)).toThrow(ParseScheduleError);
    expect(() => parseSchedule(text)).toThrow(snippet);
  };

  it("rejects missing = before value in label span", () => {
    expectParseError(
      "name: X\n---\nMon: B 4d  -2013\n",
      "expected '=' before value",
    );
  });

  it("rejects value without = on bare weekday", () => {
    expectParseError(
      "name: X\n---\nMon -2013\n",
      "unexpected day-header suffix",
    );
  });

  it("rejects unrecognized day-header value", () => {
    expectParseError(
      "name: X\n---\nMon: B 4d = xyz\n",
      'unrecognized value "xyz"',
    );
  });

  it("rejects orphan events before first day header", () => {
    expectParseError(
      "name: X\n---\n  09:00 jmp monday\n",
      "event before first day header",
    );
  });

  it("rejects unrecognized body lines", () => {
    expectParseError("name: X\n---\nMon\nnot an event\n", "unrecognized line");
  });

  it("rejects invalid event instructions", () => {
    expectParseError(
      "name: X\n---\nMon\n  09:00 not-a-real-instruction\n",
      "unrecognized instruction",
    );
  });

  it("rejects events outside working hours", () => {
    expectParseError(
      "name: X\n---\nMon\n  08:00 busy\n",
      "event time must be a working hour",
    );
  });

  it("rejects non-zero event minutes", () => {
    expectParseError(
      "name: X\n---\nMon\n  09:30 busy\n",
      "event time must use :00 minutes",
    );
  });

  it("rejects invalid YAML header", () => {
    expectParseError("name: [unclosed\n---\nMon\n", "invalid YAML header");
  });

  it("rejects invalid today header", () => {
    expectParseError(
      "name: X\ntoday: not-a-date\n---\nMon\n",
      "invalid today: header",
    );
  });

  it("rejects invalid month in absolute date", () => {
    expectParseError(
      "name: X\n---\nMon 08 Foo 2026\n",
      "invalid month in date",
    );
  });

  it("still parses valid day headers and events", () => {
    expect(loadFromDisk("book-byte").firstDay).toBeDefined();
    expect(loadFromDisk("mathf-cast").dayBytes?.length).toBeGreaterThan(0);
  });
});

describe("example slug", () => {
  const slug = "test-example";

  it("parseSchedule attaches the given slug (empty by default)", () => {
    expect(parseSchedule("name: X\n---\n", slug).slug).toBe(slug);
    expect(parseSchedule("name: X\n---\n").slug).toBe("");
  });

});
