import { Children, isValidElement, type ReactNode } from 'react';
import Prism from 'prismjs';
import { highlightNineToFive } from 'prism-9to5';
import 'prismjs/components/prism-bash';
import 'prismjs/components/prism-markup';
import 'prismjs/components/prism-javascript';
import 'prismjs/components/prism-rust';
import 'prismjs/components/prism-toml';
import styles from '../styles/Home.module.css';
import docsStyles from '../styles/Documentation.module.css';
import { CopyButton } from './CopyButton';

function textContent(node: ReactNode): string {
  if (typeof node === 'string' || typeof node === 'number') return String(node);
  return Children.toArray(node).map((child) =>
    isValidElement<{ children?: ReactNode }>(child)
      ? textContent(child.props.children)
      : typeof child === 'string' || typeof child === 'number' ? String(child) : '',
  ).join('');
}

export function SourceBox({
  children,
  title,
  allowCopy = true,
  copyText,
  copyLabel = 'Copy',
  className,
  language,
  code,
  as: Component = 'div',
}: {
  children: ReactNode;
  title?: string;
  allowCopy?: boolean;
  copyText?: string;
  copyLabel?: string;
  className?: string;
  language: string;
  code?: string;
  as?: 'div' | 'li';
}) {
  const resolvedCopyText = copyText ?? code ?? textContent(children);
  return (
    <Component className={[styles.sourceBox, className].filter(Boolean).join(' ')}>
      {(title || allowCopy) && (
        <div className={styles.sourceTitle}>
          <span>{title}</span>
          {allowCopy && <CopyButton text={resolvedCopyText} label={copyLabel} />}
        </div>
      )}
      <div
        className={styles.sourceContent}
      >
        <div className={styles.sourceContentText}>
          {code !== undefined && language ? (() => {
            if (language === 'nineto5' || language === '9to5') {
              return (
                <pre className="language-nineto5" tabIndex={0}><code className="language-nineto5"
                  dangerouslySetInnerHTML={{ __html: highlightNineToFive(code) }} /></pre>
              );
            }
            const prismLanguage = language === 'sh' ? 'bash' : language;
            const grammar = Prism.languages[prismLanguage];
            const html = grammar && ['rust', 'html', 'javascript', 'js', 'sh', 'bash', 'toml'].includes(language)
              ? Prism.highlight(code, grammar, prismLanguage)
              : undefined;
            return html === undefined ? (
              <pre className={`language-${language}`} tabIndex={0}><code className={`language-${language}`}>{code}</code></pre>
            ) : (
              <pre className={`language-${language}`} tabIndex={0}><code className={[docsStyles.highlightedCode, `language-${language}`].join(' ')}
                dangerouslySetInnerHTML={{ __html: html }} /></pre>
            );
          })() : children}
        </div>
      </div>
    </Component>
  );
}
