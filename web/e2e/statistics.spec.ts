import type { Page } from '@playwright/test';
import type { components } from '../src/api/schema.ts';
import { asUser, documentCount, expect, liveAddress, ownArchive, test } from './test.ts';

/** The numbers of the archive on the dashboard (#493). */

type Statistics = components['schemas']['Statistics'];

const numbers = (page: Page) => page.getByRole('region', { name: 'The archive in numbers' });
/** The number behind a name. */
const numberOf = (page: Page, name: string) =>
  numbers(page)
    .locator('dl > div')
    .filter({ has: page.locator('dt', { hasText: name }) })
    .locator('dd');
const address = /\/api\/statistics\/$/;
const read = async (page: Page): Promise<Statistics> =>
  (await page.request.get('api/statistics/')).json() as Promise<Statistics>;
/** The answer of the server with some other values. */
const answerWith = (page: Page, change: Partial<Statistics>) =>
  page.route(address, async (route) => {
    const answer = await route.fetch();
    await route.fulfill({ json: { ...(await answer.json()), ...change } });
  });

test.beforeEach(({ page }) => ownArchive(page));

test('each number leads to what it counts', async ({ page }) => {
  const inbox = { name: 'New', matching_algorithm: 0, is_inbox_tag: true };
  const { id } = await (await page.request.post('api/tags/', { data: inbox })).json();
  for (const one of [101, 102, 103])
    await page.request.patch(`api/documents/${one}/`, { data: { tags: [id] } });
  await page.request.patch('api/documents/101/', { data: { archive_serial_number: 4711 } });
  const { documents_total, documents_inbox, tag_count, character_count } = await read(page);
  expect(documents_inbox).toBeGreaterThanOrEqual(3);
  await page.goto('dashboard');
  const written = (value: number | null) => (value ?? 0).toLocaleString('en-US');
  await expect(numberOf(page, 'In the inbox')).toHaveText(written(documents_inbox));
  await expect(numberOf(page, 'Documents')).toHaveText(written(documents_total));
  await expect(numberOf(page, 'Highest serial number')).toHaveText('4,711');
  await expect(numberOf(page, 'Letters in all texts')).toHaveText(written(character_count));
  await numbers(page).getByRole('link', { name: 'In the inbox' }).click();
  await expect(page).toHaveURL(/\/documents\?is_in_inbox=true$/);
  await expect(documentCount(page)).toContainText(written(documents_inbox));
  await page.goBack();
  await expect(numberOf(page, 'Tags')).toHaveText(written(tag_count));
  await numbers(page).getByRole('link', { name: 'Tags' }).click();
  await expect(page).toHaveURL(/\/attributes\/tags$/);
});

test('the five largest types have a line each, and the rest one together', async ({ page }) => {
  const types = [
    ['application/pdf', 1_500_000],
    ['image/png', 300_000],
    ['image/jpeg', 100_000],
    ['text/plain', 60_000],
    ['application/msword', 39_980],
    ['application/x-unknown', 15],
    ['text/html', 5],
  ] as const;
  const document_file_type_counts = types.map(([mime_type, mime_type_count]) => ({
    mime_type,
    mime_type_count,
  }));
  await answerWith(page, { document_file_type_counts });
  await page.goto('dashboard');
  await expect(numbers(page).getByRole('listitem')).toHaveText([
    /^PDF\W*1,500,000 · 75%$/,
    /^PNG\W*300,000 · 15%$/,
    /^JPEG\W*100,000 · 5%$/,
    /^TXT\W*60,000 · 3%$/,
    /^DOC\W*39,980 · 2%$/,
    /^Others\W*20 · < 0\.1%$/,
  ]);
  await expect(numbers(page).getByRole('link', { name: 'Others' })).toHaveCount(0);
  await numbers(page).getByRole('link', { name: 'PNG' }).click();
  await expect(page).toHaveURL(/\/documents\?mime_type=image(%2F|\/)png$/);
});

