import { type ReactNode, useState } from 'react';
import { GridList, GridListItem } from 'react-aria-components';
import { Link } from 'react-router';
import { type CustomField, RequestError } from '../api/client.ts';
import { TagLabel } from '../documents/tag-label.tsx';
import { notify } from '../notices/store.ts';
import { PreviewControl } from '../viewer/preview-control.tsx';
import { PrintButton } from '../viewer/print.tsx';
import { ActionButton, IconButton } from './button.tsx';
import { CheckField } from './check-field.tsx';
import { ChoiceField, type Typed } from './choice-fields.tsx';
import { ChoiceTable } from './choice-table.tsx';
import { ColorField } from './color-field.tsx';
import { CopyButton } from './copy-button.tsx';
import { CopyId } from './copy-id.tsx';
import { type CustomEntry, CustomValueField } from './custom-value-field.tsx';
import { DateField } from './date-field.tsx';
import { Dialog } from './dialog.tsx';
import { TextInputField, WholeNumberField } from './fields.tsx';
import styles from './gallery-page.module.css';
import { DownIcon, SettingsIcon, TagIcon, TrashIcon } from './icons.tsx';
import { ListLine } from './list-line.tsx';
import { Loading } from './loading.tsx';
import { Markdown } from './markdown.tsx';
import { Action, ActionLine, MenuOf } from './menu.tsx';
import { EmptyState, Failure, Message } from './message.tsx';
import { Page } from './page.tsx';
import { usePeople } from './people.ts';
import { RemovalQuestion } from './removal-question.tsx';
import { useRowSelection } from './row-selection.ts';
import { type Option, SelectField } from './select-field.tsx';
import { noSharing, type SharingTyped, writeSharing } from './sharing.ts';
import { SharingDialog, type SharingWay } from './sharing-dialog.tsx';
import { Table } from './table.tsx';
import { Tabs } from './tabs.tsx';
import { TagsField } from './tags-field.tsx';
import type { Unclear } from './unclear.ts';
import { When } from './when.tsx';

const tag = (id: number, name: string, color: string, text_color: string) => ({
  id,
  name,
  color,
  text_color,
  parent: null,
  is_inbox_tag: id === 1,
  document_count: id * 7,
});
const tags = [tag(1, 'Inbox', '#1f6f8b', '#ffffff'), tag(2, 'Tax', '#f2c66d', '#000000')];

const lengths = [
  { id: 'short', label: 'Short', note: '3/9/24' },
  { id: 'long', label: 'Long', note: 'March 9, 2024' },
] as const satisfies Option<string>[];

/** The documents of dev/files.ts, in the same order. */
const files = [
  'text/plain',
  'text/plain',
  'text/csv',
  'image/png',
  'image/svg+xml',
  'image/tiff',
  'image/heic',
  'text/html',
  'message/rfc822',
  'application/pdf',
  'application/pdf',
  'application/pdf',
  'application/pdf',
].map((mime_type, index) => ({
  id: 900_001 + index,
  title: `${mime_type} ${index + 1}`,
  mime_type,
  archived_file_name: null,
  root_document: null,
  versions: [],
}));

function Sample({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className={styles.sample} aria-label={title}>
      <h2>{title}</h2>
      {children}
    </section>
  );
}

type Example = Pick<CustomField, 'name' | 'data_type' | 'extra_data'> & {
  error?: string;
  isReadOnly?: boolean;
};

const extra_data = { select_options: [{ id: 'a', label: 'Open' }], default_currency: 'EUR' };
const customFields: Example[] = [
  { name: 'Long text', data_type: 'longtext', extra_data },
  { name: 'Link', data_type: 'url', extra_data },
  { name: 'Optional date', data_type: 'date', extra_data },
  { name: 'Yes, no or open', data_type: 'boolean', extra_data },
  { name: 'Whole number', data_type: 'integer', extra_data },
  { name: 'Number with an error', data_type: 'float', extra_data, error: 'This number is too large.' },
  { name: 'Amount', data_type: 'monetary', extra_data },
  { name: 'Amount that cannot be changed', data_type: 'monetary', extra_data, isReadOnly: true },
  { name: 'Choice that is gone', data_type: 'select', extra_data },
  { name: 'Documents', data_type: 'documentlink', extra_data },
];

const examples: Record<string, CustomEntry> = {
  'Long text': 'One line\nand another one',
  Link: 'https://example.test/',
  'Optional date': '9999-12-31',
  'Yes, no or open': true,
  'Whole number': 2026,
  'Number with an error': 1234.5,
  Amount: 'EUR99.90',
  'Amount that cannot be changed': 'USD12.00',
  'Choice that is gone': 'b',
  Documents: [1, 2, 999_999],
};

