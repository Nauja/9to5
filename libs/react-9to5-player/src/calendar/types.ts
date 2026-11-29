/**
 * Editor-side calendar document types. No instruction AST — titles are raw text;
 * parsing/validation happens in the Rust WASM host (`nineto5-ast`).
 */

/** Maximum length of a user-assigned label name. */
export const LABEL_MAX = 16;

/** A memory address: whole hours since the Unix epoch (UTC). */
export type SlotAddress = number;

/** A schedule's event map: slot → event title. At most one event per slot. */
export type CalendarState = Map<SlotAddress, string>;

/** Hour of day (0–23). Minutes are not addressable. */
export type TimeOfDay = number;

/** 0 = Monday … 6 = Sunday. */
export type Weekday = number;

/** User-assigned day names, lower-cased, mapping to a day index. */
export type LabelTable = ReadonlyMap<string, number>;

/** Transient UI flash for a slot mutation during a run. */
export type Effect = { type: 'set' | 'clear'; slot: SlotAddress };
