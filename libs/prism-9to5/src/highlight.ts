import Prism from 'prismjs';
import { NINETO5_LANGUAGE, registerNineToFiveLanguage } from './language';

/** Highlight a 9to5 schedule source, schedule body, or event title as Prism HTML. */
export function highlightNineToFive(code: string): string {
  registerNineToFiveLanguage();
  const grammar = Prism.languages[NINETO5_LANGUAGE];
  if (!grammar) {
    throw new Error(`Prism language "${NINETO5_LANGUAGE}" is not registered`);
  }
  return Prism.highlight(code, grammar, NINETO5_LANGUAGE);
}
