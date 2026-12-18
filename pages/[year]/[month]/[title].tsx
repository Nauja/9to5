import type { GetStaticPaths, GetStaticProps } from 'next';
import Head from 'next/head';
import { SiteLayout } from '../../../src/SiteLayout';
import { SiteSection } from '../../../src/SiteSection';
import { NewsBody } from '../../../src/NewsBody';
import { readNews, type NewsItem } from '../../../src/news';
import styles from '../../../styles/Home.module.css';

type NewsArticleProps = { article: NewsItem; builtAt: string };

export const getStaticPaths: GetStaticPaths = async () => ({
  paths: readNews().map((article) => {
    const [year, month, title] = article.path.split('/');
    return { params: { year, month, title } };
  }),
  fallback: false,
});

export const getStaticProps: GetStaticProps<NewsArticleProps> = async ({ params }) => {
  const { year, month, title } = params ?? {};
  const article = readNews().find((item) => item.path === `${year}/${month}/${title}`);
  if (!article) return { notFound: true };
  return { props: { article, builtAt: new Date().toISOString() } };
};

export default function NewsArticlePage({ article, builtAt }: NewsArticleProps) {
  return (
    <SiteLayout page="news" builtAt={builtAt}>
      <Head>
        <title>{article.title} · 9to5 News</title>
        <meta name="description" content={`${article.title} · 9to5 News`} />
      </Head>
      <section className={styles.newsArchive} aria-labelledby="news-title">
        <SiteSection
          className={`${styles.newsArticlePage} col-12 col-xl-9 mx-auto`}
          title={article.title}
          titleId="news-title"
          ariaLabelledBy="news-title"
        >
          <NewsBody blocks={article.blocks} />
          <time className={styles.newsArticleDate} dateTime={article.date}>{article.date}</time>
        </SiteSection>
      </section>
    </SiteLayout>
  );
}
