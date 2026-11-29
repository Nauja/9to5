import type { Dispatch } from "react";
import type { CalendarState } from "../calendar";
import {
  mondayOf,
  todayOf,
  todayUTC,
  type Action,
  type AppState,
  type PendingImport,
} from "./store";
import { parseSchedule } from "../examples";
import {
  AUTHOR_MAX,
  DESCRIPTION_MAX,
  LABEL_MAX,
  NAME_MAX,
  clamp,
  dedupeName,
  fromEntries,
  labelsFromEntries,
  labelsToEntries,
  labelSpansFromEntries,
  metaOf,
  sortByUpdated,
  toEntries,
  type ProgramRecord,
} from "./programs";
import { deleteProgram, getProgram, putProgram } from "./db";

function newRecord(
  name: string,
  program: CalendarState,
  today: number = todayUTC(),
  author = "",
  description = "",
): ProgramRecord {
  const now = Date.now();
  return {
    id: crypto.randomUUID(),
    name,
    author: clamp(author, AUTHOR_MAX),
    description: clamp(description, DESCRIPTION_MAX),
    createdAt: now,
    updatedAt: now,
    entries: toEntries(program),
    labels: [],
    input: "",
    today,
  };
}

async function saveQuietly(record: ProgramRecord): Promise<void> {
  try {
    await putProgram(record);
  } catch {
    /* storage unavailable; the program still opens in memory */
  }
}

async function loadQuietly(id: string): Promise<ProgramRecord | undefined> {
  try {
    return await getProgram(id);
  } catch {
    return undefined;
  }
}

/** Create a program (optionally pre-filled, e.g. from a sample) and open it. */
export async function createProgram(
  dispatch: Dispatch<Action>,
  existingNames: string[],
  baseName: string,
  program: CalendarState = new Map(),
  labels: Map<number, string> = new Map(),
  input = "",
  today: number = todayUTC(),
  author = "",
  description = "",
  enabledLibraries: string[] = [],
  module?: string,
  labelSpans: Map<number, number> = new Map(),
): Promise<void> {
  const record = newRecord(
    dedupeName(clamp(baseName, NAME_MAX) || "Untitled", existingNames),
    program,
    today,
    author,
    description,
  );
  record.labels = labelsToEntries(labels, labelSpans);
  record.input = input;
  record.enabledLibraries = enabledLibraries;
  record.module = module;
  await saveQuietly(record);
  dispatch({
    type: "create-program",
    meta: metaOf(record),
    program,
    labels,
    labelSpans,
    input,
    today,
    enabledLibraries,
    module,
  });
}

export async function switchProgram(
  dispatch: Dispatch<Action>,
  id: string,
): Promise<void> {
  const record = await loadQuietly(id);
  if (!record) return;
  dispatch({
    type: "switch-program",
    id,
    program: fromEntries(record.entries),
    labels: labelsFromEntries(record.labels),
    labelSpans: labelSpansFromEntries(record.labels),
    input: record.input ?? "",
    today: todayOf(record),
    enabledLibraries: record.enabledLibraries ?? [],
    module: record.module,
  });
}

/**
 * Parse an exported/sample `.9t5` file into a {@link PendingImport} for the review/confirm popup.
 * Events keep their literal file dates (the earliest week is anchored to its own Monday).
 */
export async function buildImport(text: string, fallbackName: string): Promise<PendingImport> {
  const ex = await parseSchedule(text);
  const today = ex.today ?? ex.firstDay ?? todayUTC();
  const program = ex.build(mondayOf(ex.firstDay ?? today));
  const rawLabels = (ex.labels ?? []).map(
    ([day, name, span]) => [day, clamp(name, LABEL_MAX), span] as [number, string, number?],
  );
  const labels = labelsFromEntries(rawLabels);
  const labelSpans = labelSpansFromEntries(rawLabels);
  return {
    title: "Import program",
    name: clamp(ex.name || fallbackName || "Imported", NAME_MAX) || "Imported",
    author: clamp(ex.author ?? "", AUTHOR_MAX),
    description: clamp(ex.blurb ?? "", DESCRIPTION_MAX),
    program,
    labels,
    labelSpans,
    input: ex.input,
    today,
    enabledLibraries: ex.libraries ?? [],
    module: ex.module,
  };
}

