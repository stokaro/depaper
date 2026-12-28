import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef, useState } from 'react';
import { api, body, RequestError } from '../api/client.ts';
import type { components } from '../api/schema.ts';
import { detailsOf } from '../attributes/kinds.ts';
import { notify } from '../notices/store.ts';
import { ActionButton } from '../parts/button.tsx';
import { CheckField } from '../parts/check-field.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { GrowingTextField, TextInputField } from '../parts/fields.tsx';
import { Loading } from '../parts/loading.tsx';
import { Failure, Message, textOfFailure } from '../parts/message.tsx';
import { QuestionChange, type QuestionNews } from '../parts/removal-question.tsx';
import { ignoreSecondClick } from '../parts/second-click.ts';
import { useApp } from '../start/app.tsx';
import type { Translate } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import { fileOf } from '../viewer/file.ts';
import { chosenQuery } from './bulk/request.ts';
import { ChosenTitles } from './chosen-titles.tsx';
import { mostMailed } from './mail.ts';
import styles from './mail-dialog.module.css';

type Mail = components['schemas']['EmailDocumentsRequest'];

export interface MailDialogProps {
  /** The documents that leave. Missing while the page asks which ones are in the list. */
  ids: readonly number[] | undefined;
  count: number;
  isOpen: boolean;
  /** The documents are others now, see `RemovalQuestion`. */
  change?: QuestionNews | undefined;
  onClose: () => void;
  onFocusLost?: () => void;
}

/** Why the mail did not leave, in the words of the server where it has some. */
// A response can also end in the middle of the JSON after the server sent the mail.
const unconfirmed = (error: unknown) => !(error instanceof RequestError) || error.kind === 'away';

function reasonOf(error: unknown, text: Translate): string {
  if (error instanceof RequestError && error.status === 429 && error.wait)
    return text('mail-too-often', { minutes: Math.ceil(error.wait / 60) });
  return detailsOf(error) || textOfFailure(error, text);
}

/** Sends documents as attachments of one mail, through the mail server of the installation. */
export function MailDialog(props: MailDialogProps) {
  // Each opening begins from new.
  return props.isOpen ? <OpenDialog {...props} /> : null;
}

