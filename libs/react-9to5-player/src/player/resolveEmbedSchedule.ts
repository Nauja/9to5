import { assetURL } from '../assetURL';

export type EmbedQuery = {
  /** Raw `.9t5` source (already resolved). */
  schedule?: string;
  /** Base64url of UTF-8 `.9t5` source. Prefer over share-JSON for embeds. */
  p?: string | string[];
  /** Relative path slug under `public/examples/`. */
  example?: string | string[];
  /** Absolute or same-origin URL of a `.9t5` schedule. */
  src?: string | string[];
  /** Directory URL containing dependency schedules (`{name}.9t5`). */
  schedules?: string | string[];
  /** Optional brief input tape. */
  input?: string | string[];
  /** Start playing as soon as the VM is ready. */
  autoplay?: string | string[];
  /** Initial player view: source, week, month, or year. */
  view?: string | string[];
  /** Allow editing the source view when set to a truthy flag. */
  editable?: string | string[];
};

export type ResolvedScheduleEmbed = {
  schedule: string;
  input: string;
  autoplay: boolean;
  schedulesBaseUrl: string;
  initialView: 'source' | 'week' | 'month' | 'year';
  allowSourceEdits: boolean;
};

function one(v: string | string[] | undefined): string | undefined {
  if (Array.isArray(v)) return v[0];
  return v;
}

function fromB64Url(encoded: string): string {
  const bin = atob(encoded.replace(/-/g, '+').replace(/_/g, '/'));
  const bytes = Uint8Array.from(bin, (c) => c.charCodeAt(0));
  return new TextDecoder().decode(bytes);
}

/**
 * Decode `?p=` for the embed player. Accepts:
 * - base64url of UTF-8 `.9t5` source (preferred)
 * - base64url of JSON `{ "source": "..." }` (or `schedule` / `9t5`)
 */
export function decodeEmbedPayload(encoded: string): string | null {
  try {
    const text = fromB64Url(encoded);
    const trimmed = text.trim();
    if (trimmed.startsWith('{')) {
      const parsed = JSON.parse(trimmed) as Record<string, unknown>;
      const source =
        (typeof parsed.source === 'string' && parsed.source) ||
        (typeof parsed.schedule === 'string' && parsed.schedule) ||
        (typeof parsed['9t5'] === 'string' && parsed['9t5']) ||
        null;
      return source;
    }
    // Raw `.9t5` — must look like a schedule (front-matter or a day header).
    if (/^name\s*:/im.test(text) || /^(mon|tue|wed|thu|fri|sat|sun)\b/im.test(text)) {
      return text;
    }
    return text;
  } catch {
    return null;
  }
}

function flag(v: string | string[] | undefined): boolean {
  return ['1', 'true', 'yes'].includes((one(v) ?? '').toLowerCase());
}

/** Resolve schedule text from embed query params (client-side). */
export async function resolveEmbedSchedule(query: EmbedQuery): Promise<ResolvedScheduleEmbed> {
  const input = one(query.input) ?? '';
  const autoplay = flag(query.autoplay);
  const schedulesBaseUrl = one(query.schedules) ?? assetURL('schedules');
  const requestedView = one(query.view);
  const initialView: ResolvedScheduleEmbed['initialView'] = requestedView === 'source'
    || requestedView === 'month'
    || requestedView === 'year'
    ? requestedView
    : 'week';
  const allowSourceEdits = flag(query.editable);
  const options = { input, autoplay, schedulesBaseUrl, initialView, allowSourceEdits };

  const p = one(query.p);
  if (p) {
    const schedule = decodeEmbedPayload(p);
    if (!schedule) throw new Error('Invalid ?p= payload');
    return { schedule, ...options };
  }

  const example = one(query.example);
  if (example) {
    const parts = example.split('/');
    if (!example || parts.some((part) => !part || part === '.' || part === '..')) {
      throw new Error(`Invalid example slug: ${example}`);
    }
    const path = parts.map(encodeURIComponent).join('/');
    const res = await fetch(assetURL(`examples/${path}.9t5`));
    if (!res.ok) throw new Error(`Failed to load example (${res.status})`);
    return { schedule: await res.text(), ...options };
  }

  const src = one(query.src);
  if (src) {
    const res = await fetch(src);
    if (!res.ok) throw new Error(`Failed to fetch src (${res.status})`);
    return { schedule: await res.text(), ...options };
  }

  throw new Error('Pass a schedule via ?p=, ?example=, or ?src=');
}

/** Encode UTF-8 `.9t5` source as a base64url `?p=` value. */
export function encodeEmbedSource(source: string): string {
  const bytes = new TextEncoder().encode(source);
  let bin = '';
  for (const b of bytes) bin += String.fromCharCode(b);
  return btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}
