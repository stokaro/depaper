import { type APIRequestContext, expect, type Page, test } from '@playwright/test';
import { createPdf } from '../dev/pdf.ts';
import { startRelay } from '../e2e/relay.ts';
import { kill, limited, start as startServer } from './server.ts';
import { type Account, headers, headersOf, newUser, signIn } from './users.ts';

/** Real documents, from the import to the page. The server accepts the same file twice, so a file that is sent again shows. */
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

const finished = (failed: number, done: number) =>
  new RegExp(`^\\W*0\\W* in progress, \\W*${failed}\\W* failed, \\W*${done}\\W* done$`);

async function ownDocuments(request: APIRequestContext, user: Account, server = direct) {
  const answer = await request.get(`${server}/api/documents/?page_size=100`, { headers: headersOf(user) });
  const { results } = (await answer.json()) as { results: { id: number; title: string; owner: number }[] };
  return results.filter(({ owner }) => owner === user.id);
}

const titles = async (request: APIRequestContext, user: Account, server = direct): Promise<string[]> =>
  (await ownDocuments(request, user, server)).map(({ title }) => title);

/** Another program of this user sends a file. */
async function send(request: APIRequestContext, user: Account, name: string, fields = {}): Promise<void> {
  const answer = await request.post(`${direct}/api/documents/post_document/`, {
    headers: headersOf(user),
    multipart: { document: pdf(name), ...fields },
  });
  expect(answer.status()).toBe(200);
}

/** Waits until the server has imported this document of the user, and returns its number. */
async function documentId(request: APIRequestContext, user: Account, title: string): Promise<number> {
  await expect.poll(() => titles(request, user), { timeout: 60_000 }).toContain(title);
  return (await ownDocuments(request, user)).find((document) => document.title === title)?.id ?? 0;
}

async function start(
  page: Page,
  request: APIRequestContext,
  base: string,
  server = direct,
): Promise<Account> {
  const user = await newUser(request, server, rights);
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
  await expect(panel(page).getByRole('status')).toHaveText(finished(0, 40), { timeout: 120_000 });
  expect((await titles(request, user)).sort()).toEqual([...names].sort());
});

test('a refused file names its reason and stops no other file', async ({ page, request }) => {
  const user = await start(page, request, direct);
  const program = {
    name: 'program.bin',
    mimeType: 'application/octet-stream',
    buffer: Buffer.from([0, 1, 2, 3]),
  };
  await choose(page, [pdf('first'), program, pdf('second')]);
  await expect(panel(page).getByRole('status')).toHaveText(finished(1, 2), { timeout: 60_000 });
  const refused = panel(page).getByRole('listitem').filter({ hasText: 'program.bin' });
  await expect(refused).toContainText('cannot import files of the type');
  expect((await titles(request, user)).sort()).toEqual(['first', 'second']);
});

test('a damaged file names its reason and the place of the kept file, also on a narrow screen', async ({
  page,
  request,
}) => {
  await start(page, request, direct);
  await page.setViewportSize({ width: 320, height: 700 });
  const damaged = { ...pdf('damaged'), buffer: Buffer.from('%PDF-1.7\nThis is no document.\n%%EOF\n') };
  await choose(page, [damaged]);
  await expect(panel(page).getByRole('status')).toHaveText(finished(1, 0), { timeout: 60_000 });
  const entry = panel(page).getByRole('listitem');
  await expect(entry).toContainText('Depaper keeps the file as depaper-imports/');
  // Nothing is cut off, and the page does not scroll to the side.
  const widths = await entry.evaluate((element) => [element.scrollWidth, element.clientWidth]);
  expect(widths[0]).toBeLessThanOrEqual(widths[1] ?? 0);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
});

test('a bookmark with a filter shows only its documents after the sign-in, and the preview opens', async ({
  page,
  request,
}) => {
  const user = await newUser(request, direct, rights);
  const tag = await request.post(`${direct}/api/tags/`, {
    headers,
    data: { name: `Tax ${user.username}`, owner: null },
  });
  expect(tag.status()).toBe(201);
  const { id } = await tag.json();
  await send(request, user, 'with tag', { tags: String(id) });
  await send(request, user, 'without tag');
  const wanted = await documentId(request, user, 'with tag');
  await documentId(request, user, 'without tag');

  await page.goto(`${direct}/documents?tags__id__all=${id}`);
  await signIn(page, user);
  await expect(page).toHaveURL(`${direct}/documents?tags__id__all=${id}`);
  const found = page.locator('[data-document]');
  await expect(found).toHaveCount(1);
  await found.getByRole('link', { name: 'with tag' }).first().click();
  await expect(page).toHaveURL(`${direct}/documents/${wanted}/details`);
  await expect(page.locator('.page canvas').first()).toBeVisible();
});

