import { BUSY_EVENT, parseInstruction } from '../calendar';

/** Map an event title to the CSS kind class used to colour it in the grids. */
export function kindOf(title: string): string {
  if (title === BUSY_EVENT) return 'k-noop';
  const r = parseInstruction(title);
  if (!r.ok) return 'k-bad';
  const k: { [op: string]: string } = {
    note: 'k-note',
    halt: 'k-flow',
    return: 'k-flow',
    handoff: 'k-flow',
    consult: 'k-flow',
    book: 'k-data',
    overbook: 'k-data',
    underbook: 'k-data',
    free: 'k-data',
    merge: 'k-data',
    shift: 'k-data',
    swap: 'k-data',
    shelve: 'k-data',
    unshelve: 'k-data',
    on: 'k-data',
    remind: 'k-data',
    print: 'k-out',
    brief: 'k-in',
    peek: 'k-in',
    look: 'k-out',
    call: 'k-data',
    dispatch: 'k-data',
    compare: 'k-data',
    check: 'k-data',
    recur: 'k-data',
    surplus: 'k-data',
    settle: 'k-data',
    allot: 'k-data',
    inc: 'k-data',
    dec: 'k-data',
    use: 'k-data',
    void: 'k-data',
    stamp: 'k-data',
    postpone: 'k-data',
    advance: 'k-data',
    move: 'k-data',
    copy: 'k-data',
    combine: 'k-data',
    label: 'k-data',
    unlabel: 'k-data',
  };
  return k[r.op] ?? 'k-data';
}
