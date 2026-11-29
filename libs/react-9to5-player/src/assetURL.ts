/**
 * URL for a file under `public/`, honoring a Next.js `basePath` (set via NEXT_PUBLIC_BASE_PATH,
 * e.g. "/9to5" for a GitHub Pages project subpath). Replaces Vite's `import.meta.env.BASE_URL`.
 */
export function assetURL(path: string): string {
  const base = process.env.NEXT_PUBLIC_BASE_PATH ?? '';
  return `${base}/${path.replace(/^\//, '')}`;
}
