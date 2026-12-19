/** One U14 word in the serialized calendar image. */
export type CalendarTypeWord = number;
export type U14 = number;
/** Serialized CalendarTypeDescriptor size, measured in U14 words. */
export const CALENDAR_TYPE_DESCRIPTOR_WORD_COUNT = 4;
export type LabelTarget = { day: number; kind: U14 };
export type RecordField = { name: string; kind: U14; offset: number };
export type RecordType = {
  name: string;
  type_index?: number | null;
  schedule: string;
  host_tag?: number | null;
  fields: RecordField[];
  span: number;
};

/** Raw U14 word image stored by `nineto5_lang::Package`. */
export type Calendar = number[];

export type MemoryType =
  | 'Calendar128' | 'Calendar256' | 'CalendarRam256'
  | 'Calendar512' | 'CalendarRam512' | 'Calendar1k' | 'CalendarRam1k'
  | 'Calendar2k' | 'CalendarRam2k' | 'Calendar4k' | 'CalendarRam4k'
  | 'Calendar8k' | 'CalendarRam8k' | 'Calendar16k' | 'CalendarRam16k'
  | 'Calendar32k' | 'CalendarRam32k' | 'Vec';

export type SourceMapInstruction = {
  raw: string;
  line_no: number;
  source_day: number;
  column: number;
  length: number;
};
export type SourceMapSlot = { instruction: number; source: SourceMapInstruction };
export type SourceMapDay = { slots: SourceMapSlot[] };
export type SourceMapLabel = {
  name: string;
  schedule: number;
  source_day: number;
  global: boolean;
  is_data: boolean;
};
export type ScheduleHeaderValue =
  | 'Null'
  | { Bool: boolean }
  | { Number: string }
  | { String: string }
  | { Array: ScheduleHeaderValue[] }
  | { Object: Record<string, ScheduleHeaderValue> };
export type ScheduleHeader = {
  extra: Record<string, ScheduleHeaderValue>;
  name: string | null;
  author: string | null;
  blurb: string | null;
  version: string | null;
  calendar_type: MemoryType | null;
};
export type Schedule = {
  header: ScheduleHeader;
  start: number;
  span: number;
  source: string | null;
  source_start_day: number;
};
export type SourceMap = {
  opcode_end: number;
  program_size: number;
  program_map_size: number;
  entry: number;
  schedules: Schedule[];
  record_types: RecordType[];
  type_count: number;
  event_bytes: Record<string, number>;
  labels: Record<string, SourceMapLabel>;
  compiled_to_source_day: Record<string, number>;
  program_to_compiled_day: Record<string, number>;
  program_map: Record<string, number>;
  days: Record<string, SourceMapDay>;
};

/** Complete SCK output: executable runtime image plus optional authoring/source indexes. */
export type CalendarPackage = {
  version: string;
  calendar_type: MemoryType;
  type_count: number;
  label_count: number;
  program_count: number;
  rom: Calendar;
  ram: number[];
  source_map: SourceMap;
};

export type VmStatus = 'running' | 'dispatch-required' | 'task-root-return-required' | 'paused' | 'waiting-for-input' | 'halted' | 'error';
export type SnapshotLabelTarget = {
  index: number;
  name: string;
  schedule: number;
  day: number;
  kind: number;
  /** Value payload span in RAM, excluding any stack type prefix. */
  span: number;
  global: boolean;
};
export type MachineSnapshot = {
  status: VmStatus;
  steps: number;
  cursor: { day: number; hour: number } | null;
  dataCursor: { day: number; hour: number };
  flags: number;
  width: number;
  entry: string;
  calendar: Array<SnapshotLabelTarget | null>;
  /** Live day bytes, including non-zero writable days and compiled schedule days. */
  dayBytes: Record<string, number>;
  schedules: Record<string, { header: unknown; days: Record<string, { byte: number; slots: unknown[] }> }>;
  output: string;
  waitingForInput: boolean;
  error: string | null;
};

export class SckError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'SckError';
  }
}
