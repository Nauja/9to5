import { Children, createElement, isValidElement, useEffect, useRef, useState, type ReactNode } from 'react';
import ReactMarkdown, { type Components } from 'react-markdown';
import remarkDirective from 'remark-directive';
import remarkGfm from 'remark-gfm';
import type { Plugin } from 'unified';
import { FeatureCalendar } from '../FeatureCalendar';
import { DeferredSchedulePlayer } from '../DeferredProgramPlayer';
import { SourceBox } from '../SourceBox';
import styles from '../../styles/Documentation.module.css';
import { markdownHref, slugifyHeading, type MarkdownDocument } from './markdown';

type DirectiveNode = {
  type: string;
  name?: string;
  attributes?: Record<string, string>;
  children?: DirectiveNode[];
  data?: {
    hName?: string;
    hProperties?: Record<string, string>;
    [key: string]: unknown;
  };
};

const componentNames: Record<string, string> = {
  'source-example': 'sourceexample',
  'player-embed': 'playerembed',
  'working-hour-calendar': 'workinghourcalendar',
};

const remark9to5Components = (() => (tree: unknown) => {
  const transform = (node: DirectiveNode) => {
    if (node.type.endsWith('Directive') && node.name && componentNames[node.name]) {
      node.data = {
        ...node.data,
        hName: componentNames[node.name],
        hProperties: node.attributes ?? {},
      };
      node.children = [];
    }
    node.children?.forEach(transform);
  };
  transform(tree as DirectiveNode);
}) as Plugin;

function nodeText(node: ReactNode): string {
  if (typeof node === 'string' || typeof node === 'number') return String(node);
  if (Array.isArray(node)) return node.map(nodeText).join('');
  if (isValidElement<{ children?: ReactNode }>(node)) return nodeText(node.props.children);
  return '';
}

function createComponents(document: Pick<MarkdownDocument, 'slug' | 'sourceExamples'>): Components {
  const headings = new Map<string, number>();
  const sources = new Map((document.sourceExamples ?? []).map((source) => [source.path, source]));
  const basePath = process.env.NEXT_PUBLIC_BASE_PATH ?? '';
  const heading = (tag: `h${1 | 2 | 3 | 4 | 5 | 6}`) => (props: any) => {
    const text = nodeText(props.children);
    const baseId = slugifyHeading(text) || 'section';
    const count = headings.get(baseId) ?? 0;
    headings.set(baseId, count + 1);
    return createElement(tag, { ...props, id: count ? `${baseId}-${count + 1}` : baseId });
  };

  return {
    h1: heading('h1'),
    h2: heading('h2'),
    h3: heading('h3'),
    h4: heading('h4'),
    h5: heading('h5'),
    h6: heading('h6'),
    code: ({ node: _node, className, children, ...props }) => {
      return <code className={className} {...props}>{children}</code>;
    },
    a: ({ href, children, ...props }) => (
      <a href={href ? markdownHref(href, document.slug) : undefined} {...props}>
        {children}
      </a>
    ),
    img: ({ src, alt, ...props }) => {
      const source = typeof src === 'string' ? markdownHref(src, document.slug) : undefined;
      const resolved = source?.startsWith('/') && basePath && !source.startsWith(`${basePath}/`)
        ? `${basePath}${source}`
        : source;
      return <img src={resolved} alt={alt ?? ''} loading="lazy" decoding="async" {...props} />;
    },
    pre: ({ node: _node, children }) => {
      const child = Children.toArray(children).find((item) => isValidElement(item));
      const className = isValidElement<{ className?: string }>(child) ? child.props.className : undefined;
      const language = /(?:^|\s)language-(\S+)/.exec(className ?? '')?.[1];
      const source = isValidElement<{ children?: ReactNode }>(child) ? nodeText(child.props.children) : '';
      const sourceTitle = language === '9to5' || language === 'nineto5'
        ? '9to5'
        : language === 'sh' || language === 'bash'
          ? 'Shell'
          : language?.toUpperCase();
      return (
        <SourceBox title={sourceTitle} className={styles.codeSnippetBox} language={language ?? 'text'} code={language ? source : undefined}>
          {language ? null : <pre className={className} tabIndex={0}>{children}</pre>}
        </SourceBox>
      );
    },
    sourceexample: ({ src }: { src?: string }) => {
      const source = src ? sources.get(src) : undefined;
      if (!source) return <p>Example file not found: {src ?? '(missing src)'}</p>;
      return (
        <div className={styles.embeddedPlayer}>
          <DeferredSchedulePlayer schedule={source.source} initialView="source" variant="embed" />
        </div>
      );
    },
    playerembed: ({ path, src }: { path?: string; src?: string }) => (
      <div className={styles.embeddedPlayer}>
        <PlayerEmbedFrame
          className={styles.playerEmbedFrame}
          src={`${basePath}${path ?? src ?? ''}`}
          title="9to5 player embed"
        />
      </div>
    ),
    workinghourcalendar: () => (
      <FeatureCalendar
        days={[
          { label: 'Mon', pattern: '01------' },
          { label: 'Tue', pattern: '--2-----' },
          { label: 'Wed', pattern: '----3---' },
          { label: 'Thu', pattern: '-----4--' },
          { label: 'Fri', pattern: '------56' },
        ]}
      />
    ),
  } as Components;
}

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

export function MarkdownContent({
  markdown,
  slug,
  sourceExamples,
}: Pick<MarkdownDocument, 'markdown' | 'slug' | 'sourceExamples'>) {
  const document = { slug, sourceExamples };
  return (
    <ReactMarkdown
      remarkPlugins={[remarkGfm, remarkDirective, remark9to5Components]}
      components={createComponents(document)}
    >
      {markdown}
    </ReactMarkdown>
  );
}
