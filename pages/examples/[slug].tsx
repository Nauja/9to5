import { readFileSync } from 'node:fs';
import path from 'node:path';
import { ScheduleEditorPage } from '../../src/ScheduleEditorPage';
import type { GetStaticPaths, GetStaticProps } from 'next';
import Head from 'next/head';
import { SAMPLE_META, type SampleMeta } from '../../src/samples';

export default function ExamplePage({ meta, source }: { meta: SampleMeta; source: string }) {
  return (
    <>
      <Head>
        <title>{`${meta.name} - 9to5`}</title>
        {meta.blurb ? (
          <>
            <meta name="description" content={meta.blurb} />
            <meta property="og:description" content={meta.blurb} />
          </>
        ) : null}
        <meta property="og:title" content={`${meta.name} - 9to5`} />
      </Head>
      <ScheduleEditorPage title={meta.name} source={source} />
    </>
  );
}

export const getStaticPaths: GetStaticPaths = async () => ({
  paths: SAMPLE_META.map((s) => ({ params: { slug: s.slug } })),
  fallback: false,
});

export const getStaticProps: GetStaticProps<{ meta: SampleMeta; source: string }> = async ({ params }) => {
  const meta = SAMPLE_META.find((sample) => sample.slug === params?.slug);
  if (!meta) return { notFound: true };
  const source = readFileSync(path.join(process.cwd(), 'public', 'examples', `${meta.slug}.9t5`), 'utf8');
  return { props: { meta, source } };
};
