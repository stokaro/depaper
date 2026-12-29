import { beforeEach, describe, expect, test, vi } from 'vitest';
import type { Document } from '../api/client.ts';
import { RequestError } from '../api/failure.ts';
import { type Upload, type UploadServer, UploadStore } from './store.ts';
import type { Task } from './task.ts';

const file = (name: string) => new File([name], name);

/** A transfer that the test ends itself. */
interface Transfer {
  name: string;
  version?: { document: number; label: string } | undefined;
  key: string;
  sent: (part: number) => void;
  accept: (taskId: string) => void;
  fail: (error: unknown) => void;
}

let transfers: Transfer[];
let tasks: Task[];
let documents: Map<number, Partial<Document>>;
let documentRequests: (readonly number[])[];
let finished: Upload[];
let maySeeTasks: boolean;
/** Questions that fail once: `tasks`, or the ID of a document. */
let failures: Set<number | 'tasks'>;
let store: UploadStore;

const task = (id: number, filename: string, changes: Partial<Task> = {}): Task => ({
  id,
  task_id: `task-${id}`,
  status: 'pending',
  input_data: { filename },
  result_data: {},
  ...changes,
});

const imported = (document_id: number): Partial<Task> => ({
  status: 'success',
  result_data: { document_id },
});

const steps = () => store.current().map(({ name, step }) => `${name}: ${step}`);
const outcome = (name: string) => store.current().find((upload) => upload.name === name)?.outcome;

/** Lets everything run that waits only for promises. */
const settle = () => new Promise((resolve) => setTimeout(resolve));

async function transfer(name: string): Promise<Transfer> {
  await vi.waitFor(() => expect(transfers.map((one) => one.name)).toContain(name));
  const found = transfers.findLast((one) => one.name === name);
  if (!found) throw new Error(`${name} was not sent`);
  return found;
}

beforeEach(() => {
  transfers = [];
  tasks = [];
  documents = new Map();
  documentRequests = [];
  finished = [];
  maySeeTasks = true;
  failures = new Set();
  const failOnce = (question: number | 'tasks') => {
    if (failures.delete(question)) throw new RequestError(500);
  };
  const server: UploadServer = {
    send: ({ name }, key, sent, version) =>
      new Promise((accept, fail) => {
        transfers.push({ name, key, sent, accept, fail, version });
      }),
    readTasks: async (count) => {
      failOnce('tasks');
      return tasks.toSorted((one, other) => other.id - one.id).slice(0, count);
    },
    readTask: async (taskId) => tasks.find(({ task_id }) => task_id === taskId),
    lookUp: async (ids) => tasks.filter((task) => ids.includes(task.task_id)),
    readDocuments: async (ids) => {
      documentRequests.push(ids);
      const found = new Map<number, Document>();
      for (const id of ids) {
        failOnce(id);
        const document = documents.get(id);
        if (document) found.set(id, document as Document);
      }
      return found;
    },
  };
  store = new UploadStore(
    server,
    (upload) => finished.push(upload),
    () => maySeeTasks,
  );
});

