import { describe, expect, it } from 'vitest';
import { offeredActions, runningOf, trashNotice } from './parts.ts';
import {
  type Action,
  actions,
  atAddress,
  copyOf,
  mailChanged,
  newAction,
  newTrigger,
  nextKey,
  problemsOfAction,
  problemsOfTrigger,
  sentOf,
  trashesAll,
  triggers,
  type Workflow,
  withCustomFields,
  workflowFieldsOf,
  workflowsWith,
  wrongPairs,
} from './workflow.ts';

const { key: _key, ...trigger } = newTrigger(0);
it('offers automatic suggestions only when the server runs that action', () => {
  const available: number[] = [actions.mail];
  const settings = { ai_enabled: true, workflow_parts: { actions: available } };
  const when = [{ type: triggers.added }];
  expect(offeredActions(settings, when)).not.toContain(actions.suggestions);
  available.push(actions.suggestions);
  expect(offeredActions(settings, when)).toContain(actions.suggestions);
});
const { key: _other, email: _email, webhook: _webhook, passwords: _passwords, ...action } = newAction(0);
it('keeps workflow approval separate from manual suggestions and other rules', () => {
  const settings = {
    ai_enabled: false,
    workflow_parts: {
      actions: [actions.suggestions, actions.trash],
      approved_suggestions: [7],
    },
  };
  const flow = { id: 7, triggers: [{ type: triggers.added }], actions: [{ type: actions.suggestions }] };
  expect(offeredActions(settings, flow.triggers)).toContain(actions.suggestions);
  expect(offeredActions(settings, [{ type: triggers.started }])).not.toContain(actions.suggestions);
  expect(runningOf(settings, flow)).toBe('all');
  expect(runningOf({ ...settings, ai_enabled: true }, { ...flow, id: 9 })).toBe('none');
  expect(runningOf(settings, { ...flow, triggers: [{ type: triggers.started }] })).toBe('none');
  expect(trashNotice(settings, { ...flow, id: 9, actions: [...flow.actions, { type: actions.trash }] })).toBe(
    'workflow-trash-waits',
  );
});

const stored: Workflow = {
  id: 7,
  name: 'Bank',
  order: 2,
  enabled: true,
  triggers: [
    {
      ...trigger,
      id: 11,
      type: triggers.added,
      sources: [1, 2],
      schedule_offset_days: 0,
      schedule_recurring_interval_days: 1,
      filter_has_tags: [3, 900],
      filter_filename: null,
      filter_path: null,
      filter_custom_field_query: null,
    },
  ],
  actions: [
    {
      ...action,
      id: 21,
      assign_title: null,
      assign_tags: [5],
      ai_suggestion_fields: null,
      email: null,
      webhook: null,
      passwords: null,
    },
    {
      ...action,
      id: 22,
      type: actions.webhook,
      assign_title: null,
      ai_suggestion_fields: null,
      email: null,
      passwords: null,
      webhook: {
        id: 31,
        url: 'https://example.org/hook',
        use_params: true,
        as_json: true,
        params: { count: 5, enabled: true, title: '{{ doc_title }}' },
        body: null,
        headers: { Authorization: 'Bearer x' },
        include_document: false,
      },
    },
  ],
};
const fields = workflowFieldsOf(stored);
const changedAction = (index: number, change: Partial<Action>) => ({
  entries: fields.actions.entries.map((one, place) => (place === index ? { ...one, ...change } : one)),
});

describe('sentOf', () => {
  it('sends the switch alone, so no trigger and no action changes', () => {
    expect(sentOf({ enabled: false }, stored)).toEqual({ enabled: false });
  });

  it('keeps the entries that nobody has touched, with their IDs and nothing else', () => {
    expect(sentOf({ actions: fields.actions }, stored)).toEqual({
      actions: [
        { id: 21, type: 1 },
        { id: 22, type: 4 },
      ],
    });
  });

  it('sends only the new values of an entry, in the order of the list', () => {
    const { entries } = changedAction(0, { assign_title: ' {{ created_year }} ', assign_tags: [5, 6] });
    expect(sentOf({ actions: { entries: entries.toReversed() } }, stored).actions).toEqual([
      { id: 22, type: 4 },
      { id: 21, type: 1, assign_title: '{{ created_year }}', assign_tags: [5, 6] },
    ]);
  });

  it('sends a webhook as a whole, and a number stays a number', () => {
    const [, hook] = fields.actions.entries;
    const webhook = { ...(hook as Action).webhook, as_json: false };
    expect(sentOf({ actions: changedAction(1, { webhook }) }, stored).actions?.[1]).toEqual({
      id: 22,
      type: 4,
      webhook: {
        url: 'https://example.org/hook',
        use_params: true,
        as_json: false,
        params: { count: 5, enabled: true, title: '{{ doc_title }}' },
        body: null,
        headers: { Authorization: 'Bearer x' },
        include_document: false,
      },
    });
  });

  it('sends only the fields of the type', () => {
    const [sent] = sentOf({ triggers: { entries: [{ ...newTrigger(-1), filter_filename: '*.pdf' }] } })
      .triggers as object[];
    expect(sent).toEqual({ type: 1, sources: [1, 2, 3, 4], filter_filename: '*.pdf', filter_path: null });
    const { entries } = changedAction(0, { type: actions.passwords, passwords: 'one\n two \n' });
    expect(sentOf({ actions: { entries } }, stored).actions?.[0]).toEqual({
      id: 21,
      type: 5,
      passwords: ['one', ' two '],
    });
  });
});

