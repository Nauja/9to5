import { SourceBox } from './SourceBox';
import type { NewsContentBlock } from './news';
import styles from '../styles/Home.module.css';

export function NewsBody({ blocks }: { blocks: NewsContentBlock[] }) {
  return (
    <div className={styles.newsArticleBody}>
      {blocks.map((block, index) => block.kind === 'markdown' ? (
        <div
          key={`markdown-${index}`}
          dangerouslySetInnerHTML={{ __html: block.html }}
        />
      ) : (
        <SourceBox key={`source-${index}`} title={block.title} className={styles.newsSourceBox}>
          <pre className={styles.usageCode}>{block.code}</pre>
        </SourceBox>
      ))}
    </div>
  );
}
