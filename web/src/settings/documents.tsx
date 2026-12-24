import { may, type Right } from '../pages/table.ts';
import { SelectField } from '../parts/select-field.tsx';
import { useMyself } from '../start/app.tsx';
import type { MessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import { Group, Pick, Switch, VisibleList } from './fields.tsx';
import styles from './settings-page.module.css';
import { useForm } from './use-settings-form.ts';

export function DocumentSettings() {
  return (
    <div className={styles.columns}>
      <div>
        <List />
        <DocumentPage />
        <Preview />
        <Notes />
      </div>
      <div>
        <Suggestions />
        <Changes />
        <Editor />
      </div>
    </div>
  );
}

const sizes = [10, 25, 50, 100] as const;

function List() {
  const { text } = useLanguage();
  const { number } = useFormats();
  const { value, change, isReadOnly } = useForm();
  const label = text('page-size');
  const options = sizes.map((size) => ({ id: String(size), label: number(size) }));
  return (
    <Group title={text('settings-list')}>
      <SelectField
        label={label}
        value={String(value('documentListSize'))}
        onChange={(next) => {
          const size = sizes.find((one) => String(one) === next);
          if (size) change('documentListSize', size);
        }}
        groups={[{ title: label, options }]}
        isReadOnly={isReadOnly}
      />
      <Switch name="tags.show_hierarchy" label={text('tags-with-path')} hint={text('tags-with-path-hint')} />
    </Group>
  );
}

/** The fields that a user can hide, with the right that somebody needs to have them on the page at all. */
const documentFields = [
  { id: 'archive_serial_number', name: 'field-serial' },
  { id: 'correspondent', name: 'field-correspondent', right: 'view_correspondent' },
  { id: 'document_type', name: 'field-type', right: 'view_documenttype' },
  { id: 'storage_path', name: 'field-path', right: 'view_storagepath' },
  { id: 'tags', name: 'field-tags', right: 'view_tag' },
] as const satisfies { id: string; name: MessageId; right?: Right }[];

function DocumentPage() {
  const { text } = useLanguage();
  const myself = useMyself();
  const fields = documentFields.filter((field) => !('right' in field) || may(myself, field.right));
  return (
    <Group title={text('settings-document')}>
      <VisibleList
        name="document_details.hidden_fields"
        title={text('settings-fields')}
        hint={text('settings-fields-hint')}
        options={fields.map(({ id, name }) => ({ id, label: text(name) }))}
      />
      <Switch name="document_editing.remove_inbox_tags" label={text('save-without-inbox')} />
    </Group>
  );
}

function Preview() {
  const { text } = useLanguage();
  return (
    <Group title={text('settings-preview')}>
      <Switch name="document_details.native_pdf_viewer" label={text('viewer-native')} />
      <Pick
        name="document_details.pdf_viewer_zoom_setting"
        label={text('viewer-zoom')}
        hint={text('viewer-zoom-hint')}
        options={[
          { id: 'page-width', label: text('zoom-page-width') },
          { id: 'page-fit', label: text('zoom-page-fit') },
        ]}
      />
      <Switch name="document_editing.overlay_thumbnail" label={text('viewer-thumbnail')} />
    </Group>
  );
}

function Notes() {
  const { text } = useLanguage();
  return (
    <Group title={text('section-notes')} planned={[160]}>
      <Switch name="notes_enabled" label={text('notes-on')} hint={text('notes-on-hint')} />
    </Group>
  );
}

function Suggestions() {
  const { text } = useLanguage();
  const hasAi = useMyself().settings.ai_enabled === true;
  return (
    <Group title={text('settings-suggestions')} planned={[159]}>
      <Switch name="document_editing.auto_suggest" label={text('suggestions-auto')} />
      {hasAi && (
        <Pick
          name="document_editing.suggestion_source"
          label={text('suggestions-source')}
          options={[
            { id: 'ml', label: text('suggestions-learned') },
            { id: 'ai', label: text('suggestions-ai') },
            { id: 'both', label: text('suggestions-both') },
          ]}
        />
      )}
    </Group>
  );
}

function Changes() {
  const { text } = useLanguage();
  return (
    <Group title={text('settings-bulk')} planned={[155]}>
      <Switch name="bulk_edit.confirmation_dialogs" label={text('bulk-ask')} />
      <Switch name="bulk_edit.apply_on_close" label={text('bulk-on-close')} />
    </Group>
  );
}

function Editor() {
  const { text } = useLanguage();
  return (
    <Group title={text('settings-editor')} planned={[217]}>
      <Pick
        name="document_editing.default_edit_mode"
        label={text('editor-result')}
        options={[
          { id: 'create', label: text('editor-new-document') },
          { id: 'update', label: text('editor-new-version') },
        ]}
      />
    </Group>
  );
}
