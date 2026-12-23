import { useMutation, useQueryClient } from '@tanstack/react-query';
import { type FormEvent, useState } from 'react';
import { api, body, type Document, type Name, RequestError, type Tag } from '../api/client.ts';
import { documentQuery } from '../api/queries.ts';
import { may } from '../pages/table.ts';
import { ActionButton } from '../parts/button.tsx';
import { ChoiceField, DateField, TagsField, TextInputField, WholeNumberField } from '../parts/fields.tsx';
import { useFailureText } from '../parts/message.tsx';
import { useUnsaved } from '../parts/unsaved.tsx';
import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './document-form.module.css';
import { afterSave, type Draft, edit, shown } from './draft.ts';

type Fields = Pick<
  Document,
  'title' | 'archive_serial_number' | 'created' | 'correspondent' | 'document_type' | 'tags'
>;

const fieldsOf = (document: Document): Fields => ({
  title: document.title,
  archive_serial_number: document.archive_serial_number,
  created: document.created,
  correspondent: document.correspondent,
  document_type: document.document_type,
  tags: document.tags,
});

interface DocumentFormProps {
  document: Document;
  /** A list is undefined if the user may not view this type. The form has no field for it then. */
  correspondents: Name[] | undefined;
  documentTypes: Name[] | undefined;
  tags: Tag[] | undefined;
}

export function DocumentForm({ document, correspondents, documentTypes, tags }: DocumentFormProps) {
  const { text } = useLanguage();
  const queries = useQueryClient();
  const [draft, setDraft] = useState<Draft<Fields>>({ stored: fieldsOf(document), edits: {} });
  const [loaded, setLoaded] = useState(document);
  if (loaded !== document) {
    // The document was loaded again, and somebody else may have changed it.
    setLoaded(document);
    setDraft(afterSave(draft, {}, fieldsOf(document)));
  }
  const mayChange = may(useMyself(), 'change_document');
  const values = shown(draft);
  const changed = Object.keys(draft.edits).length > 0;
  useUnsaved(changed, `/documents/${document.id}`);

  const save = useMutation({
    mutationFn: async (changes: Partial<Fields>) =>
      body(await api.PATCH('/api/documents/{id}/', { params: { path: { id: document.id } }, body: changes })),
    onSuccess: async (answer, sent) => {
      const { queryKey } = documentQuery(document.id);
      // Somebody has taken the right to view documents away. The page asks again and shows the reason.
      if (!('title' in answer)) return queries.invalidateQueries({ queryKey });
      setDraft((current) => afterSave(current, sent, fieldsOf(answer)));
      // An answer that is still on its way can be older than this one.
      await queries.cancelQueries({ queryKey });
      queries.setQueryData(queryKey, answer);
      queries.invalidateQueries({ queryKey: ['documents'] });
    },
  });
  const reasons = save.error instanceof RequestError ? save.error.reasons : {};
  const failureText = useFailureText();
  const words = Object.values(reasons).join(' ');
  // The words of the server say what is wrong with a value. For the rest, they are only an addition.
  const needsText = save.error instanceof RequestError && ['forbidden', 'busy'].includes(save.error.kind);

  const field = <FieldName extends keyof Fields>(name: FieldName) => ({
    value: values[name],
    onChange: (value: Fields[FieldName]) => setDraft((current) => edit(current, name, value)),
    error: reasons[name],
    isReadOnly: !mayChange,
  });
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (changed && !save.isPending) save.mutate(draft.edits);
  };

  return (
    <form className={styles.form} onSubmit={submit} noValidate>
      <TextInputField label={text('field-title')} {...field('title')} />
      <WholeNumberField
        label={text('field-serial')}
        hint={text('field-serial-hint')}
        {...field('archive_serial_number')}
      />
      <DateField label={text('field-created')} {...field('created')} />
      {correspondents && (
        <ChoiceField label={text('field-correspondent')} items={correspondents} {...field('correspondent')} />
      )}
      {documentTypes && (
        <ChoiceField label={text('field-type')} items={documentTypes} {...field('document_type')} />
      )}
      {tags && <TagsField label={text('field-tags')} items={tags} {...field('tags')} />}
      {mayChange && (
        <div className={styles.actions}>
          <ActionButton main type="submit" isDisabled={!changed || save.isPending}>
            {text(save.isPending ? 'saving' : 'save')}
          </ActionButton>
          <ActionButton
            isDisabled={!changed}
            onPress={() => {
              save.reset();
              setDraft((current) => ({ ...current, edits: {} }));
            }}
          >
            {text('discard')}
          </ActionButton>
          <p role="status">{save.isSuccess && !changed && text('saved')}</p>
        </div>
      )}
      {save.isError && (
        <p role="alert" className={styles.failure}>
          {needsText && `${failureText(save.error)} `}
          {words || (!needsText && text('request-failed'))}
        </p>
      )}
    </form>
  );
}
