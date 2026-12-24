import { useQuery } from '@tanstack/react-query';
import { Fragment, useEffect, useRef, useState } from 'react';
import { RequestError } from '../api/failure.ts';
import { LaterPart } from '../parts/later-part.tsx';
import { usePreference } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import {
  displayOf,
  type FileOf,
  fetchFile,
  previewAddress,
  previewWithWords,
  reasonOfFailure,
  UnreadableFile,
} from './file.ts';
import { CutText, FileFailure, NoPreview, Waiting } from './file-message.tsx';
import { readText } from './read-text.ts';
import styles from './viewer.module.css';
import { splitAtWords } from './words.ts';

// PDF.js is large and only needed when pages are visible.
const loadPdfViewer = async () => (await import('./pdf-viewer.tsx')).default;

interface Props {
  file: FileOf;
  words: string[];
  /** Without controls, for a small window beside something else. */
  isSmall: boolean;
}

/** A file does not change while it is visible, so nothing asks for it again. */
const once = { staleTime: 'static', gcTime: 0 } as const;

/** Chooses how a file is shown, and loads only what this file needs. */
export function FileView({ file, words, isSmall }: Props) {
  const { text } = useLanguage();
  const wantsNative = usePreference('document_details.native_pdf_viewer');
  switch (displayOf(file)) {
    case 'pages':
      // Phones have no viewer that could stand in a page.
      return wantsNative && !isSmall && navigator.pdfViewerEnabled !== false ? (
        <div className={styles.desk}>
          <iframe className={styles.native} src={previewWithWords(file.id, words)} title={text('viewer')} />
        </div>
      ) : (
        <Pages file={file} words={words} isSmall={isSmall} />
      );
    case 'tiff':
      return <TiffFile file={file} words={words} isSmall={isSmall} />;
    case 'picture':
      return <Picture file={file} isSmall={isSmall} />;
    case 'text':
      return <PlainText file={file} words={words} isSmall={isSmall} />;
    case 'none':
      return (
        <Notice>
          <NoPreview id={file.id} />
        </Notice>
      );
  }
}

const Notice = ({ children }: { children: React.ReactNode }) => (
  <div className={styles.desk}>
    <div className={styles.message}>{children}</div>
  </div>
);

const Arriving = ({ id }: { id: number }) => (
  <div className={styles.desk}>
    <Waiting id={id} />
  </div>
);

const Pages = ({ file: { id }, ...props }: Props & { content?: Uint8Array<ArrayBuffer> }) => (
  <LaterPart
    key={id}
    load={loadPdfViewer}
    id={id}
    {...props}
    waiting={<Arriving id={id} />}
    failedClass={styles.message}
  />
);

function TiffFile(props: Props) {
  const { id } = props.file;
  const pdf = useQuery({
    queryKey: ['file', id, 'tiff'],
    queryFn: async ({ signal }) => {
      const [file, { pdfFromTiff }] = await Promise.all([
        fetchFile(id, signal).then((response) => response.arrayBuffer()),
        import('./tiff.ts'),
      ]);
      return pdfFromTiff(new Uint8Array(file));
    },
    ...once,
  });
  if (pdf.data) return <Pages {...props} content={pdf.data} />;
  if (!pdf.error) return <Arriving id={id} />;
  if (pdf.error instanceof RequestError) {
    return (
      <Notice>
        <FileFailure id={id} error={pdf.error} onRetry={() => pdf.refetch()} />
      </Notice>
    );
  }
  // A rare form of TIFF. Safari can perhaps show it.
  return <Picture {...props} />;
}

function Picture({ file: { id, title }, isSmall }: Pick<Props, 'file' | 'isSmall'>) {
  const { text } = useLanguage();
  const [attempt, setAttempt] = useState(0);
  const [isShown, setShown] = useState(false);
  const [error, setError] = useState<Error>();
  if (error) {
    const retry = () => {
      setError(undefined);
      setAttempt(attempt + 1);
    };
    return (
      <Notice>
        {error instanceof UnreadableFile ? (
          <NoPreview id={id} />
        ) : (
          <FileFailure id={id} error={error} onRetry={retry} />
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
          src={previewAddress(id)}
          alt={title || text('untitled', { id })}
          onLoad={() => setShown(true)}
          onError={async () => setError(await reasonOfFailure(id))}
        />
      </Scroller>
      {!isShown && <Waiting id={id} />}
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

function PlainText({ file: { id }, words, isSmall }: Props) {
  const area = useRef<HTMLPreElement>(null);
  const limit = isSmall ? longest.window : longest.page;
  const answer = useQuery({
    queryKey: ['file', id, 'text', limit],
    queryFn: ({ signal }) => readText(id, limit, signal),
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
        <FileFailure id={id} error={answer.error} onRetry={() => answer.refetch()} />
      </Notice>
    );
  }
  if (!answer.data) return <Arriving id={id} />;
  return (
    <>
      {answer.data.isCut && !isSmall && (
        <div className={styles.message}>
          <CutText id={id} />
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
