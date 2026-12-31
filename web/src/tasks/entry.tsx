import { memo, type ReactNode, useId } from 'react';
import { Link } from 'react-router';
import { pageAddress } from '../address.ts';
import type { OlderCopy } from '../api/queries.ts';
import { may } from '../pages/table.ts';
import { IconButton } from '../parts/button.tsx';
import { LooseCheck } from '../parts/check-field.tsx';
import { AlarmIcon, CheckIcon, CrossIcon, DownIcon, UpIcon } from '../parts/icons.tsx';
import { useNarrow } from '../parts/media.ts';
import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import styles from './entry.module.css';
import type { Task } from './requests.ts';
import { canGo, factsOf, formatted, hasFailed } from './task.ts';
import { operationText, sourceText, statusText, typeText } from './words.ts';

export interface EntryActions {
  /** Missing without the right to dismiss. `isPointed` says that the place of the pointer has chosen the entry. */
  onDismiss: ((task: Task, isPointed: boolean) => void) | undefined;
  onChoose: (id: number, isChosen: boolean) => void;
  onOpen: (id: number, isOpen: boolean) => void;
}

/** One task. The page asks every few seconds, and only an entry with news draws again. */
export const Entry = memo(function Entry({
  task,
  isChosen,
  isOpen,
  olderCopy,
  number,
  onDismiss,
  onChoose,
  onOpen,
}: EntryActions & {
  task: Task;
  isChosen: boolean;
  isOpen: boolean;
  /** The document that had the file of this import before. */
  olderCopy: OlderCopy | undefined;
  /** Only if another entry has the same name and time. */
  number: number | undefined;
}) {
  const language = useLanguage();
  const { text } = language;
  const formats = useFormats();
  const myself = useMyself();
  const isPhone = useNarrow('phone');
  const id = useId();
  const facts = factsOf(task, olderCopy);
  const { file, operation, documents, message, missing, document, older } = facts;
  const type = typeText(language, task.task_type, task.task_type_display);
  const source = sourceText(language, task.trigger_source, task.trigger_source_display);
  const name = file ?? (operation ? operationText(language, operation) : type);
  const created = formats.time(task.date_created);
  const label = { name, time: created };
  const isDismissible = !!onDismiss && canGo(task);
  const isFailure = hasFailed(task);
  const skipped = task.task_type === 'consume_file' && task.result_data?.workflow_skipped === true;

  const state = (
    <p className={isFailure ? styles.failed : styles.state}>
      {isFailure && <AlarmIcon />}
      {task.status === 'success' && <CheckIcon />}
      {statusText(language, task.status, task.status_display)}
    </p>
  );
  // The server writes the message, and it can be in another language than the page.
  const result = message && (
    <p className={isOpen || skipped ? styles.message : styles.beginning}>
      <bdi>{message}</bdi>
    </p>
  );
  const seesDocuments = may(myself, 'view_document');
  const links = (
    <>
      {task.task_type === 'consume_file' && task.result_data?.scan_original === true && (
        <a href={pageAddress(`api/tasks/${task.id}/original/`)}>{text('task-scan-download')}</a>
      )}
      {document && seesDocuments && (
        <Link
          to={`/documents/${document.id}/details`}
          // Whoever opens the new document has seen the result.
          onClick={() => document.isNew && isDismissible && onDismiss(task, false)}
        >
          {text(document.isNew ? 'task-document' : 'task-subject')}
        </Link>
      )}
      {older && !older.isInTrash && seesDocuments && (
        <Link to={`/documents/${older.id}/details`}>{text('task-older')}</Link>
      )}
      {older?.isInTrash && seesDocuments && may(myself, 'delete_document') && (
        <Link to="/trash">{text('task-older-trash')}</Link>
      )}
    </>
  );
  return (
    <li className={styles.entry} data-task={task.id}>
      {/* Two files can have the same name. The group tells their buttons apart. */}
      {/* biome-ignore lint/a11y/useSemanticElements: a fieldset is for a form */}
      <div
        role="group"
        aria-label={number ? text('task-entry-number', { ...label, number }) : text('task-entry', label)}
        className={styles.line}
      >
        <div className={styles.choice}>
          {isDismissible && (
            <LooseCheck
              label={text('task-choose', { name })}
              value={isChosen}
              onChange={(next) => onChoose(task.id, next)}
            />
          )}
        </div>
        <div className={styles.name}>
          <span className={styles.title} dir="auto">
            {name}
          </span>
          <span className={styles.kind}>
            {/* An entry without a file has the type as its name already. */}
            {name !== type && <span>{type}</span>}
            <span>{source}</span>
            {documents !== undefined && <span>{text('document-count', { count: documents })}</span>}
          </span>
          <Marks isCopy={!!older} isDismissed={task.acknowledged} />
          {isPhone && state}
        </div>
        {!isPhone && <time className={styles.time}>{created}</time>}
        <div className={styles.result}>
          {!isPhone && state}
          {(!isPhone || isOpen || skipped) && result}
          {missing.length > 0 && <Missing parts={missing} />}
          <p className={styles.links}>{links}</p>
        </div>
        <div className={styles.actions}>
          <IconButton
            label={text('task-details', { name })}
            icon={isOpen ? <UpIcon /> : <DownIcon />}
            aria-expanded={isOpen}
            aria-controls={`${id}-details`}
            onPress={() => onOpen(task.id, !isOpen)}
          />
          {isDismissible && (
            <IconButton
              label={text('task-dismiss', { name })}
              icon={<CrossIcon />}
              onPress={({ pointerType }) => onDismiss(task, ['mouse', 'touch', 'pen'].includes(pointerType))}
            />
          )}
        </div>
        <div id={`${id}-details`} className={styles.details} hidden={!isOpen}>
          {isOpen && <Details task={task} />}
        </div>
      </div>
    </li>
  );
});

