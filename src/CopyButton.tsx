import { useState } from 'react';
import { Clipboard, ClipboardCheck } from 'react-bootstrap-icons';
import styles from '../styles/Home.module.css';

export function CopyButton({
  text,
  label = 'Copy',
  className,
}: {
  text: string;
  label?: string;
  className?: string;
}) {
  const [copied, setCopied] = useState(false);

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(text);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    } catch {
      window.prompt('Copy:', text);
    }
  };

  return (
    <button
      type="button"
      className={[styles.usageCopy, className].filter(Boolean).join(' ')}
      onClick={() => void copy()}
      aria-label={copied ? 'Copied' : label}
    >
      {copied ? <ClipboardCheck aria-hidden /> : <Clipboard aria-hidden />}
      <span className={styles.usageCopyLabel}>{copied ? 'Copied' : 'Copy'}</span>
    </button>
  );
}
