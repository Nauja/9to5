import {
  ParseError,
  type Diagnostic,
  type SourceSchedule,
  type ParseInstructionResult,
} from './types';

type ErrorPayload = {
  ok?: false;
  error?: string;
  diagnostics?: Diagnostic[];
};

type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

type AstWasmModule = {
  default: (
    module_or_path?:
      | { module_or_path: InitInput | Promise<InitInput> }
      | InitInput
      | Promise<InitInput>,
  ) => Promise<unknown>;
  parseSchedule: (source: string) => SourceSchedule;
  parseInstruction: (
    title: string,
  ) =>
    | { ok: true; op: string }
    | { ok: false; error: string; diagnostics?: Diagnostic[] };
};

function isErrorPayload(value: unknown): value is ErrorPayload {
  return (
    typeof value === 'object' &&
    value !== null &&
    ('error' in value || 'diagnostics' in value)
  );
}

function throwParseError(caught: unknown): never {
  if (isErrorPayload(caught)) {
    throw new ParseError(caught.error || 'Parse failed', caught.diagnostics ?? []);
  }
  if (caught instanceof Error) throw caught;
  throw new ParseError(String(caught), []);
}

/** High-level wrapper around the wasm-bindgen `nineto5_ast` module. */
export class AstRuntime {
  constructor(private readonly api: AstWasmModule) {}

  /** Parse `.9t5` source into a Schedule object. */
  parseSchedule(source: string): SourceSchedule {
    try {
      return this.api.parseSchedule(source);
    } catch (caught) {
      throwParseError(caught);
    }
  }

  /** Parse one event title; returns the kind opcode keyword used by the UI. */
  parseInstruction(title: string): ParseInstructionResult {
    const value = this.api.parseInstruction(title);
    if (value.ok) return value;
    return {
      ok: false,
      error: value.error,
      diagnostics: value.diagnostics ?? [],
    };
  }
}

const runtimeCache = new Map<string, Promise<AstRuntime>>();

/**
 * Load the wasm-bindgen glue (`nineto5_ast.js`).
 *
 * When `wasmUrl` is omitted, bindgen resolves `nineto5_ast_bg.wasm` next to the
 * JS module via `import.meta.url` when both generated files are colocated.
 *
 * @param moduleUrl application-provided URL of the generated JS module
 * @param wasmUrl optional override for the `.wasm` asset
 */
export function loadAstRuntime(
  moduleUrl: string,
  wasmUrl?: string,
): Promise<AstRuntime> {
  const cacheKey = `${moduleUrl}|${wasmUrl ?? ''}`;
  let pending = runtimeCache.get(cacheKey);
  if (!pending) {
    pending = (async () => {
      // Load from the supplied URL without asking the bundler to resolve it.
      const mod = (await import(
        /* webpackIgnore: true */ moduleUrl
      )) as AstWasmModule;
      if (wasmUrl) {
        await mod.default({ module_or_path: wasmUrl });
      } else {
        await mod.default();
      }
      return new AstRuntime(mod);
    })();
    runtimeCache.set(cacheKey, pending);
  }
  return pending;
}
