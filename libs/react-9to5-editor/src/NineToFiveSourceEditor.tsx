import { useEffect, useId, useRef, useState, type CSSProperties, type MouseEvent } from 'react';
import { createPortal } from 'react-dom';
import Editor from 'react-simple-code-editor';
import { highlightNineToFive, NINETO5_LANGUAGE } from 'prism-9to5';
import {
  ParseError,
  loadAstRuntime,
  type Diagnostic,
} from '9to5-ast';

export type SourceValidateMode = 'schedule' | 'instruction' | 'off';

export type NineToFiveSourceEditorProps = {
  value: string;
  onValueChange: (value: string) => void;
  /** How to validate. Defaults to `schedule`. */
  validate?: SourceValidateMode;
  /** URL of wasm-bindgen glue (`nineto5_ast.js`). Required when validate is not `off`. */
  wasmUrl?: string;
  /**
   * Map the editor value to the string that is parsed (e.g. reattach a YAML
   * header). Defaults to identity.
   */
  toParseSource?: (editorValue: string) => string;
  /**
   * Subtract this many lines from diagnostic line numbers when the parse
   * source is longer than the visible editor value (e.g. prepended header).
   */
  diagnosticLineOffset?: number;
  /** Debounce before running validation (ms). */
  validateMs?: number;
  /** Fired after each validation pass. */
  onValidityChange?: (ok: boolean, diagnostics: Diagnostic[]) => void;
  /** Hide the editor's own error line when the parent renders a shared status footer. */
  showInlineError?: boolean;
  /** 1-based line in the visible editor to highlight (for example, the running instruction). */
  activeLine?: number | null;
  /** Additional 1-based source lines reported by an external compiler. */
  errorLines?: number[];
  /** 1-based columns and source spans reported by an external compiler. */
  errorSpans?: { line: number; column: number; length: number; message?: string }[];
  className?: string;
  editorClassName?: string;
  editorViewportClassName?: string;
  'aria-label'?: string;
  padding?: number | CSSProperties;
  style?: CSSProperties;
  textareaClassName?: string;
  preClassName?: string;
  tabSize?: number;
  disabled?: boolean;
  readOnly?: boolean;
};

function highlightWithLines(
  code: string,
  errorLines: Set<number>,
  errorSpans: Map<number, { column: number; length: number; message?: string }>,
  activeLine: number | null,
): string {
  const sourceLines = code.split('\n');
  const yamlEnd = sourceLines.findIndex(
    (line, index) => index < 32 && line.replace(/\r$/, '') === '---',
  );
  const escapeHtml = (text: string) =>
    text
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  const lines =
    yamlEnd < 0
      ? highlightNineToFive(code).split('\n')
      : [
          ...sourceLines.slice(0, yamlEnd + 1).map(escapeHtml),
          ...highlightNineToFive(sourceLines.slice(yamlEnd + 1).join('\n')).split('\n'),
        ];
  if (
    errorLines.size === 0 && errorSpans.size === 0 &&
    (activeLine == null || activeLine < 1)
  ) return lines.join('\n');
  for (let index = 0; index < lines.length; index++) {
    const classes = [];
    if (errorLines.has(index + 1) || errorSpans.has(index + 1)) {
      classes.push('nineto5-source-editor__error-line');
    }
    if (index + 1 === activeLine) classes.push('nineto5-source-editor__active-line');
    if (classes.length) {
      const span = errorSpans.get(index + 1);
      const style = span
        ? ` style="--error-column:${span.column - 1}ch;--error-length:${span.length}ch"`
        : '';
      lines[index] = `<span class="${classes.join(' ')}"${style}>${lines[index] || ' '}</span>`;
    }
  }
  return lines.join('\n');
}

/**
 * Prism-highlighted 9to5 editor with debounced WASM parse diagnostics.
 */
