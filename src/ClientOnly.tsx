import { useSyncExternalStore, type ReactNode } from 'react';

const subscribe = () => () => {};

/**
 * Render children only after the client has mounted. Used for date-dependent, non-seeded routes
 * (home, saved programs, shared memos): under `output: 'export'` every page is generated at build
 * time, so rendering "today"'s calendar server-side would mismatch the viewer's date on hydration.
 * The SSG example pages don't use this — they render from build-time seed values that match.
 */
export function ClientOnly({ children }: { children: ReactNode }) {
  // false on the server and the first client render, true afterwards — no setState-in-effect.
  const mounted = useSyncExternalStore(
    subscribe,
    () => true,
    () => false,
  );
  return mounted ? <>{children}</> : null;
}
