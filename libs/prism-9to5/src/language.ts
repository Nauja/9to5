import Prism from 'prismjs';

/** Prism language id for 9to5 schedule / instruction source. */
export const NINETO5_LANGUAGE = 'nineto5';

const month = '(?:Jan(?:uary)?|Feb(?:ruary)?|Mar(?:ch)?|Apr(?:il)?|May|Jun(?:e)?|Jul(?:y)?|Aug(?:ust)?|Sep(?:tember)?|Oct(?:ober)?|Nov(?:ember)?|Dec(?:ember)?)';
const weekday = '(?:Mon(?:day)?|Tue(?:sday)?|Wed(?:nesday)?|Thu(?:rsday)?|Fri(?:day)?|Sat(?:urday)?|Sun(?:day)?)';

/** Prism grammar for the current 9to5 schedule grammar and instructions. */
export function registerNineToFiveLanguage(prism: typeof Prism = Prism): void {
  if (prism.languages[NINETO5_LANGUAGE]) return;

  prism.languages[NINETO5_LANGUAGE] = {
    comment: {
      pattern: /(^|[^\\])#.*/,
      lookbehind: true,
    },
    string: [
      { pattern: /"""[\s\S]*?"""/, greedy: true },
      { pattern: /"(?:\\.|[^\\"])*"/, greedy: true },
      { pattern: /'(?:\\.|[^\\'])*'/, greedy: true },
    ],
    // Absolute body headers are month/year, optionally preceded by weekday/day.
    // ISO dates belong to YAML `start`, and `*` is no longer a header.
    'day-name': {
      pattern: new RegExp(
        `^((?:${weekday}\\s+\\d{1,2}\\s+${month}|${month})\\s+-?\\d{4,}\\s+)[A-Z][A-Za-z0-9_]*(?=:)`,
        'im',
      ),
      lookbehind: true,
      alias: 'symbol',
    },
    'day-header': {
      pattern: new RegExp(`^(?:${weekday}\\s+\\d{1,2}\\s+${month}|${month})\\s+-?\\d{4,}(?=\\s|:|$)`, 'im'),
      alias: 'important',
    },
    time: {
      // Only the seven working-hour slots and their supported am/pm spellings.
      pattern: /\b(?:09|10|11|13|14|15|16):00\b|\b(?:9|10|11)\s?am\b|\b[1-4]\s?pm\b/i,
      alias: 'number',
    },
    'record-name': {
      pattern: /(\brecord\s+)[A-Z][A-Za-z0-9_]*/,
      lookbehind: true,
      alias: 'type',
    },
    'record-type': [
      {
        pattern: /(^[ \t]*)[A-Z][A-Za-z0-9_]*(?=[ \t]+[A-Za-z_][A-Za-z0-9_]*[ \t]*=)/m,
        lookbehind: true,
        alias: 'type',
      },
      {
        pattern: /\b[A-Z][A-Za-z0-9_]*(?=\s*\()/,
        alias: 'type',
      },
    ],
    'record-keyword': { pattern: /\brecord\b/, alias: 'keyword' },
    keyword: /\b(?:const|on|book|overbook|underbook|recur|settle|allot|inc|dec|compare|dispatch|free|merge|shift|halt|return|handoff|consult|swap|shelve|unshelve|if|not|flip|only-or|only-and|roll|by|discard)\b/,
    'field-name': {
      pattern: /(^[ \t]*(?:bool|char|label|string|u7|i7|u14|i14|u21|i21|u28|i28|f14|[A-Z][A-Za-z0-9_]*)(?:\[\d+\])?[ \t]+)[a-z][A-Za-z0-9_]*/m,
      lookbehind: true,
    },
    type: /\b(?:bool|char|label|string|u7|i7|u14|i14|u21|i21|u28|i28|f14)\b/,
    boolean: /\b(?:true|false)\b/,
    field: /(?:\.|->)[a-z][A-Za-z0-9_]*/,
    // Month/day names also occur in calendar values; color them as built-ins.
    'day-word': {
      pattern: /\b(?:monday|tuesday|wednesday|thursday|friday|saturday|sunday|today|tomorrow|yesterday|now)\b/i,
      alias: 'builtin',
    },
    number: /\b(?:0[xX][\da-fA-F]+|0[bB][01]+|\d+)(?:\.\d+)?\b/,
    // Labels include optional library qualification and record-field paths.
    symbol: /\b_?[A-Z][A-Za-z0-9_]*(?:'[A-Za-z0-9_]*)?(?:\.(?:[A-Z][A-Za-z0-9_]*|[a-z][A-Za-z0-9_]*))*/,
    // A lowercase instruction at the start of an event is a syscall unless it
    // was already recognized as a built-in keyword. `dispatch` may name one too.
    syscall: [
      { pattern: /(^[ \t]*(?:(?:09|10|11|13|14|15|16):00\s+)?)[a-z][A-Za-z0-9_-]*\b/m, lookbehind: true },
      { pattern: /(\bdispatch\s+)[a-z][A-Za-z0-9_-]*\b/, lookbehind: true },
    ],
    operator: /(?:->|==|!=|<=|>=|[&*#+=<>/-])/,
    punctuation: /[\[\]{}():,.]/,
  };
}

registerNineToFiveLanguage();
