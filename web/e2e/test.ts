import { createHash } from 'node:crypto';
import { type BrowserContext, test as base, expect, type Page } from '@playwright/test';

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

export const test = base.extend<Checks>({
  expectedMessages: [[], { option: true }],
  quiet: [
    async ({ page, baseURL, expectedMessages }, use) => {
      const problems: string[] = [];
      page.on('console', (message) => {
        if (message.type() !== 'error') return;
        // Firefox shows an error object as the one word "Error".
        const { url, lineNumber, columnNumber } = message.location();
        if (url === workerScript && message.text().includes('NS_BINDING_ABORTED')) return;
        problems.push(`${message.text()} (${url}:${lineNumber}:${columnNumber})`);
      });
      page.on('pageerror', (error) => {
        // WebKit reports it when a table measures itself again in the next frame. Nothing is lost.
        if (!error.message.startsWith('ResizeObserver loop completed'))
          problems.push(error.stack || error.message);
      });
      page.on('request', (request) => {
        const { protocol, origin } = new URL(request.url());
        if (protocol.startsWith('http') && origin !== new URL(baseURL ?? '').origin) {
          problems.push(`request to ${request.url()}`);
        }
      });
      await use(undefined);
      expect(problems.filter((text) => !expectedMessages.some((expected) => expected.test(text)))).toEqual(
        [],
      );
    },
    { auto: true },
  ],
});

export { expect };

/** Fluent puts invisible marks around inserted values, so that writing directions do not mix. */
export const allDocuments = /^\u206810,000\u2069 documents$/;

/**
 * An own document for each test and browser, because they share one server. A
 * repeated test gets another one.
 */
export function ownDocument(number: number): number {
  const { project, retry, repeatEachIndex } = test.info();
  const index = ['chromium', 'firefox', 'webkit', 'phone'].indexOf(project.name);
  return 2000 + index * 1000 + number * 20 + retry + repeatEachIndex * 2;
}

/**
 * Lets the page belong to a user of this test alone. The uploads of a user
 * appear in all pages of this user, so a test with uploads needs it.
 */
export async function ownUser(context: BrowserContext): Promise<void> {
  const { testId, project, repeatEachIndex, retry } = test.info();
  const hash = createHash('sha256').update(`${testId} ${project.name} ${repeatEachIndex} ${retry}`);
  const id = 100 + (hash.digest().readUInt32BE() % 1_000_000_000);
  await context.addCookies([{ name: 'test_user', value: String(id), url: 'http://127.0.0.1:4321/' }]);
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
  permissions?: string[];
  settings?: Record<string, unknown>;
}

/**
 * Lets the tests of this page be another user than the administrator of
 * dev/api.ts. The preferences of this user are kept here, in `settings`, and
 * the server of the other tests does not change.
 */
export async function asUser(page: Page | BrowserContext, account: Account) {
  const { permissions, settings = {}, ...user } = account;
  const stored = { settings, writes: 0 };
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
        settings: stored.settings,
      },
    });
  });
  return stored;
}

/** Tells the page that the user looks at it again. It then asks the server for news. */
export async function comeBack(page: Page): Promise<void> {
  await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange', { bubbles: true })));
}
