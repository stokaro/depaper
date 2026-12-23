import { beforeEach, describe, expect, test, vi } from 'vitest';
import type { Document } from '../api/client.ts';
import { RequestError } from '../api/failure.ts';
import { type Upload, type UploadServer, UploadStore } from './store.ts';
import type { Task } from './task.ts';

const file = (name: string) => new File([name], name);

/** A transfer that the test ends itself. */
interface Transfer {
  name: string;
  sent: (part: number) => void;
  accept: (taskId: string) => void;
  fail: (error: unknown) => void;
}

let transfers: Transfer[];
let tasks: Task[];
let documents: Map<number, Partial<Document>>;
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
  finished = [];
  maySeeTasks = true;
  failures = new Set();
  const failOnce = (question: number | 'tasks') => {
    if (failures.delete(question)) throw new RequestError(500);
  };
  const server: UploadServer = {
    send: ({ name }, sent) =>
      new Promise((accept, fail) => {
        transfers.push({ name, sent, accept, fail });
      }),
    readTasks: async (count) => {
      failOnce('tasks');
      return tasks.toSorted((one, other) => other.id - one.id).slice(0, count);
    },
    readTask: async (taskId) => tasks.find(({ task_id }) => task_id === taskId),
    readDocument: async (id) => {
      failOnce(id);
      return documents.get(id) as Document | undefined;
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
  /** The server says twice that it has no task for the file. */
  const askTwice = async () => {
    await store.ask();
    await store.ask();
  };

  beforeEach(() => store.ask());

  test('sends a file again when the server does not have it, but not for ever', async () => {
    store.add([file('a')]);
    const first = await transfer('a');
    first.sent(0.4);
    first.fail(lost);
    await settle();
    expect(steps()).toEqual(['a: interrupted']);
    expect(store.hasTransfers()).toBe(true);
    expect(store.hasOpenTasks()).toBe(true);
    // The server can need a moment after the last byte, so its first answer does not count.
    store.resume();
    await store.ask();
    await settle();
    expect(transfers).toHaveLength(1);
    await store.ask();
    await vi.waitFor(() => expect(transfers).toHaveLength(2));
    transfers[1]?.fail(lost);
    await settle();
    await askTwice();
    expect(steps()).toEqual(['a: failed']);
    expect(outcome('a')).toEqual({ kind: 'refused', reason: 'lost' });

    const [upload] = store.current();
    expect(upload?.canRepeat).toBe(true);
    store.repeat(upload?.id ?? 0);
    await vi.waitFor(() => expect(transfers).toHaveLength(3));
    expect(store.current()[0]?.outcome).toBeUndefined();
  });

  test('does not send a file again that the server has, also when the browser did not see its end', async () => {
    store.add([file('a')]);
    (await transfer('a')).fail(lost);
    await settle();
    await store.ask();
    documents.set(5, { id: 5, title: 'Bill' });
    tasks.push(task(7, 'a', imported(5)));
    await store.ask();
    await settle();
    expect(transfers).toHaveLength(1);
    expect(steps()).toEqual(['a: done']);
  });

  test('lets the next files wait until it is clear where the lost one is', async () => {
    store.add(['a', 'b', 'c', 'd', 'e'].map(file));
    (await transfer('a')).fail(lost);
    (await transfer('b')).accept('task-2');
    await settle();
    expect(transfers.map(({ name }) => name)).toEqual(['a', 'b', 'c']);
    await askTwice();
    await settle();
    expect(transfers.map(({ name }) => name)).toEqual(['a', 'b', 'c', 'a', 'd']);
  });

  test('finds the file also when the question for a document fails', async () => {
    store.add([file('a')]);
    (await transfer('a')).fail(lost);
    await settle();
    tasks.push(task(6, 'mail', imported(5)), task(7, 'a'));
    failures.add(5);
    await expect(store.ask()).rejects.toThrow();
    await askTwice();
    expect(steps()).toEqual(['mail: done', 'a: waiting']);
    expect(transfers).toHaveLength(1);
  });

  test('lets the user decide when a task with this name came before the browser saw the end', async () => {
    store.add([file('a')]);
    const { sent, fail } = await transfer('a');
    sent(0.9);
    tasks.push(task(7, 'a'));
    await store.ask();
    fail(lost);
    await settle();
    await askTwice();
    expect(steps()).toEqual(['a: waiting', 'a: unknown']);
    expect(transfers).toHaveLength(1);
  });

  test('does not count a question that fails as an answer', async () => {
    store.add([file('a')]);
    (await transfer('a')).fail(lost);
    await settle();
    for (let question = 0; question < 3; question += 1) {
      failures.add('tasks');
      await expect(store.ask()).rejects.toThrow();
    }
    await store.ask();
    await settle();
    expect(steps()).toEqual(['a: interrupted']);
    expect(transfers).toHaveLength(1);
  });

  test('lets the user decide when there are more new tasks than in one answer', async () => {
    store.add([file('a')]);
    (await transfer('a')).fail(lost);
    await settle();
    const others = Array.from({ length: 200 }, (_, index) => task(index + 8, `other ${index}`));
    tasks.push(task(7, 'a'), ...others);
    await askTwice();
    expect(steps().filter((step) => step.startsWith('a: '))).toEqual(['a: unknown']);
    expect(transfers).toHaveLength(1);
  });

  test('of two files with one name lets the user decide', async () => {
    store.add([file('a'), file('a')]);
    await vi.waitFor(() => expect(transfers).toHaveLength(2));
    for (const { fail } of transfers) fail(lost);
    await settle();
    tasks.push(task(7, 'a'));
    await askTwice();
    expect(steps()).toEqual(['a: waiting', 'a: unknown', 'a: unknown']);
    expect(transfers).toHaveLength(2);
  });

  test('does not take the task of another file with the same name that is still sent', async () => {
    store.add([file('a'), file('a')]);
    await vi.waitFor(() => expect(transfers).toHaveLength(2));
    transfers[0]?.fail(lost);
    await settle();
    // The server has the second file, and its answer is on the way.
    tasks.push(task(7, 'a'));
    await askTwice();
    expect(steps()).toEqual(['a: sending', 'a: interrupted']);
    transfers[1]?.accept('task-7');
    await settle();
    await askTwice();
    await vi.waitFor(() => expect(transfers).toHaveLength(3));
    expect(steps()).toEqual(['a: waiting', 'a: sending']);
  });

  test('without the right to see tasks lets the user decide', async () => {
    maySeeTasks = false;
    store.add([file('a')]);
    (await transfer('a')).fail(lost);
    await settle();
    await store.ask();
    expect(steps()).toEqual(['a: unknown']);
    expect(store.current()[0]?.canRepeat).toBe(true);
  });

  test('after the end of a file never sends it again by itself, and finds its task', async () => {
    store.add([file('a')]);
    const { sent, fail } = await transfer('a');
    sent(1);
    fail(new RequestError(502));
    await settle();
    expect(steps()).toEqual(['a: unknown']);
    store.resume();
    await askTwice();
    expect(transfers).toHaveLength(1);
    tasks.push(task(7, 'a', { status: 'started' }));
    await store.ask();
    expect(steps()).toEqual(['a: working']);
  });

  test('of the session waits for the user, and the server does not have the file', async () => {
    store.add([file('a')]);
    (await transfer('a')).fail(new RequestError(401));
    await settle();
    expect(steps()).toEqual(['a: interrupted']);
    store.resume();
    await vi.waitFor(() => expect(transfers).toHaveLength(2));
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

  test('has no link when the user may not see the document', async () => {
    await start('a', 1);
    tasks = [task(1, 'a', imported(5))];
    await store.ask();
    expect(outcome('a')).toEqual({ kind: 'imported', document: undefined, isCopy: false });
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

  test('is found when many others came after it', async () => {
    await start('a', 1);
    documents.set(5, { id: 5, title: 'Bill' });
    const others = Array.from({ length: 200 }, (_, index) => task(index + 2, `other ${index}`));
    tasks = [task(1, 'a', imported(5)), ...others];
    await store.ask();
    expect(outcome('a')).toMatchObject({ kind: 'imported' });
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

  test('is the own file when the browser learned late that the file has left', async () => {
    await store.ask();
    store.add([file('a')]);
    const own = await transfer('a');
    tasks = [task(1, 'a')];
    await store.ask();
    own.accept('task-1');
    await settle();
    expect(steps()).toEqual(['a: waiting']);
  });

  test('is not mixed up with an own file whose answer is still on its way', async () => {
    await store.ask();
    store.add([file('a')]);
    const own = await transfer('a');
    own.sent(1);
    tasks = [task(1, 'a', imported(5)), task(2, 'mail', imported(6))];
    await store.ask();
    expect(steps()).toEqual(['mail: done', 'a: sending']);
    own.accept('task-1');
    await settle();
    await store.ask();
    expect(steps()).toEqual(['mail: done', 'a: done']);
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