test('a document of another user looks like one that does not exist', async ({ page, request }) => {
  await start(page, request, direct);
  const other = await newUser(request, direct, rights);
  await send(request, other, 'private');
  const id = await documentId(request, other, 'private');
  for (const hidden of [id, 999_999]) {
    await page.goto(`${direct}/documents/${hidden}/details`);
    await expect(page).toHaveURL(`${direct}/404`);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Nothing is here');
  }
});

test('the same file again says that the archive has it, and leads to the new document', async ({
  page,
  request,
}) => {
  await start(page, request, direct);
  const invoice = pdf('invoice');
  await choose(page, [invoice]);
  await expect(panel(page).getByRole('status')).toHaveText(finished(0, 1), { timeout: 60_000 });
  await choose(page, [invoice]);
  await expect(panel(page).getByRole('status')).toHaveText(finished(0, 2), { timeout: 60_000 });
  const copy = panel(page).getByRole('listitem').first();
  await expect(copy).toContainText('The archive already has a document with the same content.');
  await copy.getByRole('link', { name: 'invoice' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'invoice' })).toBeVisible();
});

test('a file from another program of the user appears, and one of another user does not', async ({
  page,
  request,
}) => {
  const user = await start(page, request, direct);
  const other = await newUser(request, direct, rights);
  await send(request, other, 'foreign');
  await expect.poll(() => titles(request, other), { timeout: 60_000 }).toEqual(['foreign']);
  await send(request, user, 'own');
  await expect(panel(page).getByRole('link', { name: 'own' })).toBeVisible({ timeout: 60_000 });
  await expect(panel(page).getByRole('listitem')).toHaveCount(1);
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
    await expect(panel(page)).toContainText('The connection is lost. It goes on by itself.');
    relay.repair();
    await expect(panel(page).getByRole('link', { name: 'late' })).toBeVisible({ timeout: 60_000 });
    await expect(panel(page).getByRole('listitem')).toHaveCount(1);
    expect(await titles(request, user)).toEqual(['late']);
    relay.close();
  });

  // The server stores the first two names in another form: a Mac takes an accented letter apart.
  for (const [names, moments] of [
    [['Mu\u0308ller'], [0, 50]],
    [['What now?'], [0, 50]],
    [
      ['same', 'same'],
      [0, 10, 25, 50, 100, 200, 400],
    ],
  ] as const) {
    test(`around the end of ${names.join(' and ')} adds each file once`, async ({ page, request }) => {
      test.slow();
      const relay = await startRelay(direct);
      const user = await start(page, request, relay.address);
      let count = 0;
      for (const milliseconds of moments) {
        relay.breakAtNextEnd(milliseconds);
        await choose(
          page,
          names.map((name, index) => pdf(name, 1000 + index)),
        );
        count += names.length;
        // As long as a short failure of a network takes.
        await page.waitForTimeout(milliseconds + 300);
        relay.repair();
        await expect(panel(page).getByRole('status')).toHaveText(finished(0, count), { timeout: 60_000 });
        await expect(panel(page).getByRole('listitem')).toHaveCount(count);
        expect(await titles(request, user)).toHaveLength(count);
      }
      relay.close();
    });
  }

  test('because the server dies while files arrive adds each of them once', async ({ page, request }) => {
    test.slow();
    const user = await start(page, request, limited, limited);
    const names = Array.from({ length: 30 }, (_, index) => `file ${index}`);
    await choose(
      page,
      names.map((name) => pdf(name, 500_000)),
    );
    for (const done of [1, 8]) {
      await expect(async () => {
        expect((await titles(request, user, limited)).length).toBeGreaterThanOrEqual(done);
      }).toPass({ timeout: 60_000 });
      await kill();
      await startServer();
    }
    const status = panel(page).getByRole('status');
    await expect(status).toHaveText(/^\W*0\W* in progress/, { timeout: 120_000 });
    // A file that was on its way both times waits for the user.
    const again = panel(page).getByRole('button', { name: 'Send it again' });
    for (let left = await again.count(); left > 0; left -= 1) await again.first().click();
    await expect(status).toHaveText(finished(0, 30), { timeout: 60_000 });
    expect((await titles(request, user, limited)).toSorted()).toEqual(names.toSorted());
    // The dead server has started some imports, and the next one has done them again. That is no failure.
    await expect(page.getByRole('alertdialog').filter({ hasText: 'was not added' })).toHaveCount(0);
  });

  test('is not the reason that the page names for a file above the limit of the server', async ({
    page,
    request,
  }) => {
    await start(page, request, limited, limited);
    await choose(page, [pdf('large', 45_000_000)]);
    await expect(panel(page)).toContainText('This file is larger than the server or its proxy allows.', {
      timeout: 60_000,
    });
    await expect(panel(page).getByRole('status')).toHaveText(finished(1, 0));
  });
});
