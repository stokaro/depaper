import { Boundary } from '../parts/boundary.tsx';
import { useLanguage } from '../text/language.tsx';
import { type FileOf, fileOf, keyOf, numberOf, UnreadableFile } from './file.ts';
import { FileFailure } from './file-message.tsx';
import { FileView } from './file-view.tsx';
import { usePasswordMemory } from './passwords.ts';
import styles from './viewer.module.css';

/**
 * The file of a document, large, with controls. It fills its place. The words are marked in the file from the
 * start, for example the ones for which the list was filtered.
 */
export function FilePreview({ document, words = [] }: { document: FileOf; words?: string[] }) {
  const { text } = useLanguage();
  const file = fileOf(document);
  usePasswordMemory(numberOf(file));
  return (
    <section className={styles.viewer} aria-label={text('section-preview')}>
      <Boundary
        // A new version is shown from the start.
        key={keyOf(file)}
        fallback={
          <div className={styles.message}>
            <FileFailure file={file} error={new UnreadableFile()} onRetry={() => {}} />
          </div>
        }
      >
        <FileView file={file} words={words} isSmall={false} />
      </Boundary>
    </section>
  );
}
