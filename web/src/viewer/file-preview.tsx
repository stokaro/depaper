import { Boundary } from '../parts/boundary.tsx';
import { useLanguage } from '../text/language.tsx';
import { type FileOf, UnreadableFile } from './file.ts';
import { FileFailure } from './file-message.tsx';
import { FileView } from './file-view.tsx';
import { usePasswordMemory } from './passwords.ts';
import styles from './viewer.module.css';

/**
 * The file of a document, large, with controls. It fills its place. The words are marked in the file from the
 * start, for example the ones for which the list was filtered.
 */
export function FilePreview({ document: file, words = [] }: { document: FileOf; words?: string[] }) {
  const { text } = useLanguage();
  usePasswordMemory(file.id);
  // Another kind of file, for example after the archive file was made, is shown from the start.
  const version = `${file.id} ${file.mime_type} ${file.archived_file_name}`;
  return (
    <section className={styles.viewer} aria-label={text('section-preview')}>
      <Boundary
        key={version}
        fallback={
          <div className={styles.message}>
            <FileFailure id={file.id} error={new UnreadableFile()} onRetry={() => {}} />
          </div>
        }
      >
        <FileView file={file} words={words} isSmall={false} />
      </Boundary>
    </section>
  );
}
