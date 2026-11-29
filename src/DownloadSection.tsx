import type { ReactNode } from 'react';
import styles from '../styles/Home.module.css';

export type DownloadPlatform = {
  name: string;
  icon: ReactNode;
  href?: string;
};

export type DownloadAction = {
  label: string;
  icon: ReactNode;
  href: string;
  external?: boolean;
};

export function DownloadSection({
  title,
  description,
  platforms,
  action,
}: {
  title: string;
  description: ReactNode;
  platforms?: DownloadPlatform[];
  action?: DownloadAction;
}) {
  return (
    <div className={styles.downloadSubsection}>
      <h3 className={styles.downloadSubsectionTitle}>
        {title}
      </h3>
      <p className={styles.downloadSubsectionLead}>{description}</p>
      {action ? (
        <div className={styles.docDownload}>
          <a
            href={action.href}
            className={styles.docFolderLink}
            target={action.external ? '_blank' : undefined}
            rel={action.external ? 'noreferrer' : undefined}
          >
            {action.icon}
            {action.label}
          </a>
        </div>
      ) : (
        <ul className={`${styles.downloadList} ${styles.downloadPlatforms}`}>
          {(platforms ?? []).map(({ name, icon, href }) => (
            <li className={styles.downloadItem} key={name}>
              <a href={href}>
                {icon}
                <span className={styles.downloadItemLabel}>{name}</span>
              </a>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
