import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useLayoutEffect, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { RequestError } from '../api/client.ts';
import {
  conflicts,
  type Draft,
  edit,
  hasArrived,
  isChanged,
  keepOwn,
  newDraft,
  refresh,
  refreshAfter,
  shown,
  stillUnanswered,
  Unanswered,
} from '../documents/draft.ts';
import type { Typed } from '../parts/choice-fields.tsx';
import { randomColor } from '../parts/color.ts';
import { type Matching, newMatching } from '../parts/matching.ts';
import { readSharing, type Sharing, writeSharing } from '../parts/sharing.ts';
import { isUnclear, type Unclear } from '../parts/unclear.ts';
import { newestObjectAccess, newObjectAccess } from '../preferences/new-objects.ts';
import { useApp, useMyself } from '../start/app.tsx';
import {
  changeLabel,
  createLabel,
  type Label,
  type LabelChange,
  type LabelKind,
  loadLabelsAgain,
  readLabel,
} from './kinds.ts';

/**
 * Everything that the dialog can change. Only a tag has a color, a parent and the mark for the inbox, and only a
 * storage path has a template in `path`.
 */
export interface LabelFields extends Matching, Sharing {
  name: string;
  color: string | Unclear;
  parent: number | null;
  is_inbox_tag: boolean;
  path: string;
}

export type LabelField = keyof LabelFields;

/** The fields with a name that is no choice yet. */
type LabelTyped = Partial<Record<'parent' | keyof Sharing, Typed>>;

const readFields = (label: Label): LabelFields => ({
  name: label.name,
  color: label.color ?? '',
  parent: label.parent ?? null,
  is_inbox_tag: label.is_inbox_tag === true,
  path: label.path ?? '',
  matching_algorithm: label.matching_algorithm,
  match: label.match,
  is_insensitive: label.is_insensitive,
  ...readSharing(label),
});

/** The body of a request with only these fields. A color that is none never comes here. */
export function writeFields(kind: LabelKind, fields: Partial<LabelFields>): LabelChange {
  const { color, parent, is_inbox_tag, path, name, matching_algorithm, match, is_insensitive, ...sharing } =
    fields;
  const own = { name: name?.trim(), matching_algorithm, match, is_insensitive };
  const ofTag = kind === 'tags' && { color: isUnclear(color) ? undefined : color, parent, is_inbox_tag };
  const ofPath = kind === 'storage_paths' && { path: path?.trim() };
  const given = Object.entries({ ...own, ...ofTag, ...ofPath }).filter(([, value]) => value !== undefined);
  return { ...Object.fromEntries(given), ...writeSharing(sharing) } as LabelChange;
}

/** The label as the server has it now. */
interface Answer {
  id: number;
  fields: LabelFields;
  /** The changes that this save had. */
  sent: Partial<LabelFields>;
}

export interface Saved {
  id: number;
  name: string;
  isNew: boolean;
  /** The user has typed something since the press on the button. It was not in this save. */
  hasMore: boolean;
}

/**
 * The server gets a typed name or template without the spaces around it. So a later comparison must not see them
 * either. An old one that has some stays as it is until the user changes it.
 */
const withoutSpaces = (draft: Draft<LabelFields>): Draft<LabelFields> =>
  (['name', 'path'] as const).reduce((next, field) => {
    const typed = next.edits[field];
    return typed === undefined ? next : edit(next, field, typed.trim());
  }, draft);

/** Without these, there is nothing to save. */
export const isEmpty = (kind: LabelKind, { name, path }: Pick<LabelFields, 'name' | 'path'>): boolean =>
  !name.trim() || (kind === 'storage_paths' && !path.trim());

/** Somebody else has changed the same field. The user has to decide before anything can be saved. */
export class Stop extends Error {}

interface Saving {
  draft: Draft<LabelFields>;
  /** The changes of a save before, if the server did not answer to it. */
  lost: Draft<LabelFields> | undefined;
}

