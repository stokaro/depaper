import { describe, expect, it } from 'vitest';
import type { CustomField } from '../api/client.ts';
import { type Draft, edit, newDraft, refresh } from '../documents/draft.ts';
import {
  answered,
  type ChoiceKey,
  changeFor,
  choicesToSend,
  type Definition,
  definitionOf,
  hasNewChoices,
  keyOf,
  newKey,
  orderBeside,
  pageOf,
  pagesFor,
  problemsOf,
  questionsOf,
  refreshEntries,
  type StoredChoice,
  shownChoices,
} from './definition.ts';

const [open, paid, late] = [keyOf('a'), keyOf('b'), keyOf('c')];
const stored = (...choices: StoredChoice[]): CustomField => ({
  id: 3,
  name: 'State',
  data_type: 'select',
  extra_data: { select_options: choices },
  document_count: 0,
});
const three = stored({ id: 'a', label: 'Open' }, { id: 'b', label: 'Paid' }, { id: 'c', label: 'Late' });
const change = (changes: Record<ChoiceKey, string | undefined>, from = three): Draft<Definition> =>
  Object.entries(changes).reduce(
    (draft, [key, label]) => edit(draft, key as ChoiceKey, label),
    newDraft(definitionOf(from)),
  );
const labels = (draft: Draft<Definition>, order?: ChoiceKey[], field = three) =>
  shownChoices(draft, field, order).map(({ label }) => label);

describe('the list for the server', () => {
  it('changes only what the user has changed, and keeps the choice of somebody else', () => {
    const draft = change({ [open]: ' Not paid ', [late]: undefined, [newKey(1)]: 'In part' });
    const newest = [
      { id: 'a', label: 'Open' },
      { id: 'x', label: 'Refused', color: 'red' },
      { id: 'b', label: 'Paid in full' },
      { id: 'c', label: 'Late' },
    ];
    expect(choicesToSend(newest, draft, undefined)).toEqual([
      { id: 'a', label: 'Not paid' },
      { id: 'x', label: 'Refused', color: 'red' },
      { id: 'b', label: 'Paid in full' },
      { id: null, label: 'In part' },
    ]);
  });

  it('does not bring back a choice that somebody else has removed', () => {
    const draft = change({ [open]: 'Not paid' });
    expect(choicesToSend([{ id: 'b', label: 'Paid' }], draft, undefined)).toEqual([
      { id: 'b', label: 'Paid' },
    ]);
  });

  it('has the order of the user, and unknown choices behind it', () => {
    const draft = change({ [newKey(1)]: 'In part' });
    const newest = [...(three.extra_data?.select_options ?? []), { id: 'x', label: 'Refused' }];
    const order = [paid, newKey(1), open, late];
    expect(choicesToSend(newest, draft, order).map(({ label }) => label)).toEqual([
      'Paid',
      'In part',
      'Open',
      'Late',
      'Refused',
    ]);
  });

  it('keeps an old choice with an empty ID, and leaves out new ones without a text', () => {
    const old = stored({ id: '', label: 'Unknown' }, { id: 'a', label: 'Open' });
    const draft = change({ [newKey(1)]: ' ', [open]: 'Not paid' }, old);
    expect(choicesToSend(old.extra_data?.select_options ?? [], draft, undefined)).toEqual([
      { id: '', label: 'Unknown' },
      { id: 'a', label: 'Not paid' },
    ]);
  });

  it('is not needed for another name of the field, or for an empty new choice', () => {
    const named = edit(newDraft(definitionOf(three)), 'name', 'Payment');
    expect(hasNewChoices(named, undefined)).toBe(false);
    expect(hasNewChoices(change({ [newKey(1)]: '' }), undefined)).toBe(false);
    expect(hasNewChoices(change({ [late]: undefined }), undefined)).toBe(true);
    expect(hasNewChoices(named, [paid, open, late])).toBe(true);
  });
});

