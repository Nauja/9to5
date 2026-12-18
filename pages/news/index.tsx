import type { GetStaticProps } from 'next';
import Head from 'next/head';
import { SiteLayout } from '../../src/SiteLayout';
import { SiteSection } from '../../src/SiteSection';
import { NewsBody } from '../../src/NewsBody';
import { readNews, type NewsItem } from '../../src/news';
import styles from '../../styles/Home.module.css';

const base = process.env.NEXT_PUBLIC_BASE_PATH ?? '';

type NewsPageProps = { news: NewsItem[]; builtAt: string };

export const getStaticProps: GetStaticProps<NewsPageProps> = async () => ({
  props: { news: readNews(), builtAt: new Date().toISOString() },
});

export default function NewsPage({ news, builtAt }: NewsPageProps) {
  return (
    <SiteLayout page="news" builtAt={builtAt}>
      <Head>
        <title>News · 9to5</title>
        <meta name="description" content="News and updates from the 9to5 language and tools." />
      </Head>
      <section className={styles.newsArchive} aria-label="News articles">
        <div className={`${styles.newsArchiveList} row justify-content-center`}>
          {news.map((item) => (
            <SiteSection
              id={item.slug}
              key={item.slug}
              className={`${styles.newsArticle} col-12 col-xl-9`}
              title={item.title}
              titleId={`news-title-${item.slug}`}
              ariaLabelledBy={`news-title-${item.slug}`}
            >
              {(heading) => (
                <>
                  <header className={styles.newsArticleHeader}>
                    <a className={styles.newsArticleLink} href={`${base}/${item.path}/`}>
                      {heading}
                    </a>
                  </header>
                  <NewsBody blocks={item.blocks} />
                  <time className={styles.newsArticleDate} dateTime={item.date}>{item.date}</time>
                </>
              )}
            </SiteSection>
          ))}
        </div>
      </section>
    </SiteLayout>
  );
}
