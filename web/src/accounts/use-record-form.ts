import { type QueryClient, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { RequestError } from '../api/client.ts';
import { isAway } from '../api/failure.ts';
import {
  conflicts,
  type Draft,
  edit,
  hasArrived,
  isChanged,
  keepOwn,
  leaveOut,
  newDraft,
  refreshAfter,
  shown,
  stillUnanswered,
  Unanswered,
} from '../documents/draft.ts';
import { loadAccountsAgain } from './requests.ts';

/** Somebody else has changed the same field. The user has to decide before anything can be saved. */
export class Stop extends Error {}

/** The changes of two people together do something that this user has not seen yet. */
class LookAgain extends Stop {}

/** What the form has to know about users or groups. */
export interface RecordKind<Fields extends object, Stored extends { id: number }> {
  name: string;
  /** The entries of a new one. */
  first: Fields;
  read: (id: number) => Promise<Stored>;
  fieldsOf: (stored: Stored) => Fields;
  create: (fields: Fields) => Promise<unknown>;
  /** `fields` has all entries, for a server that wants two of them together. */
  change: (id: number, changes: Partial<Fields>, fields: Fields) => Promise<unknown>;
  /** The texts that the server gets without the spaces around them. */
  texts: readonly (keyof Fields)[];
  /** What is old after a change. Without it, the users and the groups. */
  loadAgain?: (queries: QueryClient) => Promise<unknown>;
  /**
   * Whether the user has to look again, because of what somebody else has saved meanwhile. `entered` is what stood in
   * the dialog, and `now` is what a save would make of it.
   */
  needsLook?: (entered: Fields, now: Fields) => boolean;
  /** Nobody can read this one, so nobody knows after a lost answer whether the server has it. */
  secret?: keyof Fields;
}

/** Lists have the order in which the user has chosen their entries. */
const isEqual = <Fields extends object>(one: Fields, other: Fields, name: keyof Fields): boolean =>
  JSON.stringify(one[name]) === JSON.stringify(other[name]);

/**
 * The entries of a dialog for one account. A save reads the account first and sends only what the user has
 * changed. So a right that somebody else gives or takes away at the same time stays as they want it.
 */
export function useRecordForm<Fields extends object, Stored extends { id: number }>({
  kind,
  id,
  endsSession = () => false,
  onSaved,
  onFailed,
}: {
  kind: RecordKind<Fields, Stored>;
  /** Without it, the form creates one. */
  id: number | undefined;
  /** Whether this change signs the person at the screen out. Then nothing more can be asked. */
  endsSession?: (changes: Partial<Fields>) => boolean;
  /** Both run also after the dialog is closed. */
  onSaved: (saved: { fields: Fields; isNew: boolean; isSignedOut: boolean }) => void;
  onFailed: (fields: Fields, error: Error) => void;
}) {
  const queries = useQueryClient();
  const isNew = id === undefined;
  const { texts, secret, loadAgain = loadAccountsAgain } = kind;
  const [stored, setStored] = useState<Stored>();
  const [draft, setDraft] = useState<Draft<Fields> | undefined>(() =>
    isNew ? newDraft(kind.first) : undefined,
  );
  const [sent, setSent] = useState<Fields>();
  const first = useQuery({
    queryKey: ['account', kind.name, id],
    queryFn: () => kind.read(id ?? 0),
    enabled: !isNew && !draft,
    // Each opening begins with the present state.
    gcTime: 0,
    staleTime: 0,
  });
  if (!draft && first.data && !first.isFetching) {
    setStored(first.data);
    setDraft(newDraft(kind.fieldsOf(first.data)));
  }

  const withoutSpaces = (entries: Draft<Fields>): Draft<Fields> =>
    texts.reduce((next, name) => {
      const { [name]: typed } = next.edits;
      return typeof typed === 'string' ? edit(next, name, typed.trim() as Fields[keyof Fields]) : next;
    }, entries);

  const change = async (
    known: number,
    entered: Draft<Fields>,
    lost: Draft<Fields> | undefined,
  ): Promise<{ fields: Fields; isSignedOut: boolean }> => {
    const now = await kind.read(known).catch((error) => {
      throw stillUnanswered(error, lost);
    });
    const latest = refreshAfter(
      entered,
      kind.fieldsOf(now),
      lost && (secret ? leaveOut(lost, [secret]) : lost),
    );
    // The dialog goes the same step, so that it shows what is sent now.
    flushSync(() => {
      setStored(now);
      setDraft(latest);
    });
    if (conflicts(latest).length > 0) throw new Stop();
    if (kind.needsLook?.(shown(entered), shown(latest))) throw new LookAgain();
    const fields = shown(latest);
    if (!isChanged(latest)) return { fields, isSignedOut: false };
    const isSignedOut = endsSession(latest.edits);
    setSent(fields);
    try {
      await kind.change(known, latest.edits, fields);
      return { fields, isSignedOut };
    } catch (error) {
      if (!isAway(error)) throw error;
      // The server can have the change, although no answer came.
      const after = await kind.read(known).catch((failure) => failure as Error);
      const isOver = after instanceof RequestError && after.kind === 'signed-out';
      if (isSignedOut && isOver) return { fields, isSignedOut };
      // A secret never comes back, so a change with one stays open.
      if (after instanceof Error || !hasArrived(latest, kind.fieldsOf(after))) throw new Unanswered(latest);
      return { fields, isSignedOut };
    }
  };

  const create = async (entered: Draft<Fields>) => {
    const fields = shown(entered);
    setSent(fields);
    await kind.create(fields).catch((error) => {
      // The list then shows whether it is there.
      throw isAway(error) ? new Unanswered(entered) : error;
    });
    return { fields, isSignedOut: false };
  };

  /** The state of React comes a moment after a press, and a second press can be faster. */
  const isSending = useRef(false);
  const save = useMutation({
    mutationFn: ({ draft, lost }: { draft: Draft<Fields>; lost: Draft<Fields> | undefined }) =>
      isNew ? create(draft) : change(id, draft, lost),
    onSuccess: (saved) => {
      // Without a session, each question would only open the dialog for the sign-in.
      if (!saved.isSignedOut) void loadAgain(queries);
      onSaved({ ...saved, isNew });
    },
    onError: (error, { draft }) => {
      onFailed(shown(draft), error);
      if (error instanceof Unanswered) void loadAgain(queries);
    },
    onSettled: () => {
      isSending.current = false;
    },
    // The entries can have a password, so they go with the dialog.
    gcTime: 0,
  });
  const { error } = save;
  const lost = error instanceof Unanswered ? (error.sent as Draft<Fields>) : undefined;
  const reasons: Readonly<Partial<Record<string, string>>> =
    error instanceof RequestError ? error.reasons : {};
  const values = draft && shown(draft);
  /** A reason is about the value that the server got, and not about a newer one. */
  const isOutdated = (name: string) =>
    !!sent && !!values && name in values && !isEqual(sent, values, name as keyof Fields);
  return {
    isNew,
    /** What the server had at the last answer, also what nobody can change here. */
    stored,
    draft,
    values,
    change: <Name extends keyof Fields>(name: Name, value: Fields[Name]) =>
      setDraft((present) => present && edit(present, name, value)),
    /** Fields that somebody else has changed too. */
    conflicts: draft && !isNew ? conflicts(draft) : [],
    /** Answers all these conflicts at once. */
    settle: (keepsOwn: boolean) =>
      setDraft(
        (present) =>
          present &&
          conflicts(present).reduce(
            (next, name) =>
              keepsOwn ? keepOwn(next, name, present.stored[name]) : edit(next, name, present.stored[name]),
            present,
          ),
      ),
    /** Why the server has refused a value, as long as it stands in its field. */
    reasons: Object.fromEntries(
      Object.entries(reasons).filter(([name]) => !isOutdated(name)),
    ) as typeof reasons,
    /** All fields with a reason, also after a change. */
    refused: Object.keys(reasons),
    loading: { error: first.error, again: () => void first.refetch() },
    error: error instanceof Stop || lost ? undefined : error,
    isUnanswered: !!lost,
    needsLook: error instanceof LookAgain,
    /** The reason why the last save has not worked. Each one is another object. */
    failure: error,
    isSaving: save.isPending,
    isSending: () => isSending.current,
    save: () => {
      if (!draft || isSending.current) return;
      isSending.current = true;
      const entered = withoutSpaces(draft);
      setDraft(entered);
      save.mutate({ draft: entered, lost });
    },
  };
}
