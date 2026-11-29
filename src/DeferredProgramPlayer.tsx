import dynamic from 'next/dynamic';
import { useEffect, useState } from 'react';
import type { SchedulePlayerProps } from './SchedulePlayer';

const SchedulePlayer = dynamic(
  () => import('react-9to5-player').then((m) => m.SchedulePlayer),
  { ssr: false, loading: () => null },
);

/**
 * Mount {@link SchedulePlayer} only after the browser is idle so the host page
 * can paint and hydrate without waiting on the player / WASM chunk.
 */
export function DeferredSchedulePlayer(props: SchedulePlayerProps) {
  const [ready, setReady] = useState(false);

  useEffect(() => {
    let cancelled = false;
    const arm = () => {
      if (!cancelled) setReady(true);
    };

    if (typeof window.requestIdleCallback === 'function') {
      const id = window.requestIdleCallback(arm, { timeout: 2000 });
      return () => {
        cancelled = true;
        window.cancelIdleCallback(id);
      };
    }

    const timer = window.setTimeout(arm, 0);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, []);

  if (!ready) return null;
  return <SchedulePlayer {...props} />;
}

/** @deprecated Alias for older page imports. */
export const DeferredProgramPlayer = DeferredSchedulePlayer;
