// Minimalist instruction glyphs for the Employee Handbook (§3).
// The SVGs live in public/icons/actions/<name>.svg (single source of truth) and
// share public/favicon.svg's style: flat, grid-aligned, no rounded corners, warm
// paper/ink palette with red/yellow accents. A day is a column of hour slots; a
// filled (ink) cell is a booked event, an outlined cell is free.

export type InstructionIconName =
  | 'print'
  | 'book'
  | 'free'
  | 'move'
  | 'copy'
  | 'postpone'
  | 'advance'
  | 'swap'
  | 'jump'
  | 'jump-back'
  | 'call'
  | 'brief'
  | 'remind'
  | 'set-reminder'
  | 'look'
  | 'halt'
  | 'shelve'
  | 'unshelve'
  | 'label'
  | 'unlabel';

const ICON_FILE: Record<InstructionIconName, string> = {
  print: 'print',
  book: 'book',
  free: 'free',
  move: 'move',
  copy: 'copy',
  postpone: 'postpone',
  advance: 'advance',
  swap: 'swap',
  jump: 'jump',
  'jump-back': 'jump-back',
  call: 'call',
  brief: 'brief',
  remind: 'remind',
  'set-reminder': 'set-reminder',
  look: 'look',
  halt: 'halt',
  shelve: 'shelve',
  unshelve: 'unshelve',
  label: 'label',
  unlabel: 'unlabel',
};

const LABELS: Record<InstructionIconName, string> = {
  print: 'print',
  book: 'book',
  free: 'free',
  move: 'move',
  copy: 'copy',
  postpone: 'postpone',
  advance: 'advance',
  swap: 'swap',
  jump: 'jump',
  'jump-back': 'jump back',
  call: 'call',
  brief: 'brief',
  remind: 'remind',
  'set-reminder': 'set reminder',
  look: 'look',
  halt: 'halt',
  shelve: 'shelve',
  unshelve: 'unshelve',
  label: 'label',
  unlabel: 'unlabel',
};

export function InstructionIcon({ name }: { name: InstructionIconName }) {
  return (
    <img
      className="ins-icon"
      src={`/icons/actions/${ICON_FILE[name]}.svg`}
      alt={LABELS[name]}
      width={22}
      height={22}
    />
  );
}
