import type { ReactNode } from 'react';
import styles from '../styles/Home.module.css';

export function SiteSection({
  id,
  className,
  title,
  titleId,
  ariaLabel,
  ariaLabelledBy,
  children,
}: {
  id?: string;
  className?: string;
  title: string;
  titleId?: string;
  ariaLabel?: string;
  ariaLabelledBy?: string;
  children: ReactNode | ((heading: ReactNode) => ReactNode);
}) {
  const heading = <h2 id={titleId} className={styles.siteSectionTitle}>{title}</h2>;
  const renderContent = typeof children === 'function';
  const content = renderContent ? children(heading) : children;
  return (
    <article
      id={id}
      className={[styles.siteSection, className].filter(Boolean).join(' ')}
      aria-label={ariaLabel}
      aria-labelledby={ariaLabelledBy}
    >
      {!renderContent && heading}
      {content}
    </article>
  );
}
