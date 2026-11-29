import { NineToFiveCode } from 'react-9to5-editor';
import { kindOf } from './kind';
import { BUSY_EVENT } from '../calendar';

/** Calendar event title: Prism-highlight instructions; leave notes plain. */
export function EventTitle({
  title,
  className,
}: {
  title: string;
  className?: string;
}) {
  if (title === BUSY_EVENT) return 'busy';
  if (kindOf(title) === 'k-note') {
    return className ? <span className={className}>{title}</span> : title;
  }
  return <NineToFiveCode code={title} as="span" className={className} />;
}
