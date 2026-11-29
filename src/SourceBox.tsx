import type { ReactNode } from 'react';
import styles from '../styles/Home.module.css';
import { CopyButton } from './CopyButton';

export function SourceBox({
  children,
  title,
  allowCopy = false,
  copyText = '',
  copyLabel = 'Copy',
  className,
  as: Component = 'div',
}: {
  children: ReactNode;
  title?: string;
  allowCopy?: boolean;
  copyText?: string;
  copyLabel?: string;
  className?: string;
  as?: 'div' | 'li';
}) {
  return (
    <Component className={[styles.sourceBox, className].filter(Boolean).join(' ')}>
      {title && <div className={styles.sourceTitle}>{title}</div>}
      <div
        className={[
          styles.sourceContent,
          allowCopy && styles.sourceContentCopyable,
        ]
          .filter(Boolean)
          .join(' ')}
      >
        <div className={styles.sourceContentText}>{children}</div>
        {allowCopy && <CopyButton text={copyText} label={copyLabel} />}
      </div>
    </Component>
  );
}
