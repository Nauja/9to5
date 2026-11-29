// Random funny notes dropped by a title-less `book <addr>`. Every line must
// start with a capital letter so it is classified as a note (a comment that is
// ignored when executed), never mistaken for an instruction.
const FUNNY_NOTES = [
  'Mandatory fun, attendance optional',
  'Pretend to look busy',
  'Stare meaningfully at a spreadsheet',
  'Reply-all to a thread you regret',
  'Schedule a meeting about meetings',
  'Aggressively rename a folder',
  'Important nap (do not disturb)',
  'Synergize the paradigm offline',
  'Drink coffee, achieve nothing',
  'Circle back, then circle back again',
  'Touch base with the printer',
  'Quietly update your resume',
  'Reorganize the snack drawer',
  'Brainstorm, but with snacks',
  'Forward this to someone else',
  'Practice your out-of-office reply',
];

/** Pick a random funny note for a title-less `book`. */
export function randomFunnyTitle(): string {
  return FUNNY_NOTES[Math.floor(Math.random() * FUNNY_NOTES.length)];
}
