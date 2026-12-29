import { useEffect, useRef, useState } from 'react';
import { Boundary } from '../parts/boundary.tsx';
import { useLanguage } from '../text/language.tsx';
import { type FileOf, fileOf, keyOf, numberOf, type Place, previewMark, UnreadableFile } from './file.ts';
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
  loadedAt,
  words = [],
  isPaused = false,
}: {
  document: FileOf;
  loadedAt: number;
  words?: string[];
  isPaused?: boolean;
}) {
  const { text } = useLanguage();
  const file = fileOf(document);
  usePasswordMemory(numberOf(file));
  const place = useRef<Place>({ id: file.id, page: 1 });
  // Rebuilding an archive changes neither the version ID nor the original checksum.
  // Only a new content mark should replace the pages and reset the viewer.
  const { id, version, hasArchive } = file;
  const last = useRef<{ key: string; mark: string } | null>(null);
  const [revision, setRevision] = useState(0);
  const key = keyOf(file);
  useEffect(() => {
    if (!hasArchive || isPaused || !loadedAt) return;
    const stop = new AbortController();
    const before = last.current;
    // The browser's own PDF viewer does not expose response headers. For that
    // viewer the first HEAD also establishes the initial mark.
    previewMark({ id, version }, stop.signal).then(
      (mark) => {
        if (!mark || stop.signal.aborted || before !== last.current) return;
        last.current = { key, mark };
        if (before?.key === key && before.mark !== mark) setRevision((n) => n + 1);
      },
      () => {
        // Keep the current pages across an outage and check on the next document refresh.
      },
    );
    return () => stop.abort();
  }, [hasArchive, isPaused, id, key, version, loadedAt]);
  if (hasArchive)
    file.onMark = (mark) => {
      last.current = { key, mark };
    };
  // On a phone a user can open the preview tab after losing access.
  const [started, setStarted] = useState(!isPaused);
  if (!started && !isPaused) setStarted(true);
  if (!started) return null;
  return (
    <section className={styles.viewer} aria-label={text('section-preview')} inert={isPaused}>
      <Boundary
        // Nothing of the old version stays but the number of the page.
        key={`${key} ${revision}`}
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
