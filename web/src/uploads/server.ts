import { apiAddress } from '../address.ts';
import { api, body, changeHeaders, RequestError } from '../api/client.ts';
import type { components } from '../api/schema.ts';
import { answerLimit, fileArrived, fileLost, report } from '../api/server-state.ts';
import type { Live } from '../start/live.ts';
import type { UploadServer } from './store.ts';
import { type Task, taskFrom } from './task.ts';

/**
 * Sends one file. It uses the older interface of the browser, because fetch
 * does not tell how much of a file has left the browser.
 */
const send: UploadServer['send'] = (file, key, onSent, version) =>
  new Promise((accept, refuse) => {
    const form = new FormData();
    // The server refuses a file with another size, so a browser cannot lose a part of it without a word.
    form.append('file_size', String(file.size));
    // Without the name, Chromium and Firefox send the path of a file in a folder.
    form.append('document', file, file.name);
    if (!version) form.append('from_webui', 'true');
    else if (version.label) form.append('version_label', version.label);
    const request = new XMLHttpRequest();
    const target = version ? `${version.document}/versions/add` : 'post_document';
    request.open('POST', apiAddress(`/api/documents/${target}/`));
    request.setRequestHeader('Accept', 'application/json; version=10');
    for (const [name, value] of Object.entries(changeHeaders())) request.setRequestHeader(name, value);
    request.setRequestHeader('Idempotency-Key', key);
    request.upload.onprogress = ({ loaded, total }) => onSent(loaded / total);
    request.upload.onload = () => onSent(1);
    const fail = (error: RequestError) => {
      report(error.kind, false, error.wait);
      if (error.kind === 'away') fileLost();
      refuse(error);
    };
    request.onerror = () => fail(new RequestError(undefined));
    request.onload = () => {
      let answer: unknown;
      try {
        answer = JSON.parse(request.responseText);
      } catch {
        // A proxy answers with a page of its own, for example when the file is too large for it.
      }
      if (request.status !== 200) {
        const wait = request.getResponseHeader('Retry-After');
        return fail(
          new RequestError(
            request.status,
            answer,
            new Headers(wait ? { 'Retry-After': wait } : {}),
            request.responseURL,
          ),
        );
      }
      report();
      fileArrived();
      accept(String(answer));
    };
    // The form has its own copy of the file. This line keeps the copy until the end. Without it, WebKit can
    // remove the copy while a tool holds the request back, and then it sends 0 bytes.
    request.onloadend = () => form.delete('document');
    request.send(form);
  });

/** The simple list belongs to version 9 of the API, and the interface asks for version 10. */
const tasksOf = (answer: components['schemas']['PaginatedTaskList'] | unknown[]) =>
  'results' in answer ? answer.results.map(taskFrom) : [];

/** Only one batch is in flight. A late reply cannot reach the next batch
 * because a timeout replaces the connection. */
function lookUp(live: Live, ids: string[]): Promise<Task[]> {
  return new Promise((resolve, reject) => {
    const stop = live.listen({
      onMessage: ({ type, data }) => {
        if (type !== 'import_lookup' || (data !== null && !Array.isArray(data))) return;
        stop();
        clearTimeout(timer);
        resolve(data?.map(taskFrom) ?? []);
      },
      onChange: () => {
        stop();
        clearTimeout(timer);
        reject(new Error('The connection closed during the lookup'));
      },
    });
    const timer = setTimeout(() => live.renew(), 15_000);
    try {
      live.send({ type: 'import_lookup', data: ids });
    } catch (error) {
      stop();
      clearTimeout(timer);
      reject(error);
    }
  });
}

/** What the uploads need from the server, for the user with this ID. */
export const uploadServer = (owner: number, live: Live): UploadServer => ({
  lookUp: (ids) => lookUp(live, ids),
  send,
  readTasks: async (page_size) => {
    const query = { task_type: ['consume_file' as const], owner, ordering: '-date_created', page_size };
    return tasksOf(body(await api.GET('/api/tasks/', { params: { query }, signal: answerLimit() })));
  },
  readTask: async (task_id) =>
    tasksOf(body(await api.GET('/api/tasks/', { params: { query: { task_id } }, signal: answerLimit() })))[0],
  readDocuments: async (ids) => {
    const query = { id__in: ids.join(','), page_size: ids.length, fields: 'id,title,duplicate_documents' };
    const answer = await api.GET('/api/documents/', { params: { query }, signal: answerLimit() });
    if ([403, 404].includes(answer.response.status)) return new Map();
    return new Map(body(answer).results.map((document) => [document.id, document]));
  },
});
