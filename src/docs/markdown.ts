export type TocItem = { depth: number; title: string; id: string };

export type MarkdownDocument = {
  slug: string;
  title: string;
  markdown: string;
  toc: TocItem[];
  sourceExamples?: { path: string; filename: string; source: string }[];
};

export function slugifyHeading(value: string): string {
  return value
    .toLowerCase()
    .replace(/[`*_~]/g, '')
    .replace(/[^\p{L}\p{N} -]/gu, '')
    .trim()
    .replace(/\s+/g, '-');
}

function plainHeading(value: string): string {
  return value
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .replace(/[`*_~]/g, '')
    .trim();
}

export function markdownMetadata(slug: string, markdown: string): Pick<MarkdownDocument, 'title' | 'toc'> {
  const fallbackTitle = slug.split('/').pop()?.replace(/\.md$/, '').replace(/[-_]/g, ' ') ?? 'Documentation';
  const toc: TocItem[] = [];
  const counts = new Map<string, number>();
  let title = fallbackTitle;
  let foundTitle = false;
  let fence: string | undefined;

  for (const line of markdown.replace(/\r\n?/g, '\n').split('\n')) {
    const fenceMatch = /^\s*(`{3,}|~{3,})/.exec(line);
    if (fenceMatch) {
      const marker = fenceMatch[1][0];
      if (!fence) fence = marker;
      else if (fence === marker) fence = undefined;
      continue;
    }
    if (fence) continue;

    const heading = /^(#{1,6})\s+(.+?)\s*#*\s*$/.exec(line);
    if (!heading) continue;
    const depth = heading[1].length;
    const headingTitle = plainHeading(heading[2]);
    const baseId = slugifyHeading(headingTitle) || 'section';
    const count = counts.get(baseId) ?? 0;
    counts.set(baseId, count + 1);
    const id = count ? `${baseId}-${count + 1}` : baseId;
    if (depth > 1) toc.push({ depth, title: headingTitle, id });
    else if (!foundTitle) {
      title = headingTitle;
      foundTitle = true;
    }
  }

  return { title, toc };
}

export function markdownHref(rawHref: string, currentSlug: string): string {
  const href = rawHref.replace(/&amp;/g, '&');
  if (/^(https?:|mailto:|#)/i.test(href) || href.startsWith('//')) return href;
  if (href.startsWith('/')) {
    const basePath = process.env.NEXT_PUBLIC_BASE_PATH ?? '';
    return basePath && !href.startsWith(`${basePath}/`) ? `${basePath}${href}` : href;
  }
  if (/^[a-z][a-z\d+.-]*:/i.test(href)) return '#';

  const [filePart, ...fragmentParts] = href.split('#');
  const parts = currentSlug.split('/').slice(0, -1);
  for (const part of filePart.split('/')) {
    if (!part || part === '.') continue;
    if (part === '..') parts.pop();
    else parts.push(part.replace(/\.md$/i, ''));
  }
  const page = `/docs/${parts.map(encodeURIComponent).join('/')}/`;
  return `${page}${fragmentParts.length ? `#${fragmentParts.join('#')}` : ''}`;
}
