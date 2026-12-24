import { type ReactNode, useState } from 'react';
import { GridList, GridListItem } from 'react-aria-components';
import { RequestError } from '../api/client.ts';
import { TagLabel } from '../documents/tag-label.tsx';
import { notify } from '../notices/store.ts';
import { PreviewControl } from '../viewer/preview-control.tsx';
import { PrintButton } from '../viewer/print.tsx';
import { ActionButton, IconButton } from './button.tsx';
import { CheckField } from './check-field.tsx';
import { ChoiceField, TagsField, type Typed } from './choice-fields.tsx';
import { CopyId } from './copy-id.tsx';
import { DateField } from './date-field.tsx';
import { Dialog } from './dialog.tsx';
import { TextInputField, WholeNumberField } from './fields.tsx';
import styles from './gallery-page.module.css';
import { DownIcon, SettingsIcon, TagIcon, TrashIcon } from './icons.tsx';
import { Loading } from './loading.tsx';
import { Action, ActionLine, MenuOf } from './menu.tsx';
import { EmptyState, Failure, Message } from './message.tsx';
import { Page } from './page.tsx';
import { type Option, SelectField } from './select-field.tsx';
import { Table } from './table.tsx';
import { When } from './when.tsx';

const tag = (id: number, name: string, color: string, text_color: string) => ({
  id,
  name,
  color,
  text_color,
  parent: null,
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
}));

function Sample({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className={styles.sample} aria-label={title}>
      <h2>{title}</h2>
      {children}
    </section>
  );
}

/**
 * All common parts on one page, at the address /parts. It is for contributors
 * and for the browser tests, and it is not in a release. Its texts are
 * examples, so they are not in the catalog.
 */
export function GalleryPage() {
  const [title, setTitle] = useState('Water bill');
  const [serial, setSerial] = useState<number | null>(1042);
  const [date, setDate] = useState('2026-03-02');
  const [choice, setChoice] = useState<number | null>(1);
  const [chosen, setChosen] = useState([1, 2]);
  const [typed, setTyped] = useState<{ one?: Typed | undefined; many?: Typed | undefined }>({});
  const [length, setLength] = useState<(typeof lengths)[number]['id']>('short');
  const [isOn, setOn] = useState(true);
  const [added] = useState(() => Date.now() - 3 * 60 * 60 * 1000);
  const [open, setOpen] = useState<'form' | 'question'>();
  const close = () => setOpen(undefined);
  return (
    <Page title="Common parts" actions={<CopyId id={42} />}>
      <Sample title="Buttons">
        <div className={styles.row}>
          <ActionButton main>{'Save'}</ActionButton>
          <ActionButton>{'Discard changes'}</ActionButton>
          <ActionButton isDisabled>{'Not now'}</ActionButton>
          <IconButton label="Move to the trash" icon={<TrashIcon />} />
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
        </div>
        <Dialog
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
