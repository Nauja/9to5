import { readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { parse as parseYaml } from 'yaml';
import { renderMarkdown } from './docs/markdown';

export type NewsItem = {
  slug: string;
  path: string;
  title: string;
  date: string;
  summary: string;
  html: string;
};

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
      const document = renderMarkdown(`news/${slug}`, frontMatter[2]);
      const title = String(metadata.title ?? document.title);
      return {
        slug,
        path: `${date.slice(0, 4)}/${date.slice(5, 7)}/${titleSlug(title)}`,
        title,
        date,
        summary: String(metadata.summary ?? ''),
        html: document.html,
      };
    })
    .sort((a, b) => b.date.localeCompare(a.date) || b.slug.localeCompare(a.slug));
}