/** The dialog for the access of many objects. Its first page comes with the changes of many documents. */
function ManyObjects({ isOpen, onClose }: { isOpen: boolean; onClose: () => void }) {
  const [value, setValue] = useState(noSharing);
  const [typed, setTyped] = useState<SharingTyped>({});
  const [way, onWay] = useState<SharingWay>('merge');
  const people = usePeople(isOpen);
  return (
    <SharingDialog
      target={{ count: 12, way, onWay }}
      isOpen={isOpen}
      onClose={onClose}
      onSave={() => {
        notify({ kind: 'good', text: JSON.stringify({ way, ...writeSharing(value) }) });
        onClose();
      }}
      isSaving={false}
      fields={{
        value,
        onChange: (field, next) => setValue((before) => ({ ...before, [field]: next })),
        typed,
        onTyped: (field, next) =>
          setTyped(({ [field]: _, ...others }) => (next ? { ...others, [field]: next } : others)),
        people,
      }}
    />
  );
}

/** A list with pages, whose rows the user can choose and remove. */
function Letters() {
  const [letters, setLetters] = useState(() =>
    Array.from({ length: 8 }, (_, index) => ({ id: index + 1, name: `Letter ${index + 1}` })),
  );
  const [page, setPage] = useState(1);
  const [isAsking, setAsking] = useState(false);
  const shown = letters.slice(page * 5 - 5, page * 5);
  const selection = useRowSelection(shown.map(({ id }) => id));
  const count = selection.ids.length;
  return (
    <>
      <ActionButton isDisabled={!count} onPress={() => setAsking(true)}>
        {'Remove the chosen letters'}
      </ActionButton>
      <ChoiceTable
        label="Letters"
        items={shown}
        columns={[
          { id: 'name', title: 'Name', width: '1fr', cell: ({ name }) => name, isName: true },
          { id: 'pages', title: 'Pages', width: 'max-content', cell: ({ id }) => id * 2 },
        ]}
        nameOf={({ name }) => name}
        selection={selection}
        isFixed={({ id }) => id === 3}
      />
      <ListLine isBusy={false} page={page} pages={Math.ceil(letters.length / 5)} onPage={setPage}>
        {count ? `${count} chosen` : `${letters.length} letters`}
      </ListLine>
      <RemovalQuestion
        title="Remove the letters?"
        confirm="Remove"
        isOpen={isAsking}
        onClose={() => setAsking(false)}
        onConfirm={() => {
          setAsking(false);
          setLetters(letters.filter(({ id }) => !selection.ids.includes(id)));
          setPage(1);
        }}
      >
        <p>{`You have chosen ${count}.`}</p>
      </RemovalQuestion>
    </>
  );
}

const markdown =
  '**Paid** by [the bank](https://example.test/a), see:\n\n- [x] the bill\n- [ ] `ASN 42`\n\n> Keep it.';

/**
 * All common parts on one page, at the address /parts. It is for contributors
 * and for the browser tests, and it is not in a release. Its texts are
 * examples, so they are not in the catalog.
 */