describe('copyOf', () => {
  it('has the same values, and nothing that points to the original', () => {
    const copy = copyOf(stored, 'Copy of Bank');
    const sent = sentOf(copy);
    expect(sent.actions?.[1]?.webhook?.params).toEqual({ count: 5, enabled: true, title: '{{ doc_title }}' });
    expect(sent.name).toBe('Copy of Bank');
    expect(sent.triggers?.[0]).toMatchObject({ type: 2, filter_has_tags: [3, 900] });
    expect(JSON.stringify(sent)).not.toMatch(/"id"/);
    expect(nextKey(copy.actions.entries)).toBe(-3);
  });
});

describe('problems', () => {
  it('requires new header values for a changed address, also in a copy', () => {
    for (const draft of [fields, copyOf(stored, 'Copy')]) {
      const hook = draft.actions.entries[1] as Action;
      const webhook = atAddress(hook.webhook, 'https://example.org/changed');
      expect(webhook.headers.map(({ value }) => value)).toEqual(['']);
      expect(problemsOfAction({ ...hook, webhook })).toEqual({ headers: 'missing' });
      expect(problemsOfAction({ ...hook, webhook: { ...webhook, headers: [] } })).toEqual({});
      const headers = webhook.headers.map((header) => ({ ...header, value: 'new test value' }));
      expect(problemsOfAction({ ...hook, webhook: { ...webhook, headers } })).toEqual({});
    }
  });

  it('clears only the custom values removed from the selection', () => {
    const one = {
      ...newAction(-1),
      assign_custom_fields: [1, 2],
      assign_custom_fields_values: { 1: 'incomplete', 2: 'kept', 3: 'hidden' },
    };
    expect(withCustomFields(one, [2])).toEqual({
      assign_custom_fields: [2],
      assign_custom_fields_values: { 2: 'kept', 3: 'hidden' },
    });
  });

  it('has a trigger for the beginning of an import without a filter', () => {
    expect(problemsOfTrigger(newTrigger(-1))).toEqual({ filter_filename: 'filter' });
    expect(problemsOfTrigger({ ...newTrigger(-1), filter_mailrule: 3 })).toEqual({});
    expect(problemsOfTrigger({ ...newTrigger(-1), type: triggers.manual })).toEqual({});
  });

  it('has a trigger with a rule or a date that is not complete', () => {
    const one = { ...newTrigger(-1), type: triggers.scheduled, matching_algorithm: 3 };
    expect(problemsOfTrigger(one)).toEqual({ match: 'missing' });
    expect(
      problemsOfTrigger({
        ...one,
        match: 'x',
        schedule_is_recurring: true,
        schedule_recurring_interval_days: 0,
        schedule_date_field: 'custom_field',
      }),
    ).toEqual({ schedule_recurring_interval_days: 'missing', schedule_date_custom_field: 'missing' });
  });

  it('has an action without what its type needs', () => {
    const of = (type: Action['type']) => Object.keys(problemsOfAction({ ...newAction(-1), type }));
    expect(of(actions.assign)).toEqual([]);
    expect(of(actions.mail)).toEqual(['to', 'subject', 'body']);
    expect(of(actions.webhook)).toEqual(['url']);
    expect(of(actions.passwords)).toEqual(['passwords']);
    expect(of(actions.suggestions)).toEqual(['ai_suggestion_fields']);
  });

  it('has a line without a name, and the second one with the same name', () => {
    const pairs = [
      { name: 'X-Key', value: '1' },
      { name: 'x-key ', value: '2' },
      { name: '', value: '3' },
      { name: '', value: '' },
    ];
    expect([...wrongPairs(pairs, true)]).toEqual([
      [1, 'double'],
      [2, 'missing'],
    ]);
    expect([...wrongPairs(pairs, false)]).toEqual([[2, 'missing']]);
  });
});

