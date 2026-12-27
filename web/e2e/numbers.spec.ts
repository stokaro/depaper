import type { Page, Route, WebSocketRoute } from '@playwright/test';
import { asUser, expect, liveAddress, ownArchive, test, withoutLiveConnection } from './test.ts';

/** The numbers of the saved views and of the failed tasks in the navigation (#457). */

const navigation = (page: Page) => page.getByRole('navigation', { name: 'Main navigation' });
/** The whole name of the entry, as a screen reader says it. */
const entry = (page: Page, name: RegExp) => navigation(page).getByRole('link', { name });
const counts = '**/api/documents/counts/';
const tasks = '**/api/tasks/status_counts/**';

async function createView(page: Page, name: string, ...rules: [type: number, value: string][]) {
  const filter_rules = rules.map(([rule_type, value]) => ({ rule_type, value }));
  const answer = await page.request.post('api/saved_views/', { data: { name, filter_rules } });
  expect(answer.status()).toBe(201);
  return (await answer.json()).id as number;
}
/** A view with all documents that have this text in their title. */
const titled = (page: Page, name: string, title: string) => createView(page, name, [0, title]);

const store = (page: Page, settings: object) => page.request.post('api/ui_settings/', { data: { settings } });
const show = (page: Page, ids: number[], more = {}) =>
  store(page, { saved_views: { sidebar_views_visible_ids: ids, ...more } });
const rename = async (page: Page, id: number, title: string) =>
  expect((await page.request.patch(`api/documents/${id}/`, { data: { title } })).ok()).toBe(true);

/** The questions for numbers, with the lists of each one. */
function questions(page: Page): object[][] {
  const asked: object[][] = [];
  page.on('request', (request) => {
    if (request.url().endsWith('/api/documents/counts/')) asked.push(request.postDataJSON().filters);
  });
  return asked;
}
/** Messages of the server. This one does not send them after a change of a single document, as the real one does. */
async function messages(page: Page): Promise<(message: object) => void> {
  let current: WebSocketRoute | undefined;
  await page.routeWebSocket(liveAddress, (socket) => {
    socket.connectToServer();
    current = socket;
  });
  return (message) => current?.send(JSON.stringify(message));
}
const changed = { type: 'document_updated', data: { document_id: 101, modified: '2026-03-01T10:00:00Z' } };
const answer = (route: Route, ...numbers: (number | null)[]) => route.fulfill({ json: { counts: numbers } });

test.beforeEach(({ page }) => ownArchive(page));

test('each view has its number from one request, and it follows a change of somebody else', async ({
  page,
}) => {
  const own = 'quite special';
  for (const id of [101, 102]) await rename(page, id, `A ${own} letter ${id}`);
  await show(page, [
    await titled(page, 'Special', own),
    await titled(page, 'Nothing', 'no document has this'),
    await titled(page, 'Third', `${own} letter 101`),
  ]);
  const say = await messages(page);
  const asked = questions(page);
  await page.goto('dashboard');
  await expect(entry(page, /^Special\W*2\W* documents$/)).toBeVisible();
  await expect(entry(page, /^Nothing\W*0\W* documents$/)).toBeVisible();
  await expect(entry(page, /^Third\W*1\W* document$/)).toBeVisible();
  expect(asked).toHaveLength(1);
  expect(asked[0]).toHaveLength(3);
  await rename(page, 103, `Another ${own} one`);
  say(changed);
  await expect(entry(page, /^Special\W*3\W* documents$/)).toBeVisible();
  expect(asked).toHaveLength(2);
});

test('the preference switches them off, and then nobody asks', async ({ page }) => {
  await show(page, [await titled(page, 'Bills', 'bill')], { sidebar_views_show_count: false });
  const asked = questions(page);
  await page.goto('dashboard');
  await expect(entry(page, /^Bills$/)).toBeVisible();
  await page.waitForTimeout(1500);
  expect(asked).toEqual([]);
  await page.goto('settings');
  await page.getByText('Show the number of documents at each view in the navigation').click();
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(entry(page, /^Bills\W*\d+\W* documents?$/)).toBeVisible();
});

