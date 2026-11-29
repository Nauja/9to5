import styles from '../styles/Calendars.module.css';
import { CopyButton } from './CopyButton';

export function HighlightedListing({ lines, source }: { lines: string[]; source: string }) {
  return (
    <div className={styles.sourceCodeBox}>
      <div className={styles.sourceCodeTools}>
        <CopyButton text={source} />
      </div>
      <pre className={styles.scheduleCode}>
        <code>
          {lines.map((html, index) => (
            <span
              className={styles.sourceLine}
              key={index}
              style={{ gridTemplateColumns: `${Math.max(4, String(lines.length).length + 2)}ch max-content` }}
            >
              <span className={styles.sourceLineNumber} aria-hidden="true">{index + 1}</span>
              <span className={styles.sourceLineText} dangerouslySetInnerHTML={{ __html: html || '&nbsp;' }} />
            </span>
          ))}
        </code>
      </pre>
    </div>
  );
}