describe('sending', () => {
  test('goes in the order of the files, three at a time', async () => {
    store.add(['a', 'b', 'c', 'd', 'e'].map(file));
    await settle();
    expect(transfers.map(({ name }) => name)).toEqual(['a', 'b', 'c']);
    expect(steps()).toEqual(['e: queued', 'd: queued', 'c: sending', 'b: sending', 'a: sending']);
    transfers[1]?.accept('task-1');
    await transfer('d');
    expect(transfers).toHaveLength(4);
  });

  test('tells how much of a file has left the browser', async () => {
    store.add([file('a')]);
    (await transfer('a')).sent(0.25);
    expect(store.current()[0]?.sent).toBe(0.25);
    expect(store.hasTransfers()).toBe(true);
  });

  test('of one file goes on when another is refused, and the reason stays', async () => {
    store.add([file('a'), file('b')]);
    (await transfer('a')).fail(new RequestError(400, { document: ['File type not supported'] }));
    (await transfer('b')).accept('task-1');
    await settle();
    expect(steps()).toEqual(['b: waiting', 'a: failed']);
    expect(outcome('a')).toEqual({ kind: 'refused', reason: 'said', words: 'File type not supported' });
    expect(store.current()[1]?.canRepeat).toBe(false);
    expect(finished.map(({ name }) => name)).toEqual(['a']);
  });

  test('names a limit for the size, a missing right and an unreadable file', async () => {
    const broken = file('c');
    broken.slice = () => {
      throw new DOMException('gone', 'NotReadableError');
    };
    store.add([file('a'), file('b'), broken]);
    (await transfer('a')).fail(new RequestError(413, '<html>'));
    (await transfer('b')).fail(new RequestError(403, { detail: 'No' }));
    await settle();
    expect(['a', 'b', 'c'].map(outcome)).toEqual([
      { kind: 'refused', reason: 'too-large' },
      { kind: 'refused', reason: 'forbidden' },
      { kind: 'refused', reason: 'unreadable' },
    ]);
  });
});

describe('a lost connection', () => {
  const lost = new RequestError(undefined);

  beforeEach(() => store.ask());

  test('retrying a version shows the attempt ahead of a newer completed upload', async () => {
    const version = { document: 101, label: 'Signed' };
    store.add([file('draft.pdf')], version);
    (await transfer('draft.pdf')).fail(new RequestError(502));
    await settle();
    store.resume();
    await vi.waitFor(() => expect(transfers).toHaveLength(2));
    transfers[1]?.fail(new RequestError(502));
    await settle();
    const id = store.current()[0]?.id ?? 0;
    store.add([file('other.pdf')], version);
    (await transfer('other.pdf')).accept('task-2');
    await settle();
    tasks.push(task(2, 'other.pdf', imported(101)));
    await store.ask();
    expect(steps()).toEqual(['other.pdf: done', 'draft.pdf: failed']);
    store.repeat(id);
    await settle();
    expect(steps()).toEqual(['draft.pdf: sending', 'other.pdf: done']);
  });

  test('a version keeps the document, name and key through both kinds of retry', async () => {
    const version = { document: 101, label: 'Signed' };
    const added = vi.fn();
    store.add([file('letter.pdf')], version, added);
    (await transfer('letter.pdf')).fail(lost);
    await settle();
    store.resume();
    await vi.waitFor(() => expect(transfers).toHaveLength(2));
    transfers[1]?.fail(new RequestError(502));
    await settle();
    const id = store.current()[0]?.id ?? 0;
    store.repeat(id);
    await vi.waitFor(() => expect(transfers).toHaveLength(3));
    expect(new Set(transfers.map(({ key }) => key)).size).toBe(1);
    expect(transfers.map((send) => send.version)).toEqual([version, version, version]);
    transfers[2]?.accept('task-1');
    await settle();
    tasks.push(task(1, 'letter.pdf', imported(101)));
    await store.ask();
    expect(finished).toMatchObject([
      { version, step: 'failed' },
      { version, step: 'done' },
    ]);
    expect(added).toHaveBeenCalledTimes(1);
  });

  test('sends the file again with the same key, but not for ever', async () => {
    store.add([file('a')]);
    (await transfer('a')).fail(lost);
    await settle();
    expect(steps()).toEqual(['a: interrupted']);
    expect(store.hasTransfers()).toBe(true);
    expect(transfers).toHaveLength(1);
    store.resume();
    await vi.waitFor(() => expect(transfers).toHaveLength(2));
    transfers[1]?.fail(new RequestError(502));
    await settle();
    expect(steps()).toEqual(['a: failed']);
    expect(outcome('a')).toEqual({ kind: 'refused', reason: 'lost' });
    store.resume();
    await settle();
    expect(transfers).toHaveLength(2);

    const [upload] = store.current();
    expect(upload?.canRepeat).toBe(true);
    store.repeat(upload?.id ?? 0);
    await vi.waitFor(() => expect(transfers).toHaveLength(3));
    expect(store.current()[0]?.outcome).toBeUndefined();
    expect(new Set(transfers.map(({ key }) => key)).size).toBe(1);
  });

  test('lets the next files wait until the server is back', async () => {
    store.add(['a', 'b', 'c', 'd', 'e'].map(file));
    (await transfer('a')).fail(lost);
    (await transfer('b')).accept('task-2');
    await settle();
    expect(transfers.map(({ name }) => name)).toEqual(['a', 'b', 'c']);
    store.resume();
    await settle();
    expect(transfers.map(({ name }) => name)).toEqual(['a', 'b', 'c', 'a', 'd']);
  });

  test('shows no second entry for a file that the server has', async () => {
    store.add([file('a')]);
    const first = await transfer('a');
    first.sent(1);
    // Another program sends a file with the same name, and nobody can know yet which one is which.
    tasks.push(task(7, 'a', imported(5)), task(8, 'a'));
    await store.ask();
    first.fail(lost);
    await settle();
    await store.ask();
    expect(steps()).toEqual(['a: interrupted']);
    store.resume();
    await vi.waitFor(() => expect(transfers).toHaveLength(2));
    await store.ask();
    expect(steps()).toEqual(['a: sending']);
    transfers[1]?.accept('task-7');
    await settle();
    await store.ask();
    expect(steps()).toEqual(['a: waiting', 'a: done']);
    expect(finished).toHaveLength(1);
  });

  test('works in the same way without the right to see tasks', async () => {
    maySeeTasks = false;
    store.add([file('a')]);
    const { sent, fail } = await transfer('a');
    sent(1);
    fail(lost);
    await settle();
    store.resume();
    await vi.waitFor(() => expect(transfers).toHaveLength(2));
    transfers[1]?.accept('task-7');
    await settle();
    expect(steps()).toEqual(['a: handed-over']);
    expect(transfers[1]?.key).toBe(transfers[0]?.key);
  });

  test('of the session waits for the user, and does not count as an attempt', async () => {
    store.add([file('a')]);
    for (let attempt = 0; attempt < 3; attempt += 1) {
      await vi.waitFor(() => expect(transfers).toHaveLength(attempt + 1));
      transfers[attempt]?.fail(new RequestError(401));
      await settle();
      expect(steps()).toEqual(['a: interrupted']);
      store.resume();
    }
  });
});

