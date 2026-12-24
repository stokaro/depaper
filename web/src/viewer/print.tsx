import { useEffect, useRef, useState } from 'react';
import { RequestError } from '../api/failure.ts';
import { notify } from '../notices/store.ts';
import { ActionButton, IconButton } from '../parts/button.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { CrossIcon, PrintIcon } from '../parts/icons.tsx';
import { useFailureText } from '../parts/message.tsx';
import { useLanguage } from '../text/language.tsx';
import {
  ChangedFile,
  displayOf,
  type FileOf,
  fileOf,
  numberOf,
  reasonOfFailure,
  TextTooLong,
} from './file.ts';
import type { PasswordForm } from './password-form.tsx';
import { usePasswordMemory } from './passwords.ts';
import type { Question } from './print-file.ts';
import styles from './viewer.module.css';

/**
 * Sends the file that the preview shows to the print dialog, without another tab. Another press stops it. A
 * file without a preview has no button, because no browser can print it. A list has many of them, so there
 * each one has the title of its document in its name: `isInList`.
 */
export function PrintButton({ document, isInList = false }: { document: FileOf; isInList?: boolean }) {
  const { text } = useLanguage();
  const failureText = useFailureText();
  const file = fileOf(document);
  const title = file.title || text('untitled', { id: file.id });
  const work = useRef<AbortController>(undefined);
  const [isBusy, setBusy] = useState(false);
  const [place, setPlace] = useState<{ page: number; pages: number }>();
  const [asked, setAsked] = useState<{ question: Question; Form: typeof PasswordForm }>();
  usePasswordMemory(numberOf(file));
  // Who leaves the document does not wait for its pages.
  useEffect(() => () => work.current?.abort(), []);
  if (displayOf(file) === 'none') return null;

  const reasonText = (error: unknown) => {
    if (error instanceof TextTooLong) return text('print-long');
    if (error instanceof RequestError) {
      return error.kind === 'missing' ? text('preview-missing') : failureText(error);
    }
    return text('preview-failed');
  };
  const stop = () => {
    work.current?.abort();
    work.current = undefined;
    setBusy(false);
    setPlace(undefined);
    setAsked(undefined);
  };
  const print = async () => {
    const controller = new AbortController();
    work.current = controller;
    const isCurrent = () => work.current === controller && !controller.signal.aborted;
    setBusy(true);
    try {
      const [{ printFile }, { PasswordForm: Form }] = await Promise.all([
        import('./print-file.ts'),
        import('./password-form.tsx'),
      ]);
      await printFile(file, {
        onQuestion: (question) => isCurrent() && setAsked(question && { question, Form }),
        onPage: (page, pages) => isCurrent() && setPlace({ page, pages }),
        signal: controller.signal,
      });
    } catch (error) {
      if (!isCurrent()) return;
      if (error instanceof ChangedFile) {
        notify({ kind: 'alarm', text: text('print-changed', { title }) });
        return stop();
      }
      const isKnown = error instanceof RequestError || error instanceof TextTooLong;
      const reason = isKnown ? error : await reasonOfFailure(file);
      if (!isCurrent()) return;
      notify({ kind: 'alarm', text: text('print-failed', { title }), details: reasonText(reason) });
    }
    if (isCurrent()) stop();
  };

  return (
    <div className={styles.print}>
      <IconButton
        label={
          isInList && !isBusy ? text('print-document', { title }) : text(isBusy ? 'print-stop' : 'print')
        }
        icon={isBusy ? <CrossIcon /> : <PrintIcon />}
        onPress={isBusy ? stop : print}
      />
      {/* A screen reader hears once that something happens, and not each page. */}
      <span className={styles.unseen} role="status">
        {isBusy ? text('print-prepares') : ''}
      </span>
      {place && (
        <span className={styles.progress} aria-hidden="true">
          {text('print-page', place)}
        </span>
      )}
      <Dialog
        title={text('print')}
        isOpen={!!asked}
        onClose={stop}
        actions={<ActionButton onPress={stop}>{text('print-stop')}</ActionButton>}
      >
        {asked && <asked.Form question={asked.question} onAnswer={asked.question.answer} />}
      </Dialog>
    </div>
  );
}
