import fs from 'node:fs';
import path from 'node:path';
import type { GetStaticPaths, GetStaticProps } from 'next';
import { DocumentationPage } from '../../src/docs/DocumentationPage';
import { renderMarkdown, type MarkdownDocument } from '../../src/docs/markdown';

type PageProps = {
  documents: MarkdownDocument[];
  current?: MarkdownDocument;
};

const docsRoot = path.join(process.cwd(), 'docs');
const examplesRoot = path.join(process.cwd(), 'public', 'examples');

function renderDocument(slug: string, file: string): MarkdownDocument {
  const sourceExamples: NonNullable<MarkdownDocument['sourceExamples']> = [];
  const playerEmbeds: NonNullable<MarkdownDocument['playerEmbeds']> = [];
  const sourceExampleIndices = new Map<string, number>();
  const sourceExampleIndex = (filename: string) => {
    const existing = sourceExampleIndices.get(filename);
    if (existing !== undefined) return existing;
    const docsFilename = filename.startsWith('docs/') ? filename.slice('docs/'.length) : filename;
    const docsPath = path.join(docsRoot, docsFilename);
    const sourcePath = filename.startsWith('guide/')
      ? path.join(docsRoot, filename)
      : fs.existsSync(docsPath)
        ? docsPath
        : path.join(examplesRoot, filename);
    const source = fs.readFileSync(sourcePath, 'utf8').trimEnd();
    const index = sourceExamples.push({ filename: path.basename(filename), source }) - 1;
    sourceExampleIndices.set(filename, index);
    return index;
  };
  const markdown = fs
    .readFileSync(file, 'utf8')
    .replace(/<!-- working-hour-calendar -->/g, '\n\nDOC_WORKING_HOUR_CALENDAR\n\n')
    .replace(
      /<!-- example: ((?:[\w-]+\/)*[\w-]+\.9t5) -->/g,
      (_marker, filename: string) => {
        const index = sourceExampleIndex(filename);
        return `\n\nDOC_SOURCE_EXAMPLE_${index}\n\n`;
      },
    )
    .replace(
      /<!-- source: ((?:[\w-]+\/)*[\w-]+\.9t5) -->/g,
      (_marker, filename: string) => {
        const index = sourceExampleIndex(filename);
        return `\n\nDOC_SOURCE_EMBED_${index}\n\n`;
      },
    )
    .replace(
      /<!-- player-embed: (\/embed\/player\/\?[\w%&=./-]+) -->/g,
      (_marker, embedPath: string) => {
        const index = playerEmbeds.push({ path: embedPath, title: '9to5 player embed' }) - 1;
        return `\n\nDOC_PLAYER_EMBED_${index}\n\n`;
      },
    );
  const document = renderMarkdown(slug, markdown);
  return {
    ...document,
    html: document.html
      .replace(/<p>DOC_SOURCE_EXAMPLE_(\d+)<\/p>/g, '<div data-source-example="$1"></div>')
      .replace(/<p>DOC_SOURCE_EMBED_(\d+)<\/p>/g, '<div data-source-embed="$1"></div>')
      .replace(/<p>DOC_PLAYER_EMBED_(\d+)<\/p>/g, '<div data-player-embed="$1"></div>')
      .replace(/<p>DOC_CODE_SNIPPET_(\d+)<\/p>/g, '<div data-code-snippet="$1"></div>')
      .replace(/<p>DOC_WORKING_HOUR_CALENDAR<\/p>/g, '<div data-working-hour-calendar></div>'),
    sourceExamples,
    playerEmbeds,
  };
}

function findMarkdownFiles(directory: string): string[] {
  return fs.readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    const fullPath = path.join(directory, entry.name);
    if (entry.isDirectory()) return findMarkdownFiles(fullPath);
    return entry.isFile() && entry.name.endsWith('.md') ? [fullPath] : [];
  });
}

function readDocuments(): MarkdownDocument[] {
  return findMarkdownFiles(docsRoot)
    .filter((file) => path.relative(docsRoot, file).split(path.sep)[0] !== 'news')
    .sort()
    .map((file) => {
      const slug = path.relative(docsRoot, file).replace(/\\/g, '/').replace(/\.md$/, '');
      return renderDocument(slug, file);
    })
    .filter((doc) => doc.slug !== 'index');
}

export const getStaticPaths: GetStaticPaths = async () => {
  const documents = readDocuments();
  return {
    paths: [
      { params: { slug: [] } },
      ...documents.map((doc) => ({ params: { slug: doc.slug.split('/') } })),
    ],
    fallback: false,
  };
};

export const getStaticProps: GetStaticProps<PageProps> = async ({ params }) => {
  const documents = readDocuments();
  const slug = Array.isArray(params?.slug) ? params.slug.join('/') : '';
  const home = slug ? undefined : renderDocument('index', path.join(docsRoot, 'index.md'));
  return {
    props: {
      documents,
      ...(slug ? { current: documents.find((doc) => doc.slug === slug) } : { current: home }),
    },
  };
};

export default function DocumentationRoute(props: PageProps) {
  return <DocumentationPage {...props} />;
}
