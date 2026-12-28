import { type FormEvent, useEffect, useId, useRef, useState } from 'react';
import { RequestError } from '../api/client.ts';
import { isAway } from '../api/failure.ts';
import { detailsOf } from '../attributes/kinds.ts';
import { typeNames } from '../documents/custom-text.ts';
import { notify } from '../notices/store.ts';
import { ActionButton } from '../parts/button.tsx';
import { CopyId } from '../parts/copy-id.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { TextInputField } from '../parts/fields.tsx';
import { Loading } from '../parts/loading.tsx';
import { hasMouse } from '../parts/media.ts';
import { Failure, Message, useFailureText } from '../parts/message.tsx';
import { SelectField } from '../parts/select-field.tsx';
import { useApp } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { isCurrency, typedCurrency } from '../text/money.ts';
import { ChoiceList } from './choice-list.tsx';
import type { Question } from './definition.ts';
import styles from './field-dialog.module.css';
import {
  type DataType,
  type DefinitionForm,
  Outrun,
  Unanswered,
  Undecided,
  useDefinition,
} from './use-definition.ts';

export interface FieldDialogProps {
  /** The field to change. Without it, the dialog creates one. */
  id?: number | undefined;
  /** The name for a new field, for example what the user has typed into a search before. */
  suggested?: string;
  isOpen: boolean;
  onClose: () => void;
  /** Runs when a new field is there and all lists know it. It does not run after "Cancel". */
  onCreated?: (id: number) => void;
  /** Some callers can use only certain types of new fields. */
  allowsType?: (type: DataType) => boolean;
}

/** Creates or changes a custom field. It knows nothing about the page behind it. */
export function FieldDialog(props: FieldDialogProps) {
  // Each opening begins from new.
  return props.isOpen ? <OpenDialog {...props} /> : null;
}

const typeOptions = Object.keys(typeNames) as DataType[];

const titles = { create: { title: 'new-field' }, change: { title: 'edit-field' } } as const;

function OpenDialog({ id, suggested = '', onClose, onCreated, allowsType }: FieldDialogProps) {
  const { text } = useLanguage();
  const formId = useId();
  const { language } = useApp();
  const failureText = useFailureText();
  /** The user can close the dialog before the server has answered. Then a notice says the end. */
  const isHere = useRef(false);
  useEffect(() => {
    isHere.current = true;
    return () => {
      isHere.current = false;
    };
  }, []);
  const form = useDefinition({
    id,
    suggested,
    onSaved: ({ id, name, isNew }) => {
      notify({
        kind: 'good',
        text: language.current().text(isNew ? 'label-created' : 'label-saved', { name }),
      });
      if (!isHere.current) return;
      if (isNew) onCreated?.(id);
      onClose();
    },
    onFailed: (name, error) => {
      if (isHere.current) return;
      const { text } = language.current();
      const isUnknown = error instanceof Unanswered || isAway(error);
      const words = () => {
        if (error instanceof Undecided) return text('label-conflict');
        return error instanceof Outrun ? text('field-outrun') : detailsOf(error) || failureText(error);
      };
      notify({
        kind: 'alarm',
        text: text(isUnknown ? 'label-save-open' : 'label-not-saved', { name }),
        ...(!isUnknown && { details: words() }),
      });
    },
  });
  const [tries, setTries] = useState(0);
  const { values, isNew, isSaving, dataType, error, undecided } = form;
  // The list of choices then shows the one that has the same name now.
  const [seen, setSeen] = useState(undecided);
  if (undecided !== seen) {
    setSeen(undecided);
    if (undecided) setTries((before) => before + 1);
  }
  const reasons = error instanceof RequestError ? error.reasons : {};
  const submit = (event: FormEvent) => {
    event.preventDefault();
    // The dialog can be inside of the form of a document, as React sees it.
    event.stopPropagation();
    setTries((before) => before + 1);
    form.save();
  };
  const settingsError = reasons.extra_data ?? reasons.error;
  const isAtField = !!(reasons.name || (settingsError && (dataType === 'monetary' || dataType === 'select')));
  return (
    <Dialog
      isForm
      title={text(titles[isNew ? 'create' : 'change'].title)}
      isOpen
      onClose={onClose}
      actions={
        <>
          <ActionButton main type="submit" form={formId} isDisabled={form.isEmpty || isSaving}>
            {text(isSaving ? 'saving' : isNew ? 'create' : 'save')}
          </ActionButton>
          <ActionButton onPress={onClose}>{text('cancel')}</ActionButton>
        </>
      }
    >
      {values ? (
        // While the entries are on their way, a new one would get lost.
        <form id={formId} className={styles.form} onSubmit={submit} inert={isSaving} noValidate>
          <TextInputField
            label={text('name')}
            value={values.name}
            onChange={(name) => form.change('name', name)}
            error={reasons.name}
            // On a phone, the focus opens a keyboard over the other fields. A new field needs a name first.
            autoFocus={isNew || hasMouse()}
          />
          {isNew ? (
            <SelectField<DataType>
              label={text('field-kind')}
              value={dataType}
              onChange={form.setType}
              groups={[
                {
                  title: text('field-kind'),
                  options: typeOptions
                    .filter((id) => !allowsType || allowsType(id))
                    .map((id) => ({ id, label: text(typeNames[id]) })),
                },
              ]}
              hint={text('field-kind-hint')}
              error={reasons.data_type}
            />
          ) : (
            <TextInputField
              label={text('field-kind')}
              value={text(typeNames[dataType])}
              onChange={() => {}}
              isReadOnly
              hint={text('field-kind-fixed')}
            />
          )}
          {dataType === 'select' && <ChoiceList form={form} tries={tries} />}
          {dataType === 'monetary' && <CurrencyField form={form} error={settingsError} />}
          {!isNew && form.field && <CopyId id={form.field.id} />}
        </form>
      ) : form.loading.error ? (
        <Failure error={form.loading.error} onRetry={form.loading.again} />
      ) : (
        <Loading />
      )}
      {form.isRefused && <Message kind="alarm">{text('label-incomplete')}</Message>}
      {form.isOutrun && <Message kind="alarm">{text('field-outrun')}</Message>}
      {form.isUnanswered && <Message kind="alarm">{text('save-unanswered')}</Message>}
      {form.questions[0] && <Decision form={form} question={form.questions[0]} />}
      {dataType === 'select' && settingsError && <Message kind="alarm">{settingsError}</Message>}
      {error && !isAtField && <Failure error={error} />}
    </Dialog>
  );
}