test('each file has its own key, also one that is chosen again, on an address without HTTPS', async () => {
  vi.stubGlobal('crypto', { getRandomValues: crypto.getRandomValues.bind(crypto) });
  const same = file('a');
  store.add([same, same]);
  store.add([same]);
  await vi.waitFor(() => expect(transfers).toHaveLength(3));
  vi.unstubAllGlobals();
  const keys = transfers.map(({ key }) => key);
  expect(new Set(keys).size).toBe(3);
  for (const key of keys) expect(key).toMatch(/^[0-9a-f]{32}$/);
});

describe('a browser that sends less than the file', () => {
  const incomplete = () => new RequestError(400, { file_size: ['The file has 0 bytes and not 5.'] });

  test('sends it again at once with the same key', async () => {
    store.add([file('a.pdf')]);
    const first = await transfer('a.pdf');
    first.fail(incomplete());
    await vi.waitFor(() => expect(transfers).toHaveLength(2));
    const second = await transfer('a.pdf');
    expect(second.key).toBe(first.key);
    second.accept('task-1');
    await vi.waitFor(() => expect(steps()).toEqual(['a.pdf: waiting']));
    expect(finished).toEqual([]);
  });

  test('is told in own words when it happens again', async () => {
    store.add([file('a.pdf')]);
    for (const count of [1, 2]) {
      await vi.waitFor(() => expect(transfers).toHaveLength(count));
      transfers.at(-1)?.fail(incomplete());
    }
    await vi.waitFor(() => expect(steps()).toEqual(['a.pdf: failed']));
    expect(outcome('a.pdf')).toEqual({ kind: 'refused', reason: 'incomplete' });
    const [upload] = store.current();
    expect(upload?.canRepeat).toBe(true);
    store.repeat(upload?.id ?? 0);
    await vi.waitFor(() => expect(transfers).toHaveLength(3));
  });
});

