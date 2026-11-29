import { useEffect } from 'react';
import Head from 'next/head';
import { useRouter } from 'next/router';
import { NineToFiveCode } from 'react-9to5-editor';
import { SourceBox } from '../../src/SourceBox';
import styles from '../../styles/SourceEmbed.module.css';

export default function EmbedSourcePage() {
  const router = useRouter();
  const source = typeof router.query.source === 'string' ? router.query.source : '';
  const title = typeof router.query.title === 'string' ? router.query.title : 'Source';

  useEffect(() => {
    if (!router.isReady || !source) return;
    const reportHeight = () => {
      window.parent.postMessage(
        { type: '9to5-source-embed-resize', height: document.documentElement.scrollHeight },
        '*',
      );
    };
    const observer = new ResizeObserver(reportHeight);
    observer.observe(document.documentElement);
    observer.observe(document.body);
    reportHeight();
    void document.fonts?.ready.then(reportHeight);
    return () => observer.disconnect();
  }, [router.isReady, source, title]);

  return (
    <main className={styles.page}>
      <style jsx global>{`
        html,
        body,
        #__next {
          background-color: transparent !important;
        }
      `}</style>
      <Head>
        <title>{title} · 9to5 source</title>
        <meta name="robots" content="noindex" />
      </Head>
      {source ? (
        <SourceBox title={title} allowCopy copyText={source} copyLabel={`Copy ${title}`}>
          <pre className={styles.code}>
            <NineToFiveCode as="code" code={source} />
          </pre>
        </SourceBox>
      ) : (
        <p className={styles.help}>Pass a source program in the <code>source</code> URL parameter.</p>
      )}
    </main>
  );
}