test('a view without a number does not stop the others, and is not asked again with them', async ({
  page,
}) => {
  await show(page, [await titled(page, 'Bills', 'bill'), await titled(page, 'Slow', 'slow')]);
  const asked = questions(page);
  await page.route(counts, (route) => {
    const { length } = route.request().postDataJSON().filters;
    return answer(route, ...(length === 2 ? [asked.length + 7, null] : [asked.length + 7]));
  });
  const say = await messages(page);
  await page.goto('dashboard');
  await expect(entry(page, /^Bills\W*8\W* documents$/)).toBeVisible();
  await expect(entry(page, /^Slow$/)).toBeVisible();
  say(changed);
  await expect(entry(page, /^Bills\W*9\W* documents$/)).toBeVisible();
  expect(asked.map((lists) => lists.length)).toEqual([2, 1]);
});

test('messages that come together are one request, and the next one waits', async ({ page }) => {
  await show(page, [await titled(page, 'Bills', 'bill')]);
  const say = await messages(page);
  const asked = questions(page);
  await page.goto('dashboard');
  await expect(entry(page, /^Bills\W*\d+\W* documents?$/)).toBeVisible();
  for (let index = 0; index < 100; index += 1) say(changed);
  await expect.poll(() => asked.length).toBe(2);
  for (let index = 0; index < 100; index += 1) say(changed);
  // Five seconds have to pass after the last answer.
  await page.waitForTimeout(2500);
  expect(asked).toHaveLength(2);
  await expect.poll(() => asked.length).toBe(3);
});

test('the page of a view brings its number itself', async ({ page }) => {
  const id = await titled(page, 'Special', 'very own title');
  await rename(page, 101, 'A very own title');
  await show(page, [id]);
  const say = await messages(page);
  await page.route(counts, (route) => answer(route, null));
  await page.goto('dashboard');
  await expect(entry(page, /^Special$/)).toBeVisible();
  await entry(page, /^Special$/).click();
  await expect(page.locator('[data-document]')).toHaveCount(1);
  await expect(entry(page, /^Special\W*1\W* document$/)).toBeVisible();
  // The list loads again after a change of somebody else, and its number is still right.
  const list = page.waitForResponse(/\/api\/documents\/\?/);
  say(changed);
  await list;
  await page.waitForTimeout(6000);
  await expect(entry(page, /^Special\W*1\W* document$/)).toBeVisible();
  // A changed list is not the view any more.
  await page.getByRole('searchbox', { name: /^Title/ }).fill('nothing like this');
  await expect(page.locator('[data-document]')).toHaveCount(0);
  await expect(entry(page, /^Special\W*1\W* document$/)).toBeVisible();
});

test.describe('a server that does not count', () => {
  test.use({ expectedMessages: [/status of 503/] });

  test('takes the old numbers away, because they can be wrong', async ({ page }) => {
    await show(page, [await titled(page, 'Bills', 'bill')]);
    let isBusy = false;
    const say = await messages(page);
    await page.route(counts, (route) =>
      isBusy ? route.fulfill({ status: 503, json: { detail: 'Too much to do.' } }) : answer(route, 8),
    );
    await page.goto('dashboard');
    await expect(entry(page, /^Bills\W*8\W* documents$/)).toBeVisible();
    isBusy = true;
    say(changed);
    await expect(entry(page, /^Bills$/)).toBeVisible();
  });
});

test('a hidden tab asks nothing, and asks again when somebody looks', async ({ page }) => {
  await show(page, [await titled(page, 'Bills', 'bill')]);
  const say = await messages(page);
  const asked = questions(page);
  await page.goto('dashboard');
  await expect(entry(page, /^Bills\W*\d+\W* documents?$/)).toBeVisible();
  const look = (isHidden: boolean) =>
    page.evaluate((hidden) => {
      Object.defineProperty(document, 'hidden', { value: hidden, configurable: true });
      document.dispatchEvent(new Event('visibilitychange'));
    }, isHidden);
  await look(true);
  say(changed);
  await page.waitForTimeout(1500);
  expect(asked).toHaveLength(1);
  await look(false);
  await expect.poll(() => asked.length).toBe(2);
});

test('without the live connection, the page asks each minute', async ({ page }) => {
  await withoutLiveConnection(page);
  await page.clock.install();
  await show(page, [await titled(page, 'Bills', 'bill')]);
  const asked = questions(page);
  await page.goto('dashboard');
  await page.clock.runFor(1000);
  await expect(entry(page, /^Bills\W*\d+\W* documents?$/)).toBeVisible();
  expect(asked).toHaveLength(1);
  // In steps of less than a minute, so that no question seems to have no answer.
  await page.clock.runFor(45_000);
  await page.waitForLoadState('networkidle');
  await page.clock.runFor(20_000);
  await expect.poll(() => asked.length).toBeGreaterThan(1);
  // The real time runs too, so a slow computer can have one more.
  expect(asked.length).toBeLessThan(4);
});

