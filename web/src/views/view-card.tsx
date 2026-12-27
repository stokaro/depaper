import { memo, useId, useState } from 'react';
import { type CustomKey, customIdOf, customKey, isCustomKey } from '../documents/custom-fields.ts';
import { type FieldId, type Form, fields, forms } from '../documents/display.ts';
import { shown as shownIn, Unanswered } from '../documents/draft.ts';
import type { CustomFields } from '../documents/use-custom-fields.ts';
import { ActionButton, IconButton } from '../parts/button.tsx';
import { CheckField } from '../parts/check-field.tsx';
import { TextInputField } from '../parts/fields.tsx';
import { PeopleIcon, TrashIcon } from '../parts/icons.tsx';
import { LaterDialog } from '../parts/later-dialog.tsx';
import { Failure, Message } from '../parts/message.tsx';
import { NumberField } from '../parts/number-field.tsx';
import { RowLink } from '../parts/row-link.tsx';
import { SelectField } from '../parts/select-field.tsx';
import { isUnclear } from '../parts/unclear.ts';
import { useApp } from '../start/app.tsx';
import type { MessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import { ColumnsField } from './columns-field.tsx';
import styles from './manage.module.css';
import { columnsFor, fieldsOf, openQuestions, type ViewDraft, type ViewFields } from './manage.ts';
import { PictureField } from './picture-field.tsx';
import { pictureTexts } from './picture-names.ts';
import type { PictureName } from './pictures.ts';
import type { View } from './state.ts';
import { reasonsFor, Undecided, type ViewsForm } from './use-manage.ts';
import { ViewPicture } from './view-picture.tsx';

const loadAccess = async () => (await import('./view-access.tsx')).ViewAccess;
const loadDeletion = async () => (await import('./view-deletion.tsx')).ViewDeletion;

export const formNames = {
  table: 'form-table',
  smallCards: 'form-small-cards',
  largeCards: 'form-large-cards',
} as const satisfies Record<Form, MessageId>;

/** The form of a view that names none. */
const usual = 'usual';

/** One view with all its fields. */
export const ViewCard = memo(function ViewCard({
  view,
  draft,
  failure,
  isInSidebar,
  isOnDashboard,
  edit,
  insist,
  show,
  forget,
  offered,
  custom,
}: {
  view: View;
  /** What the user has changed. */
  draft: ViewDraft | undefined;
  /** Why the last save has left this view out. */
  failure: unknown;
  isInSidebar: boolean;
  isOnDashboard: boolean;
  offered: readonly FieldId[];
  custom: CustomFields;
} & Pick<ViewsForm, 'edit' | 'insist' | 'show' | 'forget'>) {
  const { text } = useLanguage();
  const headingId = useId();
  const { preferences } = useApp();
  const { id, name } = view;
  const value = draft ? shownIn(draft) : fieldsOf(view);
  const access = view.user_access;
  const isFixed = access?.change !== true;
  const reasons = reasonsFor(failure);
  const hasReason = reasons.name !== undefined || reasons.page_size !== undefined;
  const [open, setOpen] = useState<'access' | 'deletion'>();
  const close = () => setOpen(undefined);

  const nameOf = (column: string): string => {
    if (!isCustomKey(column)) return text(fields[column as FieldId]?.name ?? 'column-unknown');
    return custom?.get(customIdOf(column) ?? 0)?.name ?? text('column-unknown');
  };
  const customKeys: CustomKey[] = [...(custom?.keys() ?? [])].map(customKey);
  const columns = columnsFor(value.display_fields, offered, customKeys);
  const inWords = (field: keyof ViewFields): string => {
    const { stored } = draft ?? { stored: fieldsOf(view) };
    const { [field]: one } = stored;
    if (one === null || isUnclear(one)) return text(field === 'display_mode' ? 'form-usual' : 'no-value');
    if (field === 'display_fields')
      return stored.display_fields.map(nameOf).join(', ') || text('columns-usual');
    if (field === 'icon') return text(pictureTexts[one as PictureName]);
    return field === 'display_mode' ? text(formNames[one as Form]) : String(one);
  };
  return (
    <section className={styles.card} aria-labelledby={headingId} data-view={id} tabIndex={-1}>
      <header className={styles.heading}>
        <ViewPicture name={view.icon} />
        <h2 id={headingId}>
          <RowLink to={`/view/${id}`}>
            <bdi>{name}</bdi>
          </RowLink>
        </h2>
        {draft && <span className={styles.changed}>{text('view-changed')}</span>}
        <span className={styles.tools}>
          {access?.share && (
            <IconButton
              label={text('access-title', { name })}
              icon={<PeopleIcon />}
              // After this, the user can be without the right to save.
              reason={draft && text('view-save-first')}
              onPress={() => setOpen('access')}
            />
          )}
          {access?.delete && (
            <IconButton
              label={text('view-delete', { name })}
              icon={<TrashIcon />}
              onPress={() => setOpen('deletion')}
            />
          )}
        </span>
      </header>
      {isFixed && <p className={styles.hint}>{text('view-fixed')}</p>}
      {isFixed && draft && <ActionButton onPress={() => forget(id)}>{text('discard')}</ActionButton>}
      {!isFixed &&
        openQuestions(draft).map((field) => (
          <Message
            key={field}
            kind="alarm"
            actions={
              <>
                <ActionButton onPress={() => draft && edit(view, field, draft.stored[field])}>
                  {text('conflict-take')}
                </ActionButton>
                <ActionButton onPress={() => insist(id, field)}>{text('conflict-keep')}</ActionButton>
              </>
            }
          >
            {text('label-conflict-value', { field: text(fieldNames[field]), value: inWords(field) })}
            {' – '}
            {text('view-conflict')}
          </Message>
        ))}
      <div className={styles.fieldsOfCard}>
        <TextInputField
          label={text('name')}
          value={value.name}
          onChange={(next) => edit(view, 'name', next)}
          error={reasons.name}
          isReadOnly={isFixed}
        />
        {isFixed ? (
          <p>{text('picture-is', { name: text(pictureTexts[value.icon as PictureName]) })}</p>
        ) : (
          <PictureField value={value.icon as PictureName} onChange={(next) => edit(view, 'icon', next)} />
        )}
        {(['sidebar', 'dashboard'] as const).map((shelf) => (
          <CheckField
            key={shelf}
            label={text(shelf === 'sidebar' ? 'view-in-sidebar' : 'view-on-dashboard')}
            {...(!preferences.canSave && { hint: text('view-shelf-not-saved') })}
            value={shelf === 'sidebar' ? isInSidebar : isOnDashboard}
            onChange={(isOn) => show(shelf, id, isOn)}
            isReadOnly={!preferences.canSave}
          />
        ))}
        <SelectField<Form | typeof usual>
          label={text('form')}
          value={value.display_mode ?? usual}
          onChange={(next) => edit(view, 'display_mode', next === usual ? null : next)}
          groups={[
            {
              title: text('form'),
              options: [
                { id: usual, label: text('form-usual') },
                ...forms.map((one) => ({ id: one, label: text(formNames[one]) })),
              ],
            },
          ]}
          isReadOnly={isFixed}
        />
        <NumberField
          isWhole
          label={text('view-page-size')}
          hint={text('view-page-size-help')}
          value={value.page_size}
          onChange={(next) => edit(view, 'page_size', next)}
          error={reasons.page_size}
          isReadOnly={isFixed}
        />
      </div>
      <ColumnsField
        {...columns}
        nameOf={nameOf}
        onChange={(next) => edit(view, 'display_fields', next)}
        isReadOnly={isFixed}
      />
      {failure instanceof Unanswered && <Message kind="alarm">{text('save-unanswered')}</Message>}
      {failure !== undefined &&
        !hasReason &&
        !(failure instanceof Undecided) &&
        !(failure instanceof Unanswered) && <Failure error={failure} />}
      <LaterDialog load={loadAccess} view={view} isOpen={open === 'access'} onClose={close} />
      <LaterDialog
        load={loadDeletion}
        view={view}
        isOpen={open === 'deletion'}
        onClose={close}
        onDeleted={() => forget(id, true)}
      />
    </section>
  );
});

const fieldNames = {
  name: 'name',
  icon: 'picture',
  page_size: 'view-page-size',
  display_mode: 'form',
  display_fields: 'visible-fields',
} as const satisfies Record<keyof ViewFields, MessageId>;