test('a server with too much to do has not taken the file', async () => {
  store.add([file('a')]);
  const { sent, fail } = await transfer('a');
  sent(1);
  fail(new RequestError(503, { detail: 'Busy' }, new Headers({ 'Retry-After': '5' })));
  await settle();
  expect(steps()).toEqual(['a: failed']);
  expect(outcome('a')).toEqual({ kind: 'refused', reason: 'busy' });
  expect(store.current()[0]?.canRepeat).toBe(true);
});

describe('the import', () => {
  const start = async (name: string, id: number) => {
    store.add([file(name)]);
    (await transfer(name)).accept(`task-${id}`);
    await settle();
  };

  test('ends with a link to the document', async () => {
    await start('a', 1);
    expect(store.hasOpenTasks()).toBe(true);
    expect(store.hasTransfers()).toBe(false);
    tasks = [task(1, 'a', { status: 'started' })];
    await store.ask();
    expect(steps()).toEqual(['a: working']);
    documents.set(5, { id: 5, title: 'Bill' });
    tasks = [task(1, 'a', imported(5))];
    await store.ask();
    expect(steps()).toEqual(['a: done']);
    expect(outcome('a')).toEqual({ kind: 'imported', document: { id: 5, title: 'Bill' }, isCopy: false });
    await store.ask();
    expect(finished).toHaveLength(1);
  });

  test('names what the document does not have from its file', async () => {
    await start('a', 1);
    documents.set(5, { id: 5, title: 'Bill' });
    const missing = ['The comments are left out.'];
    tasks = [task(1, 'a', { status: 'success', result_data: { document_id: 5, missing } })];
    await store.ask();
    expect(outcome('a')).toMatchObject({ kind: 'imported', document: { id: 5 }, missing });
  });

  test('names the old documents that are still there, also one that nobody can open any more', async () => {
    await start('a', 1);
    documents.set(5, { id: 5, title: 'Bill' });
    documents.set(3, { id: 3, title: 'Page 1' });
    const originals_kept = [
      { id: 3, reason: 'other_version' },
      { id: 4, reason: 'other_document' },
    ];
    tasks = [task(1, 'a', { status: 'success', result_data: { document_id: 5, originals_kept } })];
    await store.ask();
    expect(outcome('a')).toMatchObject({
      kept: {
        count: 2,
        named: [
          { id: 3, title: 'Page 1', reason: 'other_version' },
          { id: 4, title: '', reason: 'other_document' },
        ],
      },
    });
  });

  test('has no link when the user may not see the document', async () => {
    await start('a', 1);
    tasks = [task(1, 'a', imported(5))];
    await store.ask();
    expect(outcome('a')).toEqual({ kind: 'imported', document: undefined, isCopy: false });
  });

  test('reads the titles of 100 completed uploads in one request', async () => {
    await store.ask();
    const numbers = Array.from({ length: 100 }, (_, i) => i + 1);
    tasks = numbers.slice(0, 50).map((id) => task(id, `file ${id}`));
    await store.ask();
    tasks = numbers.map((id) => task(id, `file ${id}`));
    await store.ask();
    for (const id of numbers) documents.set(id, { id, title: `Title ${id}` });
    tasks = numbers.map((id) => task(id, `file ${id}`, imported(id)));
    await store.ask();
    expect(documentRequests).toEqual([numbers]);
    for (const id of numbers)
      expect(outcome(`file ${id}`)).toMatchObject({ document: { id, title: `Title ${id}` } });
  });

  test('says that the same file is there already, also when it was imported', async () => {
    await start('a', 1);
    await start('b', 2);
    await start('c', 3);
    documents.set(5, {
      id: 5,
      title: 'Bill',
      duplicate_documents: [{ id: 4, title: 'Old bill', deleted_at: null }],
    });
    documents.set(4, { id: 4, title: 'Old bill' });
    const failure = (result_data: Task['result_data']) => ({ status: 'failure' as const, result_data });
    tasks = [
      task(1, 'a', imported(5)),
      task(2, 'b', failure({ duplicate_of: 4 })),
      task(3, 'c', failure({ duplicate_of: 9, duplicate_in_trash: true })),
    ];
    await store.ask();
    expect(outcome('a')).toMatchObject({ kind: 'imported', isCopy: true });
    expect(outcome('b')).toMatchObject({ reason: 'duplicate', document: { id: 4, title: 'Old bill' } });
    expect(outcome('c')).toMatchObject({ reason: 'duplicate-in-trash', document: undefined });
  });

  test('fails with the words of the server', async () => {
    await start('a', 1);
    tasks = [task(1, 'a', { status: 'failure', result_data: { error_message: 'a: the file is damaged' } })];
    await store.ask();
    expect(outcome('a')).toEqual({ kind: 'refused', reason: 'said', words: 'a: the file is damaged' });
  });

  test('a live result follows a retry even when the previous task left the recent page', async () => {
    await start('a', 1);
    tasks = [task(1, 'a', { status: 'failure', result_data: { next_task_id: 'task-70' } })];
    store.connected(true);
    store.receive([task(1, 'a', { status: 'started' })]);
    store.hear({ taskId: 'task-70', code: 'finished', part: 1, isEnd: true });
    store.receive([task(70, 'a', imported(5))]);
    await store.ask();
    expect(steps()).toEqual(['a: done']);
    expect(finished).toHaveLength(1);
  });

  test('while offline a replacement has one row even if its predecessor is outside the list', async () => {
    await store.ask();
    await start('a', 1);
    store.connected(false);
    tasks = [
      task(1, 'a', { status: 'failure', result_data: { next_task_id: 'task-70' } }),
      ...Array.from({ length: 60 }, (_, i) => task(i + 2, 'recent', imported(6))),
      task(70, 'a', imported(5)),
    ];
    await store.ask();
    await store.ask();
    expect(steps().filter((step) => step.startsWith('a:'))).toEqual(['a: done']);
    expect(finished.filter(({ name }) => name === 'a')).toHaveLength(1);
  });

  test('a reconnect can repeat only known rows and omit an older upload', async () => {
    await start('a', 1);
    await start('b', 2);
    tasks = [task(1, 'a', imported(5))];
    store.connected(true);
    store.receive([task(2, 'b')]);
    await store.ask();
    expect(steps()).toEqual(['b: waiting', 'a: done']);
  });

  test('a reconnect follows more than one replacement outside the recent page', async () => {
    await start('a', 1);
    tasks = [
      task(1, 'a', { status: 'failure', result_data: { next_task_id: 'task-20' } }),
      task(20, 'a', { status: 'failure', result_data: { next_task_id: 'task-70' } }),
    ];
    store.connected(true);
    store.receive([task(20, 'a', { status: 'started' })]);
    store.hear({ taskId: 'task-70', code: 'finished', part: 1, isEnd: true });
    store.receive([task(70, 'a', imported(5))]);
    await store.ask();
    expect(steps()).toEqual(['a: done']);
    expect(finished).toHaveLength(1);
  });

  test('reconnecting checks an old open upload outside the recent page', async () => {
    await start('a', 1);
    tasks = [task(1, 'a', imported(5))];
    store.connected(true);
    store.receive(Array.from({ length: 50 }, (_, i) => task(i + 10, 'recent', imported(6))));
    await store.ask();
    expect(steps()).toEqual(['a: done']);
  });

  test('the live connection can deliver an older task after a newer one', async () => {
    store.connected(true);
    await store.ask();
    store.receive([task(70, 'next')]);
    await store.ask();
    store.hear({ taskId: 'task-2', code: 'finished', part: 1, isEnd: true });
    store.receive([task(2, 'mail', imported(6))]);
    await store.ask();
    expect(steps()).toEqual(['mail: done', 'next: waiting']);
    expect(finished).toHaveLength(1);
  });

  test('goes on with the next task after a restart of the server', async () => {
    await start('a', 1);
    const result_data = { error_message: 'The server was stopped.', next_task_id: 'task-2' };
    tasks = [task(1, 'a', { status: 'failure', result_data }), task(2, 'a', { status: 'started' })];
    await store.ask();
    expect(steps()).toEqual(['a: working']);
    // Also when many others came in the meantime.
    const others = Array.from({ length: 60 }, (_, index) => task(index + 4, `other ${index}`, imported(6)));
    const again = { status: 'failure' as const, result_data: { next_task_id: 'task-3' } };
    tasks = [task(2, 'a', again), task(3, 'a', imported(5)), ...others];
    await store.ask();
    await store.ask();
    expect(steps().filter((step) => step.startsWith('a: '))).toEqual(['a: done']);
    expect(finished.filter(({ name }) => name === 'a')).toHaveLength(1);
  });

  test('is found when many others came after it', async () => {
    await start('a', 1);
    documents.set(5, { id: 5, title: 'Bill' });
    const others = Array.from({ length: 200 }, (_, index) => task(index + 2, `other ${index}`));
    tasks = [task(1, 'a', imported(5)), ...others];
    await store.ask();
    expect(outcome('a')).toMatchObject({ kind: 'imported' });
  });

  test('a loss of access during an import ends tracking and drops buffered tasks', async () => {
    store.connected(true);
    await start('a', 1);
    store.hear({ taskId: 'task-1', code: 'finished', part: 1, isEnd: true });
    store.receive([task(1, 'a', imported(5))]);
    store.receive(null);
    await store.ask();
    expect(steps()).toEqual(['a: handed-over']);
    expect(documentRequests).toEqual([]);
    expect(store.hasQuestion()).toBe(false);
    store.dismiss();
    await start('b', 2);
    expect(steps()).toEqual(['b: handed-over']);
    store.receive([]);
    await start('c', 3);
    expect(steps()).toEqual(['c: waiting', 'b: handed-over']);
  });

  test('cannot be followed without the right to see tasks', async () => {
    maySeeTasks = false;
    await start('a', 1);
    expect(steps()).toEqual(['a: handed-over']);
    expect(store.hasOpenTasks()).toBe(false);
  });
});

