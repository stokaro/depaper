import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { api, body, type CustomField, RequestError } from '../api/client.ts';
import { isAway } from '../api/failure.ts';
import { customFieldsQuery, viewsQuery } from '../api/queries.ts';
import { answerLimit } from '../api/server-state.ts';
import { type Draft, edit, newDraft } from '../documents/draft.ts';
import { isCurrency } from '../text/money.ts';
import {
  answered,
  type ChoiceKey,
  changeFor,
  choicesOf,
  choicesToSend,
  type Definition,
  definitionOf,
  type Entries,
  isNew as isNewChoice,
  type Lost,
  newKey,
  orderBeside,
  problemsOf,
  type Question,
  questionsOf,
  refreshEntries,
  shownChoices,
} from './definition.ts';

export type DataType = CustomField['data_type'];

/** So often a save begins again when somebody else has changed the choices right before it. */
const mostTries = 3;

/** Somebody else has changed the same or added the same name, and the user has to decide first. Nothing was sent. */
export class Undecided extends Error {}

/** Others change the choices so often that no save has come in between. Nothing was saved. */
export class Outrun extends Error {}

/** No answer came to a change, and the server does not say whether it has it. */
export class Unanswered extends Error {
  readonly lost: Lost;

  constructor(lost: Lost) {
    super('The server did not answer to a change of a custom field');
    this.lost = lost;
  }
}

const readField = async (id: number): Promise<CustomField> =>
  body(await api.GET('/api/custom_fields/{id}/', { params: { path: { id } }, signal: answerLimit() }));

/** The names of the fields, the columns of the list and of the views, and the values of the documents. */
export const loadFieldsAgain = (queries: ReturnType<typeof useQueryClient>) =>
  Promise.all(
    [customFieldsQuery.queryKey, viewsQuery.queryKey, ['documents'], ['document']].map((queryKey) =>
      queries.invalidateQueries({ queryKey }),
    ),
  );

export interface Saved {
  id: number;
  name: string;
  isNew: boolean;
}

