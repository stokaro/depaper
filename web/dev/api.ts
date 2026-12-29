/**
 * Answers the API requests of the interface from the synthetic archive. It is
 * used by `pnpm dev`, `pnpm preview` and the browser tests, until the server
 * has these endpoints. It is not part of the built interface.
 */

import type { IncomingHttpHeaders } from 'node:http';
import { answerAccounts } from './accounts.ts';
import { type Archive, createArchive } from './archive.ts';
import { createBulkChanges } from './bulk.ts';
import { accessOf, changeDocument, type Document, nobody } from './changes.ts';
import { createConfiguration } from './configuration.ts';
import { answerFields } from './fields.ts';
import { fileAnswer, sampleDocument } from './files.ts';
import { answerForms } from './forms.ts';
import { createImports } from './imports.ts';
import { answerLabels, changeMany, isLabelKind } from './labels.ts';
import { filtered, selectionData, sorted, withHit, wordsWith } from './list.ts';
import type { Listen } from './live.ts';
import { linesOf, logNames } from './logs.ts';
import { answerMail, isMailResource } from './mail.ts';
import { createNotes } from './notes.ts';
import { addVersion } from './pages.ts';
import { createProfile } from './profile.ts';
import { sendMail } from './send-documents.ts';
import { createShares } from './shares.ts';
import { statisticsOf } from './statistics.ts';
import { systemStatus } from './status.ts';
import { suggestionsFor } from './suggestions.ts';
import { createTasks } from './tasks.ts';
import { createTrash, serverSettings } from './trash.ts';
import { answerViews } from './views.ts';
import { answerWorkflows } from './workflows.ts';

const json = (body: unknown, status = 200): Response => Response.json(body, { status });
const missing = (): Response => json({ detail: 'Not found.' }, 404);
const forbidden = (): Response => json({ detail: 'Your rights for this object do not allow this.' }, 403);

function listAnswer(results: unknown[], url: URL, more: object = {}): Response {
  const size = Number(url.searchParams.get('page_size')) || 25;
  const page = Number(url.searchParams.get('page')) || 1;
  const start = (page - 1) * size;
  if (page > 1 && start >= results.length) return missing();
  const link = (target: number): string => {
    const address = new URL(url);
    address.searchParams.set('page', String(target));
    return address.href;
  };
  return json({
    count: results.length,
    next: start + size < results.length ? link(page + 1) : null,
    previous: page > 1 ? link(page - 1) : null,
    results: results.slice(start, start + size),
    ...more,
  });
}

/** The answer to a change, or the reasons against it. */
function change(archive: Archive, document: Document, body: object, url: URL): Response | undefined {
  const since = url.searchParams.get('unchanged_since');
  if (since && since !== document.modified)
    return json({ detail: 'Somebody has changed this document in the meantime.' }, 409);
  const refused = changeDocument(archive, document, body);
  return refused && json(refused, 400);
}

/** Everything that an administrator may do. A test that needs less replaces the answer. */
const permissions = [
  'document',
  'tag',
  'correspondent',
  'documenttype',
  'storagepath',
  'customfield',
  'savedview',
  'sharelink',
  'sharelinkbundle',
  'workflow',
  'ocrtemplate',
  'mailaccount',
  'mailrule',
  'processedmail',
  'user',
  'group',
  'note',
  'logentry',
  'paperlesstask',
  'uisettings',
  'applicationconfiguration',
].flatMap((kind) => ['view', 'add', 'change', 'delete'].map((action) => `${action}_${kind}`));

const user = {
  id: 1,
  username: 'anna',
  first_name: 'Anna',
  last_name: 'Example',
  is_staff: true,
  is_superuser: true,
};

/** The headers of a request that this API looks at. */
export const sentHeaders = ({
  cookie = '',
  'content-type': type,
  'idempotency-key': key,
  range,
}: IncomingHttpHeaders) => ({
  Cookie: cookie,
  ...(typeof key === 'string' && { 'Idempotency-Key': key }),
  ...(type && { 'Content-Type': type }),
  ...(range && { Range: range }),
});

