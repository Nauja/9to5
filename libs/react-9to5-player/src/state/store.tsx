/* eslint-disable react-refresh/only-export-components */
import {
  createContext,
  useContext,
  useEffect,
  useReducer,
  useRef,
  useState,
  type Dispatch,
  type ReactNode,
} from "react";
import { useRouter } from "next/router";
import type { CalendarPackage } from "9to5-sck";
import type {
  CalendarState,
  EditorMachine,
  SlotAddress,
} from "../calendar";
import type { ByteFormat } from "../calendar";
import { createEditorMachine, capitalizeLabel, prefetchAstRuntime } from "../calendar";
import {
  dayFromISO,
  dayFromYMD,
  dayOf,
  dayToISO,
  monthOfWeek,
  projectCalendar,
  weekdayOf,
} from "../calendar";
import {
  fromEntries,
  labelsFromEntries,
  labelsToEntries,
  labelSpansFromEntries,
  labelTable,
  metaOf,
  sortByUpdated,
  toEntries,
  type ProgramMeta,
  type ProgramRecord,
} from "./programs";
import { getProgram, listPrograms, putProgram } from "./db";
import {
  loadScheduleDependencies,
  parseSchedule,
  tryLoadExample,
  type ParsedSchedule,
} from "../examples";
import type { MainToWorker } from "../workers/protocol";
import { WasmExecutionHost } from "../runtime/WasmExecutionHost";

export type Mode = "ready" | "run";
export type ViewMode = "week" | "month" | "year";
export interface AppState {
  /** The authored program. Never mutated by execution. */
  program: CalendarState;
  /** Named-day labels for the open program: day index → name. */
  labels: Map<number, string>;
  /** Span in days for each label (absent = default 1). */
  labelSpans: Map<number, number>;
  /**
   * Compiled SCK image for the open program (display + play source of truth).
   * Cleared when the bureau edits the schedule so the next run recompiles.
   */
  compiled: CalendarPackage | null;
  /** Initial text available to the schedule's `brief` syscall. */
  briefInput: string;
  /** Ticking state saved when the machine parks for input; restored on submit/cancel. */
  tickingBeforeWait?: boolean;
  /** All saved programs (metadata only; calendars live in IndexedDB). */
  programs: ProgramMeta[];
  /** Id of the program currently open; null before hydration or while previewing a sample. */
  currentProgramId: string | null;
  /**
   * A sample being previewed: not persisted, not in the library. The first
   * user edit (program !== pristine) files it as a real program. `slug` is the
   * sample's filename slug, used to reflect `/examples/<slug>` in the URL.
   */
  draft: {
    name: string;
    slug: string;
    author: string;
    description: string;
    pristine: CalendarState;
  } | null;
  /** True once the program library has been loaded from IndexedDB. */
  hydrated: boolean;
  /** Live machine while in run mode. */
  machine: EditorMachine | null;
  mode: Mode;
  /** True while the run clock is firing steps. */
  ticking: boolean;
  speedMs: number;
  /** Day index of the Monday of the displayed week. */
  weekStart: number;
  /** Whether the grid pane shows a single week or a whole month. */
  viewMode: ViewMode;
  /** How a day's byte is shown beside its bit squares. */
  byteFormat: ByteFormat;
  follow: boolean;
  /** The open program's reference "today" (day index): drives the ●today marker and nav. */
  today: number;
  /** An import (shared `#p=` memo or `.9t5` file) awaiting the user's review/edit; null when none. */
  pendingImport: PendingImport | null;
  /** Program source parse failure message; shown in a modal when set. */
  parseError: string | null;
  /** Dependency schedules included in the source header. */
  enabledLibraries: string[];
  /** URL of the native JS module the open program loads (with consent) for `call`; null when none. */
  module: string | null;
  /** Loaded native modules, keyed by URL — retired; kept empty. */
  nativeModules: Map<string, { name: string }>;
  /** Module URLs the user declined or that failed to load this session — not retried or re-prompted. */
  deniedModules: string[];
  /**
   * Bumped on every `start` and on every action that nulls `machine` (`reset`, a schedule/module
   * change mid-run). Echoed by the execution worker on every message so `worker-snapshot`/
   * `worker-module-denied` can drop replies from a run this state has already superseded.
   */
  runId: number;
  /** Commands queued for the execution worker; drained (and posted in order) by an effect. */
  workerOutbox: MainToWorker[];
}

export type Action =
  | {
      type: "hydrate";
      programs: ProgramMeta[];
      currentId: string;
      program: CalendarState;
      labels: Map<number, string>;
      labelSpans?: Map<number, number>;
      input: string;
      today: number;
      enabledLibraries?: string[];
      module?: string;
    }
  | {
      type: "create-program";
      meta: ProgramMeta;
      program: CalendarState;
      labels: Map<number, string>;
      labelSpans?: Map<number, number>;
      input: string;
      today: number;
      enabledLibraries?: string[];
      module?: string;
    }
  | {
      type: "switch-program";
      id: string;
      program: CalendarState;
      labels: Map<number, string>;
      labelSpans?: Map<number, number>;
      input: string;
      today: number;
      enabledLibraries?: string[];
      module?: string;
    }
  | {
      type: "preview-program";
      name: string;
      slug: string;
      author: string;
      description: string;
      program: CalendarState;
      labels: Map<number, string>;
      labelSpans?: Map<number, number>;
      input: string;
      today: number;
      enabledLibraries?: string[];
      module?: string;
      /** Compiled image projected into `program` / labels (kept for play). */
      compiled?: CalendarPackage | null;
    }
  | { type: "set-compiled"; compiled: CalendarPackage | null }
  | {
      type: "set-program-details";
      id: string;
      name: string;
      author: string;
      description: string;
    }
  | { type: "offer-import"; pending: PendingImport }
  | { type: "dismiss-import" }
  | { type: "show-parse-error"; message: string }
  | { type: "clear-parse-error" }
  | {
      type: "remove-program";
      id: string;
      /** Present when the deleted program was open: what to open instead. */
      next?: {
        currentId: string;
        created?: ProgramMeta;
        program: CalendarState;
        labels: Map<number, string>;
        labelSpans?: Map<number, number>;
        input: string;
        today: number;
        enabledLibraries?: string[];
        module?: string;
      };
    }
  | { type: "register-programs"; programs: ProgramMeta[] }
  | { type: "set-enabled-libraries"; libraries: string[] }
  | { type: "set-module"; module: string | null }
  | { type: "set-native-modules"; loaded: [string, { name: string }][] }
  | { type: "deny-modules"; urls: string[] }
  | { type: "start"; ticking: boolean }
  | { type: "step" }
  | { type: "play" }
  | { type: "pause" }
  | { type: "reset" }
  | { type: "submit-brief-input"; text: string }
  | { type: "cancel-brief-input" }
  | { type: "speed"; ms: number }
  | { type: "week"; weekStart: number }
  | { type: "view"; viewMode: ViewMode }
  | { type: "byte-format"; byteFormat: ByteFormat }
  | { type: "follow"; follow: boolean }
  | { type: "worker-snapshot"; runId: number; machine: EditorMachine }
  | { type: "worker-module-denied"; runId: number; url: string };

