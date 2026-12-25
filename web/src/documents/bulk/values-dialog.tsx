import { type FormEvent, type ReactNode, useId, useState } from 'react';
import type { CustomField, CustomValue } from '../../api/client.ts';
import { ActionButton } from '../../parts/button.tsx';
import type { Typed } from '../../parts/choice-fields.tsx';
import { type CustomEntry, CustomValueField } from '../../parts/custom-value-field.tsx';
import { Dialog } from '../../parts/dialog.tsx';
import { Failure, Message } from '../../parts/message.tsx';
import { QuestionChange } from '../../parts/removal-question.tsx';
import { isUnclear } from '../../parts/unclear.ts';
import { useLanguage } from '../../text/language.tsx';
import styles from './values-dialog.module.css';

/** One value for each added field. It stands in the place of the question, because it says the same and more. */
export function ValuesDialog({
  count,
  fields,
  children,
  isBusy,
  error,
  change,
  onSend,
  onClose,
  onFocusLost,
}: {
  /** The number of documents. */
  count: number;
  /** The fields that the documents get. */
  fields: readonly CustomField[];
  /** What else happens. */
  children: ReactNode;
  isBusy: boolean;
  error: unknown;
  /** The number of documents is another one now, see `RemovalQuestion`. */
  change: { count: number; text: string } | undefined;
  onSend: (values: ReadonlyMap<number, CustomValue>) => void;
  onClose: () => void;
  onFocusLost: () => void;
}) {
  const { text } = useLanguage();
  const formId = useId();
  const [values, setValues] = useState<ReadonlyMap<number, CustomEntry>>(new Map());
  const [typed, setTyped] = useState<ReadonlyMap<number, Typed>>(new Map());
  const [hasTried, setTried] = useState(false);
  const isOpenEntry = typed.size > 0 || [...values.values()].some(isUnclear);
  const submit = (event: FormEvent) => {
    event.preventDefault();
    // React sees the dialog inside of the page.
    event.stopPropagation();
    setTried(isOpenEntry);
    if (isOpenEntry || isBusy) return;
    onSend(new Map(fields.map(({ id }) => [id, (values.get(id) ?? null) as CustomValue])));
  };
  return (
    <Dialog
      isForm
      title={text('bulk-question', { count })}
      isOpen
      onClose={onClose}
      onFocusLost={onFocusLost}
      actions={
        <>
          <ActionButton main type="submit" form={formId} isDisabled={isBusy}>
            {text('bulk-confirm')}
          </ActionButton>
          <ActionButton onPress={onClose}>{text('cancel')}</ActionButton>
        </>
      }
    >
      <form id={formId} className={styles.form} onSubmit={submit} noValidate>
        {change && <QuestionChange key={change.count}>{change.text}</QuestionChange>}
        <p>{text('bulk-values-help')}</p>
        {fields.map((field) => (
          <CustomValueField
            key={field.id}
            field={field}
            value={values.get(field.id) ?? null}
            onChange={(next) => setValues((before) => new Map(before).set(field.id, next))}
            typed={typed.get(field.id)}
            onTyped={(next) =>
              setTyped((before) => {
                const after = new Map(before);
                if (next) after.set(field.id, next);
                else after.delete(field.id);
                return after;
              })
            }
          />
        ))}
        {children}
        {hasTried && isOpenEntry && <Message kind="alarm">{text('bulk-values-incomplete')}</Message>}
        {error != null && <Failure error={error} />}
      </form>
    </Dialog>
  );
}
