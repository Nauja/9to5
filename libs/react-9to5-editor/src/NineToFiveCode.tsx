import type { ElementType, HTMLAttributes } from 'react';
import { highlightNineToFive, NINETO5_LANGUAGE } from 'prism-9to5';

export type NineToFiveCodeProps = {
  /** Source text to highlight (full schedule, schedule body, or event title). */
  code: string;
  /** Wrapper element. Defaults to `code` for inline titles; use `pre` for blocks. */
  as?: ElementType;
} & Omit<HTMLAttributes<HTMLElement>, 'children' | 'dangerouslySetInnerHTML'>;

/**
 * Renders Prism-highlighted 9to5 source. Import `prism-9to5/styles.css` once
 * at the app root so token colors apply.
 */
export function NineToFiveCode({
  code,
  as: Tag = 'code',
  className,
  ...rest
}: NineToFiveCodeProps) {
  const classes = ['language-' + NINETO5_LANGUAGE, className]
    .filter(Boolean)
    .join(' ');
  return (
    <Tag
      {...rest}
      className={classes}
      dangerouslySetInnerHTML={{ __html: highlightNineToFive(code) }}
    />
  );
}
