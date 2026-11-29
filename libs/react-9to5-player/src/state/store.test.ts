import { describe, expect, it } from 'vitest';
import { initState, reduce, type AppState } from './store';
import { MachineState } from '../calendar';
import type { MainToWorker } from '../workers/protocol';

/** A state with one scheduled event, so `start` leaves the machine `running` (not `halted`). */
function withOneEvent(state: AppState): AppState {
  const slot = 100 * 24 + 9; // some day, 9am
  return { ...state, program: new Map([[slot, 'print "a"']]) };
}

function lastOutbox(state: AppState): MainToWorker {
  const msg = state.workerOutbox[state.workerOutbox.length - 1];
  if (!msg) throw new Error('workerOutbox is empty');
  return msg;
}

describe('start', () => {
  it('bumps runId and enqueues a start command carrying it', () => {
    const s0 = withOneEvent(initState());
    const s1 = reduce(s0, { type: 'start', ticking: true });

    expect(s1.runId).toBe(s0.runId + 1);
    expect(s1.mode).toBe('run');
    const msg = lastOutbox(s1);
    expect(msg).toMatchObject({ type: 'start', runId: s1.runId, ticking: true });
  });

  it('does not tick when the program is empty (machine halts immediately)', () => {
    const s1 = reduce(initState(), { type: 'start', ticking: true });
    expect(s1.machine?.status).toBe('halted');
    expect(s1.ticking).toBe(false);
    expect(lastOutbox(s1)).toMatchObject({ type: 'start', ticking: false });
  });
});

describe('step/play/pause', () => {
  function runningState(): AppState {
    return reduce(withOneEvent(initState()), { type: 'start', ticking: false });
  }

  it('step enqueues a step command for the current runId without touching machine locally', () => {
    const s0 = runningState();
    const s1 = reduce(s0, { type: 'step' });
    expect(s1.machine).toBe(s0.machine); // unchanged — the worker owns stepping now
    expect(lastOutbox(s1)).toEqual({ type: 'step', runId: s0.runId });
  });

  it('step is a no-op when nothing is running', () => {
    const s0 = initState();
    const s1 = reduce(s0, { type: 'step' });
    expect(s1).toBe(s0);
  });

  it('play sets ticking and enqueues a play command', () => {
    const s0 = runningState();
    const s1 = reduce(s0, { type: 'play' });
    expect(s1.ticking).toBe(true);
    expect(lastOutbox(s1)).toEqual({ type: 'play', runId: s0.runId });
  });

  it('pause clears ticking and enqueues a pause command', () => {
    const s0 = reduce(runningState(), { type: 'play' });
    const s1 = reduce(s0, { type: 'pause' });
    expect(s1.ticking).toBe(false);
    expect(lastOutbox(s1)).toEqual({ type: 'pause', runId: s0.runId });
  });
});

describe('reset and machine-nulling actions', () => {
  function runningState(): AppState {
    return reduce(withOneEvent(initState()), { type: 'start', ticking: true });
  }

  it('reset bumps runId, nulls the machine, and aborts the worker', () => {
    const s0 = runningState();
    const s1 = reduce(s0, { type: 'reset' });
    expect(s1.runId).toBe(s0.runId + 1);
    expect(s1.machine).toBeNull();
    expect(s1.mode).toBe('edit');
    expect(lastOutbox(s1)).toEqual({ type: 'abort' });
  });

  it('set-enabled-libraries bumps runId, nulls the machine, and aborts the worker', () => {
    const s0 = runningState();
    const s1 = reduce(s0, { type: 'set-enabled-libraries', libraries: [] });
    expect(s1.runId).toBe(s0.runId + 1);
    expect(s1.machine).toBeNull();
    expect(lastOutbox(s1)).toEqual({ type: 'abort' });
  });

  it('set-module bumps runId, nulls the machine, and aborts the worker', () => {
    const s0 = runningState();
    const s1 = reduce(s0, { type: 'set-module', module: 'https://example.com/mod.js' });
    expect(s1.runId).toBe(s0.runId + 1);
    expect(s1.machine).toBeNull();
    expect(lastOutbox(s1)).toEqual({ type: 'abort' });
  });
});

describe('speed', () => {
  it('speed updates speedMs and enqueues set-speed', () => {
    const s0 = initState();
    const s1 = reduce(s0, { type: 'speed', ms: 42 });
    expect(s1.speedMs).toBe(42);
    expect(lastOutbox(s1)).toEqual({ type: 'set-speed', ms: 42 });
  });
});

describe('worker-snapshot / worker-module-denied runId filtering', () => {
  it('applies a snapshot for the current runId', () => {
    const s0 = reduce(withOneEvent(initState()), { type: 'start', ticking: false });
    const haltedMachine = MachineState.revive({ ...s0.machine!, status: 'halted' as const });
    const s1 = reduce(s0, { type: 'worker-snapshot', runId: s0.runId, machine: haltedMachine });
    expect(s1.machine?.status).toBe('halted');
  });

  it('drops a snapshot from a superseded runId', () => {
    const s0 = reduce(withOneEvent(initState()), { type: 'start', ticking: false });
    const staleMachine = MachineState.revive({ ...s0.machine!, status: 'error' as const, error: { message: 'stale', at: 0 } });
    const s1 = reduce(s0, { type: 'worker-snapshot', runId: s0.runId - 1, machine: staleMachine });
    expect(s1).toBe(s0);
  });

  it('drops a module-load-failed reply from a superseded runId, applies a current one', () => {
    const s0 = reduce(withOneEvent(initState()), { type: 'start', ticking: false });

    const staleDrop = reduce(s0, {
      type: 'worker-module-denied',
      runId: s0.runId - 1,
      url: 'https://example.com/old.js',
    });
    expect(staleDrop).toBe(s0);

    const applied = reduce(s0, {
      type: 'worker-module-denied',
      runId: s0.runId,
      url: 'https://example.com/mod.js',
    });
    expect(applied.deniedModules).toContain('https://example.com/mod.js');
  });
});

describe('submit-brief-input / cancel-brief-input', () => {
  function waitingState(): AppState {
    const s0 = reduce(withOneEvent(initState()), { type: 'start', ticking: true });
    const waiting = MachineState.revive({ ...s0.machine!, waitingForInput: true });
    return { ...reduce(s0, { type: 'worker-snapshot', runId: s0.runId, machine: waiting }), tickingBeforeWait: true };
  }

  it('submit-brief-input restores tickingBeforeWait locally and enqueues the same for the worker', () => {
    const s0 = waitingState();
    const s1 = reduce(s0, { type: 'submit-brief-input', text: 'hello' });
    expect(s1.machine?.waitingForInput).toBe(false);
    expect(s1.ticking).toBe(true);
    expect(lastOutbox(s1)).toEqual({
      type: 'submit-brief-input',
      runId: s0.runId,
      text: 'hello',
      ticking: true,
    });
  });

  it('cancel-brief-input restores tickingBeforeWait locally and enqueues the same for the worker', () => {
    const s0 = waitingState();
    const s1 = reduce(s0, { type: 'cancel-brief-input' });
    expect(s1.machine?.waitingForInput).toBe(false);
    expect(lastOutbox(s1)).toEqual({
      type: 'cancel-brief-input',
      runId: s0.runId,
      ticking: true,
    });
  });
});
