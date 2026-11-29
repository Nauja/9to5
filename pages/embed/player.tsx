import { useEffect, useRef, useState } from 'react';
import Head from 'next/head';
import { useRouter } from 'next/router';
import { DeferredProgramPlayer } from '../../src/DeferredProgramPlayer';
import type { ResolvedScheduleEmbed } from 'react-9to5-player';
import styles from '../../styles/Embed.module.css';

/**
 * Minimalist read-only runner for third-party embeds.
 *
 * Pass a schedule with one of:
 * - `?p=<base64url>` — UTF-8 `.9t5` source (or JSON `{ "source": "..." }`)
 * - `?example=<slug>` — built-in sample under `public/examples/`
 * - `?src=<url>` — fetch a `.9t5` (requires CORS)
 *
 * Options: `?input=`, `?autoplay=1`, `?schedules=<directory-url>`, `?view=`,
 * and `?editable=1`.
 */
export default function EmbedPlayerPage() {
  const router = useRouter();
  const page = useRef<HTMLElement>(null);
  const [resolved, setResolved] = useState<ResolvedScheduleEmbed | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const reportHeight = () => {
      const height = page.current?.scrollHeight ?? 0;
      window.parent.postMessage(
        { type: '9to5-player-embed-resize', height },
        '*',
      );
    };
    const observer = new ResizeObserver(reportHeight);
    if (page.current) observer.observe(page.current);
    reportHeight();
    void document.fonts?.ready.then(reportHeight);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    if (!router.isReady) return;
    let cancelled = false;
    setError(null);
    setResolved(null);
    void (async () => {
      try {
        const { resolveEmbedSchedule } = await import('react-9to5-player');
        const next = await resolveEmbedSchedule(router.query);
        if (!cancelled) setResolved(next);
      } catch (e) {
        if (!cancelled) {
          setError(e instanceof Error ? e.message : String(e));
        }
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [router.isReady, router.query]);

  return (
    <main ref={page} className={styles.page}>
      <style jsx global>{`
        html,
        body,
        #__next {
          min-height: 0;
          margin: 0;
          background: transparent !important;
        }
      `}</style>
      <Head>
        <title>9to5 player</title>
        <meta name="robots" content="noindex" />
      </Head>

      {error ? (
        <div className={styles.help}>
          <p className={styles.error}>{error}</p>
          <p>
            Embed a schedule with{' '}
            <code>?p=</code> (base64url of a <code>.9t5</code>),{' '}
            <code>?example=</code> (sample slug), or <code>?src=</code> (URL).
          </p>
          <p>
            Dependency schedules load from the site&apos;s <code>/schedules/</code> directory by
            default. Set <code>?schedules=</code> to use another directory.
          </p>
          <p>
            Example:{' '}
            <code>/embed/player/?example=hello&amp;autoplay=1</code>
          </p>
        </div>
      ) : resolved ? (
        <DeferredProgramPlayer
          schedule={resolved.schedule}
          schedulesBaseUrl={resolved.schedulesBaseUrl}
          input={resolved.input}
          autoplay={resolved.autoplay}
          initialView={resolved.initialView}
          allowSourceEdits={resolved.allowSourceEdits}
          variant="embed"
        />
      ) : (
        <p className={styles.loading}>Loading…</p>
      )}
    </main>
  );
}
