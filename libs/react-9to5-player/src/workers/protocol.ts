import type { EditorMachine } from '../calendar';

/**
 * Commands the editor queues for the WASM execution host (`WasmExecutionHost`).
 * Named historically for the old JS worker; the host drains this outbox.
 */
export type MainToWorker =
  | {
      type: 'start';
      runId: number;
      machine: EditorMachine;
      ticking: boolean;
      speedMs: number;
    }
  | { type: 'step'; runId: number }
  | { type: 'play'; runId: number }
  | { type: 'pause'; runId: number }
  | { type: 'set-speed'; ms: number }
  | { type: 'submit-brief-input'; runId: number; text: string; ticking: boolean }
  | { type: 'cancel-brief-input'; runId: number; ticking: boolean }
  | { type: 'abort' };

/** Replies historically posted by the JS worker; WASM host dispatches snapshots via React. */
export type WorkerToMain =
  | {
      type: 'snapshot';
      runId: number;
      machine: EditorMachine;
    }
  | { type: 'module-load-failed'; runId: number; url: string };
