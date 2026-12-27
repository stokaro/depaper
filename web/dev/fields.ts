/** The custom fields of the synthetic archive. */

import type { Archive } from './archive.ts';
import { changeDocument, type Document } from './changes.ts';

type CustomField = Archive['customFields'][number];
type Settings = NonNullable<CustomField['extra_data']>;
type Choice = { id?: string | null; label?: string };

const json = (value: unknown, status = 200) => Response.json(value, { status });
const missing = () => json({ detail: 'There is no such object.' }, 404);

/** The last ID in each archive. A deleted field does not leave its ID to the next one: a page can have an entry for it. */
const lastFields = new WeakMap<Archive, number>();
let lastChoice = 0;

/** What the server refuses in the settings of a field. */
function problemOf(type: CustomField['data_type'], data: Settings | null | undefined): object | undefined {
  if (type === 'select') {
    const choices: Choice[] = data?.select_options ?? [];
    if (!choices.length) return { error: ['A selection needs at least one choice.'] };
    if (choices.some(({ label }) => !label?.trim())) return { error: ['A choice needs a label.'] };
  }
  const currency = data?.default_currency;
  if (type === 'monetary' && currency && currency.length !== 3)
    return { error: ['A currency has three letters.'] };
  return undefined;
}

const withIds = (data: Settings | null | undefined): Settings | null => {
  if (!data?.select_options) return data ?? null;
  const select_options = (data.select_options as Choice[]).map((choice) => {
    lastChoice += 1;
    return { ...choice, id: choice.id || `choice${String(lastChoice).padStart(10, '0')}` };
  });
  return { ...data, select_options } as Settings;
};

/** The documents lose their value for this field, or the field too. */
function changeValues(
  archive: Archive,
  field: number,
  change: (value: Document['custom_fields'][number]) => Document['custom_fields'],
): void {
  for (const document of archive.documents) {
    if (!document.custom_fields.some((one) => one.field === field)) continue;
    const custom_fields = document.custom_fields.flatMap((one) =>
      one.field === field ? change(one) : [one],
    );
    if (JSON.stringify(custom_fields) !== JSON.stringify(document.custom_fields))
      changeDocument(archive, document, { custom_fields });
  }
}

const isTaken = (archive: Archive, name: unknown, id?: number) =>
  archive.customFields.some((field) => field.name === name && field.id !== id);

/** The list, one field, and everything that changes them. */
export async function answerFields(
  archive: Archive,
  id: number | undefined,
  request: Request,
  listAnswer: (items: object[], url: URL) => Response,
): Promise<Response> {
  const counted = (field: CustomField) => ({
    ...field,
    document_count: archive.documents.filter(({ custom_fields }) =>
      custom_fields.some((one) => one.field === field.id),
    ).length,
  });
  if (request.method === 'POST') {
    const field: Pick<CustomField, 'name' | 'data_type' | 'extra_data'> = await request.json();
    if (isTaken(archive, field.name))
      return json({ name: ['There is a custom field with this name already.'] }, 400);
    const problem = problemOf(field.data_type, field.extra_data);
    if (problem) return json(problem, 400);
    const next = Math.max(lastFields.get(archive) ?? 0, ...archive.customFields.map((one) => one.id)) + 1;
    lastFields.set(archive, next);
    const created = { ...field, id: next, extra_data: withIds(field.extra_data) } as CustomField;
    archive.customFields.push(created);
    return json(created, 201);
  }
  if (id === undefined) {
    const { compare } = new Intl.Collator('en');
    const fields = archive.customFields.toSorted((one, other) => compare(one.name, other.name));
    return listAnswer(fields.map(counted), new URL(request.url));
  }
  const field = archive.customFields.find((one) => one.id === id);
  if (!field) return missing();
  if (request.method === 'DELETE') {
    archive.customFields.splice(archive.customFields.indexOf(field), 1);
    changeValues(archive, id, () => []);
    return new Response(null, { status: 204 });
  }
  if (request.method === 'PATCH') {
    const { name, extra_data, removed_options } = (await request.json()) as Partial<CustomField> & {
      removed_options?: string[];
    };
    if (name !== undefined && isTaken(archive, name, id))
      return json({ name: ['There is a custom field with this name already.'] }, 400);
    if (extra_data !== undefined) {
      const problem = problemOf(field.data_type, extra_data);
      if (problem) return json(problem, 400);
      const kept = new Set((extra_data?.select_options as Choice[] | undefined)?.map((choice) => choice.id));
      const gone = (field.extra_data?.select_options ?? []).filter((choice) => !kept.has(choice.id));
      if (removed_options && gone.some((choice) => !removed_options.includes(choice.id)))
        return json({ detail: 'The field has a choice that would go away without a name.' }, 409);
      field.extra_data = withIds(extra_data);
      const lost = new Set<unknown>(gone.map((choice) => choice.id));
      changeValues(archive, id, (one) => [lost.has(one.value) ? { ...one, value: null } : one]);
    }
    if (name !== undefined) field.name = name;
  }
  return json(counted(field));
}
