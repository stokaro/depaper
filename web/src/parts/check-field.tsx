import { CheckboxButton, CheckboxField, type CheckboxFieldProps, Text } from 'react-aria-components';
import styles from './check-field.module.css';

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
}: {
  label: string;
  hint?: string;
  value: boolean;
  onChange: (value: boolean) => void;
}) {
  return (
    <CheckboxField isSelected={value} onChange={onChange} className={styles.field ?? ''}>
      <CheckboxButton className={styles.button ?? ''}>
        <Box />
        <span>{label}</span>
      </CheckboxButton>
      <Text slot="description" className={styles.hint}>
        {hint}
      </Text>
    </CheckboxField>
  );
}

/** The box of a row in a table, or of all rows at the top. The name of the row belongs to its name. */
export const RowCheck = (props: Pick<CheckboxFieldProps, 'aria-label'>) => (
  <CheckboxField {...props} slot="selection">
    <CheckboxButton className={`${styles.button} ${styles.row}`}>
      <Box />
    </CheckboxButton>
  </CheckboxField>
);
