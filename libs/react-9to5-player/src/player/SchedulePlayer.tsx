import { useCallback, useEffect, useId, useRef, useState, type CSSProperties } from 'react';
import {
  ArrowClockwise,
  CheckCircleFill,
  GearFill,
  PauseFill,
  PlayFill,
  SkipEndFill,
  StopFill,
} from 'react-bootstrap-icons';
import { NineToFiveSourceEditor } from 'react-9to5-editor';
import { assetURL } from '../assetURL';
import { formatSpeed, posToSpeed, speedToPos } from '../state/clockSpeed';
import { BriefInputModal } from '../bureau/BriefInputModal';
import { CalendarPane } from '../bureau/CalendarPane';
import {
  PlayerProvider,
  useApp,
  useDispatch,
} from '../state/store';
import styles from './SchedulePlayer.module.css';

export type SchedulePlayerProps = {
  /** Initial raw source; may be omitted when `scheduleUrls` supplies schedules. */
  schedule?: string;
  /** Initial player view. Defaults to the week calendar. */
  initialView?: 'source' | 'week' | 'month' | 'year';
  /** Whether source editing is initially enabled. Defaults to false. */
  allowSourceEdits?: boolean;
  /** Explicit dependency sources keyed by schedule name; these take priority over URL lookup. */
  schedules?: Record<string, string>;
  /** Selectable schedules keyed by display name, with each value being its source URL. */
  scheduleUrls?: Record<string, string>;
  /** Name selected initially when `scheduleUrls` is provided. Defaults to the first key. */
  initialScheduleName?: string;
  /** Directory URL containing `{schedule-name}.9t5` dependency files. */
  schedulesBaseUrl?: string;
  input?: string;
  /** Start playing once the schedule is loaded into the store. */
  autoplay?: boolean;
  /** Visual density: hero matches the marketing page; embed is a full-width runner. */
  variant?: 'hero' | 'embed';
  className?: string;
  /** Steps pace while playing (ms per step). */
  speedMs?: number;
  /** Maximum visible printer lines, from 1 to 5. Defaults to 5. */
  printerMaxLines?: number;
  /** Maximum height of Source view; defaults to `min(50vh, 30rem)`. */
  sourceMaxHeight?: CSSProperties['maxHeight'];
  /** Reports whether the current source compiled into this player's calendar. */
  onCompileStatusChange?: (status: PlayerCompileStatus) => void;
  /** Reports the 1-based source line for the instruction currently executing. */
  onCursorLineChange?: (line: number | null) => void;
  /** Receives valid edits made in the player's Source view. */
  onSourceChange?: (source: string) => void;
};

export type PlayerCompileStatus =
  | { status: 'compiling' }
  | { status: 'compiled' }
  | { status: 'error'; message: string };

function errorCount(message: string): number {
  const match = /(?:found\s+)?(\d+)\s+errors?/i.exec(message);
  return match ? Math.max(1, Number(match[1])) : 1;
}

function errorSpans(message: string): { line: number; column: number; length: number; message?: string }[] {
  return [...message.matchAll(/(?:^|\n\n)[^:\n]+:(\d+):(\d+)\n[^\n]*\n([ \t]*)(\^+)(?:\nerror: ([^\n]+))?/g)]
    .map((match) => ({
      line: Number(match[1]),
      column: Number(match[2]),
      length: match[4].length,
      message: match[5],
    }))
    .filter((span) => Number.isInteger(span.line) && span.line > 0);
}

/**
 * Compact calendar runner for the home hero and `/embed/player`.
 */
