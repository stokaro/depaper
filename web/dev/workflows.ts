import type { components } from '../src/api/schema.ts';
import { newAction, newTrigger } from '../src/workflows/workflow.ts';
import type { Archive } from './archive.ts';

type Schemas = components['schemas'];
type Workflow = Schemas['Workflow'];
type Trigger = Schemas['WorkflowTrigger'];
type Action = Schemas['WorkflowAction'];

/** What this server runs, as the real one says it. */
export const workflowParts = {
  triggers: [1, 2, 3, 4, 5],
  actions: [1, 2, 3, 4, 6, 7, 8],
  skip_at_start: true,
  approved_suggestions: [],
};

const json = (body: unknown, status = 200): Response => Response.json(body, { status });

const { key: _trigger, ...anyTrigger } = newTrigger(0);
const { key: _action, email: _email, webhook: _webhook, passwords: _passwords, ...anyAction } = newAction(0);

const trigger = (id: number, more: Partial<Trigger>): Trigger => ({
  ...anyTrigger,
  sources: [1, 2, 3],
  schedule_offset_days: 0,
  schedule_recurring_interval_days: 1,
  filter_filename: null,
  filter_path: null,
  filter_custom_field_query: null,
  id,
  ...more,
});
const action = (id: number, more: Partial<Action>): Action => ({
  ...anyAction,
  assign_title: null,
  assign_custom_fields_values: null,
  ai_suggestion_fields: null,
  email: null,
  webhook: null,
  passwords: null,
  id,
  ...more,
});

export interface WorkflowData {
  workflows: Workflow[];
  /** The last ID of a trigger or an action. */
  last: number;
}

/** One that runs, one of which only a part runs, and one that is turned off. */
export const createWorkflows = (): WorkflowData => ({
  last: 100,
  workflows: [
    {
      id: 1,
      name: 'Letters of the bank',
      order: 0,
      enabled: true,
      triggers: [
        trigger(11, { type: 1, filter_filename: '*bank*' }),
        trigger(12, { type: 2, filter_has_tags: [2], filter_has_correspondent: 2 }),
      ],
      actions: [
        action(21, { assign_tags: [5], assign_title: '{{ created_year }} {{ correspondent }}' }),
        action(22, { type: 2, remove_tags: [1] }),
      ],
    },
    {
      id: 2,
      name: 'Tell the accountant',
      mail_needs_review: true,
      order: 1,
      enabled: true,
      triggers: [trigger(13, { type: 2, filter_has_any_document_types: [1, 900] })],
      actions: [
        action(23, { assign_tags: [4] }),
        action(24, {
          type: 3,
          email: {
            id: 1,
            subject: '{{ doc_title }}',
            body: 'A new invoice: {{ doc_url }}',
            to: 'accounting@example.org',
            include_document: true,
          },
        }),
        action(25, { type: 6 }),
      ],
    },
    {
      id: 3,
      name: 'Clean up',
      order: 2,
      enabled: false,
      schedule_needs_review: true,
      triggers: [trigger(14, { type: 4, schedule_offset_days: 365 })],
      actions: [action(26, { type: 6 })],
    },
  ],
});

type Sent = { id?: number | null } & Record<string, unknown>;

/** The rules of the server that the page meets. The tests of the server look at all of them. */
export async function answerWorkflows(
  { automation }: Archive,
  id: string | undefined,
  request: Request,
  /** Nothing for a superuser. */
  { rights }: { rights: string[] | undefined },
  list: (results: unknown[], url: URL) => Response,
): Promise<Response> {
  const verbs: Record<string, string> = { POST: 'add', PATCH: 'change', DELETE: 'delete' };
  if (id === 'schedule_preview' && request.method === 'POST')
    return json({ due: 50, all_documents: !rights });
  if (rights && !rights.includes(`${verbs[request.method] ?? 'view'}_workflow`))
    return json({ detail: 'No.' }, 403);
  const found = automation.workflows.find((one) => String(one.id) === id);
  if (id && !found) return json({ detail: 'Not found.' }, 404);
  const sorted = automation.workflows.toSorted((a, b) => a.order - b.order || a.id - b.id);
  if (request.method === 'GET') return found ? json(found) : list(sorted, new URL(request.url));
  if (request.method === 'DELETE') {
    automation.workflows = automation.workflows.filter((one) => one !== found);
    return new Response(null, { status: 204 });
  }
  const { triggers, actions, approve_webhooks, ...others } = (await request.json()) as Partial<
    Omit<Workflow, 'triggers' | 'actions'>
  > & { triggers?: Sent[]; actions?: Sent[]; approve_webhooks?: boolean };
  if (automation.workflows.some((one) => one !== found && one.name === others.name))
    return json({ name: ['Another workflow has this name.'] }, 400);
  const wrong = actions?.findIndex(({ assign_title }) => String(assign_title ?? '').includes('{{ wrong'));
  if (wrong !== undefined && wrong >= 0) {
    const reasons = { assign_title: ['There is no placeholder with the name "wrong".'] };
    return json({ actions: { [wrong]: reasons } }, 400);
  }
  const badHook = actions?.findIndex(({ webhook }) => JSON.stringify(webhook ?? '').includes('no.example'));
  if (badHook !== undefined && badHook >= 0)
    return json({ actions: { [badHook]: { webhook: ['Nobody can send a request to this address.'] } } }, 400);
  const complete = <One extends { id: number }>(
    sent: Sent[] | undefined,
    before: One[],
    create: (id: number, more: object) => One,
  ): One[] =>
    sent?.map(({ id, ...values }) => {
      const stored = before.find((one) => one.id === id);
      if (stored) return { ...stored, ...values };
      automation.last += 1;
      return create(automation.last, values);
    }) ?? before;
  const next: Workflow = {
    id: found?.id ?? Math.max(0, ...automation.workflows.map((one) => one.id)) + 1,
    name: '',
    order: 0,
    enabled: true,
    ...found,
    ...others,
    triggers: complete(triggers, found?.triggers ?? [], trigger),
    actions: complete(actions, found?.actions ?? [], action),
  };
  if (next.enabled || !next.triggers.some((item) => item.type === 4)) delete next.schedule_needs_review;
  if (actions?.every((action) => action.type !== 3 || action.email)) delete next.mail_needs_review;
  if (approve_webhooks && actions?.every((action) => action.type !== 4 || action.webhook))
    delete next.webhook_needs_review;
  if (found) automation.workflows = automation.workflows.map((one) => (one === found ? next : one));
  else automation.workflows.push(next);
  return json(next, found ? 200 : 201);
}
