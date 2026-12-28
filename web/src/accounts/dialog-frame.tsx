import { type FormEvent, type ReactNode, useEffect, useEffectEvent, useId, useRef } from 'react';
import { isAway } from '../api/failure.ts';
import { detailsOf } from '../attributes/kinds.ts';
import { Unanswered } from '../documents/draft.ts';
import { notify } from '../notices/store.ts';
import { ActionButton } from '../parts/button.tsx';
import { CopyId } from '../parts/copy-id.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { Loading } from '../parts/loading.tsx';
import { hasMouse } from '../parts/media.ts';
import { Failure, Message, useFailureText } from '../parts/message.tsx';
import { useApp } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './account-dialog.module.css';
import { Stop } from './use-record-form.ts';

/**
 * Says how a save has ended. A server can need long for an answer, and the user can close the dialog meanwhile. An
 * open dialog shows a failure itself.
 */
export function useNotices(onClose: () => void) {
  const { language } = useApp();
  const failureText = useFailureText();
  const isHere = useRef(false);
  useEffect(() => {
    isHere.current = true;
    return () => {
      isHere.current = false;
    };
  }, []);
  return {
    saved: (name: string, isNew: boolean) => {
      notify({
        kind: 'good',
        text: language.current().text(isNew ? 'label-created' : 'label-saved', { name }),
      });
      if (isHere.current) onClose();
    },
    failed: (name: string, error: Error) => {
      if (isHere.current) return;
      const { text } = language.current();
      const isUnknown = error instanceof Unanswered || isAway(error);
      const reason = error instanceof Stop ? text('label-conflict') : detailsOf(error) || failureText(error);
      notify({
        kind: 'alarm',
        text: text(isUnknown ? 'label-save-open' : 'label-not-saved', { name }),
        ...(!isUnknown && { details: reason }),
      });
    },
  };
}

/**
 * The dialog is longer than most screens. After a save that has not worked, the user sees the field with the
 * problem, or the message below the form.
 */
function useProblemInSight(failure: Error | null, refusal: object | undefined) {
  const form = useRef<HTMLFormElement>(null);
  const messages = useRef<HTMLDivElement>(null);
  const show = useEffectEvent(() => {
    const field = form.current?.querySelector<HTMLElement>('[aria-invalid=true]');
    // On a phone, the focus opens a keyboard over half of the dialog.
    if (field && hasMouse()) return field.focus();
    if (field) return field.scrollIntoView({ block: 'center' });
    const { current: place } = messages;
    place?.scrollIntoView({ block: 'nearest' });
    // The form cannot have the focus while it saves, so Enter in a field loses it.
    if (!document.activeElement?.closest('button')) place?.focus({ preventScroll: true });
  });
  // Once for each try, and never while the user repairs it.
  useEffect(() => {
    if (failure) show();
  }, [failure]);
  useEffect(() => {
    if (refusal) show();
  }, [refusal]);
  return { form, messages };
}

/** What the dialogs for a user and for a group have in common: the buttons, and what can go wrong with a save. */
export function AccountDialogFrame({
  title,
  form,
  isEmpty,
  fields,
  isLocked = false,
  canSave = true,
  isIncomplete = false,
  refusal,
  note,
  isNoteAlarm = false,
  others,
  conflicts,
  onSubmit,
  onClose,
  children,
}: {
  title: string;
  form: {
    isNew: boolean;
    isSaving: boolean;
    stored: { id: number } | undefined;
    values: object | undefined;
    reasons: object;
    refused: readonly string[];
    loading: { error: Error | null; again: () => void };
    error: Error | null | undefined;
    isUnanswered: boolean;
    needsLook: boolean;
    failure: Error | null;
    settle: (keepsOwn: boolean) => void;
  };
  /** Without a name, there is nothing to save. */
  isEmpty: boolean;
  /** Keep a single-use answer in this dialog until the server replies. */
  isLocked?: boolean;
  /** A preview can be pending while the user continues editing. */
  canSave?: boolean;
  /** Those that show the reason of the server themselves. */
  fields: readonly string[];
  /** An entry is no value yet, so nothing can be saved. */
  isIncomplete?: boolean;
  /** The user wanted to save such an entry. Another object for each try. */
  refusal?: object | undefined;
  /** What the save would do. The form is long, so it stands beside the button. */
  note?: ReactNode;
  /** Something can get lost. */
  isNoteAlarm?: boolean;
  /** Parts that act at once, and not with "Save". They stand below the form, so Enter in one of them saves nothing. */
  others?: ReactNode;
  conflicts: readonly { field: string; value: string }[];
  onSubmit: () => void;
  onClose: () => void;
  children: ReactNode;
}) {
  const { text } = useLanguage();
  const formId = useId();
  const { isNew, isSaving, stored, values, error, loading } = form;
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (canSave && !isEmpty && !isLocked && !isSaving) onSubmit();
  };
  const place = useProblemInSight(form.failure, refusal);
  const isAtField = (names: readonly string[]) => names.some((name) => fields.includes(name));
  return (
    <Dialog
      isForm
      isWide
      title={title}
      isOpen
      onClose={isLocked ? undefined : onClose}
      note={note && <Message kind={isNoteAlarm ? 'alarm' : 'info'}>{note}</Message>}
      actions={
        <>
          <ActionButton
            main
            type="submit"
            form={formId}
            isDisabled={isEmpty || isSaving || isLocked || !canSave}
          >
            {text(isSaving ? 'saving' : isNew ? 'create' : 'save')}
          </ActionButton>
          <ActionButton isDisabled={isLocked} onPress={onClose}>
            {text('cancel')}
          </ActionButton>
        </>
      }
    >
      {values ? (
        // While the entries are on their way, a new one would get lost.
        <form
          id={formId}
          ref={place.form}
          className={styles.form}
          onSubmit={submit}
          inert={isSaving}
          noValidate
        >
          {children}
          {stored && <CopyId id={stored.id} />}
        </form>
      ) : loading.error ? (
        <Failure error={loading.error} onRetry={loading.again} />
      ) : (
        <Loading />
      )}
      {others}
      <div ref={place.messages} tabIndex={-1} className={styles.messages}>
        {refusal && isIncomplete && <Message kind="alarm">{text('label-incomplete')}</Message>}
        {isAtField(Object.keys(form.reasons)) && <Message kind="alarm">{text('account-refused')}</Message>}
        {form.needsLook && <Message kind="alarm">{text('label-look-again')}</Message>}
        {form.isUnanswered && <Message kind="alarm">{text('save-unanswered')}</Message>}
        {conflicts.length > 0 && (
          <Message
            kind="alarm"
            actions={
              <>
                <ActionButton onPress={() => form.settle(false)}>{text('conflict-take')}</ActionButton>
                <ActionButton onPress={() => form.settle(true)}>{text('conflict-keep')}</ActionButton>
              </>
            }
          >
            <p>{text('label-conflict')}</p>
            {conflicts.map(({ field, value }) => (
              <p key={field}>{text('label-conflict-value', { field, value })}</p>
            ))}
          </Message>
        )}
        {error && !isAtField(form.refused) && <Failure error={error} />}
      </div>
    </Dialog>
  );
}
