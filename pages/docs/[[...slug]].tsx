import fs from 'node:fs';
import path from 'node:path';
import type { GetStaticPaths, GetStaticProps } from 'next';
import { DocumentationPage } from '../../src/docs/DocumentationPage';
import { markdownMetadata, type MarkdownDocument } from '../../src/docs/markdown';

type PageProps = {
  documents: MarkdownDocument[];
  current?: MarkdownDocument;
};

const docsRoot = path.join(process.cwd(), 'docs');
const examplesRoot = path.join(process.cwd(), 'public', 'examples');

function renderDocument(slug: string, file: string): MarkdownDocument {
  const sourceExamples: NonNullable<MarkdownDocument['sourceExamples']> = [];
  const sourceExamplePaths = new Set<string>();
  const readSourceExample = (filename: string) => {
    if (sourceExamplePaths.has(filename)) return;
    const docsFilename = filename.startsWith('docs/') ? filename.slice('docs/'.length) : filename;
    const docsPath = path.join(docsRoot, docsFilename);
    const sourcePath = filename.startsWith('guide/')
      ? path.join(docsRoot, filename)
      : fs.existsSync(docsPath)
        ? docsPath
        : path.join(examplesRoot, filename);
    const source = fs.readFileSync(sourcePath, 'utf8').trimEnd();
    sourceExamples.push({ path: filename, filename: path.basename(filename), source });
    sourceExamplePaths.add(filename);
  };
  const markdown = fs.readFileSync(file, 'utf8');
  for (const match of markdown.matchAll(/::(?:source-embed|source-example)\{src="((?:[\w-]+\/)*[\w-]+\.9t5)"\}/g)) {
    readSourceExample(match[1]);
  }
  const metadata = markdownMetadata(slug, markdown);
  return {
    slug,
    ...metadata,
    markdown,
    sourceExamples,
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
