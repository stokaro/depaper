import type { ReactNode } from 'react';
import {
  CheckboxButton,
  CheckboxField,
  type CheckboxFieldProps,
  FieldError,
  Text,
} from 'react-aria-components';
import styles from './check-field.module.css';
import { LabelText } from './label-text.tsx';

/** The box itself. The sign in it shows the state, so that color is not the only difference. */
const Box = () => (
  <span className={styles.box}>
    <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
      <path className={styles.check} d="M3.5 8.5l3 3 6-7" />
      <path className={styles.some} d="M4 8h8" />
    </svg>
  </span>
);

/** One choice between yes and no. */
export function CheckField({
  label,
  hint,
  value,
  onChange,
  error,
  isReadOnly = false,
}: {
  label: string;
  hint?: string;
  value: boolean;
  onChange: (value: boolean) => void;
  /** Reason why the server refused the value. */
  error?: string | undefined;
  isReadOnly?: boolean;
}) {
  return (
    <CheckboxField
      isSelected={value}
      onChange={onChange}
      isInvalid={!!error}
      isReadOnly={isReadOnly}
      className={styles.field ?? ''}
    >
      <CheckboxButton className={styles.button ?? ''}>
        <Box />
        <span>
          <LabelText>{label}</LabelText>
        </span>
      </CheckboxButton>
      <Text slot="description" className={styles.hint}>
        {hint}
      </Text>
      <FieldError className={styles.error ?? ''}>{error}</FieldError>
    </CheckboxField>
  );
}

/** The box without a visible name, large enough for a finger. Another part can put something beside it. */
export const RowBox = ({
  className = '',
  children,
}: {
  className?: string | undefined;
  children?: ReactNode;
}) => (
  <CheckboxButton className={`${styles.button} ${styles.row} ${className}`}>
    <Box />
    {children}
  </CheckboxButton>
);

/** The box of a row in a table, or of all rows at the top. The name of the row belongs to its name. */
export const RowCheck = (props: Pick<CheckboxFieldProps, 'aria-label'>) => (
  <CheckboxField {...props} slot="selection">
    <RowBox />
  </CheckboxField>
);

/** The box of an entry in a list that is no table. It is large enough for a finger, and only its name is hidden. */
export const LooseCheck = ({
  label,
  value,
  onChange,
  isDisabled = false,
  isReadOnly = false,
}: {
  label: string;
  value: boolean;
  onChange: (value: boolean) => void;
  isDisabled?: boolean;
  isReadOnly?: boolean;
}) => (
  <CheckboxField
    aria-label={label}
    isSelected={value}
    onChange={onChange}
    isDisabled={isDisabled}
    isReadOnly={isReadOnly}
  >
    <RowBox />
  </CheckboxField>
);