/** Like {@link buildImport}, but returns an error message instead of throwing. */
export async function tryBuildImport(
  text: string,
  fallbackName: string,
): Promise<{ ok: true; pending: PendingImport } | { ok: false; error: string }> {
  try {
    return { ok: true, pending: await buildImport(text, fallbackName) };
  } catch (e) {
    const error =
      e instanceof Error ? e.message : String(e);
    return { ok: false, error };
  }
}

/** Set a program's name, author, description, and enabled libraries together (the Details modal). */
export async function setProgramDetails(
  dispatch: Dispatch<Action>,
  id: string,
  otherNames: string[],
  name: string,
  author: string,
  description: string,
  libraries: string[],
  module: string | null,
): Promise<void> {
  const record = await loadQuietly(id);
  if (!record) return;
  const finalName = dedupeName(
    clamp(name, NAME_MAX) || record.name,
    otherNames,
  );
  const finalAuthor = clamp(author, AUTHOR_MAX);
  const finalDescription = clamp(description, DESCRIPTION_MAX);
  await saveQuietly({
    ...record,
    name: finalName,
    author: finalAuthor,
    description: finalDescription,
    enabledLibraries: libraries,
    module: module ?? undefined,
    updatedAt: Date.now(),
  });
  dispatch({
    type: "set-program-details",
    id,
    name: finalName,
    author: finalAuthor,
    description: finalDescription,
  });
  dispatch({ type: "set-enabled-libraries", libraries });
  dispatch({ type: "set-module", module });
}

export async function duplicateProgram(
  dispatch: Dispatch<Action>,
  id: string,
  existingNames: string[],
): Promise<void> {
  const source = await loadQuietly(id);
  if (!source) return;
  const today = todayOf(source);
  const copy = newRecord(
    dedupeName(`${source.name} copy`, existingNames),
    new Map(),
    today,
  );
  copy.entries = source.entries;
  copy.labels = source.labels;
  copy.input = source.input ?? "";
  copy.enabledLibraries = source.enabledLibraries ?? [];
  copy.module = source.module;
  await saveQuietly(copy);
  dispatch({
    type: "create-program",
    meta: metaOf(copy),
    program: fromEntries(copy.entries),
    labels: labelsFromEntries(copy.labels),
    labelSpans: labelSpansFromEntries(copy.labels),
    input: copy.input,
    today,
    enabledLibraries: copy.enabledLibraries,
    module: copy.module,
  });
}

/** Delete a program; if it was open, fall back to the most recent one (or a fresh Untitled). */
export async function removeProgram(
  dispatch: Dispatch<Action>,
  id: string,
  state: AppState,
): Promise<void> {
  try {
    await deleteProgram(id);
  } catch {
    /* storage unavailable; still drop it from the session */
  }

  if (id !== state.currentProgramId) {
    dispatch({ type: "remove-program", id });
    return;
  }

  const remaining = sortByUpdated(state.programs.filter((p) => p.id !== id));
  if (remaining.length > 0) {
    const successor = remaining[0];
    const record = await loadQuietly(successor.id);
    dispatch({
      type: "remove-program",
      id,
      next: {
        currentId: successor.id,
        program: fromEntries(record?.entries ?? []),
        labels: labelsFromEntries(record?.labels ?? []),
        labelSpans: labelSpansFromEntries(record?.labels ?? []),
        input: record?.input ?? "",
        today: record ? todayOf(record) : todayUTC(),
        enabledLibraries: record?.enabledLibraries ?? [],
        module: record?.module,
      },
    });
  } else {
    const fresh = newRecord("Untitled", new Map());
    await saveQuietly(fresh);
    dispatch({
      type: "remove-program",
      id,
      next: {
        currentId: fresh.id,
        created: metaOf(fresh),
        program: new Map(),
        labels: new Map(),
        input: "",
        today: todayOf(fresh),
      },
    });
  }
}