/** Tests that upload files or store preferences are other users, so that they do not disturb each other. */
const userWith = (cookies: string) => Number(/\btest_user=(\d+)/.exec(cookies)?.[1] ?? user.id);
const userOf = (request: Request) => userWith(request.headers.get('Cookie') ?? '');

/** A test with fewer rights writes them down in a cookie: the number of the user, and then the rights. */
function rightsWith(cookies: string): { id: number; rights: string[] | undefined } {
  const [, id, rights] = /\btest_rights=(\d+)\.([\w.]*)/.exec(cookies) ?? [];
  return { id: Number(id ?? user.id), rights: rights?.split('.') };
}
const rightsOf = (request: Request) => rightsWith(request.headers.get('Cookie') ?? '');

interface Api {
  answer: (request: Request) => Promise<Response>;
  listen: Listen;
}

/** The test that wants an archive of its own writes its number into this cookie. */
const archiveOf = (cookies: string | null) => /\btest_archive=(\d+)/.exec(cookies ?? '')?.[1];

/**
 * The archive that all tests share, and a small one for each test that changes labels. These changes are
 * visible on every page, so a shared archive would show them to the other tests.
 */
export function createApi(): Api {
  const common = createOne(createArchive());
  const own = new Map<string, Api>();
  const apiFor = (cookies: string | null): Api => {
    const name = archiveOf(cookies);
    if (name === undefined) return common;
    const api = own.get(name) ?? createOne(createArchive(100));
    own.set(name, api);
    return api;
  };
  return {
    answer: (request) => apiFor(request.headers.get('Cookie')).answer(request),
    listen: (cookies, send, panel, lookup) => apiFor(cookies).listen(cookies, send, panel, lookup),
  };
}