describe('the choices in the dialog', () => {
  it('stand in the order of the server, and new ones at the end', () => {
    expect(labels(change({ [newKey(1)]: '', [paid]: undefined }))).toEqual(['Open', 'Late', '']);
    expect(labels(change({ [newKey(1)]: 'New' }), [newKey(1), late, paid, open])).toEqual([
      'New',
      'Late',
      'Paid',
      'Open',
    ]);
  });

  it('have an order of their own only if it is another one', () => {
    expect(orderBeside(three, [open, paid, late])).toBeUndefined();
    expect(orderBeside(three, [open, late, newKey(1)])).toBeUndefined();
    expect(orderBeside(three, [paid, open, late])).toEqual([paid, open, late]);
    expect(orderBeside(three, [newKey(1), open, paid, late])).toBeDefined();
  });

  it('are marked when they are empty or double, but only the ones that the user has touched', () => {
    const old = stored({ id: 'a', label: 'Open' }, { id: 'b', label: 'Open' }, { id: 'c', label: 'Late' });
    const marks = (changes: Record<ChoiceKey, string | undefined>) => {
      const draft = change(changes, old);
      return [...problemsOf(draft, shownChoices(draft, old, undefined))];
    };
    expect(marks({})).toEqual([]);
    expect(marks({ [late]: 'Too late' })).toEqual([]);
    expect(marks({ [late]: ' ' })).toEqual([[late, 'empty']]);
    expect(marks({ [newKey(1)]: '' })).toEqual([]);
    expect(marks({ [newKey(1)]: 'Late ', [newKey(2)]: 'Paid' })).toEqual([[newKey(1), 'double']]);
    expect(marks({ [newKey(1)]: 'Paid', [newKey(2)]: 'Paid' })).toEqual([
      [newKey(1), 'double'],
      [newKey(2), 'double'],
    ]);
  });

  it('are on pages of eight', () => {
    expect([pagesFor(0), pagesFor(8), pagesFor(9)]).toEqual([1, 1, 2]);
    expect([pageOf(0), pageOf(7), pageOf(8)]).toEqual([1, 1, 2]);
  });
});

describe('a change of somebody else', () => {
  const changedTo = (draft: Draft<Definition>, ...choices: StoredChoice[]) =>
    refresh(draft, definitionOf(stored(...choices)));

  it('of another choice is no question', () => {
    const draft = changedTo(
      change({ [open]: 'Not paid' }),
      { id: 'a', label: 'Open' },
      { id: 'b', label: 'Settled' },
    );
    expect(questionsOf(draft)).toEqual([]);
    expect(draft.edits).toEqual({ [open]: 'Not paid' });
  });

  it('of the same choice is a question with both names', () => {
    const draft = changedTo(change({ [open]: 'Not paid' }), { id: 'a', label: 'Waiting' });
    const [question] = questionsOf(draft);
    expect(question).toEqual({
      key: open,
      kind: 'renamed',
      before: 'Open',
      own: 'Not paid',
      other: 'Waiting',
    });
    if (!question) return;
    expect(answered(draft, question, false, newKey(5)).edits).toEqual({});
    const own = answered(draft, question, true, newKey(5));
    expect([questionsOf(own), own.edits]).toEqual([[], { [open]: 'Not paid' }]);
  });

  it('of a choice that the user removes is a question too', () => {
    const draft = changedTo(change({ [open]: undefined }), { id: 'a', label: 'Waiting' });
    const [question] = questionsOf(draft);
    expect(question).toEqual({
      key: open,
      kind: 'renamed',
      before: 'Open',
      own: undefined,
      other: 'Waiting',
    });
    if (!question) return;
    expect(answered(draft, question, false, newKey(5)).edits).toEqual({});
    const own = answered(draft, question, true, newKey(5));
    expect([questionsOf(own), own.edits]).toEqual([[], { [open]: undefined }]);
  });

  it('that has removed it leaves the user a new choice with the same name, or none', () => {
    const draft = changedTo(change({ [open]: 'Not paid' }), { id: 'b', label: 'Paid' });
    const [question] = questionsOf(draft);
    expect(question).toEqual({ key: open, kind: 'removed' });
    if (!question) return;
    const own = answered(draft, question, true, newKey(5));
    expect(own.edits).toEqual({ [newKey(5)]: 'Not paid' });
    expect(choicesToSend([{ id: 'b', label: 'Paid' }], own, undefined)).toEqual([
      { id: 'b', label: 'Paid' },
      { id: null, label: 'Not paid' },
    ]);
    expect(answered(draft, question, false, newKey(5)).edits).toEqual({});
  });

  it('that has removed the same one is no question', () => {
    expect(questionsOf(changedTo(change({ [open]: undefined }), { id: 'b', label: 'Paid' }))).toEqual([]);
  });
});

