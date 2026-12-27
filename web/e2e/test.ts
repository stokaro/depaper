import { createHash } from 'node:crypto';
import {
  type APIRequestContext,
  type BrowserContext,
  test as base,
  expect,
  type Locator,
  type Page,
  type Request,
  type WebSocketRoute,
} from '@playwright/test';
import { firstWithTrash, serverSettings } from '../dev/trash.ts';
import type { components } from '../src/api/schema.ts';

interface Checks {
  /** Messages in the console that a test expects, for example after a refused request. */
  expectedMessages: RegExp[];
  /** Fails a test that leaves an error in the console or asks another server for something. */
  quiet: undefined;
}

/**
 * Playwright loads this script into each worker of Firefox. When the page is
 * left before that has ended, Firefox reports an error of the script. The
 * address is one of the browser, so no error of our own page can have it.
 */
const workerScript = 'chrome://juggler/content/content/WorkerMain.js';

/**
 * When somebody leaves while PDF.js still opens a file, its worker ends in the middle of the work. A promise
 * in the worker then fails without a handler, and each browser writes that down in its own form. Nothing is
 * lost.
 */
const endOfWorker = /Error: Worker was terminated\b.*\/pdf\.worker\.min-/s;

/** The live connection of the page, see docs/live-connection.md. */
export const liveAddress = /\/ws\/status\/$/;

/**
 * Browsers write down each live connection that does not open, also when the page itself ends it because the
 * test takes the server away. The page works without it. The tests of the uploads look at the connection.
 */
const lostConnection = /ws:\/\/\S+\/ws\/status\//;

export const test = base.extend<Checks>({
  expectedMessages: [[], { option: true }],
  quiet: [
    async ({ page, baseURL, expectedMessages }, use) => {
      const problems: string[] = [];
      const note = (problem: string) => {
        if (!endOfWorker.test(problem) && !lostConnection.test(problem)) problems.push(problem);
      };
      page.on('console', (message) => {
        if (message.type() !== 'error') return;
        // Firefox shows an error object as the one word "Error".
        const { url, lineNumber, columnNumber } = message.location();
        if (url === workerScript && message.text().includes('NS_BINDING_ABORTED')) return;
        note(`${message.text()} (${url}:${lineNumber}:${columnNumber})`);
      });
      page.on('pageerror', (error) => {
        // WebKit reports it when a table measures itself again in the next frame. Nothing is lost.
        if (!error.message.startsWith('ResizeObserver loop completed')) note(error.stack || error.message);
      });
      page.on('request', (request) => {
        const { protocol, origin } = new URL(request.url());
        if (protocol.startsWith('http') && origin !== new URL(baseURL ?? '').origin) {
          problems.push(`request to ${request.url()}`);
        }
      });
      await use(undefined);
      // A page that polls can still ask while the test ends.
      if (!page.isClosed()) await page.unrouteAll({ behavior: 'ignoreErrors' });
      expect(problems.filter((text) => !expectedMessages.some((expected) => expected.test(text)))).toEqual(
        [],
      );
    },
    { auto: true },
  ],
});

export { expect };

/** Fluent puts invisible marks around inserted values, so that writing directions do not mix. */
export const allDocuments = /^\u2068(?:12,\d{3}|11,9\d\d)\u2069 documents$/;

/** The number of documents above the list. */
export const documentCount = (page: Page) => page.locator('h1 + [role=status]');

/** The IDs of the documents in the list, in their order. */
export const shownDocuments = (page: Page): Promise<number[]> =>
  page
    .locator('[data-document]')
    .evaluateAll((rows) => rows.map((row) => Number((row as HTMLElement).dataset.document)));

/** The requests for a document itself, or for any one. The page asks with parameters, and the tests without. */
export const requestsOf = (document?: number): RegExp =>
  new RegExp(`/api/documents/${document ?? '\\d+'}/(?:\\?.*)?$`);

/** What the server answers for the same list. */
export async function documentsOfServer(request: APIRequestContext, query: string) {
  const answer = await request.get(`api/documents/?page_size=50&${query}`);
  expect(answer.ok()).toBe(true);
  const { count, results }: { count: number; results: components['schemas']['Document'][] } =
    await answer.json();
  return { count, results, ids: results.map(({ id }) => id) };
}

/**
 * A tag that only this test has, on these documents. So other tests do not change the list. They must not change
 * the tags of these documents either: this reads the tags and then writes all of them, and one tag would be lost.
 */
export async function ownTag(request: APIRequestContext, documents: number[]): Promise<number> {
  // The name comes last in each list of tags, so the first ones are the same for every test.
  const name = `Zz ${test.info().testId} ${test.info().project.name} ${Math.random()}`;
  const { id } = await (await request.post('api/tags/', { data: { name } })).json();
  for (const document of documents) {
    const { tags } = await (await request.get(`api/documents/${document}/`)).json();
    await request.patch(`api/documents/${document}/`, { data: { tags: [...tags, id] } });
  }
  return id;
}