export function mondayOf(day: number): number {
  return day - weekdayOf(day);
}

export function todayUTC(): number {
  return Math.floor(Date.now() / 86_400_000);
}

/** The earliest event's day index, or undefined if the calendar is empty. */
export function firstEventDay(
  slots: Iterable<SlotAddress>,
): number | undefined {
  let earliest: number | undefined;
  for (const slot of slots) {
    const day = dayOf(slot);
    if (earliest === undefined || day < earliest) earliest = day;
  }
  return earliest;
}

/** A record's reference "today": its saved value, else its first event's day, else real today. */
export function todayOf(record: ProgramRecord): number {
  return (
    record.today ??
    firstEventDay(record.entries.map(([slot]) => slot)) ??
    todayUTC()
  );
}

function defaultWeekStart(program: CalendarState, today: number): number {
  return mondayOf(firstEventDay(program.keys()) ?? today);
}

/** Open a calendar: reset any run in progress and show its first week. */
function withProgram(
  state: AppState,
  program: CalendarState,
  labels: Map<number, string>,
  input: string,
  today: number,
  enabled: string[] = [],
  module: string | null = null,
  labelSpans: Map<number, number> = new Map(),
  compiled: CalendarPackage | null = null,
): AppState {
  return toWorker({
    ...state,
    program,
    labels,
    labelSpans,
    compiled,
    briefInput: input,
    today,
    draft: null,
    machine: null,
    mode: "ready",
    ticking: false,
    runId: state.runId + 1,
    weekStart: defaultWeekStart(program, today),
    enabledLibraries: enabled.filter(s => s !== 'stack'),
    module,
    parseError: null,
  }, { type: "abort" });
}

/** The source calendar; dependency sources are supplied explicitly to the SCK. */
function runtimeCalendar(state: AppState): CalendarState {
  return state.program;
}

/** Build the label lookup table for the authored schedule. */
function runtimeLabels(state: AppState): Map<string, number> {
  return labelTable(state.labels);
}

/** Queue a command for the execution worker; drained (in order) by an effect in `AppProvider`. */
function toWorker(state: AppState, msg: MainToWorker): AppState {
  return { ...state, workerOutbox: [...state.workerOutbox, msg] };
}

/** Rebuild user label maps from the machine's live name → day table (day ≥ 0 only). */
function syncUserLabelsFromMachine(
  state: AppState,
  machine: EditorMachine,
): { labels: Map<number, string>; labelSpans: Map<number, number> } {
  const userCasing = new Map<string, string>();
  const authoredSpanByName = new Map<string, number>();
  for (const [day, name] of state.labels) {
    userCasing.set(name.toLowerCase(), name);
    const span = state.labelSpans.get(day);
    if (span !== undefined && span > 1) authoredSpanByName.set(name.toLowerCase(), span);
  }
  const labels = new Map<number, string>();
  const labelSpans = new Map<number, number>();
  for (const [lowerName, day] of machine.labels) {
    if (!userCasing.has(lowerName)) continue;
    labels.set(day, userCasing.get(lowerName) ?? capitalizeLabel(lowerName));
    const span = machine.labelSpans.get(day) ?? authoredSpanByName.get(lowerName);
    if (span !== undefined && span > 1) labelSpans.set(day, span);
  }
  return { labels, labelSpans };
}

function afterStep(state: AppState, machine: EditorMachine): AppState {
  const waitingForInput = machine.waitingForInput ?? false;
  const ticking = state.ticking && machine.status === "running" && !waitingForInput;
  const tickingBeforeWait = waitingForInput
    ? (state.tickingBeforeWait ?? state.ticking)
    : undefined;
  let weekStart = state.weekStart;
  if (state.follow && machine.cursor !== null) {
    weekStart = mondayOf(dayOf(machine.cursor));
  }
  const { labels, labelSpans } = syncUserLabelsFromMachine(state, machine);
  return { ...state, machine, labels, labelSpans, ticking, tickingBeforeWait, weekStart };
}

/** Exported for reducer-level tests (dispatching actions without mounting `AppProvider`). */
export function reduce(state: AppState, action: Action): AppState {
  return reduceCore(state, action);
}

