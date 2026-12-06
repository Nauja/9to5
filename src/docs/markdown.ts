export type TocItem = { depth: number; title: string; id: string };

export type MarkdownDocument = {
  slug: string;
  title: string;
  html: string;
  toc: TocItem[];
  sourceExamples?: { filename: string; source: string }[];
  playerEmbeds?: { path: string; title: string }[];
  codeSnippets?: { language: string; source: string }[];
};

export function slugifyHeading(value: string): string {
  return value
    .toLowerCase()
    .replace(/[`*_~]/g, '')
    .replace(/[^\p{L}\p{N} -]/gu, '')
    .trim()
    .replace(/\s+/g, '-');
}

function escapeHtml(value: string): string {
  return value
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

function markdownHref(rawHref: string, currentSlug: string): string {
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

function renderInline(value: string, currentSlug: string): string {
  const tokens: string[] = [];
  const protect = (html: string) => {
    const key = `\u0000${tokens.length}\u0000`;
    tokens.push(html);
    return key;
  };

  let text = escapeHtml(value);
  text = text.replace(/`([^`]+)`/g, (_match, code: string) =>
    protect(`<code>${code}</code>`),
  );
  text = text.replace(/!\[([^\]]*)\]\(([^\s)]+)(?:\s+"([^"]*)")?\)/g, (_match, alt: string, href: string, title?: string) => {
    let src = markdownHref(href, currentSlug);
    const basePath = process.env.NEXT_PUBLIC_BASE_PATH ?? '';
    if (src.startsWith('/') && !src.startsWith('//') && basePath && !src.startsWith(`${basePath}/`)) {
      src = `${basePath}${src}`;
    }
    const titleAttr = title ? ` title="${escapeHtml(title)}"` : '';
    return protect(`<img src="${escapeHtml(src)}" alt="${alt}"${titleAttr} loading="lazy" decoding="async">`);
  });
  text = text.replace(/\[([^\]]+)\]\(([^\s)]+)(?:\s+"([^"]*)")?\)/g, (_match, label: string, href: string, title?: string) => {
    const safeHref = escapeHtml(markdownHref(href, currentSlug));
    const titleAttr = title ? ` title="${escapeHtml(title)}"` : '';
    return protect(`<a href="${safeHref}"${titleAttr}>${label}</a>`);
  });
  text = text.replace(/\*\*(.+?)\*\*/g, '<strong>$1</strong>');
  text = text.replace(/(^|[^*])\*([^*]+)\*(?!\*)/g, '$1<em>$2</em>');
  text = text.replace(/~~(.+?)~~/g, '<del>$1</del>');
  return text.replace(/\u0000(\d+)\u0000/g, (_match, index: string) => tokens[Number(index)]);
}

function tableCells(line: string, currentSlug: string): string[] {
  return line.trim().replace(/^\|/, '').replace(/\|$/, '').split('|').map((cell) => renderInline(cell.trim(), currentSlug));
}

export function renderMarkdown(slug: string, markdown: string): MarkdownDocument {
  const lines = markdown.replace(/\r\n?/g, '\n').split('\n');
  const toc: TocItem[] = [];
  const output: string[] = [];
  const codeSnippets: NonNullable<MarkdownDocument['codeSnippets']> = [];
  const slugCounts = new Map<string, number>();
  let title = slug.split('/').pop()?.replace(/\.md$/, '').replace(/[-_]/g, ' ') ?? 'Documentation';
  let paragraph: string[] = [];
  let listType: 'ul' | 'ol' | undefined;
  let code: string[] | undefined;
  let codeLang = '';

  const flushParagraph = () => {
    if (paragraph.length) {
      output.push(`<p>${renderInline(paragraph.join(' ').trim(), slug)}</p>`);
      paragraph = [];
    }
  };
  const closeList = () => {
    if (listType) output.push(`</${listType}>`);
    listType = undefined;
  };
  const openList = (type: 'ul' | 'ol') => {
    if (listType === type) return;
    closeList();
    listType = type;
    output.push(`<${type}>`);
  };

  for (let lineIndex = 0; lineIndex < lines.length; lineIndex += 1) {
    const line = lines[lineIndex];
    const fence = /^\s*```\s*([\w+-]*)\s*$/.exec(line);
    if (fence) {
      flushParagraph();
      closeList();
      if (code) {
        const index = codeSnippets.push({ language: codeLang, source: code.join('\n') }) - 1;
        output.push(`<p>DOC_CODE_SNIPPET_${index}</p>`);
        code = undefined;
        codeLang = '';
      } else {
        code = [];
        codeLang = fence[1];
      }
      continue;
    }
    if (code) {
      code.push(line);
      continue;
    }

    if (line.trim().startsWith('|') && /^\s*\|?\s*:?-{3,}/.test(lines[lineIndex + 1] ?? '')) {
      flushParagraph();
      closeList();
      const headers = tableCells(line, slug);
      output.push('<table><thead><tr>');
      for (const cell of headers) output.push(`<th>${cell}</th>`);
      output.push('</tr></thead><tbody>');
      lineIndex += 2;
      while (lineIndex < lines.length && lines[lineIndex].trim().startsWith('|')) {
        output.push('<tr>');
        for (const cell of tableCells(lines[lineIndex], slug)) output.push(`<td>${cell}</td>`);
        output.push('</tr>');
        lineIndex += 1;
      }
      output.push('</tbody></table>');
      lineIndex -= 1;
      continue;
    }

    const heading = /^(#{1,6})\s+(.+?)\s*#*\s*$/.exec(line);
    if (heading) {
      flushParagraph();
      closeList();
      const depth = heading[1].length;
      const headingText = heading[2];
      const baseId = slugifyHeading(headingText) || 'section';
      const count = slugCounts.get(baseId) ?? 0;
      slugCounts.set(baseId, count + 1);
      const id = count ? `${baseId}-${count + 1}` : baseId;
      if (depth > 1) toc.push({ depth, title: headingText.replace(/[`*_~]/g, ''), id });
      else if (title === slug.split('/').pop()?.replace(/\.md$/, '').replace(/[-_]/g, ' ')) title = headingText.replace(/[`*_~]/g, '');
      output.push(`<h${depth} id="${id}">${renderInline(headingText, slug)}</h${depth}>`);
      continue;
    }

    const unordered = /^\s*[-*+]\s+(.+)$/.exec(line);
    const ordered = /^\s*\d+[.)]\s+(.+)$/.exec(line);
    if (unordered || ordered) {
      flushParagraph();
      const type = unordered ? 'ul' : 'ol';
      openList(type);
      output.push(`<li>${renderInline((unordered ?? ordered)![1], slug)}</li>`);
      continue;
    }
    if (/^\s*[-*_]{3,}\s*$/.test(line)) {
      flushParagraph();
      closeList();
      output.push('<hr>');
      continue;
    }
    if (!line.trim()) {
      flushParagraph();
      closeList();
      continue;
    }
    paragraph.push(line.trim());
  }

  flushParagraph();
  closeList();
  if (code) {
    const index = codeSnippets.push({ language: codeLang, source: code.join('\n') }) - 1;
    output.push(`<p>DOC_CODE_SNIPPET_${index}</p>`);
  }

  return { slug, title, html: output.join('\n'), toc, codeSnippets };
}