function Marks({ isCopy, isDismissed }: { isCopy: boolean; isDismissed: boolean }) {
  const { text } = useLanguage();
  if (!isCopy && !isDismissed) return null;
  return (
    <span className={styles.marks}>
      {isCopy && <span className={styles.mark}>{text('task-copy')}</span>}
      {isDismissed && <span className={styles.mark}>{text('task-dismissed')}</span>}
    </span>
  );
}

/** What the new document does not have from its file. Nobody would look for it, so it is not hidden. */
function Missing({ parts }: { parts: readonly string[] }) {
  const { text } = useLanguage();
  return (
    <div className={styles.missing}>
      <p>{text('upload-missing')}</p>
      <ul>
        {parts.map((part) => (
          <li key={part}>
            <bdi>{part}</bdi>
          </li>
        ))}
      </ul>
    </div>
  );
}

function Details({ task }: { task: Task }) {
  const { text } = useLanguage();
  const formats = useFormats();
  const time = (moment: string | null | undefined) => (moment ? formats.time(moment) : text('no-value'));
  const line = (title: string, content: ReactNode) => (
    <div>
      <dt>{title}</dt>
      <dd>{content}</dd>
    </div>
  );
  const data = (title: string, content: object | null) => {
    const lines = formatted(content);
    return (
      lines && (
        <section className={styles.data} aria-label={title}>
          <h3>{title}</h3>
          {/* biome-ignore lint/a11y/noNoninteractiveTabindex: without it, the keyboard cannot scroll in every browser */}
          <pre dir="ltr" translate="no" tabIndex={0}>
            {lines}
          </pre>
        </section>
      )
    );
  };
  return (
    <>
      <dl className={styles.times}>
        {line(text('task-created'), time(task.date_created))}
        {line(text('task-started'), time(task.date_started))}
        {line(text('task-ended'), time(task.date_done))}
        {line(
          text('task-number'),
          <bdi dir="ltr" translate="no">
            {task.task_id}
          </bdi>,
        )}
      </dl>
      {data(text('task-input'), task.input_data)}
      {data(text('task-result'), task.result_data ?? null)}
    </>
  );
}
