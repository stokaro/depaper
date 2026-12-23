import { apiAddress } from '../address.ts';
import { api, body, changeHeaders, RequestError } from '../api/client.ts';
import { report } from '../api/server-state.ts';
import type { UploadServer } from './store.ts';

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
    // The end is not 1 here: only the event `load` says that everything has left.
    request.upload.onprogress = ({ loaded, total }) => onSent(Math.min(loaded / total, 0.99));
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
      if (request.status !== 200) return fail(new RequestError(request.status, answer));
      report();
      accept(String(answer));
    };
    request.send(form);
  });

/** What the uploads need from the server, for the user with this ID. */
export const uploadServer = (owner: number): UploadServer => ({
  send,
  readTasks: async (page_size) => {
    const query = { task_type: 'consume_file', owner, ordering: '-date_created', page_size };
    return body(await api.GET('/api/tasks/', { params: { query } })).results;
  },
  readTask: async (task_id) =>
    body(await api.GET('/api/tasks/', { params: { query: { task_id } } })).results[0],
  readDocument: async (id) => {
    const answer = await api.GET('/api/documents/{id}/', { params: { path: { id } } });
    return [403, 404].includes(answer.response.status) ? undefined : body(answer);
  },
});