describe('an import that began somewhere else', () => {
  test('appears when it is new or still open', async () => {
    tasks = [task(1, 'old', imported(1)), task(2, 'open')];
    await store.ask();
    expect(steps()).toEqual(['open: waiting']);
    tasks.push(task(3, 'mail', imported(3)));
    await store.ask();
    expect(steps()).toEqual(['mail: done', 'open: waiting']);
  });

  test('gets its entry also when the next question fails', async () => {
    await store.ask();
    tasks = [task(6, 'mail', imported(5)), task(7, 'scan')];
    failures.add(5);
    await expect(store.ask()).rejects.toThrow();
    await store.ask();
    expect(steps()).toEqual(['scan: waiting', 'mail: done']);
  });

  test('is the own file when the browser learned late that the file has left', async () => {
    await store.ask();
    for (const [index, status] of (['pending', 'success'] as const).entries()) {
      const name = `file ${index}`;
      store.add([file(name)]);
      const own = await transfer(name);
      tasks = [task(index + 1, name, { status })];
      await store.ask();
      expect(steps()).toHaveLength(index + 2);
      own.accept(`task-${index + 1}`);
      await settle();
    }
    expect(steps()).toEqual(['file 1: done', 'file 0: waiting']);
    expect(finished).toHaveLength(1);
  });

  test('waits while the answer for an own file is on its way', async () => {
    await store.ask();
    store.add([file('a')]);
    const own = await transfer('a');
    own.sent(1);
    tasks = [task(1, 'a', imported(5)), task(2, 'mail', imported(6))];
    await store.ask();
    expect(steps()).toEqual(['a: sending']);
    own.accept('task-1');
    await settle();
    await store.ask();
    expect(steps()).toEqual(['mail: done', 'a: done']);
  });

  test('does not come back after it was removed', async () => {
    await store.ask();
    store.add([file('a')]);
    (await transfer('a')).accept('task-1');
    await settle();
    store.add([file('b')]);
    const open = await transfer('b');
    open.sent(1);
    tasks = [task(1, 'a', imported(5))];
    await store.ask();
    expect(steps()).toEqual(['b: sending', 'a: done']);
    store.dismiss();
    open.accept('task-2');
    await settle();
    await store.ask();
    expect(steps()).toEqual(['b: waiting']);
  });
});