export function SchedulePlayer({
  schedule,
  initialView = 'week',
  allowSourceEdits = false,
  schedules,
  scheduleUrls,
  initialScheduleName,
  schedulesBaseUrl,
  input = '',
  autoplay = false,
  variant = 'hero',
  className,
  speedMs = 280,
  printerMaxLines = 5,
  sourceMaxHeight,
  onCompileStatusChange,
  onCursorLineChange,
  onSourceChange,
}: SchedulePlayerProps) {
  const [source, setSource] = useState(schedule ?? '');
  const [activeScheduleName, setActiveScheduleName] = useState(
    initialScheduleName ?? Object.keys(scheduleUrls ?? {})[0] ?? '',
  );
  const [compileStatus, setCompileStatus] = useState<PlayerCompileStatus>({ status: 'compiling' });
  const [cursorLine, setCursorLine] = useState<number | null>(null);
  const scheduleLoadGeneration = useRef(0);
  const initialScheduleLoaded = useRef(false);

  useEffect(() => {
    if (schedule === undefined) return;
    setSource(schedule);
    setCompileStatus({ status: 'compiling' });
    setCursorLine(null);
  }, [schedule]);

  const handleCompileStatusChange = useCallback((status: PlayerCompileStatus) => {
    setCompileStatus(status);
    onCompileStatusChange?.(status);
  }, [onCompileStatusChange]);
  const handleCursorLineChange = useCallback((line: number | null) => {
    setCursorLine(line);
    onCursorLineChange?.(line);
  }, [onCursorLineChange]);
  const handleSourceCommit = useCallback((nextSource: string) => {
    setSource(nextSource);
    setCompileStatus({ status: 'compiling' });
    setCursorLine(null);
    onSourceChange?.(nextSource);
  }, [onSourceChange]);
  const loadSchedule = useCallback(async (name: string) => {
    const url = scheduleUrls?.[name];
    if (!url) return;
    const generation = ++scheduleLoadGeneration.current;
    setActiveScheduleName(name);
    setCompileStatus({ status: 'compiling' });
    setCursorLine(null);
    try {
      const response = await fetch(url);
      if (!response.ok) throw new Error(`Failed to load schedule (${response.status})`);
      const nextSource = await response.text();
      if (generation !== scheduleLoadGeneration.current) return;
      setSource(nextSource);
    } catch (error) {
      if (generation !== scheduleLoadGeneration.current) return;
      setCompileStatus({
        status: 'error',
        message: error instanceof Error ? error.message : String(error),
      });
    }
  }, [scheduleUrls]);
  const handleScheduleSelect = useCallback((name: string) => {
    if (name === activeScheduleName) return;
    void loadSchedule(name);
  }, [activeScheduleName, loadSchedule]);

  useEffect(() => {
    if (schedule !== undefined || initialScheduleLoaded.current || !activeScheduleName) return;
    initialScheduleLoaded.current = true;
    void loadSchedule(activeScheduleName);
  }, [activeScheduleName, loadSchedule, schedule]);

  return (
    <PlayerProvider
      source={source}
      schedules={schedules}
      schedulesBaseUrl={schedulesBaseUrl}
      input={input}
      onCompileStatusChange={handleCompileStatusChange}
      onCursorLineChange={handleCursorLineChange}
    >
      <SchedulePlayerDesk
        autoplay={autoplay}
        initialView={initialView}
        defaultAllowSourceEdits={allowSourceEdits}
        speedMs={speedMs}
        sourceMaxHeight={sourceMaxHeight}
        printerMaxLines={Math.max(1, Math.min(5, Math.floor(printerMaxLines)))}
        source={source}
        scheduleName={activeScheduleName}
        scheduleNames={Object.keys(scheduleUrls ?? {})}
        onScheduleSelect={handleScheduleSelect}
        compileStatus={compileStatus}
        cursorLine={cursorLine}
        onCompileStatusChange={handleCompileStatusChange}
        onSourceCommit={handleSourceCommit}
        className={[styles.player, styles[variant], className].filter(Boolean).join(' ')}
      />
    </PlayerProvider>
  );
}

