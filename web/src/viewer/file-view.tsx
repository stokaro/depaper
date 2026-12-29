import { useQuery } from '@tanstack/react-query';
import { Fragment, type RefObject, useEffect, useRef, useState } from 'react';
import { RequestError } from '../api/failure.ts';
import { LaterPart } from '../parts/later-part.tsx';
import { usePreference } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import {
  displayOf,
  fetchFile,
  numberOf,
  type Place,
  previewAddress,
  previewWithWords,
  reasonOfFailure,
  type ShownFile,
  type StoredFile,
  UnreadableFile,
} from './file.ts';
import { CutText, FileFailure, NoPreview, Waiting } from './file-message.tsx';
import { readText } from './read-text.ts';
import styles from './viewer.module.css';
import { splitAtWords } from './words.ts';

// PDF.js is large and only needed when pages are visible.
const loadPdfViewer = async () => (await import('./pdf-viewer.tsx')).default;

interface Props {
  file: ShownFile;
  words: string[];
  /** Without controls, for a small window beside something else. */
  isSmall: boolean;
  /** Keep what is visible, but do not load other pages after a loss of access. */
  isPaused?: boolean;
  /** Only files with pages have one. */
  place?: RefObject<Place>;
}

/** Another file gets another key, so nothing asks for the same one again. */
const once = { staleTime: 'static', gcTime: 0 } as const;

/** Chooses how a file is shown, and loads only what this file needs. */
export function FileView({ file, words, isSmall, place, isPaused = false }: Props) {
  const { text } = useLanguage();
  const wantsNative = usePreference('document_details.native_pdf_viewer');
  switch (displayOf(file)) {
    case 'pages':
      // Phones have no viewer that could stand in a page.
      return wantsNative && !isSmall && navigator.pdfViewerEnabled !== false ? (
        <div className={styles.desk}>
          {/* Only the browser controls requests inside this frame. */}
          {!isPaused && (
            <iframe className={styles.native} src={previewWithWords(file, words)} title={text('viewer')} />
          )}
        </div>
      ) : (
        <Pages file={file} words={words} isSmall={isSmall} place={place} isPaused={isPaused} />
      );
    case 'tiff':
      return <TiffFile file={file} words={words} isSmall={isSmall} place={place} isPaused={isPaused} />;
    case 'picture':
      return <Picture file={file} isSmall={isSmall} isPaused={isPaused} />;
    case 'text':
      return <PlainText file={file} words={words} isSmall={isSmall} isPaused={isPaused} />;
    case 'none':
      return (
        <Notice>
          <NoPreview file={file} />
        </Notice>
      );
  }
}

const Notice = ({ children }: { children: React.ReactNode }) => (
  <div className={styles.desk}>
    <div className={styles.message}>{children}</div>
  </div>
);

const Arriving = ({ file }: { file: StoredFile }) => (
  <div className={styles.desk}>
    <Waiting file={file} />
  </div>
);

const Pages = ({ file, ...props }: Props & { content?: Uint8Array<ArrayBuffer> }) => (
  <LaterPart
    key={numberOf(file)}
    load={loadPdfViewer}
    file={file}
    {...props}
    waiting={<Arriving file={file} />}
    failedClass={styles.message}
  />
);

function TiffFile(props: Props) {
  const { file } = props;
  const pdf = useQuery({
    queryKey: ['file', numberOf(file), 'tiff'],
    enabled: !props.isPaused,
    queryFn: async ({ signal }) => {
      const [content, { pdfFromTiff }] = await Promise.all([
        fetchFile(file, signal).then((response) => response.arrayBuffer()),
        import('./tiff.ts'),
      ]);
      return pdfFromTiff(new Uint8Array(content));
    },
    ...once,
  });
  if (pdf.data) return <Pages {...props} content={pdf.data} />;
  if (!pdf.error) return <Arriving file={file} />;
  if (pdf.error instanceof RequestError) {
    return (
      <Notice>
        <FileFailure file={file} error={pdf.error} onRetry={() => pdf.refetch()} />
      </Notice>
    );
  }
  // A rare form of TIFF. Safari can perhaps show it.
  return <Picture {...props} />;
}

function Picture({ file, isSmall, isPaused }: Pick<Props, 'file' | 'isSmall' | 'isPaused'>) {
  const { text } = useLanguage();
  const [attempt, setAttempt] = useState(0);
  const [isShown, setShown] = useState(false);
  const [error, setError] = useState<Error>();
  const [missed, setMissed] = useState(false);
  if (isPaused && !isShown) return null;
  if (!isPaused && missed) {
    setMissed(false);
    setAttempt(attempt + 1);
  }
  if (error) {
    const retry = () => {
      setError(undefined);
      setAttempt(attempt + 1);
    };
    return (
      <Notice>
        {error instanceof UnreadableFile ? (
          <NoPreview file={file} />
        ) : (
          <FileFailure file={file} error={error} onRetry={retry} />
        )}
      </Notice>
    );
  }
  return (
    <div className={styles.desk}>
      <Scroller isSmall={isSmall}>
        <img
          key={attempt}
          className={styles.picture}
          src={previewAddress(file)}
          alt={file.title || text('untitled', { id: file.id })}
          onLoad={() => setShown(true)}
          onError={async () => {
            if (isPaused) setMissed(true);
            else setError(await reasonOfFailure(file));
          }}
        />
      </Scroller>
      {!isShown && <Waiting file={file} />}
    </div>
  );
}

/** The keyboard must reach an area that scrolls. The small window belongs to a control that has the focus. */
function Scroller({ isSmall, children }: { isSmall: boolean; children: React.ReactNode }) {
  const { text } = useLanguage();
  return (
    // biome-ignore lint/a11y/useSemanticElements: a fieldset is for a form
    <div
      className={styles.scroller}
      role="group"
      aria-label={text('viewer')}
      {...(!isSmall && { tabIndex: 0 })}
    >
      {children}
    </div>
  );
}

/** Bytes of a text that are shown at most. A browser gets slow with much more. */
const longest = { page: 1_000_000, window: 20_000 };

function PlainText({ file, words, isSmall, isPaused }: Props) {
  const area = useRef<HTMLPreElement>(null);
  const limit = isSmall ? longest.window : longest.page;
  const answer = useQuery({
    queryKey: ['file', numberOf(file), 'text', limit],
    enabled: !isPaused,
    queryFn: ({ signal }) => readText(file, limit, signal),
    ...once,
  });
  const content = answer.data?.content;
  const wordList = words.join('\n');
  useEffect(() => {
    if (content === undefined || !wordList) return;
    const mark = area.current?.querySelector('mark');
    const scroller = area.current?.parentElement;
    if (mark && scroller) scroller.scrollTop = mark.offsetTop - scroller.clientHeight / 3;
  }, [content, wordList]);

  if (answer.error) {
    return (
      <Notice>
        <FileFailure file={file} error={answer.error} onRetry={() => answer.refetch()} />
      </Notice>
    );
  }
  if (!answer.data) return <Arriving file={file} />;
  return (
    <>
      {answer.data.isCut && !isSmall && (
        <div className={styles.message}>
          <CutText file={file} />
        </div>
      )}
      <div className={styles.desk}>
        <Scroller isSmall={isSmall}>
          <pre ref={area} className={styles.text}>
            {splitAtWords(answer.data.content, words).map(({ part, isFound, start }) =>
              isFound ? <mark key={start}>{part}</mark> : <Fragment key={start}>{part}</Fragment>,
            )}
          </pre>
        </Scroller>
      </div>
    </>
  );
}
