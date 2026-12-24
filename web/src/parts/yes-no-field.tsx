import { useRef } from 'react';
import { useLanguage } from '../text/language.tsx';
import { IconButton } from './button.tsx';
import { CheckField } from './check-field.tsx';
import styles from './fields.module.css';
import type { FieldProps } from './fields.tsx';
import { CrossIcon } from './icons.tsx';

/** A choice between yes and no that can also be open. The box is empty for "no" and for no answer. */
export function YesNoField({
  label,
  value,
  onChange,
  error,
  isReadOnly = false,
}: Omit<FieldProps<boolean | null>, 'hint'>) {
  const { text } = useLanguage();
  const field = useRef<HTMLDivElement>(null);
  const state = value === null ? text('no-value') : text(value ? 'yes' : 'no');
  return (
    <div ref={field} className={styles.yesNo}>
      <CheckField
        label={label}
        hint={state}
        value={value === true}
        onChange={onChange}
        error={error}
        isReadOnly={isReadOnly}
      />
      {value !== null && !isReadOnly && (
        <IconButton
          label={text('empty-field', { field: label })}
          icon={<CrossIcon />}
          onPress={() => {
            // The button goes away with the value.
            field.current?.querySelector('input')?.focus();
            onChange(null);
          }}
        />
      )}
    </div>
  );
}
