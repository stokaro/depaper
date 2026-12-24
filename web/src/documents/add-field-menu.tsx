import { useState } from 'react';
import {
  Autocomplete,
  Dialog,
  DialogTrigger,
  Input,
  ListBox,
  ListBoxItem,
  Popover,
  SearchField,
  Text,
} from 'react-aria-components';
import type { CustomField } from '../api/client.ts';
import { ActionButton } from '../parts/button.tsx';
import { PlusIcon } from '../parts/icons.tsx';
import { hasWords } from '../parts/match.ts';
import { hasMouse } from '../parts/media.ts';
import { useLanguage } from '../text/language.tsx';
import styles from './add-field-menu.module.css';
import { typeNames } from './custom-text.ts';

/**
 * A button that opens a list of the fields that the document does not have. The list stays open, so that the
 * user can add several fields one after the other.
 */
export function AddFieldMenu({
  fields,
  isOpen,
  onOpenChange,
  onAdd,
  onCreate,
}: {
  /** Nothing while the fields load. */
  fields: CustomField[] | undefined;
  isOpen: boolean;
  onOpenChange: (isOpen: boolean) => void;
  onAdd: (field: CustomField) => void;
  /** Opens the dialog for a new field with what the user has typed. Without it, the user may not add one. */
  onCreate: ((name: string) => void) | undefined;
}) {
  const { text } = useLanguage();
  return (
    <DialogTrigger isOpen={isOpen} onOpenChange={onOpenChange}>
      <ActionButton>
        <PlusIcon />
        {text('add-field')}
      </ActionButton>
      <Popover className={styles.popover ?? ''} placement="top start">
        <Dialog aria-label={text('add-field')} className={styles.dialog ?? ''}>
          <Entries fields={fields} onAdd={onAdd} onCreate={onCreate} />
        </Dialog>
      </Popover>
    </DialogTrigger>
  );
}

function Entries({
  fields,
  onAdd,
  onCreate,
}: {
  fields: CustomField[] | undefined;
  onAdd: (field: CustomField) => void;
  onCreate: ((name: string) => void) | undefined;
}) {
  const { text } = useLanguage();
  const [typed, setTyped] = useState('');
  const [news, setNews] = useState('');
  const found = fields?.filter(({ name }) => hasWords(name, typed)) ?? [];
  const add = (field: CustomField) => {
    setTyped('');
    setNews(text('field-added', { name: field.name }));
    onAdd(field);
  };
  const nothing = () => {
    if (!fields) return text('loading');
    return text(fields.length ? 'no-match' : 'no-more-fields');
  };
  return (
    <>
      {/* Enter adds a field only if it is clear which one, so nothing is marked before the user presses an arrow. */}
      <Autocomplete inputValue={typed} onInputChange={setTyped} disableAutoFocusFirst>
        <SearchField
          aria-label={text('search-in', { name: text('title-custom-fields') })}
          autoFocus={hasMouse()}
          className={styles.search ?? ''}
          onKeyDown={(event) => {
            const isMarked = (event.target as Element).getAttribute('aria-activedescendant');
            if (event.key !== 'Enter' || isMarked) return;
            event.preventDefault();
            const [only] = found;
            if (only && found.length === 1) add(only);
          }}
        >
          <Input placeholder={text('search-in', { name: text('title-custom-fields') })} />
        </SearchField>
        <ListBox
          aria-label={text('title-custom-fields')}
          className={styles.list ?? ''}
          items={found}
          dependencies={[text]}
          renderEmptyState={() => <p className={styles.nothing}>{nothing()}</p>}
          onAction={(id) => {
            const field = found.find((one) => one.id === id);
            if (field) add(field);
          }}
        >
          {(field) => (
            <ListBoxItem className={styles.entry ?? ''} textValue={field.name}>
              <Text slot="label" className={styles.name} dir="auto">
                {field.name}
              </Text>
              <Text slot="description" className={styles.type}>
                {text(typeNames[field.data_type])}
              </Text>
            </ListBoxItem>
          )}
        </ListBox>
      </Autocomplete>
      <p role="status" className={styles.unseen}>
        {news}
      </p>
      {onCreate && (
        <div className={styles.end}>
          <ActionButton onPress={() => onCreate(typed.trim())}>
            {typed.trim() ? text('create-name', { name: typed.trim() }) : text('new-field')}
          </ActionButton>
        </div>
      )}
    </>
  );
}