export function GalleryPage() {
  const [title, setTitle] = useState('Water bill');
  const [serial, setSerial] = useState<number | null>(1042);
  const [date, setDate] = useState<string | Unclear>('2026-03-02');
  const [choice, setChoice] = useState<number | null>(1);
  const [chosen, setChosen] = useState([1, 2, 98, 99]);
  const [typed, setTyped] = useState<Record<string, Typed | undefined>>({});
  const [values, setValues] = useState(examples);
  const [length, setLength] = useState<(typeof lengths)[number]['id']>('short');
  const [isOn, setOn] = useState(true);
  const [color, setColor] = useState<string | Unclear>('#7722aa');
  const [added] = useState(() => Date.now() - 3 * 60 * 60 * 1000);
  const [open, setOpen] = useState<'form' | 'question' | 'access'>();
  const close = () => setOpen(undefined);
  return (
    <Page title="Common parts" actions={<CopyId id={42} />}>
      <Sample title="A text with Markdown">
        <Markdown level={2} text={markdown} />
      </Sample>
      <Sample title="Buttons">
        <div className={styles.row}>
          <ActionButton main>{'Save'}</ActionButton>
          <ActionButton>{'Discard changes'}</ActionButton>
          <ActionButton isDisabled>{'Not now'}</ActionButton>
          <IconButton label="Move to the trash" icon={<TrashIcon />} />
          <CopyButton value="ASN00042" name="ASN00042" />
          <MenuOf
            aria-label="More"
            button={
              <ActionButton>
                {'More'}
                <DownIcon />
              </ActionButton>
            }
          >
            <Action icon={<TagIcon />}>{'Add a tag'}</Action>
            <Action isDisabled>{'Merge'}</Action>
            <ActionLine />
            <Action icon={<SettingsIcon />} href="/settings">
              {'Settings'}
            </Action>
          </MenuOf>
        </div>
      </Sample>
      <Sample title="Fields">
        <div className={styles.fields}>
          <TextInputField label="Title" value={title} onChange={setTitle} hint="A hint stays visible." />
          <TextInputField
            label="Title with an error"
            value={title}
            onChange={setTitle}
            error="Use at most 128 characters."
          />
          <TextInputField label="Title that cannot be changed" value={title} onChange={setTitle} isReadOnly />
          <WholeNumberField label="Number" value={serial} onChange={setSerial} />
          <DateField label="Date" value={date} onChange={setDate} />
          <SelectField
            label="One of a few"
            value={length}
            onChange={setLength}
            groups={[{ title: 'Lengths', options: lengths }]}
          />
          <CheckField
            label="Yes or no"
            hint="A press on the text changes it too."
            value={isOn}
            onChange={setOn}
          />
          <ColorField label="Color" value={color} onChange={setColor} standard="#0b5468" />
          <p>
            {'Added '}
            <When time={added} />
            {', a time in words'}
          </p>
          <ChoiceField
            label="One of a list"
            items={tags}
            value={choice}
            onChange={setChoice}
            typed={typed.one}
            onTyped={(one) => setTyped({ ...typed, one })}
          />
          <TagsField
            label="Many of a list"
            items={tags}
            value={chosen}
            onChange={setChosen}
            typed={typed.many}
            onTyped={(many) => setTyped({ ...typed, many })}
          />
        </div>
      </Sample>
      <Sample title="Values">
        <div className={styles.fields}>
          {customFields.map((field) => (
            <CustomValueField
              key={field.name}
              field={field}
              value={values[field.name] ?? null}
              onChange={(value) => setValues((before) => ({ ...before, [field.name]: value }))}
              typed={typed[field.name]}
              onTyped={(next) => setTyped((before) => ({ ...before, [field.name]: next }))}
              error={field.error}
              isReadOnly={field.isReadOnly}
            />
          ))}
        </div>
      </Sample>
      <Sample title="Messages and notifications">
        <Message kind="good">{'The document is saved.'}</Message>
        <Message kind="info">{'This list shows only the documents that you may see.'}</Message>
        <Failure
          error={new RequestError(400, { title: ['The title is too long.'] })}
          onRetry={() => notify({ kind: 'info', text: 'Tried again.' })}
        />
        <div className={styles.row}>
          <ActionButton onPress={() => notify({ kind: 'good', text: 'The tag is saved.' })}>
            {'Show a notification'}
          </ActionButton>
          <ActionButton
            onPress={() =>
              notify({
                kind: 'alarm',
                text: 'The mail account does not answer.',
                details: 'Timeout after 30 s',
              })
            }
          >
            {'Show an alarm'}
          </ActionButton>
        </div>
      </Sample>
      <Sample title="Dialogs">
        <div className={styles.row}>
          <ActionButton onPress={() => setOpen('form')}>{'Open a form'}</ActionButton>
          <ActionButton onPress={() => setOpen('question')}>{'Ask a question'}</ActionButton>
          <ActionButton onPress={() => setOpen('access')}>{'Share many objects'}</ActionButton>
        </div>
        <ManyObjects isOpen={open === 'access'} onClose={close} />
        <Dialog
          isForm
          title="New tag"
          isOpen={open === 'form'}
          onClose={close}
          actions={
            <>
              <ActionButton main onPress={close}>
                {'Save'}
              </ActionButton>
              <ActionButton onPress={close}>{'Cancel'}</ActionButton>
            </>
          }
        >
          <TextInputField label="Name" value={title} onChange={setTitle} />
        </Dialog>
        <Dialog
          isAlert
          title="Delete the tag?"
          isOpen={open === 'question'}
          actions={
            <>
              <ActionButton main onPress={close}>
                {'Delete'}
              </ActionButton>
              <ActionButton onPress={close}>{'Keep it'}</ActionButton>
            </>
          }
        >
          <p>{'12 documents have this tag. They stay in the archive.'}</p>
        </Dialog>
      </Sample>
      <Sample title="Tabs">
        <Tabs label="Parts of a page">
          <Link to="/parts" aria-current="page">
            {'The open part'}
          </Link>
          <Link to="/settings">{'Another part'}</Link>
        </Tabs>
      </Sample>
      <Sample title="Table">
        <Table
          label="Tags"
          items={tags}
          columns={[
            { title: 'Name', cell: (item) => <TagLabel tag={item} /> },
            { title: 'Color', cell: (item) => item.color },
            { title: 'Documents', cell: (item) => item.document_count, isNumber: true },
          ]}
        />
      </Sample>
      <Sample title="Table with rows to choose">
        <Letters />
      </Sample>
      <Sample title="Files">
        <GridList
          aria-label="Files"
          className={styles.files ?? ''}
          items={files}
          onAction={(id) => notify({ kind: 'info', text: `Opened ${id}.` })}
        >
          {(file) => (
            <GridListItem textValue={file.title} className={styles.file ?? ''}>
              <span>{file.title}</span>
              <PreviewControl document={file} words={['monday', 'invented']} />
              <PrintButton document={file} isInList />
            </GridListItem>
          )}
        </GridList>
      </Sample>
      <Sample title="Empty and loading">
        <EmptyState title="No tags yet.">
          <p>{'A tag groups documents of any type. A document can have many.'}</p>
          <ActionButton main>{'Add a tag'}</ActionButton>
        </EmptyState>
        <Loading />
      </Sample>
    </Page>
  );
}
