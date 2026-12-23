import { apiAddress } from '../address.ts';
import { api, body, changeHeaders, RequestError } from '../api/client.ts';
import type { components } from '../api/schema.ts';
import { answerLimit, report } from '../api/server-state.ts';
import type { UploadServer } from './store.ts';
import { taskFrom } from './task.ts';

/**
 * Sends one file. It uses the older interface of the browser, because fetch
 * does not tell how much of a file has left the browser.
 */
const send: UploadServer['send'] = (file, onSent) =>
  new Promise((accept, refuse) => {
    const form = new FormData();
    form.append('document', file, file.name);
    form.append('from_webui', 'true');
    const request = new XMLHttpRequest();
    request.open('POST', apiAddress('/api/documents/post_document/'));
    request.setRequestHeader('Accept', 'application/json; version=10');
    for (const [name, value] of Object.entries(changeHeaders())) request.setRequestHeader(name, value);
    // Firefox fires `load` only with the answer. If the answer gets lost, the last progress is the only
    // sign that the server can have the whole file, and sending it again could make a second document.
    request.upload.onprogress = ({ loaded, total }) => onSent(loaded / total);
    request.upload.onload = () => onSent(1);
    const fail = (error: RequestError) => {
      report(error.kind);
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
          new RequestError(request.status, answer, new Headers(wait ? { 'Retry-After': wait } : {})),
        );
      }
      report();
      accept(String(answer));
    };
    request.send(form);
  });

/** The simple list belongs to version 9 of the API, and the interface asks for version 10. */
const tasksOf = (answer: components['schemas']['PaginatedTaskList'] | unknown[]) =>
  'results' in answer ? answer.results.map(taskFrom) : [];

/** What the uploads need from the server, for the user with this ID. */
export const uploadServer = (owner: number): UploadServer => ({
  send,
  readTasks: async (page_size) => {
    const query = { task_type: ['consume_file' as const], owner, ordering: '-date_created', page_size };
    return tasksOf(body(await api.GET('/api/tasks/', { params: { query }, signal: answerLimit() })));
  },
  readTask: async (task_id) =>
    tasksOf(body(await api.GET('/api/tasks/', { params: { query: { task_id } }, signal: answerLimit() })))[0],
  readDocument: async (id) => {
    const answer = await api.GET('/api/documents/{id}/', { params: { path: { id } }, signal: answerLimit() });
    return [403, 404].includes(answer.response.status) ? undefined : body(answer);
  },
});
