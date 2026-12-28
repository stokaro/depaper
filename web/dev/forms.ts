import type { components } from '../src/api/schema.ts';
import type { Archive } from './archive.ts';
import { createPng } from './files.ts';

type Template = components['schemas']['OcrTemplate'];
type Input = components['schemas']['PatchedOcrTemplateRequest'];
export async function answerForms(
  archive: Archive,
  id: string | undefined,
  request: Request,
  { rights }: { rights: string[] | undefined },
  list: (results: unknown[], url: URL) => Response,
) {
  const { method } = request;
  const url = new URL(request.url);
  const verbs: Record<string, string> = { POST: 'add', PATCH: 'change', DELETE: 'delete' };
  const preview = id === 'document-page-image' || id === 'test-zone';
  const verb = preview ? 'view' : (verbs[method] ?? 'view');
  if (rights && (!rights.includes(verb + '_ocrtemplate') || (preview && !rights.includes('view_document'))))
    return Response.json({}, { status: 403 });
  if (id === 'document-page-image')
    return new Response(new Uint8Array(createPng(800, 1000)), { headers: { 'Content-Type': 'image/png' } });
  if (id === 'test-zone') {
    const { zone } = (await request.json()) as components['schemas']['OcrZoneTestRequest'];
    const regex = zone.validation_regex ?? '';
    return Response.json({
      raw_text: 'Invoice 48213',
      value: zone.transform === 'numeric' ? '48213' : 'Invoice 48213',
      regex,
      regex_match: regex ? regex.includes('5') : null,
    });
  }
  const found = archive.forms.find((one) => String(one.id) === id);
  if (id && !found) return Response.json({}, { status: 404 });
  if (method === 'GET') return found ? Response.json(found) : list(archive.forms, url);
  if (method === 'DELETE') {
    archive.forms = archive.forms.filter((one) => one !== found);
    return new Response(null, { status: 204 });
  }
  const body = (await request.json()) as Input;
  const now = new Date().toISOString();
  const first: Template = found ?? {
    id: Math.max(0, ...archive.forms.map((one) => one.id)) + 1,
    created: now,
    updated: now,
    name: '',
    is_insensitive: true,
    match: '',
    matching_algorithm: 1,
    enabled: true,
    sample_document: null,
    owner: 1,
    combine_formats: {},
    source_width: 1,
    source_height: 1,
    zones: [],
    user_access: { change: true, view: true, delete: true, share: true },
  };
  const { set_permissions, zones, expected: _, ...values } = body;
  const saved = {
    ...first,
    ...values,
    updated: now,
    zones: zones?.map((zone, i) => ({ ...zone, id: i + 1 })) ?? first.zones,
    permissions: set_permissions ?? first.permissions,
  } as Template;
  archive.forms = [...archive.forms.filter((one) => one !== found), saved];
  return Response.json(saved, { status: found ? 200 : 201 });
}
