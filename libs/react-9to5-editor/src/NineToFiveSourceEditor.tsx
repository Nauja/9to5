import { useEffect, useId, useRef, useState, type CSSProperties } from 'react';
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
  errorLine: number | null,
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
    (errorLine == null || errorLine < 1) &&
    (activeLine == null || activeLine < 1)
  ) return lines.join('\n');
  for (let index = 0; index < lines.length; index++) {
    const classes = [];
    if (index + 1 === errorLine) classes.push('nineto5-source-editor__error-line');
    if (index + 1 === activeLine) classes.push('nineto5-source-editor__active-line');
    if (classes.length) {
      lines[index] = `<span class="${classes.join(' ')}">${lines[index] || ' '}</span>`;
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

  const primary = diagnostics[0];
  const hasError = error != null;
  const displayLine = primary
    ? Math.max(1, primary.line - diagnosticLineOffset)
    : null;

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
      >
        <Editor
          value={value}
          onValueChange={onValueChange}
          highlight={(code) =>
            highlightWithLines(code, hasError ? displayLine : null, activeLine)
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