function SchedulePlayerDesk({
  autoplay,
  initialView,
  defaultAllowSourceEdits,
  speedMs,
  sourceMaxHeight,
  printerMaxLines,
  className,
  source,
  scheduleName,
  scheduleNames,
  onScheduleSelect,
  compileStatus,
  cursorLine,
  onCompileStatusChange,
  onSourceCommit,
}: {
  autoplay: boolean;
  initialView: 'source' | 'week' | 'month' | 'year';
  defaultAllowSourceEdits: boolean;
  speedMs: number;
  sourceMaxHeight?: CSSProperties['maxHeight'];
  printerMaxLines: number;
  className: string;
  source: string;
  scheduleName: string;
  scheduleNames: string[];
  onScheduleSelect: (name: string) => void;
  compileStatus: PlayerCompileStatus;
  cursorLine: number | null;
  onCompileStatusChange?: (status: PlayerCompileStatus) => void;
  onSourceCommit: (source: string) => void;
}) {
  const state = useApp();
  const dispatch = useDispatch();
  const autoplayed = useRef(false);
  const initialCalendarViewApplied = useRef(false);
  const [sourceView, setSourceView] = useState(initialView === 'source');
  const [allowSourceEdits, setAllowSourceEdits] = useState(defaultAllowSourceEdits);
  const [sourceDraftStatus, setSourceDraftStatus] = useState<PlayerCompileStatus>({ status: 'compiled' });
  const handleSourceDraftStatusChange = useCallback((status: PlayerCompileStatus) => {
    setSourceDraftStatus(status);
  }, []);
  const compilationPending =
    compileStatus.status !== 'compiled' || sourceDraftStatus.status !== 'compiled';
  useEffect(() => {
    dispatch({ type: 'speed', ms: speedMs });
  }, [dispatch, speedMs]);

  useEffect(() => {
    if (initialCalendarViewApplied.current || initialView === 'source') return;
    if (state.mode !== 'ready' || state.program.size === 0) return;
    initialCalendarViewApplied.current = true;
    dispatch({ type: 'view', viewMode: initialView });
  }, [dispatch, initialView, state.mode, state.program.size]);

  // Autostart after PlayerProvider has loaded the preview calendar.
  useEffect(() => {
    if (!autoplay || autoplayed.current) return;
    if (state.program.size === 0 || state.mode !== 'ready') return;
    autoplayed.current = true;
    dispatch({ type: 'start', ticking: true });
  }, [
    autoplay,
    dispatch,
    state.program.size,
    state.mode,
  ]);

  useEffect(() => {
    autoplayed.current = false;
  }, [state.draft?.slug, state.draft?.name]);

  return (
    <div className={className}>
      <CalendarPane
        leading={
          <PlayerSettings
            allowSourceEdits={allowSourceEdits}
            onAllowSourceEditsChange={setAllowSourceEdits}
          />
        }
        trailing={<PlayerTransport disabled={compilationPending} />}
        scheduleName={scheduleNames.length > 1 ? scheduleName : undefined}
        scheduleNames={scheduleNames}
        onScheduleSelect={onScheduleSelect}
        sourceView={sourceView}
        calendarViewsDisabled={compilationPending}
        onSourceClick={() => setSourceView(true)}
        onCalendarViewClick={() => setSourceView(false)}
        sourcePanel={
          <PlayerSourceView
            source={source}
            sourceMaxHeight={sourceMaxHeight}
            compileStatus={compileStatus}
            cursorLine={cursorLine}
            allowSourceEdits={allowSourceEdits}
            onSourceEditStart={() => dispatch({ type: 'pause' })}
            onSourceCommit={onSourceCommit}
            onDraftCompileStatusChange={handleSourceDraftStatusChange}
          />
        }
      />
      <PlayerPrinter maxLines={printerMaxLines} />
      {state.parseError && !onCompileStatusChange && (
        <div className={styles.compileError} role="alert">
          {errorCount(state.parseError)} {errorCount(state.parseError) === 1 ? 'error' : 'errors'}
        </div>
      )}
      <BriefInputModal />
    </div>
  );
}

