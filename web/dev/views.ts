/** The saved views of the synthetic archive. */

import type { components } from '../src/api/schema.ts';
import type { Archive } from './archive.ts';
import { accessOf, nobody } from './changes.ts';

type Schemas = components['schemas'];
export type View = Schemas['SavedView'];
type Change = Partial<Schemas['SavedViewRequest']>;

interface Reader {
  id: number;
  /** Missing for an administrator. */
  rights: string[] | undefined;
}

const json = (body: unknown, status = 200): Response => Response.json(body, { status });
const forbidden = (): Response => json({ detail: 'Your rights for this object do not allow this.' }, 403);

const mostRules = 50;
const longestValue = 255;

/** The reasons against the rules, in the form of the server: by the position of each rule. */
function problemsOf(rules: unknown): object | undefined {
  if (!Array.isArray(rules)) return { non_field_errors: ['This must be a list.'] };
  const problems: Record<string, object> = {};
  for (const [index, rule] of rules.entries()) {
    const type = Number(rule?.rule_type);
    if (!Number.isInteger(type) || type < 0 || type > mostRules)
      problems[index] = { rule_type: [`${rule?.rule_type} is not a valid choice.`] };
    else if (typeof rule.value === 'string' && rule.value.length > longestValue)
      problems[index] = { value: [`This can have at most ${longestValue} characters.`] };
  }
  return Object.keys(problems).length ? problems : undefined;
}

/** `/api/saved_views/`. `answerList` cuts the result into pages. */
export async function answerViews(
  archive: Archive,
  id: string | undefined,
  request: Request,
  { id: reader, rights }: Reader,
  answerList: (results: unknown[], url: URL) => Response,
): Promise<Response> {
  const { views } = archive;
  const access = (view: View) => accessOf(view, reader, rights, 'savedview');
  const { searchParams: query } = new URL(request.url);
  const asks = (name: string) => query.get(name) === 'true';
  const shown = (view: View) => {
    const { permissions = nobody, ...rest } = view;
    return {
      ...rest,
      ...(asks('full_perms') ? { permissions } : { user_can_change: access(view).change }),
      ...(asks('user_access') && { user_access: access(view) }),
    };
  };
  const changed = (view: View, { set_permissions: shared, ...fields }: Change): View => ({
    ...view,
    ...(fields as Partial<View>),
    ...(shared && { permissions: { ...nobody, ...shared } as NonNullable<View['permissions']> }),
    display_fields: (fields.display_fields ?? view.display_fields)?.length
      ? (fields.display_fields ?? view.display_fields)
      : null,
  });
  /** Why the server refuses this view, or nothing. */
  const refusalOf = (view: View): Response | undefined => {
    if (!view.name.trim()) return json({ name: ['This field must not be empty.'] }, 400);
    const problems = problemsOf(view.filter_rules);
    if (problems) return json({ filter_rules: problems }, 400);
    const isTaken = views.some(
      ({ id: other, name, owner }) => other !== view.id && name === view.name && owner === view.owner,
    );
    return isTaken
      ? json({ error: 'An object with this name and this owner exists already.' }, 400)
      : undefined;
  };

  if (!id && request.method === 'POST') {
    if (rights && !rights.includes('add_savedview')) return forbidden();
    const first: View = {
      id: Math.max(0, ...views.map((view) => view.id)) + 1,
      name: '',
      icon: 'funnel',
      owner: reader,
      filter_rules: [],
      sort_field: null,
      sort_reverse: false,
      page_size: null,
      display_mode: null,
      display_fields: null,
    };
    const view = changed(first, (await request.json()) as Change);
    const refusal = refusalOf(view);
    if (refusal) return refusal;
    views.push(view);
    return json(shown(view), 201);
  }
  const { compare } = new Intl.Collator('en');
  if (!id) {
    const seen = views.filter((view) => access(view).view);
    const sorted = seen.toSorted((one, other) => compare(one.name, other.name));
    return answerList(sorted.map(shown), new URL(request.url));
  }
  const place = views.findIndex((view) => view.id === Number(id));
  const view = views[place];
  if (!view || !access(view).view) return json({ detail: 'Not found.' }, 404);
  if (request.method === 'DELETE') {
    if (!access(view).delete) return forbidden();
    views.splice(place, 1);
    return new Response(null, { status: 204 });
  }
  if (request.method === 'PATCH') {
    if (!access(view).change) return forbidden();
    const next = changed(view, (await request.json()) as Change);
    const refusal = refusalOf(next);
    if (refusal) return refusal;
    views[place] = next;
    return json(shown(next));
  }
  return json(shown(view));
}