/** The entries of the dialog, for a new label or for the one with this ID. */
export function useLabelForm({
  kind,
  id: given,
  suggested,
  onSaved,
  onFailed,
}: {
  kind: LabelKind;
  id: number | undefined;
  /** The name for a new label. */
  suggested: string;
  /** Both run also after the dialog is closed. */
  onSaved: (label: Saved) => void;
  onFailed: (name: string, error: Error) => void;
}) {
  const queries = useQueryClient();
  const { preferences } = useApp();
  const { user } = useMyself();
  /** The dialog can stay open after it has created a label. The next save then changes this one. */
  const [created, setCreated] = useState<number>();
  const id = given ?? created;
  const isNew = id === undefined;
  const [draft, setDraft] = useState<Draft<LabelFields> | undefined>(() =>
    isNew
      ? newDraft({
          name: suggested.trim(),
          color: randomColor(),
          parent: null,
          is_inbox_tag: false,
          path: '',
          ...newMatching,
          ...newObjectAccess(preferences.current(), user.id),
        })
      : undefined,
  );
  const [typed, setTyped] = useState<LabelTyped>({});
  const [hasTried, setTried] = useState(false);
  /** The last save was complete, but the form has newer entries. */
  const [hasMore, setMore] = useState(false);
  const current = useRef({ draft, typed });
  useLayoutEffect(() => {
    current.current = { draft, typed };
  });
  const stored = useQuery({
    queryKey: ['label', kind, id],
    queryFn: () => readLabel(kind, id ?? 0),
    enabled: !isNew && !draft,
    // Each opening begins with the present state.
    gcTime: 0,
    staleTime: 0,
  });
  /** Who may not share the label does not see who has access. */
  const [mayShare, setMayShare] = useState(isNew);
  if (!draft && stored.data && !stored.isFetching) {
    setDraft(newDraft(readFields(stored.data)));
    setMayShare(stored.data.user_access?.share === true);
  }

  /** The dialog goes the same step as the save, so that it shows what is sent now. */
  const follow = (answer: LabelFields, lost?: Draft<LabelFields>) =>
    flushSync(() => setDraft((present) => present && refreshAfter(present, answer, lost)));

  const create = async (entered: Draft<LabelFields>): Promise<Answer> => {
    const access = await newestObjectAccess(preferences, user.id);
    const latest = refresh(entered, { ...entered.stored, ...access });
    follow(latest.stored);
    const { view_users, view_groups, change_users, change_groups, ...fields } = shown(latest);
    const holders = { view_users, view_groups, change_users, change_groups };
    const isShared = Object.values(holders).some((ids) => ids.length > 0);
    const body = writeFields(kind, { ...fields, ...(isShared && holders) });
    const { id } = await createLabel(kind, { ...body, name: fields.name });
    return { id, fields: shown(latest), sent: latest.edits };
  };

  const change = async (label: number, { draft: entered, lost }: Saving): Promise<Answer> => {
    const now = await readLabel(kind, label).catch((error) => {
      throw stillUnanswered(error, lost);
    });
    let latest = refreshAfter(entered, readFields(now), lost);
    follow(readFields(now), lost);
    for (let attempt = 0; ; attempt += 1) {
      if (conflicts(latest).length > 0) throw new Stop();
      if (!isChanged(latest)) return { id: label, fields: latest.stored, sent: {} };
      const change = writeFields(kind, latest.edits);
      const old: Partial<LabelFields> = {};
      for (const field of Object.keys(latest.edits) as LabelField[]) {
        Object.assign(old, { [field]: latest.stored[field] });
      }
      const expected = { ...writeFields(kind, old), ...(old.name !== undefined && { name: old.name }) };
      try {
        await changeLabel(kind, label, kind === 'storage_paths' ? change : { ...change, expected });
        return { id: label, fields: shown(latest), sent: latest.edits };
      } catch (error) {
        if (error instanceof RequestError && error.status === 409) {
          const after = readFields(await readLabel(kind, label));
          latest = refresh(latest, after);
          follow(after);
          if (conflicts(latest).length > 0) throw new Stop();
          if (attempt === 0) continue;
        }
        if (!(error instanceof RequestError && error.kind === 'away')) throw error;
        // The server can have the changes, although no answer came.
        const after = await readLabel(kind, label).catch(() => undefined);
        if (!after || !hasArrived(latest, readFields(after))) throw new Unanswered(latest);
        return { id: label, fields: readFields(after), sent: latest.edits };
      }
    }
  };

  /**
   * Whether the user has typed something that was not in this save. The form then goes on from the label as it is
   * now, also after it was created.
   */
  const goOn = async ({ id, fields, sent }: Answer): Promise<boolean> => {
    const next = () => current.current.draft && refresh(current.current.draft, fields, sent);
    const isMore = () => {
      const entries = next();
      const isOpen = Object.keys(current.current.typed).length > 0;
      return isOpen || (!!entries && isChanged(withoutSpaces(entries)));
    };
    if (!isMore()) return false;
    // Whoever gives a label to somebody else cannot share it anymore. If this fails, the next save says why.
    const now = await readLabel(kind, id).catch(() => undefined);
    if (!isMore()) return false;
    const entries = next();
    setDraft(entries && now ? refresh(entries, readFields(now)) : entries);
    if (now) setMayShare(now.user_access?.share === true);
    setCreated(id);
    return true;
  };

  /** The state of React comes a moment after a press, and a second press can be faster. */
  const isSending = useRef(false);
  const save = useMutation({
    mutationFn: (saving: Saving) => (isNew ? create(saving.draft) : change(id, saving)),
    onSuccess: async (answer) => {
      // A field shows the new name only when it is in the list.
      await loadLabelsAgain(queries, kind).catch(() => {});
      const hasMore = await goOn(answer);
      setMore(hasMore);
      onSaved({ id: answer.id, name: answer.fields.name, isNew, hasMore });
    },
    onError: (error, { draft: sent }) => {
      onFailed(shown(sent).name, error);
      // Without an answer, the new label can be there.
      if (error instanceof RequestError && error.kind === 'away') void loadLabelsAgain(queries, kind);
    },
    onSettled: () => {
      isSending.current = false;
    },
  });
  const { error } = save;
  const lost = error instanceof Unanswered ? (error.sent as Draft<LabelFields>) : undefined;
  const values = draft && shown(draft);
  const hasColor = kind !== 'tags' || (!!values && !isUnclear(values.color) && values.color !== '');
  const openFields = Object.keys(typed) as (keyof LabelTyped)[];
  const isIncomplete = openFields.length > 0 || !hasColor;
  // The server names no field for a name that is taken.
  const { error: taken, ...reasons } = error instanceof RequestError ? error.reasons : {};
  return {
    id,
    isNew,
    hasMore,
    draft,
    values,
    typed,
    onTyped: (field: keyof LabelTyped, next: Typed | undefined) =>
      setTyped(({ [field]: _before, ...others }) => (next ? { ...others, [field]: next } : others)),
    change: (changes: Partial<LabelFields>) =>
      setDraft(
        (present) =>
          present &&
          (Object.keys(changes) as LabelField[]).reduce(
            (next, field) => edit(next, field, changes[field] as LabelFields[LabelField]),
            present,
          ),
      ),
    mayShare,
    /** Fields that somebody else has changed too. A new label has none. */
    conflicts: draft && !isNew ? conflicts(draft) : [],
    /** Answers all these conflicts at once. */
    settle: (keepsOwn: boolean) =>
      setDraft(
        (present) =>
          present &&
          conflicts(present).reduce(
            (next, field) =>
              keepsOwn
                ? keepOwn(next, field, present.stored[field])
                : edit(next, field, present.stored[field]),
            present,
          ),
      ),
    reasons: { ...reasons, ...(taken && { name: taken }) } as Readonly<Partial<Record<string, string>>>,
    /** Why there is nothing to change. */
    loading: { error: stored.error, again: () => void stored.refetch() },
    error: error instanceof Stop || lost ? undefined : error,
    isUnanswered: !!lost,
    isSaving: save.isPending,
    /** The user wanted to save entries that are no values yet. */
    isRefused: hasTried && isIncomplete,
    openFields,
    save: () => {
      setTried(isIncomplete);
      const { draft: entries } = current.current;
      const entered = entries && withoutSpaces(entries);
      if (isIncomplete || !entered || isEmpty(kind, shown(entered)) || isSending.current) return;
      isSending.current = true;
      setDraft(entered);
      setMore(false);
      save.mutate({ draft: entered, lost });
    },
  };
}

export type LabelForm = ReturnType<typeof useLabelForm>;
