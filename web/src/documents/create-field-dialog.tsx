import { useMutation, useQueryClient } from '@tanstack/react-query';
import { type FormEvent, useId, useState } from 'react';
import { api, body, type CustomField, RequestError } from '../api/client.ts';
import { customFieldsQuery } from '../api/queries.ts';
import { ActionButton } from '../parts/button.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { GrowingTextField, TextInputField } from '../parts/fields.tsx';
import { Failure } from '../parts/message.tsx';
import { SelectField } from '../parts/select-field.tsx';
import { useLanguage } from '../text/language.tsx';
import { isCurrency, typedCurrency } from '../text/money.ts';
import { typeNames } from './custom-text.ts';
import styles from './document-form.module.css';

type DataType = CustomField['data_type'];

export interface CreateFieldProps {
  /** What the user has typed into the search before. */
  suggested: string;
  isOpen: boolean;
  onClose: () => void;
  onCreated: (id: number) => void;
}

const linesOf = (typed: string): string[] => [
  ...new Set(
    typed
      .split('\n')
      .map((line) => line.trim())
      .filter(Boolean),
  ),
];

/** Asks for the name and the type of a new custom field. The type cannot change after a document has a value. */
export function CreateFieldDialog({ suggested, isOpen, onClose, onCreated }: CreateFieldProps) {
  const { text } = useLanguage();
  const formId = useId();
  const queries = useQueryClient();
  const [name, setName] = useState(suggested);
  const [type, setType] = useState<DataType>('string');
  const [options, setOptions] = useState('');
  const [currency, setCurrency] = useState('');
  const creation = useMutation({
    mutationFn: async () => {
      const labels = linesOf(options).map((label) => ({ label }));
      const extra_data =
        type === 'select'
          ? { select_options: labels }
          : type === 'monetary' && currency.trim()
            ? { default_currency: currency.trim() }
            : null;
      const field = { name: name.trim(), data_type: type, ...(extra_data && { extra_data }) };
      return body(await api.POST('/api/custom_fields/', { body: field }));
    },
    // The document shows the new field only when its name is in the list.
    onSuccess: () => queries.invalidateQueries({ queryKey: customFieldsQuery.queryKey }),
  });
  const { error } = creation;
  const reasons = error instanceof RequestError ? error.reasons : {};
  /** The reason stands at the currency when the user wants to save, and not after its first letter. */
  const [hasTried, setTried] = useState(false);
  const isRightCurrency = type !== 'monetary' || !currency.trim() || isCurrency(currency.trim());
  const isComplete = !!name.trim() && (type !== 'select' || linesOf(options).length > 0);
  const submit = (event: FormEvent) => {
    event.preventDefault();
    // The dialog is inside of the form of the document, as React sees it.
    event.stopPropagation();
    setTried(true);
    if (!isComplete || !isRightCurrency || creation.isPending) return;
    creation.mutate(undefined, {
      // This runs only while the dialog is open. After "cancel" nobody waits for the field.
      onSuccess: ({ id }) => {
        onCreated(id);
        onClose();
      },
    });
  };
  const types = (Object.keys(typeNames) as DataType[]).map((id) => ({ id, label: text(typeNames[id]) }));
  return (
    <Dialog
      isForm
      title={text('new-field')}
      isOpen={isOpen}
      onClose={onClose}
      actions={
        <>
          <ActionButton main type="submit" form={formId} isDisabled={!isComplete || creation.isPending}>
            {text('create')}
          </ActionButton>
          <ActionButton onPress={onClose}>{text('cancel')}</ActionButton>
        </>
      }
    >
      <form id={formId} className={styles.create} onSubmit={submit} noValidate>
        <TextInputField label={text('name')} value={name} onChange={setName} error={reasons.name} autoFocus />
        <SelectField<DataType>
          label={text('field-kind')}
          value={type}
          onChange={setType}
          groups={[{ title: text('field-kind'), options: types }]}
          hint={text('field-kind-hint')}
          error={reasons.data_type}
        />
        {type === 'select' && (
          <GrowingTextField
            label={text('field-options')}
            value={options}
            onChange={setOptions}
            hint={text('field-options-hint')}
            error={reasons.extra_data}
          />
        )}
        {type === 'monetary' && (
          <TextInputField
            label={text('field-currency')}
            value={currency}
            onChange={(typed) => setCurrency(typedCurrency(typed))}
            hint={text('field-currency-hint')}
            error={hasTried && !isRightCurrency ? text('money-currency') : reasons.extra_data}
          />
        )}
        {creation.isError && Object.keys(reasons).length === 0 && <Failure error={error} />}
      </form>
    </Dialog>
  );
}
