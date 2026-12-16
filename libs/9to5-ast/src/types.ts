/** One parse diagnostic with optional source span. */
export type Diagnostic = {
  message: string;
  /** UTF-8 byte offset into the input (inclusive). */
  start: number;
  /** UTF-8 byte offset into the input (exclusive). */
  end: number;
  /** 1-based line number. */
  line: number;
  /** 1-based column number. */
  column: number;
};

export type ParseInstructionResult =
  | { ok: true; op: string }
  | { ok: false; error: string; diagnostics: Diagnostic[] };

/** Serde JSON shape of `nineto5_ast::SourceSchedule`, including authored source metadata. */
export type SourceSchedule = {
  header: SourceScheduleHeader;
  body: SourceScheduleBody;
};

export type SourceScheduleHeader = {
  name: string;
  author?: string | null;
  blurb: string;
  schedules?: string[] | null;
  [key: string]: unknown;
};

export type SourceScheduleBody = {
  leading_comment?: string | null;
  entries: SourceScheduleEntry[];
  records?: RecordDecl[];
  trailing_comment?: string | null;
};

export type RecordDecl = { name: string; fields: RecordFieldDecl[] };
export type RecordFieldDecl = {
  name: string;
  kind: string;
  default_value?: HeaderValue | null;
};

export type SourceScheduleEntry = {
  leading_comment?: string | null;
  day: { Absolute: number } | 'Next';
  label?: string | null;
  declared_kind?: string | null;
  slots: SourceScheduleSlot[];
  value?: HeaderValue;
  trailing_comment?: string | null;
};

export type SourceScheduleSlot = {
  leading_comment?: string | null;
  /** Working-hour index when explicit; omitted/null when the source left the time blank. */
  hour?: number | null;
  instruction: unknown;
  raw: string;
  line_no: number;
};

/** Serde JSON shape of the Rust AST's day-header value enum. */
export type HeaderValue =
  | { Bool: boolean }
  | { String: string }
  | { Char: number }
  | { Byte: number }
  | { SignedByte: number }
  | { U14: number }
  | { I14: number }
  | { F14: number }
  | { Expression: ValueExpr }
  | { Array: { value: HeaderValue; len: number } }
  | { ArrayValues: HeaderValue[] }
  | { ArrayRecord: { name: string; len: number } }
  | { Record: { name: string; fields: HeaderRecordField[] } };

export type HeaderRecordField = { name: string | null; value: HeaderValue };

/** Serde representation of the AST value-expression enum. */
export type ValueExpr =
  | { Bool: boolean }
  | { Char: number }
  | { Int: number }
  | { SignedInt: number }
  | { Float: number }
  | { Syscall: string }
  | { TypeOf: string }
  | { SpanOf: string }
  | { LengthOf: string }
  | { AddrValue: { addr: unknown } }
  | { LabelReference: { addr: unknown } }
  | { AddressLength: { addr: unknown } }
  | { Not: ValueExpr }
  | { BitNot: ValueExpr }
  | { Compare: { value: ValueExpr; op: unknown; rhs: ValueExpr } };

export class ParseError extends Error {
  readonly diagnostics: Diagnostic[];

  constructor(message: string, diagnostics: Diagnostic[] = []) {
    super(message);
    this.name = 'ParseError';
    this.diagnostics = diagnostics;
  }
}
