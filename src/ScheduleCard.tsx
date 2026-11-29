import styles from '../styles/Calendars.module.css';

export interface ScheduleLibrary {
  slug: string;
  name: string;
  blurb: string;
  author: string;
}

export function ScheduleCard({ library }: { library: ScheduleLibrary }) {
  const base = process.env.NEXT_PUBLIC_BASE_PATH ?? '';
  const source = `${base}/schedules/${library.slug}.9t5`;
  const detail = `${base}/schedules/${library.slug}/`;

  return (
    <article className={styles.card}>
      <a className={styles.preview} href={detail} aria-label={`View ${library.name} schedule`}>
        <span className={styles.textPreview}>
          {'> '}9to5 schedules/{library.slug}.9t5
          <br />
          {'> '}REUSABLE LIBRARY
          <br />
          {'> _'}
        </span>
      </a>
      <div className={styles.cardBody}>
        <div className={styles.cardHeading}>
          <h3><a href={detail}>{library.name}</a></h3>
          <span className={styles.mode}>Library</span>
        </div>
        <p>{library.blurb || 'A reusable 9to5 schedule library.'}</p>
        <div className={styles.cardLinks}>
          {library.author ? <span className={styles.libraryAuthor}>By {library.author}</span> : null}
          <a href={source} download={`${library.slug}.9t5`}>Source</a>
        </div>
      </div>
    </article>
  );
}