function reduceCore(state: AppState, action: Action): AppState {
  switch (action.type) {
    case "set-compiled":
      return { ...state, compiled: action.compiled };
    case "hydrate":
      return {
        ...withProgram(
          state,
          action.program,
          action.labels,
          action.input,
          action.today,
          action.enabledLibraries,
          action.module,
          action.labelSpans,
        ),
        programs: action.programs,
        currentProgramId: action.currentId,
        hydrated: true,
      };
    case "create-program":
      return {
        ...withProgram(
          state,
          action.program,
          action.labels,
          action.input,
          action.today,
          action.enabledLibraries,
          action.module,
          action.labelSpans,
        ),
        programs: [...state.programs, action.meta],
        currentProgramId: action.meta.id,
      };
    case "switch-program":
      return {
        ...withProgram(
          state,
          action.program,
          action.labels,
          action.input,
          action.today,
          action.enabledLibraries,
          action.module,
          action.labelSpans,
        ),
        currentProgramId: action.id,
        programs: state.programs.map((p) =>
          p.id === action.id ? { ...p, lastOpenedAt: Date.now() } : p,
        ),
      };
    case "preview-program":
      return {
        ...withProgram(
          state,
          action.program,
          action.labels,
          action.input,
          action.today,
          action.enabledLibraries,
          action.module,
          action.labelSpans,
          action.compiled ?? null,
        ),
        currentProgramId: null,
        draft: {
          name: action.name,
          slug: action.slug,
          author: action.author,
          description: action.description,
          pristine: action.program,
        },
      };
    case "set-program-details": {
      return {
        ...state,
        programs: state.programs.map((p) =>
          p.id === action.id
            ? {
                ...p,
                name: action.name,
                author: action.author,
                description: action.description,
              }
            : p,
        ),
      };
    }
    case "offer-import":
      return { ...state, pendingImport: action.pending };
    case "dismiss-import":
      return { ...state, pendingImport: null };
    case "show-parse-error":
      return { ...state, parseError: action.message };
    case "clear-parse-error":
      return { ...state, parseError: null };
    case "remove-program": {
      const programs = state.programs.filter((p) => p.id !== action.id);
      if (!action.next) return { ...state, programs };
      if (action.next.created) programs.push(action.next.created);
      return {
        ...withProgram(
          state,
          action.next.program,
          action.next.labels,
          action.next.input,
          action.next.today,
          action.next.enabledLibraries,
          action.next.module,
          action.next.labelSpans,
        ),
        programs,
        currentProgramId: action.next.currentId,
      };
    }
    // Register the program library without opening anything — used to mark hydration on an SSG
    // example page so the seeded preview stays put while the menu gets the program list.
    case "register-programs":
      return { ...state, programs: action.programs, hydrated: true };
    case "set-enabled-libraries": {
      if (state.draft) return state;
      // Changing library metadata drops any active run so the schedule is recompiled.
      return toWorker(
        {
          ...state,
          enabledLibraries: action.libraries.filter(s => s !== 'stack'),
          compiled: null,
          machine: null,
          mode: "ready",
          ticking: false,
          runId: state.runId + 1,
        },
        { type: "abort" },
      );
    }
    case "set-module": {
      if (state.draft) return state;
      // A new module URL is loaded (with consent) by the module loader effect, keyed off
      // `state.module`; drop any run since the native registry changes.
      return toWorker(
        {
          ...state,
          module: action.module,
          machine: null,
          mode: "ready",
          ticking: false,
          runId: state.runId + 1,
        },
        { type: "abort" },
      );
    }
    case "set-native-modules": {
      if (action.loaded.length === 0) return state;
      const nativeModules = new Map(state.nativeModules);
      for (const [url, mod] of action.loaded) nativeModules.set(url, mod);
      return { ...state, nativeModules };
    }
    case "deny-modules":
      return {
        ...state,
        deniedModules: [...new Set([...state.deniedModules, ...action.urls])],
      };
    case "start": {
      // Seed the UI snapshot from the authored schedule; the Rust host owns execution.
      const machine = createEditorMachine(
        runtimeCalendar(state),
        runtimeLabels(state),
        state.briefInput,
      );
      const runId = state.runId + 1;
      const started = afterStep(
        {
          ...state,
          mode: "run",
          ticking: action.ticking && machine.status === "running",
        },
        machine,
      );
      return toWorker(
        { ...started, runId },
        {
          type: "start",
          runId,
          machine,
          ticking: started.ticking,
          speedMs: state.speedMs,
        },
      );
    }
    case "step": {
      if (
        !state.machine ||
        (state.machine.status !== "running" && state.machine.status !== "paused")
      ) {
        return state;
      }
      return toWorker(state, { type: "step", runId: state.runId });
    }
    case "play":
      return state.machine?.status === "running" || state.machine?.status === "paused"
        ? toWorker({ ...state, ticking: true }, { type: "play", runId: state.runId })
        : state;
    case "pause":
      return toWorker({ ...state, ticking: false }, { type: "pause", runId: state.runId });
    case "reset":
      return toWorker(
        { ...state, machine: null, mode: "ready", ticking: false, runId: state.runId + 1 },
        { type: "abort" },
      );
    case "submit-brief-input": {
      if (!state.machine || !state.machine.waitingForInput) return state;
      if (action.text.length === 0) return state;
      // A local, optimistic copy for the UI to render immediately — spread rather than
      // mutate `state.machine` (reducers must not mutate their input), then `revive` to
      // reattach the `EditorMachine` prototype a plain spread doesn't carry.
      const machine = {
        ...state.machine,
        input: state.machine.input + action.text,
        waitingForInput: false,
        status: "running" as const,
      };
      // Submitted input continues the parked run, even if it was stepped manually
      // before brief requested input. Empty input stays parked.
      const ticking = true;
      return toWorker(
        afterStep({ ...state, ticking }, machine),
        { type: "submit-brief-input", runId: state.runId, text: action.text, ticking },
      );
    }
    case "cancel-brief-input": {
      if (!state.machine) return state;
      const ticking = false;
      // `cancelBriefInput` mutates in place, so hand it a local copy (reducers must not
      // mutate their input) — including its own calendar, since a shallow copy would
      // otherwise still share that Map with `state.machine`.
      const machine = {
        ...state.machine,
        calendar: new Map(state.machine.calendar),
        waitingForInput: false,
        error: { message: "brief cancelled", at: state.machine.cursor ?? 0 },
        status: "error" as const,
      };
      return toWorker(
        afterStep({ ...state, ticking }, machine),
        { type: "cancel-brief-input", runId: state.runId, ticking },
      );
    }
    case "speed":
      return toWorker({ ...state, speedMs: action.ms }, { type: "set-speed", ms: action.ms });
    case "worker-snapshot":
      if (action.runId !== state.runId) return state; // reply from a superseded run
      return afterStep(state, action.machine);
    case "worker-module-denied":
      if (action.runId !== state.runId) return state;
      return {
        ...state,
        deniedModules: [...new Set([...state.deniedModules, action.url])],
      };
    case "week":
      return { ...state, weekStart: action.weekStart };
    case "view":
      return { ...state, viewMode: action.viewMode };
    case "byte-format":
      return { ...state, byteFormat: action.byteFormat };
    case "follow":
      return { ...state, follow: action.follow };
  }
}

