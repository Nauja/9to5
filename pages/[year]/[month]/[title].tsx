import type { GetStaticPaths, GetStaticProps } from 'next';
import Head from 'next/head';
import { SiteLayout } from '../../../src/SiteLayout';
import { SiteSection } from '../../../src/SiteSection';
import { readNews, type NewsItem } from '../../../src/news';
import styles from '../../../styles/Home.module.css';

const base = process.env.NEXT_PUBLIC_BASE_PATH ?? '';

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
        <meta name="description" content={article.summary} />
      </Head>
      <section className={styles.newsArchive} aria-labelledby="news-title">
        <p className={styles.newsBackLink}><a href={`${base}/news/`}>← All News</a></p>
        <SiteSection
          as="article"
          className={styles.newsArticlePage}
          title={article.title}
          titleId="news-title"
          ariaLabelledBy="news-title"
        >
          <header className={styles.newsArticleHeader}>
            <time dateTime={article.date}>{article.date}</time>
            <p>{article.summary}</p>
          </header>
          <div
            className={styles.newsArticleBody}
            dangerouslySetInnerHTML={{ __html: article.html }}
          />
        </SiteSection>
      </section>
    </SiteLayout>
  );
}