describe('trash notices', () => {
  const settings = { workflow_parts: { triggers: [1, 2, 3], actions: [1, 2, 6] } };
  const rule = (...types: number[]) => ({
    triggers: types.map((type) => ({ type })),
    actions: [{ type: actions.trash }],
  });

  it('only counts remote reading at import with an active service', () => {
    const active = {
      workflow_parts: { triggers: [1, 2], actions: [6, 7] },
      remote_ocr: { configured: true },
    };
    const start = { ...rule(triggers.started), actions: [{ type: actions.remoteOcr }] };
    expect(runningOf({ ...active, remote_ocr: { configured: false } }, start)).toBe('none');
    expect(runningOf(active, start)).toBe('all');
    const added = {
      ...rule(triggers.added),
      actions: [...start.actions, { type: actions.trash }],
    };
    expect(runningOf(active, added)).toBe('none');
    expect(trashNotice(active, added)).toBe('workflow-trash-waits');
    const both = { ...rule(triggers.started, triggers.added), actions: start.actions };
    expect(runningOf(active, both)).toBe('some');
    const trash = { ...both, actions: added.actions };
    expect(runningOf(active, trash)).toBe('some');
    expect(trashNotice(active, trash)).toBe('workflow-trash-waits');
  });

  it('does not throw away the incoming file before import', () => {
    const start = rule(triggers.started);
    expect(runningOf(settings, start)).toBe('none');
    expect(trashNotice(settings, start)).toBe('workflow-trash-at-start');
    const both = rule(triggers.started, triggers.added);
    expect(runningOf(settings, both)).toBe('some');
    expect(trashNotice(settings, both)).toBe('workflow-trash-at-start');
  });

  it('counts an import skip only when no attachment needs the stored document', () => {
    const current = {
      workflow_parts: { triggers: [1, 2], actions: [3, 4, 6], skip_at_start: true },
    };
    const start = rule(triggers.started);
    expect(runningOf(current, start)).toBe('all');
    expect(trashNotice(current, start)).toBe('workflow-skip-import');
    expect(runningOf(current, rule(triggers.started, triggers.added))).toBe('all');
    for (const delivery of [
      { type: actions.mail, email: { include_document: true } },
      { type: actions.webhook, webhook: { include_document: true, use_params: true } },
    ]) {
      const both = { ...start, actions: [...start.actions, delivery] };
      expect(runningOf(current, both)).toBe('some');
      expect(trashNotice(current, both)).toBe('workflow-skip-needs-document');
    }
    const note = { type: actions.mail, email: { include_document: false } };
    expect(runningOf(current, { ...start, actions: [...start.actions, note] })).toBe('all');
    expect(
      trashNotice(current, { ...start, actions: [...start.actions, note], mail_needs_review: true }),
    ).toBe('workflow-trash-waits');
  });

  it('distinguishes a missing action from a missing trigger', () => {
    const mixed = rule(triggers.added, triggers.scheduled);
    expect(runningOf(settings, mixed)).toBe('some');
    expect(trashNotice(settings, mixed)).toBeUndefined();
    const blocked = { ...mixed, actions: [...mixed.actions, { type: actions.mail }] };
    expect(runningOf(settings, blocked)).toBe('none');
    expect(trashNotice(settings, blocked)).toBe('workflow-trash-waits');
  });
});