/** Shows the list in this form, as if the user had chosen it before. */
export async function showAs(page: Page, form: 'table' | 'smallCards' | 'largeCards'): Promise<void> {
  await page.addInitScript((chosen) => {
    const key = 'depaper /paperless/ 1 documents';
    if (!localStorage.getItem(key)) localStorage.setItem(key, JSON.stringify({ form: chosen }));
  }, form);
}

/**
 * Scrolls to a control and waits until the page knows. Open choices close when the page around them scrolls, and
 * the browser tells the page about a scroll only with the next frame. Playwright can click before that, a person
 * cannot.
 */
export async function scrollTo(control: Locator): Promise<void> {
  await control.scrollIntoViewIfNeeded();
  await control.evaluate(() => new Promise((done) => requestAnimationFrame(done)));
}

/**
 * An own document for each test and browser, because they share one server. A
 * repeated test gets another one. The numbers go from 0 to 111 and from 200 to 279, and some tests take
 * several with `[45, 46].map(ownDocument)`. Two tests with the same number spoil the work of each other now
 * and then. All numbers below 112 are taken. The documents from 200 to 279 are plain: they have no tags, no
 * correspondent, no owner and no custom fields.
 */
export function ownDocument(number: number): number {
  const { project, retry, repeatEachIndex } = test.info();
  const browsers = ['chromium', 'firefox', 'webkit', 'phone'];
  const index = browsers.indexOf(project.name);
  const place = retry + repeatEachIndex * 2;
  if (number >= 200) {
    const own = [...browsers, 'accessibility'].indexOf(project.name);
    return 10_001 + own * 400 + (number - 200) * 5 + place;
  }
  if (number >= 100) return 1000 + index * 240 + (number - 100) * 20 + place;
  return 2000 + index * 2000 + number * 20 + place;
}

/** Thirty own documents for a test that works through a stack. There are five stacks for each browser. */
export function ownStack(number: number): number[] {
  const { project, retry, repeatEachIndex } = test.info();
  const index = ['chromium', 'firefox', 'webkit'].indexOf(project.name);
  const first = 9000 + index * 300 + number * 60 + ((retry + repeatEachIndex) % 2) * 30;
  return Array.from({ length: 30 }, (_, place) => first + place);
}

/**
 * Lets the page belong to a user of this test alone. The uploads of a user
 * appear in all pages of this user, so a test with uploads needs it.
 */
export async function ownUser(context: BrowserContext): Promise<void> {
  const { testId, project, repeatEachIndex, retry } = test.info();
  const hash = createHash('sha256').update(`${testId} ${project.name} ${repeatEachIndex} ${retry}`);
  const id = 100 + (hash.digest().readUInt32BE() % 1_000_000_000);
  await context.addCookies([
    { name: 'test_user', value: String(id), url: new URL('/', project.use.baseURL).href },
  ]);
}

/**
 * Lets this test work with a small archive of its own: 120 documents, and the usual tags, correspondents and
 * document types. A test that changes a label needs it, because every page shows the labels. `page.request`
 * works with the same archive.
 */
export async function ownArchive(page: Page): Promise<void> {
  const { testId, project, repeatEachIndex, retry } = test.info();
  const hash = createHash('sha256').update(`${testId} ${project.name} ${repeatEachIndex} ${retry}`);
  const url = new URL('/', project.use.baseURL).href;
  await page
    .context()
    .addCookies([{ name: 'test_archive', value: String(hash.digest().readUInt32BE()), url }]);
}

/** The changes that the page sends, in the order of the requests. */
export function sentChanges(page: Page): unknown[] {
  const changes: unknown[] = [];
  page.on('request', (request) => {
    if (request.method() === 'PATCH') changes.push(request.postDataJSON());
  });
  return changes;
}

interface Account {
  id?: number;
  username?: string;
  first_name?: string;
  /** Without `permissions`, the server still treats the user as the administrator. */
  is_superuser?: boolean;
  permissions?: string[];
  settings?: Record<string, unknown>;
  /** What the server adds to the preferences in each answer. Nobody stores it. */
  ofServer?: Record<string, unknown>;
}

/**
 * Lets the tests of this page be another user than the administrator of
 * dev/api.ts. The preferences of this user are kept here, in `settings`, and
 * the server of the other tests does not change.
 */