/** Editable player source with the same parser, status footer, and cursor highlight as the home editor. */
function PlayerSourceView({
  source,
  sourceMaxHeight,
  compileStatus,
  cursorLine,
  allowSourceEdits,
  onSourceEditStart,
  onSourceCommit,
  onDraftCompileStatusChange,
}: {
  source: string;
  sourceMaxHeight?: CSSProperties['maxHeight'];
  compileStatus: PlayerCompileStatus;
  cursorLine: number | null;
  allowSourceEdits: boolean;
  onSourceEditStart: () => void;
  onSourceCommit: (source: string) => void;
  onDraftCompileStatusChange: (status: PlayerCompileStatus) => void;
}) {
  const [draft, setDraft] = useState(source);
  const [draftStatus, setDraftStatus] = useState<PlayerCompileStatus>({ status: 'compiled' });
  const [validationErrorCount, setValidationErrorCount] = useState(0);
  const committed = useRef(source);

  useEffect(() => {
    committed.current = source;
    setDraft(source);
    setDraftStatus({ status: 'compiled' });
    setValidationErrorCount(0);
  }, [source]);

  useEffect(() => {
    // Validation can finish before PlayerProvider finishes compiling the
    // package. In that order, handleValidityChange copies the old `compiling`
    // status into draftStatus; keep it synchronized once the draft is again
    // the committed source so controls do not remain disabled after compile.
    if (draft === source) setDraftStatus(compileStatus);
  }, [compileStatus, draft, source]);

  useEffect(() => {
    onDraftCompileStatusChange(draftStatus);
  }, [draftStatus, onDraftCompileStatusChange]);

  const handleValidityChange = useCallback((valid: boolean, diagnostics: { line: number; column: number; message: string }[]) => {
    setValidationErrorCount(valid ? 0 : Math.max(1, diagnostics.length));
    if (!valid) {
      const error: PlayerCompileStatus = {
        status: 'error',
        message: `${Math.max(1, diagnostics.length)} error${diagnostics.length === 1 ? '' : 's'}`,
      };
      setDraftStatus(error);
      return;
    }
    if (draft === committed.current) {
      setDraftStatus(compileStatus);
      return;
    }
    committed.current = draft;
    setDraftStatus({ status: 'compiling' });
    onSourceCommit(draft);
  }, [compileStatus, draft, onSourceCommit]);

  const status = draft === source ? compileStatus : draftStatus;
  const shownErrorCount = status.status === 'error'
    ? Math.max(validationErrorCount, errorCount(status.message))
    : 0;
  const reportedErrorSpans = status.status === 'error' ? errorSpans(status.message) : [];
  return (
    <div
      className={styles.sourcePanel}
      style={sourceMaxHeight === undefined ? undefined : { maxHeight: sourceMaxHeight }}
    >
      <NineToFiveSourceEditor
        value={draft}
        onValueChange={(next) => {
          onSourceEditStart();
          setDraft(next);
          setDraftStatus({ status: 'compiling' });
        }}
        validate="schedule"
        wasmUrl={assetURL('wasm/nineto5_ast.js')}
        onValidityChange={handleValidityChange}
        showInlineError={false}
        activeLine={draft === source ? cursorLine : null}
        errorSpans={reportedErrorSpans}
        readOnly={!allowSourceEdits}
        style={{
          font: '13px/1.55 var(--font-mono, "IBM Plex Mono", "Courier New", monospace)',
        }}
        className={styles.sourceEditor}
        editorViewportClassName={styles.sourceEditorViewport}
        textareaClassName={styles.sourceTextarea}
        aria-label="Program source"
      />
      <div
        className={`${styles.sourceCompileStatus} ${
          status.status === 'compiled'
            ? styles.sourceCompileStatusSuccess
            : status.status === 'error'
              ? styles.sourceCompileStatusError
              : styles.sourceCompileStatusPending
        }`}
        role={status.status === 'error' ? 'alert' : 'status'}
        aria-live="polite"
      >
        {status.status === 'compiled' ? (
          <>
            <CheckCircleFill aria-hidden />
            <span>Compiled</span>
          </>
        ) : status.status === 'error' ? (
          <span>{shownErrorCount} {shownErrorCount === 1 ? 'error' : 'errors'}</span>
        ) : (
          <span>Compiling source…</span>
        )}
      </div>
    </div>
  );
}

/** One-line printer readout for the compact player chrome. */
function PlayerPrinter({ maxLines }: { maxLines: number }) {
  const { machine, mode } = useApp();
  const output = (machine?.output ?? []).join('').replace(/\r\n/g, '\n');
  const lines = output.split('\n');
  if (output.endsWith('\n')) lines.pop();
  const text = lines.join('\n');
  const printerRef = useRef<HTMLPreElement>(null);
  const placeholder =
    mode === 'run' || machine ? '…' : 'printer output appears here when you press Play';

  useEffect(() => {
    const printer = printerRef.current;
    if (printer) printer.scrollTop = printer.scrollHeight;
  }, [text]);

  return (
    <div className={styles.printer} aria-label="Printer">
      <span className={styles.printerLabel}>Printer</span>
      <pre
        ref={printerRef}
        className={styles.printerLine}
        style={{ maxHeight: `calc(${maxLines * 1.55}em + 12px)` }}
      >
        {text || placeholder}
      </pre>
    </div>
  );
}

