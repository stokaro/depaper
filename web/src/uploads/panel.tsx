import { memo, useSyncExternalStore } from 'react';
import { ProgressBar } from 'react-aria-components';
import { Link } from 'react-router';
import { pageAddress } from '../address.ts';
import { ActionButton, IconButton } from '../parts/button.tsx';
import { useFocusStays } from '../parts/focus.ts';
import { AlarmIcon, CheckIcon, CrossIcon, DownIcon } from '../parts/start-icons.tsx';
import { UserText } from '../parts/user-text.tsx';
import { useApp } from '../start/app.tsx';
import type { MessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import styles from './panel.module.css';
import { isFinished, type Step, type Upload } from './store.ts';
import { keptLines, outcomeText, workText } from './text.ts';

const stepTexts = {
  queued: 'upload-step-queued',
  sending: 'upload-step-sending',
  interrupted: 'upload-step-interrupted',
  waiting: 'upload-step-waiting',
  'handed-over': 'upload-step-handed-over',
  done: 'upload-step-done',
  failed: 'upload-step-failed',
} as const satisfies Record<Exclude<Step, 'working'>, MessageId>;

/** The transfer is the first fifth of the way, and the work of the server is the rest. */
const progressOf = ({ sent, progress }: Upload) => sent * 20 + (progress?.part ?? 0) * 80;

/** One of a thousand files changes at a time. Without `memo`, the page would draw all of them again. */
const Entry = memo(function Entry({ upload }: { upload: Upload }) {
  const language = useLanguage();
  const { text } = language;
  const { uploads } = useApp();
  const { id, name, step, outcome, canRepeat } = upload;
  const hasFailed = step === 'failed';
  const isUnclear = step === 'working' && !upload.progress;
  const document = outcome?.document;
  const more = outcome && outcomeText(language, outcome);
  const missing = outcome?.kind === 'imported' && outcome.missing;
  const kept = outcome?.kind === 'imported' && outcome.kept;
  return (
    <li className={styles.entry}>
      <UserText>{name}</UserText>
      {isFinished(upload) ? (
        <IconButton
          label={text('upload-remove', { name })}
          icon={<CrossIcon />}
          onPress={() => uploads.dismiss(id)}
        />
      ) : (
        <span />
      )}
      <div className={styles.state}>
        <p className={hasFailed ? styles.failed : styles.step}>
          {hasFailed && <AlarmIcon />}
          {step === 'done' && <CheckIcon />}
          {step === 'working' ? workText(language, upload) : text(stepTexts[step])}
        </p>
        {!isFinished(upload) && (
          // Without the live connection, nobody knows how far the server is. The bar then only moves.
          <ProgressBar
            aria-label={text('upload-progress-of', { name })}
            value={progressOf(upload)}
            isIndeterminate={isUnclear}
            className={styles.bar ?? ''}
          >
            {({ percentage }) => (
              <div
                className={isUnclear ? styles.working : styles.filled}
                style={{ width: `${percentage ?? 100}%` }}
              />
            )}
          </ProgressBar>
        )}
        {more && (
          // The reason can come from the server, in another language than the page.
          <p className={styles.reason}>
            <bdi>{more}</bdi>
          </p>
        )}
        {missing && missing.length > 0 && (
          <details className={styles.missing}>
            <summary>{text('upload-missing')}</summary>
            <ul>
              {missing.map((part) => (
                <li key={part}>
                  <bdi>{part}</bdi>
                </li>
              ))}
            </ul>
          </details>
        )}
        {kept && (
          <details className={styles.missing}>
            <summary>{text('kept-title')}</summary>
            <ul>
              {keptLines(language, kept).map((line) => (
                <li key={line}>{line}</li>
              ))}
            </ul>
          </details>
        )}
        {outcome?.originalScan !== undefined && (
          <a href={pageAddress(`api/tasks/${outcome.originalScan}/original/`)}>
            {text('task-scan-download')}
          </a>
        )}
        {document && (
          <Link to={`/documents/${document.id}/details`}>
            {document.title ? <bdi>{document.title}</bdi> : text('untitled', { id: String(document.id) })}
          </Link>
        )}
        {canRepeat && <ActionButton onPress={() => uploads.repeat(id)}>{text('upload-repeat')}</ActionButton>}
      </div>
    </li>
  );
});

/** The files that were added, in the corner of every page. The button in the bar at the top opens it again. */
export function UploadPanel({ onClose }: { onClose: () => void }) {
  const { text } = useLanguage();
  const { uploads } = useApp();
  const list = useSyncExternalStore(uploads.subscribe, uploads.current);
  const focus = useFocusStays();
  const count = (test: (upload: Upload) => boolean) => list.filter(test).length;
  const failed = count(({ step }) => step === 'failed');
  const summary = text('uploads-summary', {
    open: count((upload) => !isFinished(upload)),
    failed,
    done: count(isFinished) - failed,
  });
  return (
    <section {...focus} id="upload-panel" className={styles.panel} aria-label={text('uploads')}>
      <header className={styles.header}>
        <h2>{text('uploads')}</h2>
        <IconButton label={text('uploads-fold')} icon={<DownIcon />} onPress={onClose} />
        <p role="status">{summary}</p>
      </header>
      <ul className={styles.list}>
        {list.map((upload) => (
          <Entry key={upload.id} upload={upload} />
        ))}
      </ul>
      {list.filter(isFinished).length > 1 && (
        <footer className={styles.footer}>
          <ActionButton onPress={() => uploads.dismiss()}>{text('uploads-remove-all')}</ActionButton>
        </footer>
      )}
    </section>
  );
}