export async function asUser(page: Page | BrowserContext, account: Account) {
  const { permissions, settings = {}, ofServer, ...user } = account;
  const stored = { settings, writes: 0 };
  if (permissions) {
    // The answer about a document says what this user may do with it.
    const context = 'context' in page ? page.context() : page;
    const value = [account.id ?? 1, ...permissions].join('.');
    const url = new URL('/', test.info().project.use.baseURL).href;
    await context.addCookies([{ name: 'test_rights', value, url }]);
  }
  await page.route('**/api/ui_settings/', async (route) => {
    if (route.request().method() === 'POST') {
      stored.settings = route.request().postDataJSON().settings;
      stored.writes += 1;
      return route.fulfill({ json: { success: true } });
    }
    const answer = await (await route.fetch()).json();
    await route.fulfill({
      json: {
        user: { ...answer.user, ...(permissions && { is_staff: false, is_superuser: false }), ...user },
        permissions: permissions ?? answer.permissions,
        settings: { ...stored.settings, ...ofServer },
      },
    });
  });
  return stored;
}

/**
 * Lets the page belong to a user of this test alone, with so many documents in the trash. The first one was
 * deleted an hour ago, and each next one a day before. Returns the ID of the first, and the next IDs follow.
 */
export async function ownTrash(
  page: Page,
  count: number,
  { permissions = trashRights, ofServer = {} }: Pick<Account, 'permissions' | 'ofServer'> = {},
): Promise<number> {
  const { testId, project, repeatEachIndex, retry } = test.info();
  const hash = createHash('sha256').update(`${testId} ${project.name} ${repeatEachIndex} ${retry}`);
  const id = firstWithTrash + (hash.digest().readUInt32BE() % 1_000_000) * 1000 + count;
  await asUser(page, { id, permissions, ofServer: { ...serverSettings, ...ofServer } });
  return id * 1000;
}

/** What a user needs who works with the trash and with the documents that come back. */
export const trashRights = [
  'view_uisettings',
  'view_document',
  'delete_document',
  'view_tag',
  'view_customfield',
];

/**
 * For an answer that fails. The page does not ask again by itself before this time, so a test can press
 * "Try again" first.
 */
export const muchLater = { 'Retry-After': '30' };

/**
 * Lets the page work without the live connection, as behind some proxies. It asks the server once at the start
 * then, and later every 20 seconds.
 */
export const withoutLiveConnection = (page: Page): Promise<void> =>
  page.routeWebSocket(liveAddress, (socket) => socket.close());

/** Messages of the server. This one does not send them after a change of a single document, as the real one does. */
export async function messages(page: Page): Promise<(message: object) => void> {
  let current: WebSocketRoute | undefined;
  await page.routeWebSocket(liveAddress, (socket) => {
    socket.connectToServer();
    current = socket;
  });
  return (message) => current?.send(JSON.stringify(message));
}

/** A test that goes over midnight begins here. */
export const beforeMidnight = new Date('2026-03-10T23:59:00Z');

/**
 * Waits until the page has no question on its way, as often as a test needs it. `networkidle` does not wait when the
 * page was idle once.
 */
function questionsOf(page: Page): () => Promise<void> {
  const open = new Set<Request>();
  page.on('request', (request) => void open.add(request));
  page.on('requestfinished', (request) => void open.delete(request));
  page.on('requestfailed', (request) => void open.delete(request));
  return async () => {
    // The browser tells the test about a new question a moment later.
    await page.waitForTimeout(20);
    await expect.poll(() => open.size).toBe(0);
  };
}

/**
 * Goes from `beforeMidnight` to the next day, with a clock that the test has installed. `change` is what the server
 * does at midnight. It has to happen exactly then: a question before would get the documents of a day that has not
 * begun for the page. The steps are shorter than a minute. After a jump of a minute, a question that is on its way
 * seems to have no answer, and the page would take the server for away and load everything again.
 */
export async function passMidnight(page: Page, change: () => void | Promise<void> = () => {}): Promise<void> {
  const isAnswered = questionsOf(page);
  await page.clock.runFor(20_000);
  await isAnswered();
  await page.clock.pauseAt(beforeMidnight.getTime() + 59_980);
  // An answer can lead to the next question, and the page needs some time of its clock for that.
  for (let step = 0; step < 10; step += 1) {
    await isAnswered();
    await page.clock.runFor(1);
  }
  await isAnswered();
  await change();
  // The page looks at the clock every 15 seconds.
  await page.clock.runFor(20_000);
  await page.clock.resume();
}

/** Ctrl, or Cmd if the browser says that it runs on a Mac. WebKit says so on each system. */
export const modKey = (page: Page): Promise<'Meta' | 'Control'> =>
  page.evaluate(() => (/^(?:Mac|iP)/.test(navigator.platform) ? 'Meta' : 'Control'));

/** Tells the page that the user looks at it again. It then asks the server for news. */
export async function comeBack(page: Page): Promise<void> {
  await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange', { bubbles: true })));
}