/** Settings menu for player-wide playback options. */
function PlayerSettings({
  allowSourceEdits,
  onAllowSourceEditsChange,
}: {
  allowSourceEdits: boolean;
  onAllowSourceEditsChange: (allow: boolean) => void;
}) {
  const { speedMs } = useApp();
  const dispatch = useDispatch();
  const [settingsOpen, setSettingsOpen] = useState(false);
  const settingsRef = useRef<HTMLDivElement>(null);
  const speedLabelId = useId();
  const settingsMenuId = useId();

  useEffect(() => {
    if (!settingsOpen) return;
    const closeOnOutsidePointer = (event: PointerEvent) => {
      if (!settingsRef.current?.contains(event.target as Node)) {
        setSettingsOpen(false);
      }
    };
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setSettingsOpen(false);
    };
    document.addEventListener('pointerdown', closeOnOutsidePointer);
    document.addEventListener('keydown', closeOnEscape);
    return () => {
      document.removeEventListener('pointerdown', closeOnOutsidePointer);
      document.removeEventListener('keydown', closeOnEscape);
    };
  }, [settingsOpen]);

  return (
    <div className={styles.settings} ref={settingsRef}>
      <button
        type="button"
        className="btn-bureau sm"
        aria-label="Player settings"
        aria-expanded={settingsOpen}
        aria-controls={settingsMenuId}
        title="Player settings"
        onClick={() => setSettingsOpen((open) => !open)}
      >
        <GearFill aria-hidden />
      </button>
      {settingsOpen && (
        <div className={styles.settingsMenu} id={settingsMenuId}>
          <div className={styles.settingsSpeedHeading}>
            <label htmlFor={speedLabelId}>Execution speed</label>
            <output>{formatSpeed(speedMs)}</output>
          </div>
          <input
            id={speedLabelId}
            type="range"
            min="0"
            max="1000"
            step="1"
            value={speedToPos(speedMs)}
            onChange={(event) =>
              dispatch({ type: 'speed', ms: posToSpeed(Number(event.target.value)) })
            }
          />
          <label className={styles.settingsToggle}>
            <input
              type="checkbox"
              checked={allowSourceEdits}
              onChange={(event) => onAllowSourceEditsChange(event.target.checked)}
            />
            <span>Allow source edits</span>
          </label>
        </div>
      )}
    </div>
  );
}

/** Compact play / pause / step / reset controls. */
function PlayerTransport({ disabled = false }: { disabled?: boolean }) {
  const { mode, machine, ticking, program, parseError } = useApp();
  const dispatch = useDispatch();
  const ready = mode === 'ready';
  const runnable = machine?.status === 'running' || machine?.status === 'paused';
  const halted = machine?.status === 'halted' || machine?.status === 'error';
  const empty = program.size === 0;
  const blocked = disabled || empty || !!parseError;

  return (
    <div className={styles.controls} role="group" aria-label="playback">
      {ready ? (
        <button
          type="button"
          className="btn-bureau sm primary"
          aria-label="Play"
          title="Play"
          disabled={blocked}
          onClick={() => dispatch({ type: 'start', ticking: true })}
        >
          <PlayFill aria-hidden />
        </button>
      ) : runnable && ticking ? (
        <button
          type="button"
          className="btn-bureau sm"
          aria-label="Pause"
          title="Pause"
          onClick={() => dispatch({ type: 'pause' })}
        >
          <PauseFill aria-hidden />
        </button>
      ) : halted ? (
        <button
          type="button"
          className="btn-bureau sm primary"
          aria-label="Replay"
          title="Replay"
          disabled={blocked}
          onClick={() => {
            dispatch({ type: 'reset' });
            dispatch({ type: 'start', ticking: true });
          }}
        >
          <ArrowClockwise aria-hidden />
        </button>
      ) : (
        <button
          type="button"
          className="btn-bureau sm primary"
          aria-label="Play"
          title="Play"
          disabled={blocked}
          onClick={() => dispatch({ type: 'play' })}
        >
          <PlayFill aria-hidden />
        </button>
      )}
      <button
        type="button"
        className="btn-bureau sm"
        aria-label="Step"
        title="Step"
        disabled={blocked || (!ready && (!runnable || ticking))}
        onClick={() =>
          dispatch(ready ? { type: 'start', ticking: false } : { type: 'step' })
        }
      >
        <SkipEndFill aria-hidden />
      </button>
      <button
        type="button"
        className="btn-bureau sm"
        aria-label="Reset"
        title="Reset"
        disabled={ready}
        onClick={() => dispatch({ type: 'reset' })}
      >
        <StopFill aria-hidden />
      </button>
    </div>
  );
}
