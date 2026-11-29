import { assetURL } from '../assetURL';
import {
  loadAstRuntime,
  type ParseInstructionResult,
} from '9to5-ast';

export type { ParseInstructionResult };

let runtimePromise: Promise<Awaited<ReturnType<typeof loadAstRuntime>>> | null =
  null;

function runtime() {
  if (!runtimePromise) {
    runtimePromise = loadAstRuntime(assetURL('wasm/nineto5_ast.js'));
  }
  return runtimePromise;
}

/** Prefetch the slim AST WASM module so later kind lookups can use the real parser. */
export function prefetchAstRuntime(): void {
  void runtime().catch(() => {});
}

/** Parse one event title via WASM (`nineto5-ast`). */
export async function parseInstructionAsync(
  title: string,
): Promise<ParseInstructionResult> {
  const rt = await runtime();
  return rt.parseInstruction(title);
}

/**
 * Sync kind helper used by grids. Uses a cheap first-keyword heuristic so render
 * stays sync; authoritative validation is `parseInstructionAsync` / program load.
 */
export function parseInstruction(title: string): ParseInstructionResult {
  return heuristicKind(title);
}

const OPS = [
  'halt',
  'book',
  'overbook',
  'underbook',
  'recur',
  'surplus',
  'settle',
  'allot',
  'inc',
  'dec',
  'compare',
  'check',
  'dispatch',
  'free',
  'merge',
  'shift',
  'use',
  'void',
  'stamp',
  'swap',
  'print',
  'brief',
  'peek',
  'handoff',
  'consult',
  'return',
  'shelve',
  'unshelve',
  'on',
  'remind',
  'label',
  'unlabel',
  'look',
  'call',
  'postpone',
  'advance',
  'move',
  'copy',
  'combine',
] as const;

function heuristicKind(title: string): ParseInstructionResult {
  const t = title.trim();
  if (!t) return { ok: false, error: 'empty', diagnostics: [] };
  if (/^\p{Lu}/u.test(t)) return { ok: true, op: 'note' };
  const word = /^([a-zA-Z][\w-]*)/.exec(t)?.[1]?.toLowerCase() ?? '';
  if ((OPS as readonly string[]).includes(word)) return { ok: true, op: word };
  return { ok: true, op: word || 'note' };
}