it('keeps restored webhooks paused until the administrator submits every destination', () => {
  const action = stored.actions[0];
  if (!action) throw new Error('missing action');
  const webhook = {
    url: 'https://receiver.example.test/',
    headers: { 'X-Team': 'office' },
    use_params: true,
    params: { title: '{{ doc_title }}' },
    as_json: true,
    body: null,
    include_document: true,
  };
  const restored = {
    ...stored,
    webhook_needs_review: true,
    actions: [{ ...action, type: actions.webhook, webhook: { id: 1, ...webhook } }],
  };
  const current = workflowFieldsOf(restored);
  const settings = { workflow_parts: { triggers: [1, 2, 3, 4, 5], actions: [4, 6] } };
  expect(runningOf(settings, restored)).toBe('none');
  expect(
    trashNotice(settings, { ...restored, actions: [...restored.actions, { type: actions.trash }] }),
  ).toBe('workflow-trash-waits');
  expect(sentOf({ actions: current.actions }, restored)).toEqual({ actions: [{ id: 21, type: 4 }] });
  const confirmed = { ...current.actions, approveWebhooks: true };
  const dormant = {
    ...restored,
    webhook_needs_review: false,
    actions: restored.actions.map((entry) => ({ ...entry, type: actions.assign })),
  };
  const reopened = workflowFieldsOf(dormant).actions.entries;
  const enabled = reopened.map((entry) => ({ ...entry, type: actions.webhook }));
  expect(sentOf({ actions: { entries: enabled } }, dormant)).toEqual({
    actions: [{ id: 21, type: 4, webhook }],
  });
  expect(sentOf({ actions: confirmed }, restored)).toEqual({
    approve_webhooks: true,
    actions: [{ id: 21, type: 4, webhook }],
  });

  const email = { to: 'a@example.test', subject: 'Title', body: 'Letter', include_document: true };
  const mixed = {
    ...restored,
    mail_needs_review: true,
    actions: [...restored.actions, { ...action, id: 27, type: actions.mail, email: { id: 2, ...email } }],
  };
  const fields = workflowFieldsOf(mixed);
  const changed = fields.actions.entries.map((one) =>
    one.type === actions.webhook ? { ...one, webhook: { ...one.webhook, as_json: false } } : one,
  );
  expect(mailChanged(changed, mixed)).toBe(false);
  expect(sentOf({ actions: { entries: changed, approveWebhooks: true } }, mixed)).toEqual({
    approve_webhooks: true,
    actions: [
      { id: 21, type: 4, webhook: { ...webhook, as_json: false } },
      { id: 27, type: 3 },
    ],
  });
  const edited = changed.map((one) => ({ ...one, email: { ...email, subject: 'Other' } }));
  expect(mailChanged(edited, mixed)).toBe(true);
});

it('sends each restored mail for approval only after review', () => {
  const action = stored.actions[0];
  if (!action) throw new Error('missing action');
  const email = { to: 'a@example.test', subject: 'Title', body: 'Letter', include_document: true };
  const restored = {
    ...stored,
    mail_needs_review: true,
    actions: [{ ...action, type: actions.mail, email: { id: 1, ...email } }],
  };
  const current = workflowFieldsOf(restored);
  expect(sentOf({ name: 'Renamed' }, restored)).toEqual({ name: 'Renamed' });
  expect(sentOf({ actions: current.actions }, restored).actions).toEqual([{ id: 21, type: actions.mail }]);
  const approved = { ...current.actions, approveMail: true };
  expect(sentOf({ actions: approved }, restored).actions).toEqual([{ id: 21, type: actions.mail, email }]);
});

describe('workflowsWith', () => {
  it('finds the enabled ones with the object in a filter, also in one that leaves it out', () => {
    const [first] = stored.triggers;
    if (!first) throw new Error('the workflow has a trigger');
    const without = { ...stored, triggers: [{ ...first, filter_has_tags: [], filter_has_not_tags: [3] }] };
    expect(workflowsWith([stored, without], 'tags', [3])).toEqual([stored, without]);
    expect(workflowsWith([stored, without], 'tags', [900])).toEqual([stored]);
    expect(workflowsWith([{ ...stored, enabled: false }], 'tags', [3])).toEqual([]);
    // The tag of an action has the same number, and is no filter.
    expect(workflowsWith([stored], 'tags', [5])).toEqual([]);
    expect(workflowsWith([stored], 'correspondents', [3])).toEqual([]);
  });
});

describe('trashesAll', () => {
  const trash = { ...newAction(-1), type: actions.trash };
  const added = { ...newTrigger(-1), type: triggers.added };

  it('is a workflow with "move to trash" and a trigger without any filter', () => {
    const blank = { ...added, filter_custom_field_query: '  ' };
    expect(trashesAll({ triggers: [blank], actions: [trash] })).toBe(true);
    expect(trashesAll({ triggers: [added], actions: [newAction(-2), trash] })).toBe(true);
    expect(trashesAll({ triggers: [added], actions: [newAction(-2)] })).toBe(false);
    const filters = [
      { filter_filename: '*.pdf' },
      { matching_algorithm: 1 },
      { filter_has_not_tags: [3] },
      { filter_has_correspondent: 4 },
      { filter_custom_field_query: '["AND", []]' },
    ];
    for (const filter of filters)
      expect(trashesAll({ triggers: [{ ...added, ...filter }], actions: [trash] })).toBe(false);
    // One trigger without a filter is enough. At the beginning of an import, nothing goes to the trash.
    const narrow = { ...added, filter_has_tags: [3] };
    expect(trashesAll({ triggers: [narrow, added], actions: [trash] })).toBe(true);
    expect(trashesAll({ triggers: [newTrigger(-1)], actions: [trash] })).toBe(false);
  });
});