test('with one type and while texts are not counted, there is nothing wrong to read', async ({ page }) => {
  await answerWith(page, {
    document_file_type_counts: [{ mime_type: 'application/pdf', mime_type_count: 120 }],
    character_count: 12,
    character_count_is_complete: false,
    documents_inbox: null,
    current_asn: 0,
  });
  await page.goto('dashboard');
  await expect(numberOf(page, 'Documents')).toBeVisible();
  await expect(numbers(page).getByRole('listitem')).toHaveCount(0);
  for (const name of ['Letters', 'inbox', 'serial']) await expect(numbers(page)).not.toContainText(name);
});

test.describe('without an answer', () => {
  test.use({ expectedMessages: [/status of 500/] });

  test('the place says so, and the views and the upload work', async ({ page }) => {
    let isBroken = true;
    await page.route(address, (route) =>
      isBroken ? route.fulfill({ status: 500, json: {} }) : route.continue(),
    );
    await page.goto('dashboard');
    await expect(numbers(page)).toContainText('The numbers of the archive could not be loaded.');
    await expect(page.getByText('A part of this page does not load.')).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'Choose files' })).toBeVisible();
    const button = numbers(page).getByRole('button', { name: 'Try again' });
    const asked = page.waitForRequest(address);
    await button.press('Enter');
    await asked;
    // The message stays while the page asks, so nobody loses the button.
    await page.waitForTimeout(300);
    await expect(button).toBeFocused();
    // The page asks again by itself too.
    isBroken = false;
    await expect(numberOf(page, 'Documents')).toBeVisible();
    await expect(numbers(page)).not.toContainText('could not be loaded');
  });
});

test('the numbers wait for the views, and come again after a change', async ({ page }) => {
  const view = { name: 'Slow', filter_rules: [], sort_field: 'created', sort_reverse: true };
  const { id } = await (await page.request.post('api/saved_views/', { data: view })).json();
  const saved_views = { dashboard_views_visible_ids: [id] };
  await page.request.post('api/ui_settings/', { data: { settings: { saved_views } } });
  const order: string[] = [];
  let release = () => {};
  await page.route(/\/api\/documents\/\?.*truncate_content/, async (route) => {
    order.push('view');
    if (order.length === 1)
      await new Promise<void>((done) => {
        release = done;
      });
    await route.continue();
  });
  page.on('request', (request) => address.test(request.url()) && order.push('numbers'));
  let say = (_: object) => {};
  await page.routeWebSocket(liveAddress, (socket) => {
    socket.connectToServer();
    say = (message) => socket.send(JSON.stringify(message));
  });
  await page.goto('dashboard');
  await expect(page.getByRole('region', { name: 'Slow' })).toContainText('Loading');
  await page.waitForTimeout(500);
  expect(order).toEqual(['view']);
  release();
  await expect(numbers(page)).toBeVisible();
  expect(order).toEqual(['view', 'numbers']);
  const before = (await read(page)).tag_count;
  await page.request.post('api/tags/', { data: { name: 'One more', matching_algorithm: 0 } });
  for (let index = 0; index < 20; index += 1)
    say({ type: 'document_updated', data: { document_id: 101, modified: '2026-03-01T10:00:00Z' } });
  await expect(numberOf(page, 'Tags')).toHaveText(String(before + 1));
  expect(order.filter((one) => one === 'numbers')).toHaveLength(2);
});

test('a user reads only the own numbers, or a note that they are for all', async ({ page }) => {
  const asked: string[] = [];
  page.on('request', (request) => address.test(request.url()) && asked.push(request.url()));
  await asUser(page, { permissions: ['view_document', 'view_uisettings'] });
  await page.goto('dashboard');
  await expect(numberOf(page, 'Documents')).toBeVisible();
  await expect(numberOf(page, 'Tags')).toHaveCount(0);
  await expect(numbers(page)).not.toContainText('whole archive');
  await asUser(page, { permissions: ['view_document', 'view_global_statistics', 'view_uisettings'] });
  await page.reload();
  await expect(numbers(page)).toContainText('These numbers are for the whole archive.');
  asked.length = 0;
  await asUser(page, { permissions: ['view_tag', 'view_uisettings'] });
  await page.reload();
  await expect(page.getByRole('button', { name: /Anna/ })).toBeVisible();
  await page.waitForTimeout(500);
  await expect(numbers(page)).toHaveCount(0);
  expect(asked).toEqual([]);
});
