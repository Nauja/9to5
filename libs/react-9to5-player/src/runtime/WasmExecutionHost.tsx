import { useCallback, useEffect, useRef, useState } from 'react';
import { loadSckRuntime, type CalendarPackage, type MachineSnapshot, type SckMachine } from '9to5-sck';
import { applySnapshot } from '../calendar';
import { advanceWeekdays, hostToUnixDay, unixToHostDay } from '../calendar/time';
import { serializeSchedule } from '../calendar/serialize';
import { assetURL } from '../assetURL';
import { useApp, useDispatch } from '../state/store';
import { compileSource } from './compileSource';

/** Runs the text-only machine exported by the SCK WASM module. */
export function WasmExecutionHost({
  schedules = {},
  onCursorLineChange,
}: {
  schedules?: Record<string, string>;
  onCursorLineChange?: (line: number | null) => void;
}) {
  const state = useApp();
  const dispatch = useDispatch();
  const cursorLineCallback = useRef(onCursorLineChange);
  const vmRef = useRef<SckMachine | null>(null);
  const editorMachineRef = useRef(state.machine);
  const runIdRef = useRef(state.runId);
  const outboxSeen = useRef(0);
  const pendingOutbox = useRef<Array<(typeof state.workerOutbox)[number]>>([]);
  const knownDayBytes = useRef<Set<string>>(new Set());
  const [calendar, setCalendar] = useState<CalendarPackage | null>(null);
  const [machineGeneration, setMachineGeneration] = useState(0);
  editorMachineRef.current = state.machine;
  runIdRef.current = state.runId;
  cursorLineCallback.current = onCursorLineChange;

  useEffect(() => {
    if (state.mode !== 'run') cursorLineCallback.current?.(null);
  }, [state.mode]);

  const publish = useCallback((snap: MachineSnapshot, packageImage: CalendarPackage) => {
    const editorMachine = editorMachineRef.current;
    if (!editorMachine) return;
    const sourceMap = packageImage.source_map;
    const cursorSlot = snap.cursor
      ? sourceMap.days[String(snap.cursor.day)]?.slots[snap.cursor.hour ?? 0]
      : undefined;
    cursorLineCallback.current?.(
      snap.status !== 'halted' && snap.status !== 'error' && cursorSlot?.source.line_no
        ? cursorSlot.source.line_no
        : null,
    );
    const toSourceDay = (compiledDay: number) => {
      const key = String(compiledDay);
      const sourceDay = sourceMap.days[key]?.slots.find((slot) => slot.instruction !== 0)
        ?.source.source_day;
      return sourceMap.compiled_to_source_day[key] ?? sourceDay ?? compiledDay;
    };
    const addressToSourceDay = (address: number) => {
      const key = String(address);
      const compiledDay = sourceMap.program_to_compiled_day[key];
      return sourceMap.compiled_to_source_day[key] ??
        (compiledDay === undefined ? address : toSourceDay(compiledDay));
    };
    const mappedSnapshot: MachineSnapshot = {
      ...snap,
      cursor: snap.cursor ? { ...snap.cursor, day: toSourceDay(snap.cursor.day) } : null,
      calendar: snap.calendar.map((target) =>
        target ? { ...target, day: addressToSourceDay(target.day) } : null,
      ),
    };
    const programMapSize = sourceMap.program_map_size;
    const dayBytes = Object.fromEntries(
      Object.entries(snap.dayBytes ?? {}).filter(([day]) => Number(day) < programMapSize),
    );
    for (const day of knownDayBytes.current) {
      if (!(day in dayBytes)) dayBytes[day] = 0;
    }
    for (const day of Object.keys(dayBytes)) knownDayBytes.current.add(day);
    mappedSnapshot.dayBytes = dayBytes;
    const labelValueBytes: Record<string, number> = {};
    for (const target of snap.calendar) {
      if (!target) continue;
      const typeTag = (packageImage.calendar[target.kind] ?? 0) & 0xff;
      // Tag zero is the code-label type. Value labels address RAM directly;
      // their span counts payload bytes and excludes the type-index prefix.
      if (typeTag === 0) continue;
      const sourceLabel = sourceMap.labels[String(target.index)];
      if (!sourceLabel) continue;
      for (let offset = 0; offset < target.span; offset++) {
        const dataDay = programMapSize + target.day + 1 + offset;
        const byte = snap.dayBytes?.[String(dataDay)];
        if (byte !== undefined) {
          const sourceUnixDay = hostToUnixDay(sourceLabel.source_day);
          labelValueBytes[String(unixToHostDay(advanceWeekdays(sourceUnixDay, offset)))] = byte;
        }
      }
    }
    dispatch({
      type: 'worker-snapshot',
      runId: runIdRef.current,
      machine: applySnapshot(
        editorMachine,
        mappedSnapshot,
        packageImage.source_map.days,
        packageImage.source_map.compiled_to_source_day,
        packageImage.source_map.schedules,
        labelValueBytes,
      ),
    });
    if (snap.status !== 'running') dispatch({ type: 'pause' });
  }, [dispatch]);

  // Resolve or compile the package for this run.
  useEffect(() => {
    if (state.mode !== 'run' || !state.machine) {
      setCalendar(null);
      outboxSeen.current = state.workerOutbox.length;
      return;
    }
    if (state.compiled) {
      setCalendar(state.compiled);
      return;
    }
    let cancelled = false;
    void (async () => {
      try {
        const meta = state.programs.find((p) => p.id === state.currentProgramId);
        const name = state.draft?.name ?? meta?.name ?? 'Schedule';
        const author = state.draft?.author ?? meta?.author ?? '';
        const description = state.draft?.description ?? meta?.description ?? '';
        const source = serializeSchedule(
          name,
          state.program,
          state.labels,
          state.briefInput,
          state.today,
          author,
          description,
          state.labelSpans,
          state.enabledLibraries,
        );
        const compiled = await compileSource(source, schedules);
        if (cancelled) return;
        dispatch({ type: 'set-compiled', compiled });
        setCalendar(compiled);
      } catch (error) {
        if (cancelled) return;
        dispatch({
          type: 'show-parse-error',
          message: error instanceof Error ? error.message : String(error),
        });
        dispatch({ type: 'reset' });
      }
    })();
    return () => { cancelled = true; };
    // Intentionally keyed by runId — one compile (or reuse) per run.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [state.runId, state.mode]);

  // Create the SCK-hosted machine for this compiled package.
  useEffect(() => {
    if (state.mode !== 'run' || !calendar) return;
    let cancelled = false;
    let created: SckMachine | null = null;
    void (async () => {
      try {
        const sck = await loadSckRuntime(assetURL('wasm/nineto5_sck.js'));
        if (cancelled) return;
        created = sck.createMachine(calendar, state.briefInput);
        vmRef.current = created;
        knownDayBytes.current.clear();
        setMachineGeneration((generation) => generation + 1);
        publish(created.snapshot(), calendar);
        for (const message of pendingOutbox.current.splice(0)) {
          if (message.type === 'step') {
            created.stepOnce();
            void (async () => {
              if (created!.snapshot().status === 'dispatch-required') {
                await created!.dispatchPendingSyscall();
              }
              if (created!.snapshot().status === 'task-root-return-required') {
                created!.completeTaskRootReturn();
              }
              if (!cancelled) publish(created!.snapshot(), calendar);
            })();
          }
          if (message.type === 'submit-brief-input') created.pushInput(message.text);
        }
      } catch (error) {
        if (cancelled) return;
        dispatch({
          type: 'show-parse-error',
          message: error instanceof Error ? error.message : String(error),
        });
        dispatch({ type: 'reset' });
      }
    })();
    return () => {
      cancelled = true;
      if (vmRef.current === created) vmRef.current = null;
      created?.dispose();
    };
  }, [calendar, dispatch, publish, state.briefInput, state.mode, state.runId]);

  // Drain step and input commands after the machine is ready.
  useEffect(() => {
    const box = state.workerOutbox;
    const abortController = new AbortController();
    for (let i = outboxSeen.current; i < box.length; i++) {
      const message = box[i];
      if (!('runId' in message) || message.runId !== state.runId) continue;
      const vm = vmRef.current;
      if (!vm) {
        pendingOutbox.current.push(message);
      } else if (message.type === 'step') {
        vm.stepOnce();
        const status = vm.snapshot().status;
        void (async () => {
          if (status === 'dispatch-required') {
            await vm.dispatchPendingSyscall(abortController.signal);
          }
          if (abortController.signal.aborted) return;
          if (vm.snapshot().status === 'task-root-return-required') vm.completeTaskRootReturn();
          if (calendar) publish(vm.snapshot(), calendar);
        })();
      } else if (message.type === 'submit-brief-input') {
        vm.pushInput(message.text);
      }
    }
    outboxSeen.current = box.length;
    return () => abortController.abort();
  }, [calendar, publish, state.workerOutbox, state.runId]);

  // Pace text schedules according to the player's speed setting.
  useEffect(() => {
    const vm = vmRef.current;
    if (!vm || !calendar || state.mode !== 'run' || !state.ticking) return;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const abortController = new AbortController();
    let previousTime = 0;
    let lastPublished = 0;
    let accumulator = 0;
    const tick = async () => {
      const time = performance.now();
      const elapsed = previousTime ? Math.min(time - previousTime, 250) : 0;
      previousTime = time;
      const speed = state.speedMs;
      let count: number;
      if (speed <= 0) {
        count = 1000;
      } else {
        accumulator += elapsed;
        count = Math.min(1000, Math.floor(accumulator / speed));
        accumulator -= count * speed;
      }
      if (count > 0) {
        vm.runBounded(count);
        const status = vm.snapshot().status;
        if (status === 'dispatch-required') {
          await vm.dispatchPendingSyscall(abortController.signal);
          if (abortController.signal.aborted) return;
        }
        if (status === 'task-root-return-required') vm.completeTaskRootReturn();
      }
      const snapshot = vm.snapshot();
      if (time - lastPublished >= 100 || snapshot.status !== 'running') {
        publish(snapshot, calendar);
        lastPublished = time;
      }
      if (snapshot.status === 'running') timer = setTimeout(tick, 16);
    };
    timer = setTimeout(tick, 0);
    return () => {
      abortController.abort();
      if (timer !== undefined) clearTimeout(timer);
    };
  }, [calendar, machineGeneration, publish, state.mode, state.speedMs, state.ticking]);

  return null;
}