describe('the request', () => {
  it('has only what the user has changed', () => {
    const draft = edit(newDraft(definitionOf(three)), 'name', ' Payment ');
    expect(changeFor(draft, undefined, three)).toEqual({ name: 'Payment' });
    expect(changeFor(newDraft(definitionOf(three)), undefined, three)).toEqual({});
  });

  it('names the choices that go away on purpose', () => {
    const draft = change({ [late]: undefined, [open]: 'Not paid' });
    expect(changeFor(draft, undefined, three)).toEqual({
      extra_data: {
        select_options: [
          { id: 'a', label: 'Not paid' },
          { id: 'b', label: 'Paid' },
        ],
      },
      removed_options: ['c'],
    });
  });

  it('keeps settings that Depaper does not know, and takes the currency away with an empty text', () => {
    const money = {
      ...three,
      data_type: 'monetary',
      extra_data: { default_currency: 'EUR', step: 5 },
    } as const;
    const draft = edit(newDraft(definitionOf(money)), 'currency', '');
    expect(changeFor(draft, undefined, money)).toEqual({ extra_data: { default_currency: null, step: 5 } });
  });
});

describe('a request without an answer', () => {
  const [one, two] = [
    { id: 'a', label: 'Open' },
    { id: 'b', label: 'Paid' },
  ];
  const before = [one, two];
  const start = newDraft(definitionOf(stored(one, two)));
  const first = newKey(1);
  const withAll = (draft: Draft<Definition>, edits: Partial<Definition>) =>
    (Object.keys(edits) as (keyof Definition)[]).reduce((next, name) => edit(next, name, edits[name]), draft);
  /** What still has to go to the server when the user saves again. */
  const rest = (
    sent: Partial<Definition>,
    since: Partial<Definition>,
    now: StoredChoice[],
    order?: ChoiceKey[],
  ) => {
    const draft = withAll(withAll(start, sent), since);
    const lost = { edits: withAll(start, sent).edits, before };
    const field = { ...stored(...now), name: sent.name ?? 'State' };
    const next = refreshEntries({ draft, order }, field, lost);
    return { ...next, request: changeFor(next.draft, next.order, field), field };
  };
  const added = { id: 'n', label: 'Late' };

  it('leaves nothing to do when the server has all of it', () => {
    const sent = { [first]: 'Late ', [open]: 'Not paid', name: 'Payment' };
    const now = [{ id: 'a', label: 'Not paid' }, two, added];
    expect(rest(sent, {}, now).request).toEqual({});
    expect(rest({ [open]: undefined }, {}, [two]).request).toEqual({});
  });

  it('is sent again when the server has nothing of it', () => {
    expect(rest({ [first]: 'Late' }, {}, before).request).toEqual({
      extra_data: { select_options: [one, two, { id: null, label: 'Late' }] },
      removed_options: [],
    });
  });

  it('does not hide what the user has entered since then', () => {
    const { request } = rest(
      { [first]: 'Late' },
      { [open]: 'Not paid', [newKey(2)]: 'Extra', name: 'Payment' },
      [one, two, added],
    );
    expect(request).toEqual({
      name: 'Payment',
      extra_data: {
        select_options: [{ id: 'a', label: 'Not paid' }, two, added, { id: null, label: 'Extra' }],
      },
      removed_options: [],
    });
  });

  it('gives a new choice its ID, also for a newer name or when it goes away again', () => {
    const now = [one, two, added];
    expect(rest({ [first]: 'Late' }, { [first]: 'Too late' }, now).request).toMatchObject({
      extra_data: { select_options: [one, two, { id: 'n', label: 'Too late' }] },
    });
    for (const since of [undefined, ' '])
      expect(rest({ [first]: 'Late' }, { [first]: since }, now).request).toEqual({
        extra_data: { select_options: [one, two] },
        removed_options: ['n'],
      });
  });

  it('keeps the order of the user, and sends it only if the server has another one', () => {
    const order = [first, open, paid];
    expect(rest({ [first]: 'Late' }, {}, [added, one, two], order).order).toBeUndefined();
    expect(rest({ [first]: 'Late' }, {}, [one, two, added], order).order).toEqual([keyOf('n'), open, paid]);
  });

  it('and a change of somebody else after it: the choice is there once, and only the same field is a question', () => {
    const more = { id: 'm', label: 'Refused' };
    const { request } = rest({ [first]: 'Late' }, {}, [one, two, added, more]);
    expect(request).toEqual({});
    const { draft } = rest({ [open]: 'Not paid', [paid]: 'Settled' }, {}, [
      { id: 'a', label: 'Waiting' },
      two,
    ]);
    expect(questionsOf(draft)).toMatchObject([
      { key: open, kind: 'renamed', own: 'Not paid', other: 'Waiting' },
    ]);
  });
});