function CurrencyField({ form, error }: { form: DefinitionForm; error: string | undefined }) {
  const { text, formats } = useLanguage();
  const currency = form.values?.currency ?? '';
  /** The name says whether the three letters are the ones that the user means. */
  const name = () => {
    if (!isCurrency(currency.trim())) return undefined;
    const known = new Intl.DisplayNames(formats, { type: 'currency' }).of(currency.trim());
    return known === currency.trim() ? undefined : known;
  };
  return (
    <TextInputField
      label={text('field-currency')}
      value={currency}
      onChange={(typed) => form.change('currency', typedCurrency(typed))}
      hint={name() ?? text('field-currency-hint')}
      error={form.isWrongCurrency ? text('money-currency') : error}
    />
  );
}

/** Somebody else has changed the same. The user sees it and decides, one question after the other. */
function Decision({ form, question }: { form: DefinitionForm; question: Question }) {
  const { text } = useLanguage();
  const parts = () => {
    const { key, kind } = question;
    if (kind === 'removed') {
      const name = form.values?.[key] ?? '';
      return {
        words: text('choice-gone', { name }),
        take: text('choice-gone-take'),
        keep: text('choice-gone-keep'),
      };
    }
    const { before, own, other } = question;
    if (own === undefined) {
      const words = text('choice-removed-renamed', { before, other });
      return { words, take: text('choice-ask-keep'), keep: text('choice-ask-confirm') };
    }
    if (key !== 'name' && key !== 'currency') {
      const words = text('choice-renamed', { before, own, other });
      return { words, take: text('choice-renamed-take'), keep: text('choice-renamed-keep') };
    }
    const field = text(key === 'name' ? 'name' : 'field-currency');
    const words = `${text('label-conflict')} ${text('label-conflict-value', { field, value: other })}`;
    return { words, take: text('conflict-take'), keep: text('conflict-keep') };
  };
  const { words, take, keep } = parts();
  return (
    <Message
      kind="alarm"
      actions={
        <>
          <ActionButton onPress={() => form.answer(question, false)}>{take}</ActionButton>
          <ActionButton onPress={() => form.answer(question, true)}>{keep}</ActionButton>
        </>
      }
    >
      {words}
    </Message>
  );
}