/** The entries of the dialog, for a new field or for the one with this ID. */
export function useDefinition({
  id,
  suggested,
  onSaved,
  onFailed,
}: {
  id: number | undefined;
  /** The name for a new field. */
  suggested: string;
  /** Both run also after the dialog is closed. */
  onSaved: (field: Saved) => void;
  onFailed: (name: string, error: Error) => void;
}) {
  const queries = useQueryClient();
  const isNew = id === undefined;
  const [type, setType] = useState<DataType>('string');
  const [field, setField] = useState<CustomField>();
  const [draft, setDraft] = useState<Draft<Definition> | undefined>(() =>
    isNew ? edit(newDraft<Definition>({ name: '', currency: '' }), 'name', suggested) : undefined,
  );
  const [order, setOrder] = useState<readonly ChoiceKey[]>();
  const lastNew = useRef(0);
  const nextKey = () => {
    lastNew.current += 1;
    return newKey(lastNew.current);
  };
  /** The user wanted to save something that is no value yet. */
  const [hasTried, setTried] = useState(false);
  const stored = useQuery({
    queryKey: ['custom-field', id],
    queryFn: () => readField(id ?? 0),
    enabled: !isNew && !draft,
    // Each opening begins with the present state.
    gcTime: 0,
    staleTime: 0,
  });
  if (!draft && stored.data && !stored.isFetching) {
    setField(stored.data);
    setDraft(newDraft(definitionOf(stored.data)));
  }
  const dataType = field?.data_type ?? type;

  /** The dialog goes the same step as the save, so that it shows what is sent now. */
  const follow = (now: CustomField, next: Entries) =>
    flushSync(() => {
      setField(now);
      setDraft(next.draft);
      setOrder(next.order);
    });

  const create = async (entered: Draft<Definition>): Promise<Saved> => {
    const { name = '', currency = '' } = entered.edits;
    const settings =
      type === 'select'
        ? { select_options: choicesToSend([], entered, order).map(({ label }) => ({ label })) }
        : type === 'monetary' && currency.trim()
          ? { default_currency: currency.trim() }
          : undefined;
    const created = body(
      await api.POST('/api/custom_fields/', {
        body: { name: name.trim(), data_type: type, ...(settings && { extra_data: settings }) },
      }),
    );
    return { id: created.id, name: name.trim(), isNew: true };
  };

  /** Reads the field right before each try, and changes only what the user has changed. */
  const change = async (known: number, entered: Entries, lost: Lost | undefined): Promise<Saved> => {
    for (let tries = 1; ; tries += 1) {
      const now = await readField(known).catch((error) => {
        // Nobody knows more than before.
        throw lost && isAway(error) ? new Unanswered(lost) : error;
      });
      const latest = refreshEntries(entered, now, lost);
      const { draft, order } = latest;
      follow(now, latest);
      // Somebody else can have added a choice with the name of a new one.
      const isDouble = problemsOf(draft, shownChoices(draft, now, order)).size > 0;
      if (isDouble || questionsOf(draft).length) throw new Undecided();
      const sent = changeFor(draft, order, now);
      if (!Object.keys(sent).length) return { id: known, name: now.name, isNew: false };
      try {
        const place = { params: { path: { id: known } } };
        body(await api.PATCH('/api/custom_fields/{id}/', { ...place, body: sent }));
        return { id: known, name: sent.name ?? now.name, isNew: false };
      } catch (error) {
        // Somebody has added a choice since the reading. The next try has it in the list.
        if (error instanceof RequestError && error.status === 409) {
          if (tries < mostTries) continue;
          throw new Outrun();
        }
        if (!isAway(error)) throw error;
        const own: Lost = { edits: draft.edits, before: choicesOf(now) };
        const after = await readField(known).catch(() => undefined);
        const rest = after && refreshEntries(latest, after, own);
        if (!rest || Object.keys(changeFor(rest.draft, rest.order, after)).length) throw new Unanswered(own);
        return { id: known, name: after.name, isNew: false };
      }
    }
  };

  /** The state of React comes a moment after a press, and a second press can be faster. */
  const isSending = useRef(false);
  const save = useMutation({
    mutationFn: ({ draft, order, lost }: Entries & { lost: Lost | undefined }) =>
      isNew ? create(draft) : change(id, { draft, order }, lost),
    onSuccess: async (saved) => {
      // A document shows a new field only when its name is in the list.
      await queries.invalidateQueries({ queryKey: customFieldsQuery.queryKey }).catch(() => {});
      void loadFieldsAgain(queries);
      onSaved(saved);
    },
    onError: (error, { draft }) => {
      if (error instanceof Undecided) setTried(true);
      onFailed(draft.edits.name ?? draft.stored.name, error);
      if (isAway(error)) void loadFieldsAgain(queries);
    },
    onSettled: () => {
      isSending.current = false;
    },
  });

  const values = draft && { ...draft.stored, ...draft.edits };
  const choices = draft ? shownChoices(draft, field, order) : [];
  // The choices stay when the user looks at another type, but there they count for nothing.
  const problems = draft && dataType === 'select' ? problemsOf(draft, choices) : new Map();
  const isWrongCurrency =
    dataType === 'monetary' &&
    draft?.edits.currency !== undefined &&
    draft.edits.currency.trim() !== '' &&
    !isCurrency(draft.edits.currency.trim());
  const isEmpty =
    !values?.name.trim() || (dataType === 'select' && !choices.some(({ label }) => label.trim()));
  const { error } = save;
  const lost = error instanceof Unanswered ? error.lost : undefined;
  return {
    isNew,
    field,
    dataType,
    setType: (next: DataType) => {
      setType(next);
      // A selection needs a choice, so the first one has its place at once.
      if (next !== 'select' || choices.length) return;
      const key = nextKey();
      setDraft((present) => present && edit(present, key, ''));
    },
    values,
    choices,
    problems,
    isWrongCurrency: hasTried && isWrongCurrency,
    /** Without a name, or without a choice for a selection, there is nothing to save. */
    isEmpty,
    change: (name: 'name' | 'currency' | ChoiceKey, value: string) =>
      setDraft((present) => present && edit(present, name, value)),
    /** Adds choices at the end, and returns the key of the last one. */
    add: (labels: readonly string[]): ChoiceKey => {
      const keys = labels.map(nextKey);
      setDraft(
        (present) =>
          present && keys.reduce((next, key, index) => edit(next, key, labels[index] ?? ''), present),
      );
      if (order) setOrder([...order, ...keys]);
      return keys.at(-1) ?? nextKey();
    },
    remove: (key: ChoiceKey) => {
      setDraft((present) => present && edit(present, key, undefined));
      if (order) setOrder(order.filter((one) => one !== key));
    },
    move: (key: ChoiceKey, to: number) => {
      const keys = choices.map((choice) => choice.key).filter((one) => one !== key);
      setOrder(orderBeside(field, [...keys.slice(0, to), key, ...keys.slice(to)]));
    },
    /** What the user has to decide, one after the other. */
    questions: draft && !isNew ? questionsOf(draft) : [],
    answer: (question: Question, keepsOwn: boolean) =>
      setDraft((present) => present && answered(present, question, keepsOwn, nextKey())),
    /** Whether documents can have the choice. After a save without an answer, that is also true for a new one. */
    isStored: (key: ChoiceKey) => !isNewChoice(key) || !!lost?.edits[key]?.trim(),
    loading: { error: stored.error, again: () => void stored.refetch() },
    error: error instanceof Undecided || error instanceof Outrun || lost ? undefined : error,
    isOutrun: error instanceof Outrun,
    /** Another one for each save that has stopped because of somebody else. */
    undecided: error instanceof Undecided ? error : undefined,
    isUnanswered: !!lost,
    isSaving: save.isPending,
    /** The user has tried to save, and a choice or the currency is not right yet. */
    isRefused: hasTried && (problems.size > 0 || isWrongCurrency),
    save: () => {
      const isWrong = problems.size > 0 || isWrongCurrency;
      setTried(isWrong);
      if (!draft || isWrong || isEmpty || isSending.current) return;
      isSending.current = true;
      save.mutate({ draft, order, lost });
    },
  };
}

export type DefinitionForm = ReturnType<typeof useDefinition>;
