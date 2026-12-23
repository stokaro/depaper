import type { ReactNode } from 'react';
import { FieldError, Input, Label, Text, TextArea, TextField } from 'react-aria-components';
import styles from './fields.module.css';

export interface FieldProps<Value> {
  label: string;
  value: Value;
  onChange: (value: Value) => void;
  /** Reason why the server refused the value. */
  error?: string | undefined;
  hint?: string | undefined;
  /** The user may see the value, but not change it. It stays readable and can be copied. */
  isReadOnly?: boolean | undefined;
}

export function Notes({ hint, error }: { hint?: string | undefined; error?: ReactNode }) {
  return (
    <>
      {/* React Aria looks only once whether a field has a hint. So it is always there, and often empty. */}
      <Text slot="description" className={styles.hint}>
        {hint}
      </Text>
      <FieldError className={styles.error}>{error}</FieldError>
    </>
  );
}

export function TextInputField({
  label,
  value,
  onChange,
  error,
  hint,
  isReadOnly = false,
  autoFocus = false,
}: FieldProps<string> & { autoFocus?: boolean }) {
  return (
    <TextField
      className={styles.field}
      value={value}
      onChange={onChange}
      isInvalid={!!error}
      isReadOnly={isReadOnly}
      autoFocus={autoFocus}
    >
      <Label className={styles.label}>{label}</Label>
      <Input className={styles.input} autoComplete="off" {...(value && { dir: 'auto' })} />
      <Notes hint={hint} error={error} />
    </TextField>
  );
}

/** Takes digits only. The value changes with each key, so that Save is ready at once. */
export function WholeNumberField({
  label,
  value,
  onChange,
  error,
  hint,
  isReadOnly = false,
}: FieldProps<number | null>) {
  return (
    <TextField
      className={styles.field}
      value={value === null ? '' : String(value)}
      onChange={(typed) => {
        const digits = typed.replace(/\D/g, '');
        onChange(digits === '' ? null : Number(digits));
      }}
      inputMode="numeric"
      maxLength={10}
      isInvalid={!!error}
      isReadOnly={isReadOnly}
    >
      <Label className={styles.label}>{label}</Label>
      <Input className={`${styles.input} ${styles.number}`} autoComplete="off" />
      <Notes hint={hint} error={error} />
    </TextField>
  );
}

/** A long text. It runs from the right if its words do. */
export function LongTextField({
  label,
  value,
  onChange,
  error,
  hint,
  isReadOnly = false,
}: FieldProps<string>) {
  return (
    <TextField
      className={`${styles.field} ${styles.long}`}
      value={value}
      onChange={onChange}
      isInvalid={!!error}
      isReadOnly={isReadOnly}
    >
      <Label className={styles.label}>{label}</Label>
      <TextArea className={styles.area} dir="auto" />
      <Notes hint={hint} error={error} />
    </TextField>
  );
}
