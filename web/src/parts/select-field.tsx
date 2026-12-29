import {
  Button,
  Header,
  Label,
  ListBox,
  ListBoxItem,
  ListBoxSection,
  Popover,
  Select,
  SelectValue,
  Text,
} from 'react-aria-components';
import styles from './fields.module.css';
import { type FieldProps, Notes } from './fields.tsx';
import { DownIcon } from './icons.tsx';
import { LabelText } from './label-text.tsx';

export interface Option<Id extends string> {
  id: Id;
  label: string;
  /** Says more about the option, for example an example. */
  note?: string | undefined;
  /** Nobody can choose it now, for example because it would find nothing. */
  isDisabled?: boolean | undefined;
}

export interface OptionGroup<Id extends string> {
  /** One group alone needs no title. */
  title: string;
  options: Option<Id>[];
}

/** Picks one of a fixed number of options. A list that can have any length belongs into `ChoiceField`. */
export function SelectField<Id extends string>({
  label,
  value,
  instead,
  onChange,
  groups,
  error,
  hint,
  hasUserOptions = false,
  isReadOnly = false,
}: Omit<FieldProps<Id>, 'value'> & {
  groups: OptionGroup<Id>[];
  value: Id | undefined;
  /** What the field shows as long as the user has chosen nothing. */
  instead?: string | undefined;
  /** Field names and other choices that can have their own writing direction. */
  hasUserOptions?: boolean;
}) {
  const items = (options: Option<Id>[]) =>
    options.map(({ id, label: name, note, isDisabled = false }) => (
      <ListBoxItem
        key={id}
        id={id}
        textValue={name}
        isDisabled={isDisabled}
        className={`${styles.choice} ${styles.option}`}
      >
        <Text slot="label">{hasUserOptions ? <bdi>{name}</bdi> : name}</Text>
        {note && (
          <Text slot="description" className={styles.note}>
            {note}
          </Text>
        )}
      </ListBoxItem>
    ));
  return (
    <Select
      className={styles.field}
      value={value ?? null}
      onChange={(key) => key !== value && onChange(key as Id)}
      isInvalid={!!error}
      isDisabled={isReadOnly}
    >
      <Label className={styles.label}>
        <LabelText>{label}</LabelText>
      </Label>
      <Button className={`${styles.input} ${styles.select}`}>
        <SelectValue className={styles.selected}>
          {({ selectedText }) =>
            hasUserOptions && (selectedText || value) ? (
              <bdi>{selectedText || value}</bdi>
            ) : (
              selectedText || (value ?? instead)
            )
          }
        </SelectValue>
        <DownIcon />
      </Button>
      <Notes hint={hint} error={error} />
      <Popover className={`${styles.popover} ${styles.wide}`}>
        <ListBox className={styles.choices}>
          {groups.length === 1
            ? items(groups[0]?.options ?? [])
            : groups.map(({ title, options }) => (
                <ListBoxSection key={title}>
                  <Header className={styles.group}>{title}</Header>
                  {items(options)}
                </ListBoxSection>
              ))}
        </ListBox>
      </Popover>
    </Select>
  );
}
