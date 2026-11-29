import { readFileSync } from 'node:fs';
import path from 'node:path';
import Head from 'next/head';
import type { GetStaticProps } from 'next';
import { ScheduleEditorPage } from '../src/ScheduleEditorPage';
import { useRouter } from 'next/router';
import { decodeEmbedPayload } from 'react-9to5-player';

export default function EditorPage({ source }: { source: string }) {
  const { query } = useRouter();
  const encoded = typeof query.p === 'string' ? query.p : undefined;
  const shared = typeof query.program === 'string' ? query.program : undefined;
  return (
    <>
      <Head><title>9to5 - Schedule preview</title></Head>
      <ScheduleEditorPage title="Schedule preview" source={(encoded && decodeEmbedPayload(encoded)) || shared || source} />
    </>
  );
}

export const getStaticProps: GetStaticProps<{ source: string }> = async () => ({
  props: { source: readFileSync(path.join(process.cwd(), 'public/examples/hello.9t5'), 'utf8') },
});
