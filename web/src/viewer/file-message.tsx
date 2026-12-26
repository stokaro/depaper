import { useEffect, useEffectEvent, useState } from 'react';
import { canPass, RequestError } from '../api/failure.ts';
import { setFailing, subscribeToBack } from '../api/server-state.ts';
import { ActionButton } from '../parts/button.tsx';
import { LockIcon } from '../parts/icons.tsx';
import { Failure, Message } from '../parts/message.tsx';
import { usePreference } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { downloadAddress, type StoredFile, thumbnailAddress } from './file.ts';
import styles from './viewer.module.css';

function DownloadLink({ file }: { file: StoredFile }) {
  const { text } = useLanguage();
  return (
    <a href={downloadAddress(file)} download>
      {text('preview-download')}
    </a>
  );
}

/** Stands in the place of a file that no browser may or can show. */
export function NoPreview({ file }: { file: StoredFile }) {
  const { text } = useLanguage();
  return (
    <Message kind="info" actions={<DownloadLink file={file} />}>
      <p>{text('preview-none')}</p>
    </Message>
  );
}

/** Says that only the first part of a long text is visible. */
export function CutText({ file }: { file: StoredFile }) {
  const { text } = useLanguage();
  return (
    <Message kind="info" actions={<DownloadLink file={file} />}>
      <p>{text('preview-cut')}</p>
    </Message>
  );
}

interface FileFailureProps {
  file: StoredFile;
  /** A RequestError if the file did not arrive. Otherwise the file is the problem. */
  error: Error;
  /** Some pages are visible. */
  isPartly?: boolean;
  onRetry: () => void;
}

/**
 * Milliseconds between two attempts without the user. A server can answer everything else and still not send
 * the file. Without a pause, the page would then ask for it again and again.
 */
const pause = 10_000;
let nextAttempt = 0;

/** Says why a file is not visible. If the server was away, the file comes back by itself. */
export function FileFailure({ file, error, isPartly, onRetry }: FileFailureProps) {
  const { text } = useLanguage();
  const kind = error instanceof RequestError ? error.kind : undefined;
  const isWaiting = canPass(error) || kind === 'signed-out';
  const again = useEffectEvent(onRetry);
  useEffect(() => {
    if (!isWaiting) return;
    // The page hears of the failure later than the clock. The message about it is already here.
    const own = {};
    setFailing(own, 'quiet');
    let timer: ReturnType<typeof setTimeout> | undefined;
    const stop = subscribeToBack(() => {
      clearTimeout(timer);
      const rest = Math.max(nextAttempt - Date.now(), 0);
      timer = setTimeout(() => {
        nextAttempt = Date.now() + pause;
        again();
      }, rest);
    });
    return () => {
      setFailing(own);
      stop();
      clearTimeout(timer);
    };
  }, [isWaiting]);
  if (kind === 'missing') {
    return (
      <Message kind="alarm" actions={<ActionButton onPress={onRetry}>{text('try-again')}</ActionButton>}>
        <p>{text('preview-missing')}</p>
      </Message>
    );
  }
  if (kind) return <Failure error={error} onRetry={onRetry} />;
  return (
    <Message kind="alarm" actions={<DownloadLink file={file} />}>
      <p>{text(isPartly ? 'preview-partly' : 'preview-failed')}</p>
    </Message>
  );
}

/** While a file is on its way, its thumbnail stands in its place. */
export function Waiting({ file }: { file: StoredFile }) {
  const { text } = useLanguage();
  const hasThumbnail = usePreference('document_editing.overlay_thumbnail');
  const zoom = usePreference('document_details.pdf_viewer_zoom_setting');
  const [isMissing, setMissing] = useState(false);
  return (
    <div className={styles.waiting}>
      {hasThumbnail && !isMissing && (
        <img
          className={`${styles.thumbnail} ${zoom === 'page-fit' ? styles.whole : ''}`}
          src={thumbnailAddress(file)}
          alt=""
          onError={() => setMissing(true)}
        />
      )}
      <p className={styles.sign} role="status">
        {text('loading')}
      </p>
    </div>
  );
}

/** A protected file in a window that is too small for a question. */
export function Locked() {
  const { text } = useLanguage();
  return (
    <p className={styles.locked}>
      <LockIcon />
      {text('file-protected')}
    </p>
  );
}
