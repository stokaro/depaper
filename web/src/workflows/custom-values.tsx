import type { CustomField, CustomValue } from '../api/client.ts';
import { CustomValueField } from '../parts/custom-value-field.tsx';
import { Message } from '../parts/message.tsx';
import { isUnclear } from '../parts/unclear.ts';
import { useLanguage } from '../text/language.tsx';
import type { EntryForm } from './entry-fields.tsx';
import type { Action } from './workflow.ts';
import styles from './workflows.module.css';

/** The values that an action gives to its custom fields. */
export function CustomValues({ form, fields }: { form: EntryForm<Action>; fields: readonly CustomField[] }) {
  const { text } = useLanguage();
  const { value, change, reasons, typed, onTyped } = form;
  const values = value.assign_custom_fields_values;
  return (
    <fieldset className={styles.values}>
      <legend>{text('workflow-values')}</legend>
      <p className={styles.note}>{text('workflow-values-hint')}</p>
      {fields.map((field) => (
        <CustomValueField
          key={field.id}
          field={field}
          value={(values[field.id] ?? null) as CustomValue}
          onChange={(next) => {
            // Something that is no value yet, for example half of a date, keeps the workflow from being saved.
            onTyped(`value:${field.id}`, isUnclear(next) ? { text: '', isLeft: true } : undefined);
            change({ assign_custom_fields_values: { ...values, [field.id]: next } });
          }}
          typed={typed[`name:${field.id}`]}
          onTyped={(next) => onTyped(`name:${field.id}`, next)}
        />
      ))}
      {reasons.assign_custom_fields_values && (
        <Message kind="alarm">{reasons.assign_custom_fields_values}</Message>
      )}
    </fieldset>
  );
}