function OpenDialog({ ids, count, change, onClose, onFocusLost }: MailDialogProps) {
  const { text } = useLanguage();
  const { language } = useApp();
  const queries = useQueryClient();
  /** A large mail can need minutes. The user can close the dialog meanwhile, and a notice says the end. */
  const isHere = useRef(false);
  useEffect(() => {
    isHere.current = true;
    return () => {
      isHere.current = false;
    };
  }, []);
  const [addresses, setAddresses] = useState('');
  const [subject, setSubject] = useState('');
  const [message, setMessage] = useState('');
  const [wantsArchive, setWantsArchive] = useState(true);

  // A list of all matches may have grown while the dialog was opening.
  const tooMany = (ids?.length ?? count) > mostMailed;
  const files = useQuery({
    ...chosenQuery(ids ?? []),
    enabled: !!ids?.length && !tooMany,
    retry: false,
  });
  const complete = ids?.length === count && count > 0 && ids.every((id) => files.data?.has(id));
  const documents = complete && files.data ? [...files.data.values()] : undefined;
  const haveArchive = !!documents && documents.every((document) => fileOf(document).hasArchive);
  const usesArchive = wantsArchive && haveArchive;
  const retry = () => void files.refetch();

  /** The button learns too late that a mail is on its way for a quick second click. */
  const isSending = useRef(false);
  const sending = useMutation({
    mutationFn: async (mail: Mail) => body(await api.POST('/api/documents/email/', { body: mail })),
    onSuccess: (_answer, { documents }) => {
      const { text } = language.current();
      notify({ kind: 'good', text: text('mail-done', { count: documents.length }) }, { isKept: true });
      if (isHere.current) onClose();
    },
    onError: (error, { documents }) => {
      if (isHere.current) return;
      const { text } = language.current();
      // A server error can quote a private address. Keep only the outcome after closing.
      notify({
        kind: 'alarm',
        text: unconfirmed(error) ? text('mail-open') : text('mail-failed', { count: documents.length }),
      });
    },
    onSettled: () => {
      isSending.current = false;
      // The mail is in the history, and it does not change the document.
      void queries.invalidateQueries({ queryKey: ['document-history'] });
    },
    // The text of a mail goes with the dialog, and not five minutes later.
    gcTime: 0,
  });
  const { isPending, error, variables } = sending;
  const untitled = (id: number) => text('untitled', { id: String(id) });
  const isComplete = [addresses, subject, message].every((value) => value.trim() !== '');
  const canSend = !tooMany && complete && !files.isError && !files.isFetching && isComplete;
  const send = () => {
    if (!ids || !canSend || isSending.current) return;
    ignoreSecondClick();
    isSending.current = true;
    sending.mutate({
      documents: [...ids],
      addresses,
      subject,
      message,
      use_archive_version: usesArchive,
    });
  };

  const reasons = error instanceof RequestError && error.kind === 'refused' ? error.reasons : {};
  const isAtField = ['addresses', 'subject', 'message'].some((field) => reasons[field]);
  /** The reason goes when the user changes the entry that it is about. */
  const reasonAt = (field: 'addresses' | 'subject' | 'message', value: string) =>
    variables?.[field] === value ? reasons[field] : undefined;
  return (
    <Dialog
      isForm
      title={text('mail-question', { count })}
      isOpen
      onClose={onClose}
      onFocusLost={onFocusLost}
      actions={
        <>
          {/* Enter in a field does not send. Nobody can take a mail back. */}
          <ActionButton main isDisabled={isPending || !canSend} onPress={send}>
            {text(isPending ? 'mail-sending' : 'mail-confirm')}
          </ActionButton>
          <ActionButton onPress={onClose}>{text(isPending ? 'close' : 'cancel')}</ActionButton>
        </>
      }
    >
      <QuestionChange change={change} />
      <div className={styles.fields}>
        <p>{text('mail-sender')}</p>
        {tooMany ? (
          <Message kind="alarm">{text('mail-too-many', { count: mostMailed })}</Message>
        ) : !ids ? null : files.isError ? (
          <Failure error={files.error} onRetry={retry} />
        ) : files.isFetching && !documents ? (
          <Loading />
        ) : !documents ? (
          <Message
            kind="alarm"
            actions={!!ids.length && <ActionButton onPress={retry}>{text('try-again')}</ActionButton>}
          >
            {text('mail-missing-files')}
          </Message>
        ) : (
          <ChosenTitles count={count} titles={documents.map(({ id, title }) => title || untitled(id))} />
        )}
        <TextInputField
          label={text('mail-addresses')}
          hint={text('mail-addresses-hint')}
          value={addresses}
          onChange={setAddresses}
          error={reasonAt('addresses', addresses)}
          isReadOnly={isPending}
          autoFocus
        />
        <TextInputField
          label={text('mail-subject')}
          value={subject}
          onChange={setSubject}
          error={reasonAt('subject', subject)}
          isReadOnly={isPending}
        />
        <GrowingTextField
          label={text('mail-message')}
          value={message}
          onChange={setMessage}
          error={reasonAt('message', message)}
          isReadOnly={isPending}
        />
        {documents && !files.isError && !tooMany && (
          <CheckField
            label={text('mail-archive', { count })}
            hint={text(!haveArchive ? 'mail-no-archive' : 'mail-archive-hint', { count })}
            value={usesArchive}
            onChange={setWantsArchive}
            isReadOnly={isPending || !haveArchive}
          />
        )}
        <p>{text('mail-size')}</p>
      </div>
      {isPending && <Message kind="info">{text('mail-wait')}</Message>}
      {error &&
        !isAtField &&
        (unconfirmed(error) ? (
          <Message kind="alarm">{text('mail-open')}</Message>
        ) : error instanceof RequestError && error.kind === 'signed-out' ? (
          <Failure error={error} />
        ) : (
          <Message kind="alarm">{reasonOf(error, text)}</Message>
        ))}
    </Dialog>
  );
}
