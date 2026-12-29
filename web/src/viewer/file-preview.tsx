import { useRef, useState } from 'react';
import { Boundary } from '../parts/boundary.tsx';
import { useLanguage } from '../text/language.tsx';
import { type FileOf, fileOf, keyOf, numberOf, type Place, UnreadableFile } from './file.ts';
import { FileFailure } from './file-message.tsx';
import { FileView } from './file-view.tsx';
import { usePasswordMemory } from './passwords.ts';
import styles from './viewer.module.css';

/**
 * The file of a document, large, with controls. It fills its place. The words are marked in the file from the
 * start, for example the ones for which the list was filtered.
 */
export function FilePreview({
  document,
  words = [],
  isPaused = false,
}: {
  document: FileOf;
  words?: string[];
  isPaused?: boolean;
}) {
  const { text } = useLanguage();
  const file = fileOf(document);
  usePasswordMemory(numberOf(file));
  const place = useRef<Place>({ id: file.id, page: 1 });
  // On a phone a user can open the preview tab after losing access.
  const [started, setStarted] = useState(!isPaused);
  if (!started && !isPaused) setStarted(true);
  if (!started) return null;
  return (
    <section className={styles.viewer} aria-label={text('section-preview')} inert={isPaused}>
      <Boundary
        // Nothing of the old version stays but the number of the page.
        key={keyOf(file)}
        fallback={
          <div className={styles.message}>
            <FileFailure file={file} error={new UnreadableFile()} onRetry={() => {}} />
          </div>
        }
      >
        <FileView file={file} words={words} isSmall={false} place={place} isPaused={isPaused} />
      </Boundary>
    </section>
  );
}