/* ---------- persistence & sharing ---------- */

/** Pre-IndexedDB single-program storage; migrated into the library on first run. */
const LEGACY_KEY = "ninetofive.program";
/** Id of the last-opened program, restored on the next visit. */
const CURRENT_KEY = "ninetofive.current";
/** Clock speed (ms per step) persisted across visits. */
const SPEED_KEY = "ninetofive.speed";
/** Whether the grid follows the run cursor, persisted across visits. */
const FOLLOW_KEY = "ninetofive.follow";
/** Day-value display format (hex/dec/ascii), persisted across visits. */
const BYTE_FORMAT_KEY = "ninetofive.byteFormat";

function toB64Url(bytes: Uint8Array): string {
  let bin = "";
  for (const b of bytes) bin += String.fromCharCode(b);
  return btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function fromB64Url(encoded: string): Uint8Array {
  const bin = atob(encoded.replace(/-/g, "+").replace(/_/g, "/"));
  return Uint8Array.from(bin, (c) => c.charCodeAt(0));
}

export function encodeProgram(program: CalendarState): string {
  return toB64Url(new TextEncoder().encode(JSON.stringify([...program])));
}

export function decodeProgram(encoded: string): CalendarState | null {
  try {
    const entries = JSON.parse(new TextDecoder().decode(fromB64Url(encoded)));
    return Array.isArray(entries) ? fromEntries(entries) : null;
  } catch {
    return null;
  }
}

/** A program shared by link: its calendar plus the identity needed to restore it on import. */
export interface SharedProgram {
  name?: string;
  author?: string;
  description?: string;
  program: CalendarState;
  /** Legacy library metadata retained when reading older shared links. */
  enabledLibraries?: string[];
  /** URL of the native JS module the program loads (downloaded only after consent on import). */
  module?: string;
}

/**
 * An import awaiting the user's review/confirm in the details popup — from a shared `#p=` memo
 * or a `.9t5` file. A superset of {@link SharedProgram}: a `.9t5` also carries labels/input/today.
 */
export interface PendingImport {
  /** Modal title, source-specific (e.g. "Import shared memo" / "Import file"). */
  title: string;
  name?: string;
  author?: string;
  description?: string;
  program: CalendarState;
  labels?: Map<number, string>;
  labelSpans?: Map<number, number>;
  input?: string;
  today?: number;
  enabledLibraries?: string[];
  module?: string;
}

/** Encode a program and its identity for a `#p=` share link. */
export function encodeShared({
  name,
  author,
  description,
  program,
  enabledLibraries,
  module,
}: SharedProgram): string {
  const payload: Record<string, unknown> = { name, entries: [...program] };
  if (author) payload.author = author;
  if (description) payload.description = description;
  if (enabledLibraries && enabledLibraries.length)
    payload.libraries = enabledLibraries;
  if (module) payload.module = module;
  return toB64Url(new TextEncoder().encode(JSON.stringify(payload)));
}

/**
 * Decode a `#p=` share link. Accepts the rich object form ({@link encodeShared}) and the legacy
 * bare-`entries` array (older links / {@link encodeProgram}); name/author/description are absent
 * for legacy links.
 */
export function decodeShared(encoded: string): SharedProgram | null {
  try {
    const parsed = JSON.parse(new TextDecoder().decode(fromB64Url(encoded)));
    const entries = Array.isArray(parsed) ? parsed : parsed?.entries;
    if (!Array.isArray(entries)) return null;
    const meta = Array.isArray(parsed)
      ? {}
      : (parsed as Record<string, unknown>);
    const str = (v: unknown) => (typeof v === "string" ? v : undefined);
    const strings = (v: unknown) =>
      Array.isArray(v)
        ? v.filter((s): s is string => typeof s === "string")
        : undefined;
    const libraries = strings(meta.libraries);
    // Accept the new scalar `module` and the legacy `modules` array (first URL) from older links.
    const mod = str(meta.module) ?? strings(meta.modules)?.[0];
    return {
      name: str(meta.name),
      author: str(meta.author),
      description: str(meta.description),
      program: fromEntries(entries),
      enabledLibraries: libraries,
      module: mod,
    };
  } catch {
    return null;
  }
}

export function shareURL(
  name: string,
  author: string,
  description: string,
  program: CalendarState,
  enabledLibraries: string[] = [],
  module: string | null = null,
): string {
  const base = process.env.NEXT_PUBLIC_BASE_PATH ?? "";
  const url = new URL(window.location.href);
  url.hash = "";
  url.pathname = `${base}/editor`;
  // base64url is URL-safe, so it needs no further encoding as the `p` query value.
  url.search = `?p=${encodeShared({ name, author, description, program, enabledLibraries, module: module ?? undefined })}`;
  return url.toString();
}

/* ---------- path routing ----------
 * Examples are real (SSG) pages: `/examples/<slug>/`. Saved
 * programs and shared memos are dynamic/client-only, so they ride query params on the editor
 * route (`/editor?program=<slug>`, `/editor?p=<encoded>`) — which keeps Next's router in sync
 * without a server route or a 404 fallback. The calendar period is the `?d=<segment>` query on
 * any of them. */

/** A program name as a URL slug: lowercased, whitespace runs collapsed to dashes. */
export function programSlug(name: string): string {
  return name.trim().toLowerCase().replace(/\s+/g, "-");
}

const pad2 = (n: number) => String(n).padStart(2, "0");

/**
 * The period segment for the displayed calendar view: `yyyy` (year), `yyyy-mm` (month), or
 * `yyyy-mm-dd` (week's Monday). Empty for week view on today's week, so the default landing
 * URL stays clean.
 */
export function periodSegment(
  viewMode: ViewMode,
  weekStart: number,
  today: number,
): string {
  const { year, month } = monthOfWeek(weekStart);
  if (viewMode === "year") return String(year);
  if (viewMode === "month") return `${year}-${pad2(month + 1)}`;
  return weekStart === mondayOf(today) ? "" : dayToISO(weekStart);
}

/** Parse a period segment back into a view mode and the week it anchors, or null if malformed. */
export function parsePeriod(
  seg: string,
): { viewMode: ViewMode; weekStart: number } | null {
  if (/^\d{4}$/.test(seg)) {
    return {
      viewMode: "year",
      weekStart: mondayOf(dayFromYMD(Number(seg), 6, 15)),
    };
  }
  const month = /^(\d{4})-(\d{2})$/.exec(seg);
  if (month) {
    const m = Number(month[2]);
    if (m < 1 || m > 12) return null;
    return {
      viewMode: "month",
      weekStart: mondayOf(dayFromYMD(Number(month[1]), m - 1, 15)),
    };
  }
  if (/^\d{4}-\d{2}-\d{2}$/.test(seg)) {
    const day = dayFromISO(seg);
    return day === null ? null : { viewMode: "week", weekStart: mondayOf(day) };
  }
  return null;
}

/** A location parsed into the entity it opens, its calendar period, and any shared-memo payload. */
export interface ParsedRoute {
  kind: "example" | "program";
  /** Example slug, or program slug; null = editor with last/most-recent program. */
  slug: string | null;
  /** Raw `?d=` period segment (yyyy / yyyy-mm / yyyy-mm-dd), or null. */
  periodSeg: string | null;
  /** Raw `?p=` shared-memo payload, or null. */
  shared: string | null;
}

const EXAMPLE_PATH = /^\/examples\/([^/]+)/;
/** Editor shell: `/editor` or `/editor/` (program query params live here). */
const EDITOR_PATH = /^\/editor\/?$/;

/** Parse a Next `asPath` (basePath-relative, e.g. `/examples/brief/?d=2026-07`) into a route. */
export function parseRoute(asPath: string): ParsedRoute {
  const q = asPath.indexOf("?");
  const pathname =
    (q >= 0 ? asPath.slice(0, q) : asPath).replace(/\/+$/, "") || "/";
  const params = new URLSearchParams(q >= 0 ? asPath.slice(q) : "");
  const periodSeg = params.get("d");
  const ex = EXAMPLE_PATH.exec(pathname);
  if (ex)
    return {
      kind: "example",
      slug: decodeURIComponent(ex[1]),
      periodSeg,
      shared: null,
    };
  // Program / shared-memo queries belong on `/editor`. Accept bare `/` only as a
  // legacy alias so old `/?program=` links still open the editor shell.
  if (EDITOR_PATH.test(pathname) || pathname === "/") {
    return {
      kind: "program",
      slug: params.get("program"),
      periodSeg,
      shared: params.get("p"),
    };
  }
  return {
    kind: "program",
    slug: null,
    periodSeg,
    shared: null,
  };
}

/** The canonical href for a route descriptor (the inverse of {@link parseRoute}). */
function hrefForRoute(
  kind: ParsedRoute["kind"],
  slug: string | null,
  periodSeg: string,
): string {
  if (kind === "example")
    return `/examples/${slug}/${periodSeg ? `?d=${periodSeg}` : ""}`;
  const parts = [
    slug ? `program=${slug}` : "",
    periodSeg ? `d=${periodSeg}` : "",
  ].filter(Boolean);
  return parts.length ? `/editor?${parts.join("&")}` : "/editor";
}

/** The canonical href the URL should show for the current state, or null if no entity is open. */
export function currentHref(state: AppState): string | null {
  const current = state.programs.find((p) => p.id === state.currentProgramId);
  const periodSeg = periodSegment(state.viewMode, state.weekStart, state.today);
  if (state.draft) return hrefForRoute("example", state.draft.slug, periodSeg);
  if (current) {
    return hrefForRoute("program", programSlug(current.name), periodSeg);
  }
  return null;
}

/** Re-emit a parsed route as its canonical href (so URLs compare equal regardless of format). */
export function canonicalHref(route: ParsedRoute): string {
  return hrefForRoute(route.kind, route.slug, route.periodSeg ?? "");
}

/** Dispatch a sample as a preview (shared by in-app selection and hash deep links). */
export function previewExample(
  dispatch: Dispatch<Action>,
  ex: ParsedSchedule,
): void {
  // Float onto the current week by shifting the compiled entry schedule, then
  // project — display and play share that same image.
  const monday = mondayOf(todayUTC());
  const compiled = ex.buildCalendar(monday);
  const projected = projectCalendar(compiled);
  dispatch({
    type: "preview-program",
    name: ex.name,
    slug: ex.slug,
    author: ex.author ?? "",
    description: ex.blurb,
    program: projected.program,
    labels: projected.labels,
    labelSpans: projected.labelSpans,
    input: ex.input,
    today: todayUTC(),
    enabledLibraries: ex.libraries ?? [],
    module: ex.module,
    compiled,
  });
}

/** Restore the calendar view from a parsed period, or default to week view on today's week. */
function applyView(
  dispatch: Dispatch<Action>,
  state: AppState,
  parsed: { viewMode: ViewMode; weekStart: number } | null,
  fallbackToday: number,
): void {
  const viewMode = parsed?.viewMode ?? "week";
  const weekStart = parsed?.weekStart ?? mondayOf(fallbackToday);
  if (viewMode !== state.viewMode) dispatch({ type: "view", viewMode });
  if (weekStart !== state.weekStart) dispatch({ type: "week", weekStart });
}

/**
 * Load a sample for the UI; on parse failure show a modal instead of throwing.
 */
async function loadExampleForUi(
  dispatch: Dispatch<Action>,
  slug: string,
): Promise<ParsedSchedule | null> {
  const result = await tryLoadExample(slug);
  if (result.ok) return result.schedule;
  dispatch({ type: "show-parse-error", message: result.error });
  return null;
}

/**
 * Reconcile state to a parsed route: `/examples/<slug>` previews a sample,
 * `/editor?program=<slug>` opens that program, and the `?d=` period restores the calendar view.
 * Drives back/forward and in-app navigation; idempotent guards (already the current entity / view)
 * keep it from looping with the reflection effect.
 */
async function applyRoute(
  dispatch: Dispatch<Action>,
  state: AppState,
  route: ParsedRoute,
): Promise<void> {
  const parsed = route.periodSeg ? parsePeriod(route.periodSeg) : null;

  if (route.kind === "example") {
    if (state.draft?.slug !== route.slug) {
      const ex = await loadExampleForUi(dispatch, route.slug!);
      if (ex) previewExample(dispatch, ex);
    }
    applyView(dispatch, state, parsed, todayUTC());
    return;
  }

  // Program route. A bare `/editor` (no `program=`) leaves the open program as-is.
  if (!route.slug) return;
  const meta = state.programs.find((p) => programSlug(p.name) === route.slug);
  if (!meta) return;
  let today = state.today;
  if (meta.id !== state.currentProgramId) {
    const record = await getProgram(meta.id).catch(() => undefined);
    if (!record) return;
    today = todayOf(record);
    dispatch({
      type: "switch-program",
      id: meta.id,
      program: fromEntries(record.entries),
      labels: labelsFromEntries(record.labels),
      labelSpans: labelSpansFromEntries(record.labels),
      input: record.input ?? "",
      today,
      enabledLibraries: record.enabledLibraries ?? [],
      module: record.module,
    });
  }
  applyView(dispatch, state, parsed, today);
}

function newRecord(
  name: string,
  program: CalendarState,
  labels: Map<number, string> = new Map(),
  labelSpans: Map<number, number> = new Map(),
  input: string = "",
  today: number = todayUTC(),
  author = "",
  description = "",
): ProgramRecord {
  const now = Date.now();
  return {
    id: crypto.randomUUID(),
    name,
    author,
    description,
    createdAt: now,
    updatedAt: now,
    entries: toEntries(program),
    labels: labelsToEntries(labels, labelSpans),
    input,
    today,
  };
}

/**
 * Load the program library from IndexedDB (migrating the legacy localStorage program) and open the
 * entity named by the initial route: an `/examples/<slug>` page keeps its seeded preview (re-floated
 * to the current week), `/editor?program=<slug>` opens that program, and `/?p=` offers a shared memo.
 * Otherwise the last-opened (or most-recent) program opens.
 */
async function bootstrap(
  dispatch: Dispatch<Action>,
  route: ParsedRoute,
): Promise<void> {
  let records: ProgramRecord[] = [];
  let currentId: string | undefined;
  const shared = route.shared ? decodeShared(route.shared) : null;
  const parsed = route.periodSeg ? parsePeriod(route.periodSeg) : null;
  try {
    records = await listPrograms();

    if (records.length === 0) {
      const legacy = readLegacyProgram();
      if (legacy && legacy.size > 0) {
        const record = newRecord(
          "My memo",
          legacy,
          new Map(),
          new Map(),
          "",
          firstEventDay(legacy.keys()),
        );
        await putProgram(record);
        records.push(record);
        try {
          localStorage.removeItem(LEGACY_KEY);
        } catch {
          /* ignore */
        }
      }
    }

    let stored: string | null = null;
    try {
      stored = localStorage.getItem(CURRENT_KEY);
    } catch {
      /* ignore */
    }
    // A `?program=` route opens the matching program; otherwise restore the last-opened
    // (or most-recent) program.
    const routed =
      route.kind === "program" && route.slug
        ? records.find((r) => programSlug(r.name) === route.slug)
        : undefined;
    currentId = routed
      ? routed.id
      : records.some((r) => r.id === stored)
        ? (stored as string)
        : sortByUpdated(records.map(metaOf))[0]?.id;
    if (currentId === undefined) {
      const record = newRecord("Untitled", new Map());
      await putProgram(record);
      records.push(record);
      currentId = record.id;
    }
  } catch (e) {
    // IndexedDB unavailable (private mode etc.): run in-memory only.
    console.warn(
      "9to5: program storage unavailable, changes will not persist",
      e,
    );
    if (records.length === 0 || currentId === undefined) {
      const record = newRecord("Untitled", new Map());
      records = [...records, record];
      currentId = record.id;
    }
  }

  // An example page is already seeded — just register the program list (for the menu), then re-float
  // the sample to the current week (matching in-app preview behavior). Never opens a saved program.
  if (route.kind === "example") {
    dispatch({ type: "register-programs", programs: records.map(metaOf) });
    if (route.slug) {
      const ex = await loadExampleForUi(dispatch, route.slug);
      if (ex) previewExample(dispatch, ex);
    }
    if (parsed) {
      dispatch({ type: "view", viewMode: parsed.viewMode });
      dispatch({ type: "week", weekStart: parsed.weekStart });
    }
    return;
  }

  const current = records.find((r) => r.id === currentId)!;
  dispatch({
    type: "hydrate",
    programs: records.map(metaOf),
    currentId: current.id,
    program: fromEntries(current.entries),
    labels: labelsFromEntries(current.labels),
    labelSpans: labelSpansFromEntries(current.labels),
    input: current.input ?? "",
    today: todayOf(current),
    enabledLibraries: current.enabledLibraries ?? [],
    module: current.module,
  });

  // A shared `?p=` memo is offered for review/edit before import; the reflection effect rewrites the
  // URL to the open program's canonical href right after this.
  if (shared)
    dispatch({
      type: "offer-import",
      pending: {
        title: "Import shared memo",
        name: shared.name?.trim() || "Shared memo",
        author: shared.author,
        description: shared.description,
        program: shared.program,
        enabledLibraries: shared.enabledLibraries,
        module: shared.module,
      },
    });

  // Restore the view from the route's period (the effect mirrors the program's default week otherwise).
  if (parsed) {
    dispatch({ type: "view", viewMode: parsed.viewMode });
    dispatch({ type: "week", weekStart: parsed.weekStart });
  }
}

function readLegacyProgram(): CalendarState | null {
  try {
    const stored = localStorage.getItem(LEGACY_KEY);
    return stored ? decodeProgram(stored) : null;
  } catch {
    return null;
  }
}

/** Exported for reducer-level tests. */
export function initState(): AppState {
  return {
    program: new Map(),
    labels: new Map(),
    labelSpans: new Map(),
    compiled: null,
    briefInput: "",
    programs: [],
    currentProgramId: null,
    draft: null,
    hydrated: false,
    machine: null,
    mode: "ready",
    ticking: false,
    speedMs: (() => { try { return Number(localStorage.getItem(SPEED_KEY)) || 350; } catch { return 350; } })(),
    weekStart: defaultWeekStart(new Map(), todayUTC()),
    viewMode: "week",
    byteFormat: (() => {
      try {
        const v = localStorage.getItem(BYTE_FORMAT_KEY);
        if (v === "hex" || v === "dec" || v === "ascii") return v;
      } catch {
        /* ignore */
      }
      return "ascii";
    })(),
    follow: (() => {
      try {
        const v = localStorage.getItem(FOLLOW_KEY);
        if (v !== null) return v === "true";
      } catch {
        /* ignore */
      }
      return true;
    })(),
    today: todayUTC(),
    pendingImport: null,
    parseError: null,
    enabledLibraries: [],
    module: null,
    nativeModules: new Map(),
    deniedModules: [],
    runId: 0,
    workerOutbox: [],
  };
}

/* ---------- context ---------- */

const StateCtx = createContext<AppState | null>(null);
const DispatchCtx = createContext<Dispatch<Action> | null>(null);

/**
 * Isolated store for the marketing/embed {@link SchedulePlayer}: no router,
 * IndexedDB, or URL sync. Loads `source` at its
 * authored dates (so the hero calendar matches the sample `.9t5` / PNG).
 */
export function PlayerProvider({
  source,
  schedules,
  schedulesBaseUrl,
  input,
  onCompileStatusChange,
  onCursorLineChange,
  children,
}: {
  source: string;
  /** Explicit dependency sources keyed by schedule name; these take priority over URL lookup. */
  schedules?: Record<string, string>;
  /** Directory URL containing `{schedule-name}.9t5` dependency files. */
  schedulesBaseUrl?: string;
  input?: string;
  onCompileStatusChange?: (
    status:
      | { status: 'compiling' }
      | { status: 'compiled' }
      | { status: 'error'; message: string },
  ) => void;
  onCursorLineChange?: (line: number | null) => void;
  children: ReactNode;
}) {
  const [state, dispatch] = useReducer(reduce, undefined, initState);
  const [resolvedSchedules, setResolvedSchedules] = useState(schedules ?? {});
  const loadGen = useRef(0);
  const compileStatusCallback = useRef(onCompileStatusChange);

  useEffect(() => {
    compileStatusCallback.current = onCompileStatusChange;
  }, [onCompileStatusChange]);

  useEffect(() => {
    prefetchAstRuntime();
  }, []);

  useEffect(() => {
    const gen = ++loadGen.current;
    let cancelled = false;
    compileStatusCallback.current?.({ status: 'compiling' });
    void (async () => {
      try {
        const dependencies = await loadScheduleDependencies(
          source,
          schedulesBaseUrl,
          schedules,
        );
        if (cancelled || gen !== loadGen.current) return;
        setResolvedSchedules(dependencies);
        const ex = await parseSchedule(source, "player", dependencies);
        if (cancelled || gen !== loadGen.current) return;
        dispatch({ type: "register-programs", programs: [] });
        // Keep absolute dates from the source (do not float onto "this week").
        const today = ex.today ?? ex.firstDay ?? todayUTC();
        const monday = mondayOf(ex.firstDay ?? today);
        const projected = projectCalendar(ex.calendar);
        compileStatusCallback.current?.({ status: 'compiled' });
        dispatch({
          type: "preview-program",
          name: ex.name,
          slug: ex.slug || "player",
          author: ex.author ?? "",
          description: ex.blurb,
          program: projected.program,
          labels: projected.labels,
          labelSpans: projected.labelSpans,
          input: input !== undefined ? input : ex.input,
          today,
          enabledLibraries: ex.libraries ?? [],
          module: ex.module,
          compiled: ex.calendar,
        });
        dispatch({ type: "week", weekStart: monday });
        dispatch({ type: "view", viewMode: "week" });
      } catch (e) {
        if (cancelled || gen !== loadGen.current) return;
        dispatch({ type: "register-programs", programs: [] });
        const message = e instanceof Error ? e.message : String(e);
        compileStatusCallback.current?.({ status: 'error', message });
        dispatch({
          type: "show-parse-error",
          message,
        });
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [source, schedules, schedulesBaseUrl, input]);

  return (
    <StateCtx.Provider value={state}>
      <DispatchCtx.Provider value={dispatch}>
        {children}
        <WasmExecutionHost
          schedules={resolvedSchedules}
          onCursorLineChange={onCursorLineChange}
        />
      </DispatchCtx.Provider>
    </StateCtx.Provider>
  );
}

export function AppProvider({ children }: { children: ReactNode }) {
  const [state, dispatch] = useReducer(reduce, undefined, initState);
  const router = useRouter();

  // Load the program library once, reconciling to the initial route. The ref guards StrictMode's
  // double mount (which would otherwise migrate/import twice) and waits for the router to be ready
  // so query params on `/editor` (`?program=`, `?p=`, `?d=`) are available.
  const hydrating = useRef(false);
  useEffect(() => {
    if (hydrating.current || !router.isReady) return;
    hydrating.current = true;
    void bootstrap(dispatch, parseRoute(router.asPath));
  }, [router.isReady, router.asPath]);

  // Warm the desktop WASM module for ast parse helpers (kind / validation).
  useEffect(() => {
    prefetchAstRuntime();
  }, []);

  // Native JS modules are retired; deny any `module:` URL immediately.
  useEffect(() => {
    if (!state.hydrated || !state.module) return;
    if (state.deniedModules.includes(state.module)) return;
    dispatch({ type: "deny-modules", urls: [state.module] });
  }, [state.hydrated, state.module, state.deniedModules]);

  // Apply route changes after load — sample previews (`/examples/<slug>`) and program
  // switches (`/editor?program=<slug>`) from in-app navigation and browser back/forward. The handler
  // needs current state to resolve a slug, so read it through a ref. Next emits this for both its
  // own navigations and popstate; the bootstrap guard keeps it from racing the initial load.
  const stateRef = useRef(state);
  useEffect(() => {
    stateRef.current = state;
  });
  useEffect(() => {
    const onRouteChange = (url: string) => {
      if (hydrating.current)
        void applyRoute(dispatch, stateRef.current, parseRoute(url));
    };
    router.events.on("routeChangeComplete", onRouteChange);
    return () => router.events.off("routeChangeComplete", onRouteChange);
  }, [router.events]);

  // Reflect the open entity + calendar view into the URL — the single writer of the location.
  // Switching entity (program/sample) pushes a history entry so Back/Forward steps between them;
  // period and rename changes replace in place. Compared via the canonical href so format
  // differences don't loop with the route-change handler. Frozen during a run so the URL doesn't
  // churn through the execution cursor's weeks.
  const lastEntity = useRef<string | null>(null);
  useEffect(() => {
    if (!state.hydrated || state.mode !== "ready") return;
    const href = currentHref(state);
    if (!href) return;
    const entity =
      state.currentProgramId ??
      (state.draft ? `draft:${state.draft.slug}` : null);
    if (href !== canonicalHref(parseRoute(router.asPath))) {
      if (lastEntity.current !== null && entity !== lastEntity.current) {
        void router.push(href); // entity changed → new history entry
      } else {
        void router.replace(href); // initial / period / rename → in place
      }
    }
    lastEntity.current = entity;
  }, [state, router]);

  // Persist the open program. Gated on hydration so an empty pre-hydration
  // state can never overwrite the stored library; id and calendar are captured
  // together per render, so a save cannot land under the wrong program. A sample
  // preview (currentProgramId === null) is read-only and never persisted — to edit
  // it, the user Duplicates it into a real program.
  useEffect(() => {
    if (!state.hydrated) return;
    if (state.currentProgramId === null) return;
    const meta = state.programs.find((p) => p.id === state.currentProgramId);
    if (!meta) return;
    void putProgram({
      ...meta,
      updatedAt: Date.now(),
      entries: toEntries(state.program),
      labels: labelsToEntries(state.labels, state.labelSpans),
      input: state.briefInput,
      today: state.today,
      enabledLibraries: state.enabledLibraries,
      module: state.module ?? undefined,
    }).catch(() => {
      /* storage unavailable; already warned during hydration */
    });
  }, [
    state.program,
    state.labels,
    state.briefInput,
    state.today,
    state.programs,
    state.currentProgramId,
    state.hydrated,
    state.enabledLibraries,
    state.module,
  ]);

  // Remember which program is open across visits.
  useEffect(() => {
    if (!state.hydrated || state.currentProgramId === null) return;
    try {
      localStorage.setItem(CURRENT_KEY, state.currentProgramId);
    } catch {
      /* ignore */
    }
  }, [state.currentProgramId, state.hydrated]);

  // Persist clock speed across visits.
  useEffect(() => {
    try {
      localStorage.setItem(SPEED_KEY, String(state.speedMs));
    } catch {
      /* ignore */
    }
  }, [state.speedMs]);

  // Persist follow-cursor and day-value display format across visits.
  useEffect(() => {
    try {
      localStorage.setItem(FOLLOW_KEY, String(state.follow));
    } catch {
      /* ignore */
    }
  }, [state.follow]);

  useEffect(() => {
    try {
      localStorage.setItem(BYTE_FORMAT_KEY, state.byteFormat);
    } catch {
      /* ignore */
    }
  }, [state.byteFormat]);

  return (
    <StateCtx.Provider value={state}>
      <DispatchCtx.Provider value={dispatch}>
        {children}
        <WasmExecutionHost />
      </DispatchCtx.Provider>
    </StateCtx.Provider>
  );
}

export function useApp(): AppState {
  const s = useContext(StateCtx);
  if (!s) throw new Error("useApp outside provider");
  return s;
}

export function useDispatch(): Dispatch<Action> {
  const d = useContext(DispatchCtx);
  if (!d) throw new Error("useDispatch outside provider");
  return d;
}

/**
 * The calendar currently shown: live memory when running; otherwise the program plus the
 * enabled-library overlay (so the locked pre-1970 library area is visible).
 */
export function displayCalendar(state: AppState): CalendarState {
  if (state.mode === "run" && state.machine) return state.machine.calendar;
  return state.program;
}
