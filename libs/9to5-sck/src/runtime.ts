import { SckError, type CalendarPackage, type MachineSnapshot } from './types';

type ErrorPayload = {
  ok?: false;
  error?: string;
};

type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

type SckWasmModule = {
  default: (
    module_or_path?:
      | { module_or_path: InitInput | Promise<InitInput> }
      | InitInput
      | Promise<InitInput>,
  ) => Promise<unknown>;
  compileSchedule: (
    schedule: string,
    schedules?: Record<string, string> | null,
  ) => CalendarPackage;
  runSchedule: (schedule: string, input: string, schedules?: Record<string, string> | null) =>
    { output: string; error: string | null };
  embedCalendarPng: (png: Uint8Array, calendar: CalendarPackage) => Uint8Array;
  loadCalendarPng: (png: Uint8Array) => CalendarPackage;
  WasmMachine: new (packageImage: CalendarPackage, input?: string | null) => WasmMachineApi;
};

type WasmMachineApi = {
  runBounded(maxSteps: number): number;
  dispatchPendingSyscall(): void;
  pendingSleepMillis(): number | undefined;
  completeTaskRootReturn(): void;
  pushInput(text: string): void;
  snapshot(): MachineSnapshot;
  free(): void;
};

/** Bounded text-only machine hosted by the SCK WASM module. */
export class SckMachine {
  private disposed = false;

  constructor(private readonly machine: WasmMachineApi) {}

  runBounded(maxSteps: number): number { return this.machine.runBounded(maxSteps); }
  async dispatchPendingSyscall(signal?: AbortSignal): Promise<void> {
    const millis = this.machine.pendingSleepMillis();
    if (millis != null) {
      if (signal?.aborted || this.disposed) return;
      const completed = await new Promise<boolean>((resolve) => {
        const timer = setTimeout(() => {
          signal?.removeEventListener('abort', abort);
          resolve(true);
        }, millis);
        const abort = () => {
          clearTimeout(timer);
          resolve(false);
        };
        signal?.addEventListener('abort', abort, { once: true });
      });
      if (!completed || this.disposed) return;
    }
    this.machine.dispatchPendingSyscall();
  }
  completeTaskRootReturn(): void { this.machine.completeTaskRootReturn(); }
  pushInput(text: string): void { this.machine.pushInput(text); }
  snapshot(): MachineSnapshot { return this.machine.snapshot(); }
  stepOnce(): number { return this.machine.runBounded(1); }
  dispose(): void {
    this.disposed = true;
    this.machine.free();
  }
}

function isErrorPayload(value: unknown): value is ErrorPayload {
  return typeof value === 'object' && value !== null && 'error' in value;
}

function throwSckError(caught: unknown): never {
  if (isErrorPayload(caught)) {
    throw new SckError(caught.error || 'Compile failed');
  }
  if (caught instanceof Error) throw caught;
  throw new SckError(String(caught));
}

/** High-level wrapper around the wasm-bindgen `nineto5_sck` module. */
export class SckRuntime {
  constructor(private readonly api: SckWasmModule) {}

  runSchedule(schedule: string, input = '', schedules?: Record<string, string>) {
    try {
      return this.api.runSchedule(schedule, input, schedules ?? null);
    } catch (caught) {
      throwSckError(caught);
    }
  }

  /**
   * Compile schedule `.9t5` (and optional `schedules:` name → source map) into a
   * [`Calendar`] image.
   */
  compileSchedule(
    schedule: string,
    schedules?: Record<string, string>,
  ): CalendarPackage {
    try {
      return this.api.compileSchedule(schedule, schedules ?? null);
    } catch (caught) {
      throwSckError(caught);
    }
  }

  /** Embed a compiled calendar in a PNG using the Rust PNG codec. */
  embedCalendarPng(png: Uint8Array, calendar: CalendarPackage): Uint8Array {
    try {
      return this.api.embedCalendarPng(png, calendar);
    } catch (caught) {
      throwSckError(caught);
    }
  }

  /** Extract a compiled calendar from a PNG using the Rust PNG codec. */
  loadCalendarPng(png: Uint8Array): CalendarPackage {
    try {
      return this.api.loadCalendarPng(png);
    } catch (caught) {
      throwSckError(caught);
    }
  }

  /** Create a text-only browser machine for a compiled SCK package. */
  createMachine(packageImage: CalendarPackage, input = ''): SckMachine {
    try {
      return new SckMachine(new this.api.WasmMachine(packageImage, input));
    } catch (caught) {
      throwSckError(caught);
    }
  }
}

const runtimeCache = new Map<string, Promise<SckRuntime>>();

/**
 * Load the wasm-bindgen glue (`nineto5_sck.js`).
 *
 * When `wasmUrl` is omitted, bindgen resolves `nineto5_sck_bg.wasm` next to the
 * JS module via `import.meta.url` when both generated files are colocated.
 *
 * @param moduleUrl application-provided URL of the generated JS module
 * @param wasmUrl optional override for the `.wasm` asset
 */
export function loadSckRuntime(
  moduleUrl: string,
  wasmUrl?: string,
): Promise<SckRuntime> {
  const cacheKey = `${moduleUrl}|${wasmUrl ?? ''}`;
  let pending = runtimeCache.get(cacheKey);
  if (!pending) {
    pending = (async () => {
      // Load from the supplied URL without asking the bundler to resolve it.
      const mod = (await import(
        /* webpackIgnore: true */ moduleUrl
      )) as SckWasmModule;
      if (wasmUrl) {
        await mod.default({ module_or_path: wasmUrl });
      } else {
        await mod.default();
      }
      return new SckRuntime(mod);
    })();
    runtimeCache.set(cacheKey, pending);
  }
  return pending;
}
