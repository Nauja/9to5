import Head from 'next/head';
import Link from 'next/link';
import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react';
import styles from '../../styles/Documentation.module.css';
import type { MarkdownDocument } from './markdown';
import { FeatureCalendar } from '../FeatureCalendar';
import { DeferredSchedulePlayer } from '../DeferredProgramPlayer';
import { SourceBox } from '../SourceBox';
import { SourceEmbed } from '../SourceEmbed';

const basePath = process.env.NEXT_PUBLIC_BASE_PATH ?? '';

function PlayerEmbedFrame({ src, title, className }: { src: string; title: string; className: string }) {
  const frame = useRef<HTMLIFrameElement>(null);
  const [height, setHeight] = useState(560);

  useEffect(() => {
    const onMessage = (event: MessageEvent) => {
      if (event.source !== frame.current?.contentWindow) return;
      if (event.data?.type !== '9to5-player-embed-resize') return;
      if (typeof event.data.height !== 'number') return;
      setHeight(Math.max(1, Math.ceil(event.data.height)));
    };
    window.addEventListener('message', onMessage);
    return () => window.removeEventListener('message', onMessage);
  }, []);

  return (
    <iframe
      ref={frame}
      className={className}
      src={src}
      title={title}
      height={height}
      style={{ height }}
      scrolling="no"
      loading="lazy"
    />
  );
}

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

function ArticleContent({ document, html }: { document: MarkdownDocument; html: string }): ReactNode {
  const examples = document.sourceExamples ?? [];
  const playerEmbeds = document.playerEmbeds ?? [];
  const codeSnippets = document.codeSnippets ?? [];
  const marker = /<div data-source-example="(\d+)"><\/div>|<div data-source-embed="(\d+)"><\/div>|<div data-code-snippet="(\d+)"><\/div>|(<div data-working-hour-calendar><\/div>)|<div data-player-embed="(\d+)"><\/div>/g;
  const content: ReactNode[] = [];
  let cursor = 0;
  let match: RegExpExecArray | null;
  let index = 0;

  while ((match = marker.exec(html)) !== null) {
    if (match.index > cursor) {
      content.push(
        <div key={`html-${index++}`} dangerouslySetInnerHTML={{ __html: html.slice(cursor, match.index) }} />,
      );
    }
    const exampleIndex = match[1];
    const sourceEmbedIndex = match[2];
    const codeSnippetIndex = match[3];
    const playerEmbedIndex = match[5];
    const example = exampleIndex === undefined ? undefined : examples[Number(exampleIndex)];
    const sourceEmbed = sourceEmbedIndex === undefined ? undefined : examples[Number(sourceEmbedIndex)];
    const codeSnippet = codeSnippetIndex === undefined ? undefined : codeSnippets[Number(codeSnippetIndex)];
    const playerEmbed = playerEmbedIndex === undefined ? undefined : playerEmbeds[Number(playerEmbedIndex)];
    if (example) {
      content.push(
        <div key={`example-${exampleIndex}`} className={styles.embeddedPlayer}>
          <DeferredSchedulePlayer
            schedule={example.source}
            initialView="source"
            variant="embed"
          />
        </div>,
      );
    } else if (sourceEmbed) {
      content.push(
        <div key={`source-${sourceEmbedIndex}`} className={styles.embeddedSource}>
          <SourceEmbed source={sourceEmbed.source} title={sourceEmbed.filename} />
        </div>,
      );
    } else if (playerEmbed) {
      content.push(
        <div key={`player-embed-${playerEmbedIndex}`} className={styles.embeddedPlayer}>
          <PlayerEmbedFrame
            className={styles.playerEmbedFrame}
            src={`${basePath}${playerEmbed.path}`}
            title={playerEmbed.title}
          />
        </div>,
      );
    } else if (codeSnippet) {
      const sourceCode = codeSnippet.language === '9to5';
      content.push(
        sourceCode ? (
          <pre key={`code-${codeSnippetIndex}`}>
            <code className="language-9to5">{codeSnippet.source}</code>
          </pre>
        ) : (
          <SourceBox key={`code-${codeSnippetIndex}`} className={styles.codeSnippetBox}>
            <pre>
              <code>{codeSnippet.source}</code>
            </pre>
          </SourceBox>
        ),
      );
    } else if (match[4] !== undefined) {
      content.push(
        <FeatureCalendar
          key={`working-hours-${index++}`}
          days={[
            { label: 'Mon', pattern: '01------' },
            { label: 'Tue', pattern: '--2-----' },
            { label: 'Wed', pattern: '----3---' },
            { label: 'Thu', pattern: '-----4--' },
            { label: 'Fri', pattern: '------56' },
          ]}
        />,
      );
    }
    cursor = marker.lastIndex;
  }

  if (cursor < html.length) {
    content.push(
      <div key={`html-${index}`} dangerouslySetInnerHTML={{ __html: html.slice(cursor) }} />,
    );
  }
  return <>{content}</>;
}

export function DocumentationPage({ documents, current }: Props) {
  const base = process.env.NEXT_PUBLIC_BASE_PATH ?? '';
  const articleHtml = current?.html.replace(/href="\/(?!\/)/g, `href="${base}/`);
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
              <ArticleContent document={current} html={articleHtml ?? ''} />
            </article>
          ) : (
            <>
              {current ? (
                <article className={styles.article}>
                  <ArticleContent document={current} html={articleHtml ?? ''} />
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
