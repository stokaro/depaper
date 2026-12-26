import { type ComponentProps, type FormEvent, type ReactNode, useId } from 'react';
import { useLanguage } from '../text/language.tsx';
import { ActionButton } from './button.tsx';
import { CheckField } from './check-field.tsx';
import { Dialog } from './dialog.tsx';
import { Loading } from './loading.tsx';
import { Failure, Message } from './message.tsx';
import { unseenLists } from './people.ts';
import { SharingFields } from './sharing-fields.tsx';

/** What happens to the access that several objects have already. */
export type SharingWay = 'merge' | 'replace';

/**
 * Sets the owner and the shared access of one object or of many. The caller has the entries and sends the
 * request, because each kind of objects has another one.
 */
export function SharingDialog({
  target,
  isOpen,
  onClose,
  onSave,
  isSaving,
  error,
  children,
  fields,
}: {
  target:
    | { name: string }
    /** Several objects begin with empty fields, and `merge` is the usual way. */
    | { count: number; way: SharingWay; onWay: (way: SharingWay) => void };
  isOpen: boolean;
  onClose: () => void;
  onSave: () => void;
  isSaving: boolean;
  /** Why the last request failed. The dialog stays open, and the entries too. */
  error?: unknown;
  /** Messages about these entries. */
  children?: ReactNode;
  /** Nothing while the present state is on its way. */
  fields: ComponentProps<typeof SharingFields> | undefined;
}) {
  const { text } = useLanguage();
  const formId = useId();
  const isMany = 'count' in target;
  const isReplaced = isMany && target.way === 'replace';
  const lists = isReplaced && fields && unseenLists(fields.people);
  const submit = (event: FormEvent) => {
    event.preventDefault();
    // React sees the dialog inside of the form of the page.
    event.stopPropagation();
    if (fields && !isSaving) onSave();
  };
  return (
    <Dialog
      isForm
      title={
        isMany
          ? text('access-title-many', { count: target.count })
          : text('access-title', { name: target.name })
      }
      isOpen={isOpen}
      onClose={isSaving ? undefined : onClose}
      actions={
        <>
          <ActionButton main type="submit" form={formId} isDisabled={!fields || isSaving}>
            {text(isSaving ? 'saving' : 'save')}
          </ActionButton>
          <ActionButton isDisabled={isSaving} onPress={onClose}>
            {text('cancel')}
          </ActionButton>
        </>
      }
    >
      <form id={formId} onSubmit={submit} noValidate>
        {fields ? <SharingFields {...fields} isReplaced={isReplaced} /> : !error && <Loading />}
      </form>
      {isMany && (
        <CheckField
          label={text('access-merge')}
          hint={text(isReplaced ? 'access-replace-hint' : 'access-merge-hint')}
          value={!isReplaced}
          onChange={(isMerged) => target.onWay(isMerged ? 'merge' : 'replace')}
        />
      )}
      {/* Others lose something here, and this user cannot see who. */}
      {lists && <Message kind="alarm">{text('access-unseen-lost', { lists })}</Message>}
      {isReplaced && fields?.value.owner === null && (
        <Message kind="alarm">{text('access-open-warning')}</Message>
      )}
      {children}
      {error !== undefined && <Failure error={error} />}
    </Dialog>
  );
}
