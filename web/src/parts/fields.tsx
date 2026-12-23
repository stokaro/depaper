import { type CalendarDate, parseDate } from '@internationalized/date';
import { type ReactNode, useMemo } from 'react';
import {
  Button,
  Calendar,
  CalendarCell,
  CalendarGrid,
  ComboBox,
  ComboBoxValue,
  DateInput,
  DatePicker,
  DateSegment,
  Dialog,
  FieldError,
  Group,
  Heading,
  Input,
  Label,
  ListBox,
  ListBoxItem,
  ListLayout,
  Popover,
  Tag,
  TagGroup,
  TagList,
  Text,
  TextArea,
  TextField,
  Virtualizer,
} from 'react-aria-components';
import type { Tag as DocumentTag, Name } from '../api/client.ts';
import { useLanguage } from '../text/language.tsx';
import styles from './fields.module.css';
import { BackIcon, CalendarIcon, CrossIcon, DownIcon, ForwardIcon } from './icons.tsx';

interface FieldProps<Value> {
  label: string;
  value: Value;
  onChange: (value: Value) => void;
  /** Reason why the server refused the value. */
  error?: string | undefined;
  hint?: string | undefined;
  /** The user may see the value, but not change it. It stays readable and can be copied. */
  isReadOnly?: boolean | undefined;
}

function Notes({ hint, error }: { hint?: string | undefined; error?: string | undefined }) {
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

/** A date without a time zone, stored as YYYY-MM-DD. */
export function DateField({ label, value, onChange, error, hint, isReadOnly = false }: FieldProps<string>) {
  const { text } = useLanguage();
  const date = useMemo(() => parseDate(value), [value]);
  return (
    <DatePicker
      className={styles.field}
      value={date}
      onChange={(next: CalendarDate | null) => next && onChange(next.toString())}
      isInvalid={!!error}
      isReadOnly={isReadOnly}
      shouldForceLeadingZeros
    >
      <Label className={styles.label}>{label}</Label>
      <Group className={styles.input}>
        <DateInput className={styles.date}>
          {(segment) => <DateSegment segment={segment} className={styles.segment ?? ''} />}
        </DateInput>
        {!isReadOnly && (
          <Button className={styles.inner} aria-label={text('show-calendar')}>
            <CalendarIcon />
          </Button>
        )}
      </Group>
      <Notes hint={hint} error={error} />
      <Popover className={styles.popover}>
        <Dialog className={styles.calendar}>
          <Calendar>
            <header>
              <Button slot="previous" className={styles.inner} aria-label={text('previous-month')}>
                <BackIcon />
              </Button>
              <Heading />
              <Button slot="next" className={styles.inner} aria-label={text('next-month')}>
                <ForwardIcon />
              </Button>
            </header>
            <CalendarGrid>{(day) => <CalendarCell date={day} className={styles.day ?? ''} />}</CalendarGrid>
          </Calendar>
        </Dialog>
      </Popover>
    </DatePicker>
  );
}

/** Only the visible choices are in the page, because an archive can have thousands of tags. */
function Choices<Item extends Name>({ children }: { children?: (item: Item) => ReactNode }) {
  const { text } = useLanguage();
  return (
    <Popover className={`${styles.popover} ${styles.below}`}>
      <Virtualizer layout={ListLayout} layoutOptions={{ estimatedRowHeight: 32, padding: 4 }}>
        <ListBox
          className={styles.choices}
          renderEmptyState={() => <p className={styles.nothing}>{text('no-match')}</p>}
        >
          {(item: Item) => (
            <ListBoxItem className={styles.choice} textValue={item.name}>
              {children?.(item) ?? item.name}
            </ListBoxItem>
          )}
        </ListBox>
      </Virtualizer>
    </Popover>
  );
}

/** `onEmpty` is only for the user. React Aria also empties the text for a moment while a new name loads. */
function ChoiceInput({ isReadOnly, onEmpty }: { isReadOnly: boolean; onEmpty?: () => void }) {
  const { text } = useLanguage();
  return (
    <div className={styles.input}>
      <Input onChange={(event) => event.target.value === '' && onEmpty?.()} />
      {!isReadOnly && (
        <Button className={styles.inner} aria-label={text('show-choices')}>
          <DownIcon />
        </Button>
      )}
    </div>
  );
}

/**
 * Picks one entry of a list by typing a part of its name. An empty text means
 * no entry. A value that is not in the list, because the user may not see it,
 * stays until the user picks another one.
 */
export function ChoiceField({
  label,
  value,
  onChange,
  error,
  hint,
  items,
  isReadOnly = false,
}: FieldProps<number | null> & { items: Name[] }) {
  const clear = () => items.some(({ id }) => id === value) && onChange(null);
  return (
    <ComboBox
      className={styles.field}
      defaultItems={items}
      value={value}
      onChange={(key) => (typeof key === 'number' ? onChange(key) : clear())}
      isInvalid={!!error}
      isReadOnly={isReadOnly}
      allowsEmptyCollection
    >
      <Label className={styles.label}>{label}</Label>
      <ChoiceInput isReadOnly={isReadOnly} onEmpty={clear} />
      <Notes hint={hint} error={error} />
      <Choices />
    </ComboBox>
  );
}

/** Picks any number of tags. The chosen ones stand below the field and can be removed there. */
export function TagsField({
  label,
  value,
  onChange,
  error,
  hint,
  items,
  isReadOnly = false,
}: FieldProps<number[]> & { items: DocumentTag[] }) {
  const { text } = useLanguage();
  return (
    <ComboBox
      className={styles.field}
      defaultItems={items}
      selectionMode="multiple"
      value={value}
      onChange={(keys) => onChange(keys.map(Number))}
      isInvalid={!!error}
      isReadOnly={isReadOnly}
      allowsEmptyCollection
    >
      <Label className={styles.label}>{label}</Label>
      <ChoiceInput isReadOnly={isReadOnly} />
      <ComboBoxValue<DocumentTag> className={styles.chosen ?? ''}>
        {({ selectedItems }) => (
          <TagGroup
            aria-label={label}
            {...(!isReadOnly && {
              onRemove: (keys) => onChange(value.filter((id) => !keys.has(id))),
            })}
          >
            <TagList
              className={styles.tags}
              items={selectedItems.filter((item) => item !== null)}
              renderEmptyState={() => <span className={styles.hint}>{text('no-tags')}</span>}
            >
              {(tag) => (
                <Tag
                  className={styles.tag}
                  textValue={tag.name}
                  style={{ backgroundColor: tag.color, color: tag.text_color }}
                >
                  {tag.name}
                  {!isReadOnly && (
                    <Button slot="remove" aria-label={text('remove')}>
                      <CrossIcon />
                    </Button>
                  )}
                </Tag>
              )}
            </TagList>
          </TagGroup>
        )}
      </ComboBoxValue>
      <Notes hint={hint} error={error} />
      <Choices<DocumentTag>>
        {(tag) => (
          <>
            <span className={styles.swatch} style={{ backgroundColor: tag.color }} />
            {tag.name}
          </>
        )}
      </Choices>
    </ComboBox>
  );
}
