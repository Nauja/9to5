import { readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { parse as parseYaml } from 'yaml';
import { markdownMetadata } from './docs/markdown';

export type NewsItem = {
  slug: string;
  path: string;
  title: string;
  date: string;
  blocks: NewsContentBlock[];
};

export type NewsContentBlock =
  | { kind: 'markdown'; slug: string; markdown: string }
  | { kind: 'source'; title: string; code: string };

const multiErrorsOutput = `Error: compiling public/examples/multi-errors.9t5: compilation found 2 errors

MultiErrors:9:9
  09:00 missing
        ^^^^^^^
error: unknown syscall or invalid syscall signature \`missing\`

MultiErrors:11:9
  10:00 unshelve as 1
        ^^^^^^^^^^^^^
error: the value in \`unshelve as\` must have type \`type\` (use typeof(...))`;

const stackVerifierOutput = `Error: compiling public/examples/stack-verifier.9t5: compilation found 1 errors

StackVerifier:11:9
  11:00 print
        ^^^^^
error: needs another Any input, but the stack is empty`;

function renderNewsContent(slug: string, markdown: string): NewsContentBlock[] {
  const markers = new Map([
    ['{{multi-errors-output}}', { title: 'Compiler output', code: multiErrorsOutput }],
    ['{{stack-verifier-output}}', { title: 'Stack verifier output', code: stackVerifierOutput }],
  ]);
  const markerPattern = /\{\{(?:multi-errors|stack-verifier)-output\}\}/g;
  const blocks: NewsContentBlock[] = [];
  let start = 0;
  for (const match of markdown.matchAll(markerPattern)) {
    const markerIndex = match.index ?? 0;
    const body = markdown.slice(start, markerIndex);
    if (body.trim()) blocks.push({ kind: 'markdown', slug: `news/${slug}`, markdown: body });
    const source = markers.get(match[0]);
    if (source) blocks.push({ kind: 'source', ...source });
    start = markerIndex + match[0].length;
  }
  const remaining = markdown.slice(start);
  if (remaining.trim()) blocks.push({ kind: 'markdown', slug: `news/${slug}`, markdown: remaining });
  return blocks;
}

const newsRoot = path.join(process.cwd(), 'docs', 'news');

function titleSlug(title: string): string {
  return title
    .normalize('NFKD')
    .replace(/[\u0300-\u036f]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-|-$/g, '');
}

export function readNews(): NewsItem[] {
  return readdirSync(newsRoot)
    .filter((filename) => filename.endsWith('.md'))
    .map((filename) => {
      const source = readFileSync(path.join(newsRoot, filename), 'utf8');
      const frontMatter = /^---\s*\n([\s\S]*?)\n---\s*\n?([\s\S]*)$/.exec(source);
      if (!frontMatter) throw new Error(`News file is missing YAML front matter: ${filename}`);
      const metadata = parseYaml(frontMatter[1]) as Record<string, unknown>;
      const slug = filename.replace(/\.md$/, '');
      const date = metadata.date instanceof Date
        ? metadata.date.toISOString().slice(0, 10)
        : String(metadata.date ?? '');
      if (!/^\d{4}-\d{2}-\d{2}$/.test(date)) {
        throw new Error(`News file has an invalid date: ${filename}`);
      }
      const bodyWithoutSourceMarkers = frontMatter[2].replace(/\{\{(?:multi-errors|stack-verifier)-output\}\}/g, '');
      const document = markdownMetadata(`news/${slug}`, bodyWithoutSourceMarkers);
      const title = String(metadata.title ?? document.title);
      return {
        slug,
        path: `${date.slice(0, 4)}/${date.slice(5, 7)}/${titleSlug(title)}`,
        title,
        date,
        blocks: renderNewsContent(slug, frontMatter[2]),
      };
    })
    .sort((a, b) => b.date.localeCompare(a.date) || b.slug.localeCompare(a.slug));
}