test('only finished files can be removed from the list', async () => {
  store.add([file('a'), file('b'), file('c')]);
  (await transfer('a')).fail(new RequestError(400, { document: 'No' }));
  (await transfer('b')).fail(new RequestError(400, { document: 'No' }));
  await settle();
  const id = (name: string) => store.current().find((upload) => upload.name === name)?.id ?? 0;
  store.dismiss(id('c'));
  expect(steps()).toEqual(['c: sending', 'b: failed', 'a: failed']);
  store.dismiss(id('a'));
  expect(steps()).toEqual(['c: sending', 'b: failed']);
  store.dismiss();
  expect(steps()).toEqual(['c: sending']);
});

describe('the live connection', () => {
  const message = (id: number, code: string, part: number, isEnd = false) =>
    ({ taskId: `task-${id}`, code, part, isEnd }) as const;
  const progress = () => store.current().map((upload) => upload.progress?.code);

  beforeEach(() => store.ask());

  const start = async (name: string, id: number) => {
    store.add([file(name)]);
    (await transfer(name)).accept(`task-${id}`);
    await settle();
  };

  test('shows each step without a question, and asks once for the end', async () => {
    await start('a', 1);
    expect(store.hasQuestion()).toBe(false);
    for (const [code, part] of [
      ['new_file', 0],
      ['parsing_document', 0.2],
      ['save_document', 0.95],
    ] as const) {
      store.hear(message(1, code, part));
      expect(steps()).toEqual(['a: working']);
      expect(store.current()[0]?.progress).toMatchObject({ code, part });
      expect(store.hasQuestion()).toBe(false);
    }
    store.hear(message(1, 'finished', 1, true));
    expect(store.hasQuestion()).toBe(true);
    documents.set(5, { id: 5, title: 'Bill' });
    tasks = [task(1, 'a', imported(5))];
    await store.ask();
    expect(steps()).toEqual(['a: done']);
    expect(outcome('a')).toMatchObject({ document: { id: 5 } });
    expect(store.hasQuestion()).toBe(false);
  });

  test('gives a reason that has a text in each language', async () => {
    const failure = (error_message: string) => ({
      status: 'failure' as const,
      result_data: { error_message },
    });
    await start('a', 1);
    await start('b', 2);
    store.hear(message(1, 'asn_already_exists', 1, true));
    store.hear(message(2, 'failed', 1, true));
    tasks = [task(1, 'a', failure('The number is taken.')), task(2, 'b', failure('b: damaged'))];
    await store.ask();
    expect(outcome('a')).toEqual({ kind: 'refused', reason: 'number-taken' });
    // Without a name for the reason, there are only the words of the server.
    expect(outcome('b')).toEqual({ kind: 'refused', reason: 'said', words: 'b: damaged' });
  });

  test('can be faster than the answer to the upload', async () => {
    store.add([file('a'), file('b')]);
    const [first, second] = [await transfer('a'), await transfer('b')];
    first.sent(1);
    second.sent(1);
    store.hear(message(1, 'parsing_document', 0.2));
    store.hear(message(2, 'finished', 1, true));
    // It can be the file of another program, and nobody can know yet.
    expect(steps()).toEqual(['b: sending', 'a: sending']);
    expect(store.hasQuestion()).toBe(false);
    first.accept('task-1');
    second.accept('task-2');
    await settle();
    expect(steps()).toEqual(['b: working', 'a: working']);
    expect(progress()).toEqual(['finished', 'parsing_document']);
    expect(store.hasQuestion()).toBe(true);
    tasks = [task(1, 'a', { status: 'started' }), task(2, 'b', imported(5))];
    await store.ask();
    expect(steps()).toEqual(['b: done', 'a: working']);
    expect(store.hasQuestion()).toBe(false);
  });

  test('can be lost before the browser knows the task', async () => {
    store.add([file('a')]);
    (await transfer('a')).sent(1);
    // The import ended while the live connection was closed. The question about that time comes too early.
    tasks = [task(1, 'a', imported(5))];
    await store.ask();
    expect(steps()).toEqual(['a: sending']);
    expect(store.hasQuestion()).toBe(false);
    transfers[0]?.accept('task-1');
    await settle();
    expect(store.hasQuestion()).toBe(true);
    await store.ask();
    expect(steps()).toEqual(['a: done']);
    expect(store.hasQuestion()).toBe(false);
  });

  test('tells about a file of another program', async () => {
    store.hear(message(3, 'parsing_document', 0.2));
    expect(steps()).toEqual([]);
    expect(store.hasQuestion()).toBe(true);
    tasks = [task(3, 'mail', { status: 'started' })];
    await store.ask();
    expect(steps()).toEqual(['mail: working']);
    // The next message can be far away.
    expect(progress()).toEqual(['parsing_document']);
    expect(store.hasQuestion()).toBe(false);
    store.hear(message(3, 'save_document', 0.95));
    expect(progress()).toEqual(['save_document']);
  });

  test('keeps the question when it gets no answer', async () => {
    await start('a', 1);
    store.hear(message(1, 'finished', 1, true));
    tasks = [task(1, 'a', imported(5))];
    failures.add('tasks');
    await expect(store.ask()).rejects.toThrow();
    expect(store.hasQuestion()).toBe(true);
    await store.ask();
    expect(steps()).toEqual(['a: done']);
  });

  test('is newer than an answer that was on its way', async () => {
    await start('a', 1);
    tasks = [task(1, 'a')];
    const answer = store.ask();
    store.hear(message(1, 'parsing_document', 0.2));
    await answer;
    expect(steps()).toEqual(['a: working']);
    expect(progress()).toEqual(['parsing_document']);
  });

  test('leads to the next task after a restart of the server', async () => {
    await start('a', 1);
    store.hear(message(1, 'save_document', 0.95));
    store.hear(message(2, 'new_file', 0));
    expect(store.hasQuestion()).toBe(true);
    const result_data = { next_task_id: 'task-2' };
    tasks = [task(1, 'a', { status: 'failure', result_data }), task(2, 'a', { status: 'started' })];
    await store.ask();
    expect(steps()).toEqual(['a: working']);
    expect(progress()).toEqual(['new_file']);
    store.hear(message(2, 'finished', 1, true));
    tasks = [task(2, 'a', imported(5))];
    await store.ask();
    expect(steps()).toEqual(['a: done']);
    expect(finished).toHaveLength(1);
  });

  test('has no news about a file that is done or removed', async () => {
    await start('a', 1);
    store.hear(message(1, 'finished', 1, true));
    tasks = [task(1, 'a', imported(5))];
    await store.ask();
    store.hear(message(1, 'finished', 1, true));
    expect(store.hasQuestion()).toBe(false);
    store.dismiss();
    store.hear(message(1, 'finished', 1, true));
    expect(store.hasQuestion()).toBe(false);
    expect(steps()).toEqual([]);
  });

  test('says nothing without the right to see tasks', async () => {
    maySeeTasks = false;
    await start('a', 1);
    store.hear(message(1, 'parsing_document', 0.2));
    store.hear(message(2, 'new_file', 0));
    expect(steps()).toEqual(['a: handed-over']);
    expect(store.hasQuestion()).toBe(false);
  });
});
