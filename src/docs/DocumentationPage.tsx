import Head from 'next/head';
import Link from 'next/link';
import type { CSSProperties } from 'react';
import styles from '../../styles/Documentation.module.css';
import type { MarkdownDocument } from './markdown';
import { MarkdownContent } from './MarkdownContent';

type Props = {
  documents: MarkdownDocument[];
  current?: MarkdownDocument;
};

function documentHref(slug: string): string {
  return `/docs/${slug.split('/').map(encodeURIComponent).join('/')}/`;
}

function documentGroups(documents: MarkdownDocument[]) {
  const labels: Record<string, string> = {
    'getting-started': 'Getting Started',
    guide: 'Guides',
    embedding: 'Embedding',
    reference: 'Reference',
    adrs: 'Architecture decisions',
  };
  const gettingStartedSlugs = new Set([
    'guide/downloads',
    'guide/usage',
    'guide/first-schedule',
    'guide/cookbook',
    'guide/vscode',
  ]);
  const gettingStartedOrder = [
    'guide/downloads',
    'guide/usage',
    'guide/first-schedule',
    'guide/cookbook',
    'guide/vscode',
  ];
  const embeddingSlugs = new Set([
    'guide/embed-on-the-web',
    'guide/run-on-the-pico',
    'guide/display',
    'guide/adding-a-host',
    'guide/embedding-custom-types',
    'guide/embedding-custom-labels',
    'guide/adding-syscalls',
  ]);
  const groups = new Map<string, MarkdownDocument[]>();
  for (const document of documents) {
    const section = gettingStartedSlugs.has(document.slug)
      ? 'getting-started'
      : embeddingSlugs.has(document.slug)
        ? 'embedding'
        : document.slug.split('/')[0] ?? 'other';
    groups.set(section, [...(groups.get(section) ?? []), document]);
  }
  if (!groups.has('reference')) groups.set('reference', []);
  const orderedSections = ['getting-started', 'guide', 'embedding', 'reference', 'adrs'];
  const guideOrder = [
    'guide/calendar-model',
    'guide/source-format',
    'guide/first-schedule',
    'guide/running-and-packaging',
    'guide/errors',
    'guide/instructions',
    'guide/addresses',
    'guide/control-flow',
    'guide/data-types',
    'guide/data-and-stack',
    'guide/syscalls',
    'guide/memory-model',
  ];
  const embeddingOrder = [
    'guide/embed-on-the-web',
    'guide/run-on-the-pico',
    'guide/display',
    'guide/adding-a-host',
    'guide/embedding-custom-types',
    'guide/embedding-custom-labels',
    'guide/adding-syscalls',
  ];
  return [...groups].map(([section, entries]) => ({
    title: labels[section] ?? section.replace(/[-_]/g, ' ').replace(/\b\w/g, (letter) => letter.toUpperCase()),
    section,
    entries: section === 'getting-started'
      ? [...entries].sort((a, b) => gettingStartedOrder.indexOf(a.slug) - gettingStartedOrder.indexOf(b.slug))
      : section === 'guide'
      ? [...entries].sort((a, b) => {
          const aRank = guideOrder.indexOf(a.slug);
          const bRank = guideOrder.indexOf(b.slug);
          return (aRank < 0 ? guideOrder.length : aRank) - (bRank < 0 ? guideOrder.length : bRank);
        })
      : section === 'embedding'
        ? [...entries].sort((a, b) => embeddingOrder.indexOf(a.slug) - embeddingOrder.indexOf(b.slug))
      : entries,
  })).sort((a, b) => {
    const aRank = orderedSections.indexOf(a.section);
    const bRank = orderedSections.indexOf(b.section);
    return (aRank < 0 ? orderedSections.length : aRank) - (bRank < 0 ? orderedSections.length : bRank);
  });
}

export function DocumentationPage({ documents, current }: Props) {
  const base = process.env.NEXT_PUBLIC_BASE_PATH ?? '';
  const groups = documentGroups(documents);

  return (
    <div className={styles.page}>
      <Head>
        <title>{current ? `${current.title} · 9to5 Docs` : 'Documentation · 9to5'}</title>
        <meta name="description" content="Documentation for the 9to5 calendar programming language." />
      </Head>
      <header className={styles.topbar}>
        <Link href="/" className={styles.brand}>9to5</Link>
        <span>Documentation</span>
        <Link href="/" className={styles.homeLink}>Back to home</Link>
      </header>

      <div className={styles.layout}>
        <aside className={styles.sidebar} aria-label="Documentation navigation">
          <Link href="/docs/" className={`${styles.navLink} ${!current || current.slug === 'index' ? styles.active : ''}`}>
            Documentation home
          </Link>
          {groups.map((group) => (
            <section key={group.title} className={styles.navGroup}>
              <h2>{group.title}</h2>
              <nav className={styles.navList} aria-label={`${group.title} documents`}>
                {group.entries.map((doc) => (
                  <div key={doc.slug}>
                    <Link
                      href={documentHref(doc.slug)}
                      className={`${styles.navLink} ${current?.slug === doc.slug ? styles.active : ''}`}
                      aria-current={current?.slug === doc.slug ? 'page' : undefined}
                    >
                      {doc.title}
                    </Link>
                    {current?.slug === doc.slug && current.toc.length ? (
                      <div className={styles.subsectionNav} role="group" aria-label={`${doc.title} subsections`}>
                        {current.toc.map((item) => (
                          <a key={item.id} href={`#${item.id}`} style={{ '--depth': item.depth - 2 } as CSSProperties}>
                            {item.title}
                          </a>
                        ))}
                      </div>
                    ) : null}
                  </div>
                ))}
                {group.section === 'reference' && (
                  <>
                    <a className={styles.navLink} href={`${base}/9to5_instruction_set.html`}>
                      Instruction set reference
                    </a>
                    <a
                      className={styles.navLink}
                      href="https://github.com/Nauja/9to5/blob/main/crates/ast/doc/railroad/grammar.ebnf"
                    >
                      Grammar reference
                    </a>
                  </>
                )}
              </nav>
            </section>
          ))}
        </aside>

        <main className={styles.content}>
          {current && current.slug !== 'index' ? (
            <article className={styles.article}>
              <MarkdownContent
                markdown={current.markdown}
                slug={current.slug}
                sourceExamples={current.sourceExamples}
              />
            </article>
          ) : (
            <>
              {current ? (
                <article className={styles.article}>
                  <MarkdownContent
                    markdown={current.markdown}
                    slug={current.slug}
                    sourceExamples={current.sourceExamples}
                  />
                </article>
              ) : null}
              <section className={styles.welcome}>
                {groups.map((group) => (
                  <div key={group.title}>
                    <h2>{group.title}</h2>
                    <ul className={styles.documentList}>
                      {group.entries.map((doc) => (
                        <li key={doc.slug}><Link href={documentHref(doc.slug)}>{doc.title}</Link></li>
                      ))}
                    </ul>
                  </div>
                ))}
              </section>
            </>
          )}
        </main>
      </div>
    </div>
  );
}
