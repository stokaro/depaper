import { useMutation, useQueryClient } from '@tanstack/react-query';
import { type FormEvent, useEffect, useId, useRef, useState } from 'react';
import { ListBox, ListBoxItem } from 'react-aria-components';
import { api, body, RequestError } from '../api/client.ts';
import { isAway } from '../api/failure.ts';
import { viewsQuery } from '../api/queries.ts';
import { useDisplay } from '../documents/display.ts';
import { readOneOf, readTags } from '../documents/filters/choices.ts';
import { filtersFrom, withFilters } from '../documents/list-address.ts';
import type { Names } from '../documents/names.ts';
import { notify } from '../notices/store.ts';
import { ActionButton } from '../parts/button.tsx';
import { CheckField } from '../parts/check-field.tsx';
import type { Typed } from '../parts/choice-fields.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { TextInputField } from '../parts/fields.tsx';
import { Failure, Message } from '../parts/message.tsx';
import { usePeople } from '../parts/people.ts';
import { type Sharing, type SharingTyped, writeSharing } from '../parts/sharing.ts';
import { SharingFields } from '../parts/sharing-fields.tsx';
import { newestObjectAccess, newObjectAccess } from '../preferences/new-objects.ts';
import { readPreference } from '../preferences/table.ts';
import { useApp, useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { ImpossibleFilters } from './impossible-filters.tsx';
import { pictureTexts } from './picture-names.ts';
import { type PictureName, pictureNames } from './pictures.ts';
import { withoutRule } from './rules.ts';
import { type Shelf, withShown } from './shown-views.ts';
import { bodyOf, partsOf, partsOfList, type View } from './state.ts';
import type { ListPlace } from './use-place.ts';
import { ViewPicture } from './view-picture.tsx';
import styles from './views.module.css';

interface DialogProps {
  place: ListPlace;
  /** The view that the list belongs to. Its rules without a filter go into the new view too. */
  view: View | undefined;
  names: Names;
  /** The visible columns of the plain list. */
  columns: string[];
  isOpen: boolean;
  onClose: () => void;
}

/** Saves the list as a new view. */
export function SaveViewDialog(props: DialogProps) {
  // Each opening begins from new.
  return props.isOpen ? <OpenDialog {...props} /> : null;
}

/** The name of the only filter, for example the one of the tag. */
function suggestedName(address: URLSearchParams, names: Names): string {
  const filters = filtersFrom(address);
  if (Object.keys(filters).length !== 1) return '';
  const { chosen, excluded } = readTags(filters).choice;
  const found = [...(excluded.length ? [] : chosen.map((id) => names.tag?.get(id)?.name))];
  for (const kind of ['correspondent', 'document_type', 'storage_path'] as const) {
    const { ids, isNegated } = readOneOf(filters, kind).choice;
    if (!isNegated) found.push(...ids.map((id) => names[kind]?.get(id)?.name));
  }
  return (found.length === 1 && found[0]) || filters.text || filters.title_search || '';
}

const sharingFields = ['owner', 'view_users', 'view_groups', 'change_users', 'change_groups'] as const;

function OpenDialog({ place, view, names, columns, onClose }: DialogProps) {
  const { text } = useLanguage();
  const formId = useId();
  const { preferences } = useApp();
  const { user } = useMyself();
  const queries = useQueryClient();
  const [{ form }] = useDisplay();
  const { address, setAddress } = place;
  const filters = filtersFrom(address);
  const [name, setName] = useState(() => suggestedName(address, names));
  const [icon, setIcon] = useState<PictureName>('funnel');
  const [shelves, setShelves] = useState<Record<Shelf, boolean>>({ sidebar: false, dashboard: false });
  const [sharing, setSharing] = useState<Partial<Sharing>>({});
  const [typed, setTyped] = useState<SharingTyped>({});
  const [isUnfolded, setUnfolded] = useState(false);
  const isHere = useRef(false);
  useEffect(() => {
    isHere.current = true;
    return () => {
      isHere.current = false;
    };
  }, []);

  const creating = useMutation({
    mutationFn: async () => {
      const usual = await newestObjectAccess(preferences, user.id);
      const parts = view ? partsOf(address, view) : partsOfList(address, { form, visible: columns });
      const access = writeSharing({ ...usual, ...sharing });
      return body(
        await api.POST('/api/saved_views/', {
          body: { ...bodyOf(parts), ...access, name: name.trim(), icon },
        }),
      );
    },
    onSuccess: async (created) => {
      // With another owner and without access, the answer has only the number.
      const isSeen = 'name' in created;
      const known = queries.getQueryData(viewsQuery.queryKey);
      if (isSeen && known) queries.setQueryData(viewsQuery.queryKey, new Map(known).set(created.id, created));
      notify({
        kind: 'good',
        text: text('view-created', { name: name.trim() }),
        ...(isSeen && { link: { to: `/view/${created.id}`, text: text('open-view') } }),
      });
      if (isHere.current) onClose();
      const wanted = (['sidebar', 'dashboard'] as const).filter((shelf) => shelves[shelf]);
      // The new view sorts itself in by its name, and views that the page does not know yet come too.
      const all = await queries.fetchQuery({ ...viewsQuery, staleTime: 0 }).catch(() => undefined);
      if (!wanted.length || !isSeen) return;
      const now = preferences.current();
      const before = wanted.map((shelf) => ({
        shelf,
        visible: readPreference(now, `saved_views.${shelf}_views_visible_ids`),
      }));
      // Without all views, nobody knows which IDs are dead.
      const alive = all ?? new Map(before.flatMap(({ visible }) => visible.map((id) => [id, undefined])));
      await preferences.change(withShown(before, created.id, alive)).catch(() => {
        notify({ kind: 'alarm', text: text('view-not-shown', { name: name.trim() }) });
      });
    },
    onError: (error) => {
      // Perhaps the server has made the view all the same. Then it is in the menu.
      if (isAway(error)) queries.invalidateQueries({ queryKey: viewsQuery.queryKey });
    },
  });

  const { error } = creating;
  const reasons = error instanceof RequestError ? error.reasons : {};
  const people = usePeople(isUnfolded);
  const access: Sharing = { ...newObjectAccess(preferences.current(), user.id), ...sharing };
  const impossible = withoutRule(filters);
  const isOpenText = Object.keys(typed).length > 0;
  const canSave = name.trim() !== '' && !impossible.length && !isOpenText && !creating.isPending;
  const submit = (event: FormEvent) => {
    event.preventDefault();
    // React sees the dialog inside of the page behind it.
    event.stopPropagation();
    if (canSave) creating.mutate();
  };
  const isAtField = 'name' in reasons || 'error' in reasons || 'owner' in reasons;
  return (
    <Dialog
      isForm
      title={text('save-view-title')}
      isOpen
      onClose={onClose}
      actions={
        <>
          <ActionButton main type="submit" form={formId} isDisabled={!canSave}>
            {text(creating.isPending ? 'saving' : 'save')}
          </ActionButton>
          <ActionButton onPress={onClose}>{text('cancel')}</ActionButton>
        </>
      }
    >
      <form id={formId} className={styles.form} onSubmit={submit} noValidate>
        <p>{text('save-view-help')}</p>
        <ImpossibleFilters
          impossible={impossible}
          filters={filters}
          names={names}
          onRemove={(filter) => setAddress((current) => withFilters(current, [filter]))}
        />
        <TextInputField
          label={text('name')}
          value={name}
          onChange={setName}
          error={reasons.name ?? reasons.error}
          autoFocus
        />
        <PictureField value={icon} onChange={setIcon} />
        {(['sidebar', 'dashboard'] as const).map((shelf) => (
          <CheckField
            key={shelf}
            label={text(shelf === 'sidebar' ? 'view-in-sidebar' : 'view-on-dashboard')}
            {...(!preferences.canSave && { hint: text('view-shelf-not-saved') })}
            value={shelves[shelf]}
            onChange={(isShown) => setShelves({ ...shelves, [shelf]: isShown })}
            isReadOnly={!preferences.canSave}
          />
        ))}
        <details
          className={styles.folded}
          open={isUnfolded}
          onToggle={({ currentTarget }) => setUnfolded(currentTarget.open)}
        >
          <summary>{text('access')}</summary>
          {isUnfolded && (
            <SharingFields
              value={access}
              onChange={(field, value) => setSharing({ ...sharing, [field]: value })}
              typed={typed}
              onTyped={(field, next: Typed | undefined) => {
                const { [field]: _, ...others } = typed;
                setTyped(next ? { ...others, [field]: next } : others);
              }}
              people={people}
              reasons={Object.fromEntries(
                sharingFields.flatMap((field) => (reasons[field] ? [[field, reasons[field]]] : [])),
              )}
            />
          )}
        </details>
        {isAway(error) ? (
          <Message kind="alarm">{text('view-create-unanswered')}</Message>
        ) : (
          error != null && !isAtField && <Failure error={error} />
        )}
      </form>
    </Dialog>
  );
}

/** The arrow keys go through the pictures. Each one has a name for somebody who cannot see it. */
function PictureField({ value, onChange }: { value: PictureName; onChange: (name: PictureName) => void }) {
  const { text } = useLanguage();
  return (
    <details className={styles.folded}>
      <summary>
        <span>
          {text('picture-is', { name: text(pictureTexts[value]) })}
          <ViewPicture name={value} />
        </span>
      </summary>
      <ListBox
        aria-label={text('picture')}
        layout="grid"
        className={styles.pictures ?? ''}
        selectionMode="single"
        disallowEmptySelection
        selectedKeys={[value]}
        onSelectionChange={(keys) => {
          const [next] = keys === 'all' ? [] : keys;
          if (next) onChange(next as PictureName);
        }}
      >
        {pictureNames.map((name) => (
          <ListBoxItem
            key={name}
            id={name}
            textValue={text(pictureTexts[name])}
            aria-label={text(pictureTexts[name])}
            className={styles.picture ?? ''}
          >
            <ViewPicture name={name} />
          </ListBoxItem>
        ))}
      </ListBox>
    </details>
  );
}
