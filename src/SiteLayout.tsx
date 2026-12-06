import type { ReactNode } from 'react';
import { ArrowDown } from 'react-bootstrap-icons';
import { SiteNav } from './SiteNav';
import styles from '../styles/Home.module.css';

export function SiteLayout({
  page,
  builtAt,
  topPlayer,
  children,
}: {
  page: 'home' | 'news';
  builtAt: string;
  topPlayer?: ReactNode;
  children: ReactNode;
}) {
  const date = new Intl.DateTimeFormat('en-GB', {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
    hour12: false,
    timeZone: 'UTC',
    timeZoneName: 'short',
  }).format(new Date(builtAt));

  return (
    <main className={`${styles.page} container-xl`} id="top">
      <header className={styles.hero} aria-label="9to5">
        <div className={styles.heroCopy}>
          <div className={styles.titleBlock}>
            {page === 'home'
              ? <h1 className={styles.brand}>9to5</h1>
              : <div className={styles.brand}>9to5</div>}
            <div className={styles.titleRow}>
              <p className={styles.tagline}>Department of Scheduled Computation</p>
              {topPlayer && (
                <a className={styles.tryIt} href="#try">
                  Run It
                  <ArrowDown aria-hidden />
                </a>
              )}
            </div>
          </div>
        </div>
        {topPlayer && (
          <div className={styles.heroVisual} id="try">
            <div className={styles.heroStage}>
              <div className={styles.heroPlayer}>{topPlayer}</div>
            </div>
          </div>
        )}
      </header>
      <SiteNav page={page} />
      <div className={styles.siteBody}>{children}</div>
      <footer className={styles.siteFooter}>
        <p>Site built <time dateTime={builtAt}>{date}</time></p>
      </footer>
    </main>
  );
}