test('after a long round, the page also waits longer without the live connection', async ({ page }) => {
  await withoutLiveConnection(page);
  await page.clock.install();
  await show(page, [await titled(page, 'Bills', 'bill')]);
  const asked = questions(page);
  let release = () => {};
  const first = new Promise<void>((done) => {
    release = done;
  });
  await page.route(counts, async (route) => {
    await first;
    await answer(route, 8);
  });
  await page.goto('dashboard');
  await page.clock.runFor(1000);
  await expect.poll(() => asked.length).toBe(1);
  await page.clock.runFor(12_000);
  release();
  await expect(entry(page, /^Bills\W*8\W* documents$/)).toBeVisible();
  /** In small steps. In a long one, another question of the page seems to have no answer. */
  const pass = async (steps: number) => {
    for (let step = 0; step < steps; step += 1) {
      await page.clock.runFor(10_000);
      await page.waitForTimeout(100);
    }
  };
  // The round took 12 seconds, so the next one comes after 120, and not after 60.
  await pass(9);
  expect(asked).toHaveLength(1);
  await pass(6);
  expect(asked).toHaveLength(2);
});

test('the narrow form has the number at the sign, and the whole one in the hint', async ({ page }) => {
  const id = await titled(page, 'Bills', 'bill');
  await store(page, { slim_sidebar: true, saved_views: { sidebar_views_visible_ids: [id] } });
  await page.route(counts, (route) => answer(route, 12_345));
  await page.goto('dashboard');
  const bills = entry(page, /^Bills\W*12,345\W* documents$/);
  await expect(bills.getByText('999+')).toBeVisible();
  await expect(bills).toBeInViewport({ ratio: 1 });
  // A real pointer comes from somewhere.
  await page.mouse.move(600, 600);
  await bills.hover();
  await expect(page.getByRole('tooltip')).toHaveText(/^Bills, \W*12,345\W* documents$/);
});

test.describe('failed tasks', () => {
  const failed = (needs_attention: number) => ({
    json: { all: 9, needs_attention, in_progress: 0, completed: 6 },
  });

  test('have a number at their entry, which follows a failed import and goes away', async ({ page }) => {
    let number = 1;
    const say = await messages(page);
    await page.route(tasks, (route) => route.fulfill(failed(number)));
    const [question] = await Promise.all([page.waitForRequest(tasks), page.goto('dashboard')]);
    expect(new URL(question.url()).searchParams.get('acknowledged')).toBe('false');
    await expect(entry(page, /^Tasks\W*1\W* needs attention$/)).toBeVisible();
    number = 2;
    const data = {
      task_id: 'x',
      status: 'FAILED',
      message: 'failed',
      current_progress: 100,
      max_progress: 100,
    };
    say({ type: 'status_update', data });
    await expect(entry(page, /^Tasks\W*2\W* need attention$/)).toBeVisible();
    number = 0;
    say({ type: 'bulk_operation_status', data: { task_id: 'y', status: 'success' } });
    await expect(entry(page, /^Tasks$/)).toBeVisible();
  });

  test('have their whole number in the hint of the narrow form', async ({ page }) => {
    await store(page, { slim_sidebar: true });
    await page.route(tasks, (route) => route.fulfill(failed(12_345)));
    await page.goto('dashboard');
    const entries = entry(page, /^Tasks\W*12,345\W* need attention$/);
    await expect(entries.getByText('999+')).toBeVisible();
    await page.mouse.move(600, 600);
    await entries.hover();
    await expect(page.getByRole('tooltip')).toHaveText(/^Tasks, \W*12,345\W* need attention$/);
  });

  test('are no question for a user who may not see tasks', async ({ page }) => {
    await asUser(page, { permissions: ['view_uisettings', 'view_document'] });
    let count = 0;
    await page.route(tasks, (route) => {
      count += 1;
      return route.fulfill(failed(3));
    });
    await page.goto('dashboard');
    await expect(entry(page, /^Documentation/)).toBeVisible();
    await page.waitForTimeout(1500);
    expect(count).toBe(0);
  });
});
