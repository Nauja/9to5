import Head from 'next/head';

/** Fallback for unmatched paths: the app shell (rendered by `_app`) boots and opens the last program. */
export default function NotFound() {
  return (
    <Head>
      <title>9to5</title>
    </Head>
  );
}
