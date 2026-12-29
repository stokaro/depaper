import type { KeyboardEvent, ReactNode } from 'react';
import { FieldError, Input, Label, Text, TextArea, TextField } from 'react-aria-components';
import styles from './fields.module.css';
import { LabelText } from './label-text.tsx';
import { SecretInput, type SecretOptions } from './secret-input.tsx';

export interface FieldProps<Value> {
  label: string;
  value: Value;
  onChange: (value: Value) => void;
  /** Reason why the server refused the value. */
  error?: string | undefined;
  hint?: ReactNode;
  /** The user may see the value, but not change it. It stays readable and can be copied. */
  isReadOnly?: boolean | undefined;
}

/** The user is done with a text and wants to save it: with Enter, or with the key for "Save". */
export const isEnd = ({
  key,
  ctrlKey,
  metaKey,
}: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey'>): boolean =>
  key === 'Enter' || ((ctrlKey || metaKey) && key.toLowerCase() === 's');

export function Notes({ hint, error }: { hint?: ReactNode; error?: ReactNode }) {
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
  onBlur,
  value,
  onChange,
  error,
  hint,
  isReadOnly = false,
  autoFocus = false,
}: FieldProps<string> & { autoFocus?: boolean; onBlur?: () => void }) {
  return (
    <TextField
      onBlur={onBlur}
      className={styles.field}
      value={value}
      onChange={onChange}
      isInvalid={!!error}
      isReadOnly={isReadOnly}
      autoFocus={autoFocus}
    >
      <Label className={styles.label}>
        <LabelText>{label}</LabelText>
      </Label>
      <Input className={styles.input} autoComplete="off" {...(value && { dir: 'auto' })} />
      <Notes hint={hint} error={error} />
    </TextField>
  );
}

/**
 * A new password. The browser does not put an old one into the field, and a button shows what the user has typed.
 * With `isStored`, the server has one already: the empty field shows dots for it, and nobody can read it.
 */
export function SecretField({
  label,
  showLabel,
  hide,
  value,
  onChange,
  error,
  hint,
  isStored = false,
  isReadOnly = false,
}: FieldProps<string> & SecretOptions & { isStored?: boolean }) {
  return (
    <TextField
      className={styles.field}
      type="password"
      value={value}
      onChange={onChange}
      isInvalid={!!error}
      isReadOnly={isReadOnly}
    >
      <Label className={styles.label}>
        <LabelText>{label}</LabelText>
      </Label>
      <SecretInput
        showLabel={showLabel}
        hide={hide}
        autoComplete="new-password"
        {...(isStored && { placeholder: '••••••••••', hasNothingToShow: !value })}
      />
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
      <Label className={styles.label}>
        <LabelText>{label}</LabelText>
      </Label>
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
      <Label className={styles.label}>
        <LabelText>{label}</LabelText>
      </Label>
      <TextArea className={styles.area} dir="auto" />
      <Notes hint={hint} error={error} />
    </TextField>
  );
}

/** Several lines. The field grows with its text, so that a short one takes little room. */
export function GrowingTextField({
  label,
  value,
  onChange,
  error,
  hint,
  isReadOnly = false,
  isCode = false,
}: FieldProps<string> & {
  /** The text is for a program. It has a fixed width, runs from the left, and nothing corrects its spelling. */
  isCode?: boolean;
}) {
  return (
    <TextField
      className={styles.field}
      value={value}
      onChange={onChange}
      isInvalid={!!error}
      isReadOnly={isReadOnly}
      {...(isCode && { spellCheck: 'false', autoCorrect: 'off' })}
    >
      <Label className={styles.label}>
        <LabelText>{label}</LabelText>
      </Label>
      {/* The same text stands behind the field and makes room for it. */}
      <span className={`${styles.growing} ${isCode ? styles.code : ''}`} data-text={value}>
        <TextArea
          className={styles.area}
          dir={isCode ? 'ltr' : 'auto'}
          rows={2}
          {...(isCode && { translate: 'no', autoCapitalize: 'off' })}
        />
      </span>
      <Notes hint={hint} error={error} />
    </TextField>
  );
}
