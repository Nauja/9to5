import { SourceBox } from './SourceBox';
import type { NewsContentBlock } from './news';
import { MarkdownContent } from './docs/MarkdownContent';
import styles from '../styles/Home.module.css';

export function NewsBody({ blocks }: { blocks: NewsContentBlock[] }) {
  return (
    <div className={styles.newsArticleBody}>
      {blocks.map((block, index) => block.kind === 'markdown' ? (
        <div key={`markdown-${index}`}>
          <MarkdownContent markdown={block.markdown} slug={block.slug} />
        </div>
      ) : (
        <SourceBox key={`source-${index}`} title={block.title} className={styles.newsSourceBox} language="text">
          <pre className={styles.usageCode}>{block.code}</pre>
        </SourceBox>
      ))}
    </div>
  );
}