function createOne(archive: Archive): Api {
  /** Versions made with update_version start with the same recognized text as the previous file. */
  const earlierTexts = new Map<number, string>();
  /** The preferences of each user. */
  const stored = new Map<number, Record<string, unknown>>();
  const imports = createImports();
  const trash = createTrash(archive);
  const notes = createNotes(archive);
  const bulk = createBulkChanges(archive, imports, trash, earlierTexts);
  const tasks = createTasks(archive);
  const shares = createShares(archive);
  const answerProfile = createProfile(archive);
  const configuration = createConfiguration();
  const listen: Listen = (cookies, send, panel, lookup) => {
    const { id: reader, rights } = rightsWith(cookies);
    const mayRead = !rights || rights.includes('view_paperlesstask');
    const owner = userWith(cookies);
    if (panel)
      lookup((ids) => {
        const tasks = imports.tasks(new URLSearchParams({ owner: String(owner) }));
        const data = mayRead
          ? tasks
              .filter((task) => ids.includes(task.task_id))
              .map(({ id, task_id, status, input_data, result_data }) => ({
                id,
                task_id,
                status,
                input_data,
                result_data,
              }))
          : null;
        send({ type: 'import_lookup', data });
      });
    const stops = [
      imports.listen(owner, send, panel, mayRead),
      trash.listen(reader, send),
      bulk.listen(reader, send),
    ];
    return () => stops.forEach((stop) => void stop());
  };
  const answer = async (request: Request): Promise<Response> => {
    const url = new URL(request.url);
    const [, , resource, id, action, child] = url.pathname.split('/');
    if (isLabelKind(resource))
      return answerLabels(archive, resource, id || undefined, request, rightsOf(request), listAnswer);
    if (resource === 'bulk_edit_objects') return changeMany(archive, request, rightsOf(request));
    if (resource === 'saved_views')
      return answerViews(archive, id || undefined, request, rightsOf(request), listAnswer);
    if (resource === 'users' || resource === 'groups') {
      const number = id ? Number(id) : undefined;
      return answerAccounts(archive, resource, number, action, request, rightsOf(request), listAnswer);
    }
    if (resource === 'ocr_templates')
      return answerForms(archive, id || undefined, request, rightsOf(request), listAnswer);
    if (resource === 'workflows')
      return answerWorkflows(archive, id || undefined, request, rightsOf(request), listAnswer);
    if (resource && isMailResource(resource))
      return answerMail(archive, resource, id, action, request, rightsOf(request), listAnswer);
    if (
      resource === 'documents' &&
      id &&
      action === 'share_links' &&
      child === 'create' &&
      request.method === 'POST'
    )
      return shares.create(request, rightsOf(request), Number(id));
    if (resource === 'share_links' || resource === 'share_link_bundles') {
      const [one, reader] = [id || undefined, rightsOf(request)];
      const answer =
        resource === 'share_links'
          ? await shares.links(one, request, reader)
          : await shares.bundles(one, action, request, reader);
      return answer instanceof Response ? answer : listAnswer(answer, url);
    }
    if (resource === 'custom_fields')
      return answerFields(archive, id ? Number(id) : undefined, request, listAnswer);
    if (resource === 'profile') return answerProfile(request, id || undefined, userOf(request));
    if (resource === 'ui_settings') {
      const reader = userOf(request);
      if (id === 'first_visit' && request.method === 'POST') {
        const settings = stored.get(reader);
        const news = (settings?.whats_new ?? {}) as Record<string, unknown>;
        if (!news.last_seen_version) {
          const whats_new = { ...news, last_seen_version: serverSettings.depaper_version };
          stored.set(reader, { ...settings, whats_new });
        }
        return json({ success: true });
      }
      if (request.method === 'POST') {
        const { settings } = (await request.json()) as { settings: Record<string, unknown> };
        stored.set(reader, settings);
        return json({ success: true });
      }
      const settings = { ...stored.get(reader), ...serverSettings, ...configuration.appearance(reader) };
      const { first_name, last_name } = archive.users.find((one) => one.id === reader) ?? user;
      return json({ user: { ...user, id: reader, first_name, last_name }, settings, permissions });
    }
    if (resource === 'config') return configuration.answer(userOf(request), request);
    if (resource === 'tasks') {
      if (id === '910' && action === 'original') {
        return new Response('Willow', {
          headers: {
            'Content-Type': 'application/pdf',
            'Content-Disposition': 'attachment; filename="stack.pdf"',
          },
        });
      }
      const { searchParams: query } = url;
      const isReading = query.get('task_type') === 'reprocess_document';
      const started = [...bulk.tasks(query), ...(isReading ? [] : imports.tasks(query))];
      if (id === 'status_counts') return json(tasks.counts(query, started));
      if (id === 'acknowledge') {
        if (rightsOf(request).rights?.includes('change_paperlesstask') === false) return forbidden();
        return json(tasks.dismiss((await request.json()) as object, imports.tasks(new URLSearchParams())));
      }
      return listAnswer(tasks.find(query, started), url);
    }
    if (resource === 'logs') {
      if (!id) return json(logNames());
      const lines = linesOf(id, url.searchParams.get('limit'));
      return lines ? json(lines) : missing();
    }
    if (resource === 'trash') {
      const reader = rightsOf(request);
      if (id === 'restore') {
        if (request.method === 'POST')
          return trash.startRestore(reader.id, reader.rights, (await request.json()) as object);
        return trash.restoreStatus(reader.id, Number(action));
      }
      if (request.method !== 'POST')
        return listAnswer(trash.list(reader.id, reader.rights, url.searchParams), url);
      return trash.change(reader.id, reader.rights, (await request.json()) as object);
    }
    if (resource === 'status') {
      const { rights } = rightsOf(request);
      return rights?.includes('view_system_monitoring') === false ? forbidden() : json(systemStatus());
    }
    if (resource === 'statistics') {
      const { id: reader, rights } = rightsOf(request);
      const documents = archive.documents.filter((one) => accessOf(one, reader, rights).view);
      return json(statisticsOf({ ...archive, documents }));
    }
    if (resource === 'search' && id === 'autocomplete') {
      const { id: reader, rights } = rightsOf(request);
      if (rights?.includes('view_document') === false) return forbidden();
      const seen = archive.documents.filter((one) => accessOf(one, reader, rights).view);
      return json(wordsWith(seen, url.searchParams.get('term') ?? ''));
    }
    if (resource !== 'documents') return missing();
    if (id === 'post_document') {
      const key = request.headers.get('Idempotency-Key');
      return imports.receive(await request.formData(), userOf(request), key);
    }
    const { id: reader, rights } = rightsOf(request);
    const documents = () => archive.documents.filter((one) => accessOf(one, reader, rights).view);
    const visible = () => (rights ? { ...archive, documents: documents() } : archive);
    if (id === 'counts') {
      const { filters } = (await request.json()) as { filters: Record<string, string>[] };
      const counts = filters.map((one) => filtered(visible(), new URLSearchParams(one)).length);
      return json({ counts });
    }
    if (id === 'selection_data') return bulk.state(await request.json(), { id: reader, rights });
    if (id === 'bulk_edit') return bulk.start(await request.json(), { id: reader, rights });
    if (id === 'bulk_download') {
      const answer = bulk.download(await request.formData(), { id: reader, rights });
      const key = url.searchParams.get('download_id');
      if (answer.ok && key && /^[0-9a-f]{32}$/.test(key))
        answer.headers.append('Set-Cookie', `depaper_download_${key}=; Max-Age=0; Path=/; SameSite=Lax`);
      return answer;
    }
    if (id === 'rotate') return bulk.rotate(await request.json(), { id: reader, rights });
    if (action === 'edit_pdf' || action === 'remove_password')
      return bulk.pdf(action, Number(id), await request.json(), { id: reader, rights });
    if (id === 'delete') return bulk.delete(await request.json(), { id: reader, rights });
    if (id === 'reprocess') return bulk.reprocess(await request.json(), { id: reader, rights });
    if (id === 'email' && !action)
      return sendMail(await request.json(), documents(), (document, addresses) =>
        notes.noteMail(document, { id: reader, rights }, addresses),
      );
    if (id === 'merge') return bulk.merge(await request.json(), { id: reader, rights });
    if (id === 'merge_as_versions') return bulk.versions(await request.json(), { id: reader, rights });
    if (id === 'next_asn') {
      const numbers = archive.documents.map((document) => document.archive_serial_number ?? 0);
      return json(numbers.reduce((highest, number) => Math.max(highest, number), 0) + 1);
    }
    if (!id) {
      const { searchParams: query } = url;
      const seen = visible();
      // The title refresh for open documents must also find imports and viewer samples.
      // Ordinary lists keep their fixed set of documents.
      const ids = new Set((query.get('id__in')?.split(',') ?? []).map(Number));
      const extra = [...ids].flatMap((id) => {
        if (archive.documents.some((document) => document.id === id)) return [];
        const document = imports.document(id) ?? sampleDocument(id);
        return document && accessOf(document, reader, rights).view ? [document] : [];
      });
      const source = extra.length ? { ...seen, documents: [...seen.documents, ...extra] } : seen;
      const found = sorted(archive, filtered(source, query), query.get('ordering') || '-created');
      // The start of the text is enough for a card.
      const cut = found.map((document, position) =>
        withHit(
          document.content.length > 550 ? { ...document, content: document.content.slice(0, 550) } : document,
          query,
          position + 1,
        ),
      );
      const isWanted = query.get('include_selection_data') === 'true';
      return listAnswer(cut, url, isWanted ? { selection_data: selectionData(archive, found) } : {});
    }

    const document =
      archive.documents.find((candidate) => String(candidate.id) === id) ??
      imports.document(Number(id)) ??
      trash.document(Number(id), reader, !!action) ??
      sampleDocument(Number(id));
    if (!document && action === 'root') {
      const root = archive.documents.find((one) => one.versions.some((file) => file.id === Number(id)));
      if (root && accessOf(root, reader, rights).view) return json({ root_id: root.id });
    }
    if (!document || !accessOf(document, reader, rights).view) return missing();
    if (action === 'root') return json({ root_id: document.id });
    const sender = archive.correspondents.find(({ id: key }) => key === document.correspondent)?.name ?? '';
    const file = fileAnswer(document, sender, action, request);
    if (file) return file;
    const part = await notes.answer(document, { id: reader, rights }, action, request);
    if (part) return part;
    if (action === 'share_links') return shares.ofDocument(document, { id: reader, rights });
    const may = accessOf(document, reader, rights);
    if (action === 'suggestions') {
      return may.change ? json(suggestionsFor(document, archive)) : forbidden();
    }
    if (action === 'versions' && child !== 'add') {
      if (!may.change) return forbidden();
      const file = document.versions.find((file) => file.id === Number(child));
      if (!file) return missing();
      if (request.method === 'PATCH') {
        const { version_label } = (await request.json()) as { version_label: string | null };
        file.version_label = version_label?.trim() || null;
        return json(file);
      }
      if (!may.delete || file.is_root || request.method !== 'DELETE') return forbidden();
      const newest = document.versions[0] === file;
      document.versions = document.versions.filter((one) => one !== file);
      const current = document.versions[0]?.id ?? document.id;
      if (newest) document.content = earlierTexts.get(current) ?? document.content;
      earlierTexts.delete(file.id);
      document.modified = new Date().toISOString();
      return json({ current_version_id: current });
    }
    if (action === 'update_version' || (action === 'versions' && child === 'add')) {
      const form = await request.formData();
      const sent = form.get('document');
      if (!(sent instanceof File)) return json({ document: ['No file was sent.'] }, 400);
      const save = () => {
        // The name of the file says whether the import makes an archive version of it.
        earlierTexts.set(document.versions[0]?.id ?? document.id, document.content);
        addVersion(document, sent.type, sent.name.startsWith('archived'));
        const label = form.get('version_label');
        if (document.versions[0] && typeof label === 'string') document.versions[0].version_label = label;
      };
      // The page sends a key. Tests without one seed a version immediately.
      const key = request.headers.get('Idempotency-Key');
      if (key) {
        if (!may.change || rights?.includes('add_document') === false) return forbidden();
        return imports.receive(form, reader, key, { document, save });
      }
      save();
      return json(document.versions[0]?.id);
    }
    if (request.method === 'DELETE') {
      if (!may.delete) return forbidden();
      trash.add(document, reader);
      return new Response(null, { status: 204 });
    }
    const version = Number(url.searchParams.get('version'));
    const earlier = version && version !== (document.versions[0]?.id ?? document.id);
    if (earlier && !document.versions.some((file) => file.id === version)) return missing();
    const selected = earlier
      ? { ...document, content: earlierTexts.get(version) ?? document.content }
      : document;
    if (request.method === 'PATCH') {
      const body = (await request.json()) as object;
      const isShared = 'owner' in body || 'set_permissions' in body;
      if (!may.change || (isShared && !may.share)) return forbidden();
      const before = { ...selected };
      const refusal = change(archive, selected, body, url);
      if (refusal) return refusal;
      if (earlier) {
        earlierTexts.set(version, selected.content);
        Object.assign(document, selected, { content: document.content });
      }
      notes.compare(before, selected, { id: reader, rights });
      bulk.tellChanged(document);
    }
    const { permissions: shared = nobody, ...answered } = selected;
    const asks = (name: string) => url.searchParams.get(name) === 'true';
    return json({
      ...answered,
      user_can_change: accessOf(document, reader, rights && ['change_document']).change,
      ...(asks('full_perms') && { permissions: shared }),
      ...(asks('user_access') && { user_access: accessOf(document, reader, rights) }),
    });
  };
  return { answer, listen };
}
