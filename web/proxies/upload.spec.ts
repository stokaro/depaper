import { type APIRequestContext, expect, type Page, test } from '@playwright/test';
import { createPdf } from '../dev/pdf.ts';
import { startRelay } from '../e2e/relay.ts';
import { type Account, headersOf, newUser, signIn } from './users.ts';

/** Uploads with the real import. The server accepts the same file twice, so a file that is sent again shows. */
const direct = 'http://localhost:9480';
const rights = ['view_uisettings', 'add_document', 'view_document', 'view_paperlesstask', 'view_tag'];

const pdf = (name: string, padding = 0) => ({
  name: `${name}.pdf`,
  mimeType: 'application/pdf',
  buffer: Buffer.concat([createPdf(name, 'Alder & Finch', 1), Buffer.alloc(padding, '%')]),
});

const panel = (page: Page) => page.getByRole('region', { name: 'Import status' });
const choose = (page: Page, files: ReturnType<typeof pdf>[]) =>
  page.locator('input[type=file]').first().setInputFiles(files);

async function titles(request: APIRequestContext, user: Account): Promise<string[]> {
  const answer = await request.get(`${direct}/api/documents/?page_size=100`, { headers: headersOf(user) });
  const { results } = (await answer.json()) as { results: { title: string; owner: number }[] };
  return results.filter(({ owner }) => owner === user.id).map(({ title }) => title);
}

async function start(page: Page, request: APIRequestContext, base: string): Promise<Account> {
  const user = await newUser(request, direct, rights);
  await page.goto(new URL('dashboard', base).href);
  await signIn(page, user);
  await expect(page.getByRole('button', { name: 'Upload files' })).toBeVisible();
  return user;
}

test('40 files become 40 documents while the user opens other pages', async ({ page, request }) => {
  test.slow();
  const user = await start(page, request, direct);
  const names = Array.from({ length: 40 }, (_, index) => `file ${index}`);
  await choose(
    page,
    names.map((name) => pdf(name)),
  );
  const navigation = page.getByRole('navigation', { name: 'Main navigation' });
  await navigation.getByRole('link', { name: 'Documents' }).click();
  await navigation.getByRole('link', { name: /^Tags/ }).click();
  await expect(panel(page).getByRole('status')).toHaveText(
    /^\W*0\W* in progress, \W*0\W* failed, \W*40\W* done$/,
    {
      timeout: 120_000,
    },
  );
  expect((await titles(request, user)).sort()).toEqual([...names].sort());
});

test.describe('a connection that breaks', () => {
  const size = 30_000_000;

  test('in the middle of a file leads to one document', async ({ page, request }) => {
    const relay = await startRelay(direct);
    const user = await start(page, request, relay.address);
    relay.breakAfter(size / 3);
    await choose(page, [pdf('early', size)]);
    await expect(panel(page)).toContainText('The connection is lost. It goes on by itself.');
    expect(await titles(request, user)).toEqual([]);
    relay.repair();
    await expect(panel(page).getByRole('link', { name: 'early' })).toBeVisible({ timeout: 60_000 });
    expect(await titles(request, user)).toEqual(['early']);
    relay.close();
  });

  test('before the answer of the server leads to one document', async ({ page, request }) => {
    const relay = await startRelay(direct);
    const user = await start(page, request, relay.address);
    void relay.muteAfter(size);
    await choose(page, [pdf('late', size)]);
    // The server has the file, and the browser does not know it.
    await expect.poll(() => titles(request, user), { timeout: 60_000 }).toEqual(['late']);
    relay.breakOff();
    await expect(panel(page)).toContainText('The connection was lost at the end.');
    relay.repair();
    await expect(panel(page).getByRole('link', { name: 'late' })).toBeVisible({ timeout: 60_000 });
    await expect(panel(page).getByRole('listitem')).toHaveCount(1);
    expect(await titles(request, user)).toEqual(['late']);
    relay.close();
  });
});