export function NineToFiveSourceEditor({
  value,
  onValueChange,
  validate = 'schedule',
  wasmUrl,
  toParseSource,
  diagnosticLineOffset = 0,
  validateMs = 350,
  onValidityChange,
  showInlineError = true,
  activeLine = null,
  errorLines = [],
  errorSpans = [],
  className,
  editorClassName,
  editorViewportClassName,
  'aria-label': ariaLabel = '9to5 schedule source',
  padding = 12,
  style,
  textareaClassName,
  preClassName,
  tabSize = 2,
  disabled,
  readOnly,
}: NineToFiveSourceEditorProps) {
  const errorId = useId();
  const textareaId = useId();
  const [diagnostics, setDiagnostics] = useState<Diagnostic[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [hoveredError, setHoveredError] = useState<{ message: string; left: number; top: number } | null>(null);
  const onValidityRef = useRef(onValidityChange);
  useEffect(() => {
    onValidityRef.current = onValidityChange;
  }, [onValidityChange]);

  useEffect(() => {
    if (validate === 'off') {
      setDiagnostics([]);
      setError(null);
      onValidityRef.current?.(true, []);
      return;
    }
    if (!wasmUrl) {
      setError('AST wasm URL is required for validation');
      setDiagnostics([]);
      onValidityRef.current?.(false, []);
      return;
    }

    let cancelled = false;
    const timer = window.setTimeout(() => {
      void (async () => {
        const source = toParseSource ? toParseSource(value) : value;
        try {
          const rt = await loadAstRuntime(wasmUrl);
          if (cancelled) return;
          if (validate === 'instruction') {
            const result = rt.parseInstruction(source);
            if (cancelled) return;
            if (result.ok) {
              setError(null);
              setDiagnostics([]);
              onValidityRef.current?.(true, []);
            } else {
              setError(result.error);
              setDiagnostics(result.diagnostics);
              onValidityRef.current?.(false, result.diagnostics);
            }
            return;
          }
          rt.parseSchedule(source);
          if (cancelled) return;
          setError(null);
          setDiagnostics([]);
          onValidityRef.current?.(true, []);
        } catch (e) {
          if (cancelled) return;
          if (e instanceof ParseError) {
            setError(e.message);
            setDiagnostics(e.diagnostics);
            onValidityRef.current?.(false, e.diagnostics);
          } else {
            const message = e instanceof Error ? e.message : String(e);
            setError(message);
            setDiagnostics([]);
            onValidityRef.current?.(false, []);
          }
        }
      })();
    }, validateMs);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [value, validate, wasmUrl, validateMs, toParseSource]);

  const hasError = error != null;
  const primary = diagnostics[0];
  const displayLine = primary
    ? Math.max(1, primary.line - diagnosticLineOffset)
    : null;
  const displayErrorLines = new Set([
    ...diagnostics.map((diagnostic) => Math.max(1, diagnostic.line - diagnosticLineOffset)),
    ...errorLines,
  ]);
  const displayErrorSpans = new Map<number, { column: number; length: number; message?: string }>();
  for (const diagnostic of diagnostics) {
    const line = Math.max(1, diagnostic.line - diagnosticLineOffset);
    displayErrorSpans.set(line, {
      column: diagnostic.column,
      length: Math.max(1, diagnostic.end - diagnostic.start),
      message: diagnostic.message,
    });
  }
  for (const span of errorSpans) {
    displayErrorSpans.set(span.line, {
      column: span.column,
      length: Math.max(1, span.length),
      message: span.message,
    });
  }
  const handleEditorMouseMove = (event: MouseEvent<HTMLDivElement>) => {
    const pre = event.currentTarget.querySelector('pre');
    if (!pre) return setHoveredError(null);
    const preRect = pre.getBoundingClientRect();
    const preStyle = window.getComputedStyle(pre);
    const lineHeight = Number.parseFloat(preStyle.lineHeight);
    const paddingTop = Number.parseFloat(preStyle.paddingTop) || 0;
    const paddingLeft = Number.parseFloat(preStyle.paddingLeft) || 0;
    if (!Number.isFinite(lineHeight) || lineHeight <= 0) return setHoveredError(null);
    const line = Math.floor((event.clientY - preRect.top - paddingTop) / lineHeight) + 1;
    const span = displayErrorSpans.get(line);
    if (!span?.message) return setHoveredError(null);

    const canvas = document.createElement('canvas');
    const context = canvas.getContext('2d');
    if (!context) return setHoveredError(null);
    context.font = `${preStyle.fontStyle} ${preStyle.fontWeight} ${preStyle.fontSize} ${preStyle.fontFamily}`;
    const charWidth = context.measureText('0').width;
    const start = preRect.left + paddingLeft + (span.column - 1) * charWidth;
    const end = start + span.length * charWidth;
    if (event.clientX < start - 2 || event.clientX > end + 2) return setHoveredError(null);
    setHoveredError({
      message: span.message,
      left: Math.max(8, Math.min(event.clientX + 12, window.innerWidth - 368)),
      top: Math.max(8, Math.min(event.clientY + 12, window.innerHeight - 64)),
    });
  };

  return (
    <div
      className={['nineto5-source-editor', className].filter(Boolean).join(' ')}
      data-invalid={hasError ? 'true' : undefined}
    >
      <label
        htmlFor={textareaId}
        style={{
          position: 'absolute',
          width: 1,
          height: 1,
          padding: 0,
          margin: -1,
          overflow: 'hidden',
          clip: 'rect(0, 0, 0, 0)',
          whiteSpace: 'nowrap',
          border: 0,
        }}
      >
        {ariaLabel}
      </label>
      <div
        className={[
          'nineto5-source-editor__viewport',
          editorViewportClassName,
        ]
          .filter(Boolean)
          .join(' ')}
        onMouseMove={handleEditorMouseMove}
        onMouseLeave={() => setHoveredError(null)}
      >
        <Editor
          value={value}
          onValueChange={onValueChange}
          highlight={(code) =>
            highlightWithLines(
              code,
              hasError ? displayErrorLines : new Set(errorLines),
              hasError
                ? displayErrorSpans
                : new Map(errorSpans.map(({ line, column, length, message }) => [
                    line,
                    { column, length, message },
                  ])),
              activeLine,
            )
          }
          className={editorClassName}
          textareaId={textareaId}
          padding={padding}
          tabSize={tabSize}
          textareaClassName={textareaClassName}
          preClassName={[`language-${NINETO5_LANGUAGE}`, preClassName]
            .filter(Boolean)
            .join(' ')}
          style={{
            fontFamily:
              'var(--font-mono, ui-monospace, SFMono-Regular, Consolas, monospace)',
            fontSize: 11,
            lineHeight: 1.45,
            color: 'var(--ink, #212530)',
            minHeight: '100%',
            ...style,
          }}
          disabled={disabled}
          readOnly={readOnly}
        />
      </div>
      {hoveredError && typeof document !== 'undefined' && createPortal(
        <div
          className="nineto5-source-editor__error-tooltip"
          role="tooltip"
          style={{ left: hoveredError.left, top: hoveredError.top }}
        >
          {hoveredError.message}
        </div>,
        document.body,
      )}
      {hasError && showInlineError && (
        <div
          id={errorId}
          className="nineto5-source-editor__error"
          role="alert"
        >
          {primary && displayLine != null ? (
            <span>
              Line {displayLine}, col {primary.column}: {primary.message}
            </span>
          ) : (
            <span>{error}</span>
          )}
        </div>
      )}
    </div>
  );
}
