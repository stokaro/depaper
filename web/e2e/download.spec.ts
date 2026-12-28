import { readFile } from 'node:fs/promises';
import type { Page, Request } from '@playwright/test';
import { serverSettings } from '../dev/trash.ts';
import { asUser, documentCount, expect, messages, test, withoutLiveConnection } from './test.ts';

/** The files of many documents as one ZIP file (#500). */

const bar = (page: Page, name = 'Change the selected documents') => page.getByRole('region', { name });
const dialog = (page: Page) => page.getByRole('dialog', { name: /^Download/ });
const failure = (page: Page) => page.getByRole('alertdialog').filter({ hasText: 'did not begin' });
const isDownload = (request: Request) =>
  new URL(request.url()).pathname.endsWith('/api/documents/bulk_download/');

async function openDialog(page: Page, ids: readonly number[], key: 'p' | 'a' = 'p') {
  await page.goto(`documents?id__in=${ids.join()}`);
  await expect(page.locator('[data-document]')).toHaveCount(Math.min(ids.length, 50));
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press(key);
  await expect(documentCount(page)).toHaveText(/selected$/);
  await bar(page).getByRole('button', { name: 'Actions' }).click();
  await page.getByRole('menuitem', { name: 'Download …' }).click();
  await expect(dialog(page)).toBeVisible();
}

/** Presses the button, and reads the file that the browser saves. */
async function save(page: Page) {
  const saving = page.waitForEvent('download');
  await dialog(page).getByRole('button', { name: 'Download' }).click();
  const file = await saving;
  expect(file.suggestedFilename()).toBe('documents.zip');
  // The test server sends the selection. The proxy tests use a real ZIP file.
  return JSON.parse(await readFile(await file.path(), 'utf8')) as {
    ids: number[];
    files: string;
    folders: boolean;
  };
}

test('the browser saves the files as one ZIP file, and the page stays', async ({ page }) => {
  await openDialog(page, [101, 102, 103]);
  const { ids, files, folders } = await save(page);
  expect(ids.sort()).toEqual([101, 102, 103]);
  expect(files).toBe('archive');
  expect(folders).toBe(false);
  await expect(dialog(page)).toHaveCount(0);
  await expect(page.getByText(/^Your browser gets \W*3\W* documents/)).toBeVisible();
  await expect(documentCount(page)).toHaveText(/3.* selected$/);
  await expect(failure(page)).toHaveCount(0);
  await expect(page.locator('iframe')).toHaveCount(0);
  expect((await page.context().cookies()).filter(({ name }) => name.includes('depaper_download_'))).toEqual(
    [],
  );
});

test('the frame stays while the browser takes over the attachment', async ({ page }) => {
  await page.clock.install();
  await openDialog(page, [101]);
  let release = () => {};
  const held = new Promise<void>((done) => {
    release = done;
  });
  await page.route('**/api/documents/bulk_download/**', async (route) => {
    await held;
    await route.continue();
  });
  const sent = page.waitForRequest(isDownload);
  const saving = page.waitForEvent('download');
  await dialog(page).getByRole('button', { name: 'Download' }).click();
  const id = new URL((await sent).url()).searchParams.get('download_id');
  const frame = page.locator('iframe');
  await page.clock.pauseAt(Date.now() + 1000);
  try {
    // The marker can disappear just before a cleanup check, while the
    // attachment still belongs to the frame.
    const name = `depaper_download_${id}`;
    expect((await page.context().cookies()).some((cookie) => cookie.name === name)).toBe(true);
    await page.context().clearCookies({ name });
    await page.clock.runFor(500);
  } finally {
    release();
    await page.clock.resume();
  }
  expect((await saving).suggestedFilename()).toBe('documents.zip');
  await expect(frame).toHaveCount(0);
});

test('the choices stay as confirmed while the browser checks the session', async ({ page }) => {
  await openDialog(page, [101]);
  let resolve = () => {};
  const promise = new Promise<void>((done) => {
    resolve = done;
  });
  await page.route('**/api/ui_settings/', async (route) => {
    await promise;
    await route.continue();
  });
  const asked = page.waitForRequest('**/api/ui_settings/');
  await dialog(page).getByRole('button', { name: 'Download' }).click();
  await asked;
  try {
    await expect(dialog(page).getByRole('button', { name: /Files$/ })).toBeDisabled();
    await dialog(page).getByText('Use the folders and names of the archive').click();
    await expect(dialog(page).getByRole('checkbox')).not.toBeChecked();
    await dialog(page).getByRole('button', { name: 'Cancel' }).click();
  } finally {
    resolve();
  }
  await expect(dialog(page)).toHaveCount(0);
  await expect(page.locator('iframe')).toHaveCount(0);
});

test('a user chooses the files and their names', async ({ page }) => {
  await openDialog(page, [101, 102]);
  await dialog(page)
    .getByRole('button', { name: /Files$/ })
    .click();
  await page.getByRole('option', { name: 'Archive versions and originals' }).click();
  await dialog(page).getByText('Use the folders and names of the archive').click();
  expect(await save(page)).toMatchObject({ files: 'both', folders: true });
});

test('the whole list goes to the server as its filters', async ({ page }) => {
  const ids = Array.from({ length: 60 }, (_, index) => index + 1);
  await openDialog(page, ids, 'a');
  const asked = page.waitForRequest(isDownload);
  expect((await save(page)).ids.sort((a, b) => a - b)).toEqual(ids);
  const fields = new URLSearchParams((await asked).postData() ?? '');
  expect(fields.get('all')).toBe('true');
  expect(JSON.parse(fields.get('filters') ?? '')).toMatchObject({ id__in: ids.join() });
  expect(fields.has('documents')).toBe(false);
  // Without a script, a form has no header with the token.
  const cookies = await page.context().cookies();
  const token = cookies.find(({ name }) => name.endsWith('csrftoken'))?.value ?? '';
  expect(fields.get('csrfmiddlewaretoken')).toBe(token);
});

test.describe('without success', () => {
  test.use({
    expectedMessages: [
      /status of (401|429)|Failed to load|Failed to fetch|Load failed|net::ERR|NetworkError|due to access control checks/,
    ],
  });

  test('the dialog stays while the server is away', async ({ page }) => {
    await openDialog(page, [101]);
    const asked: string[] = [];
    page.on('request', (request) => isDownload(request) && asked.push(request.method()));
    await page.route('**/api/**', (route) => route.abort());
    const button = dialog(page).getByRole('button', { name: 'Download' });
    await button.click();
    await expect(dialog(page).getByRole('alert')).toContainText('The server does not answer');
    expect(asked).toEqual([]);
    await page.unroute('**/api/**');
    expect((await save(page)).ids).toEqual([101]);
  });

  test('the usual message says that the session is over', async ({ page }) => {
    await openDialog(page, [101]);
    await page.route('**/api/ui_settings/', (route) =>
      route.fulfill({ status: 401, json: { detail: 'Sign in first.' } }),
    );
    await dialog(page).getByRole('button', { name: 'Download' }).click();
    const over = page.getByRole('alertdialog', { name: 'You are signed out' });
    await expect(over).toBeVisible();
    // A download changes nothing, so nothing is lost.
    await expect(over).not.toContainText('was not saved');
  });

  test('the server says why, in the page', async ({ page }) => {
    await openDialog(page, [101]);
    await page.route('**/api/documents/bulk_download/**', (route) =>
      route.fulfill({ status: 429, json: { detail: 'You have 4 downloads already.' } }),
    );
    await dialog(page).getByRole('button', { name: 'Download' }).click();
    await expect(failure(page)).toBeVisible();
    await failure(page).getByText('Details').click();
    await expect(failure(page)).toContainText('You have 4 downloads already.');
    await expect(page.getByRole('heading', { level: 1, name: 'Documents' })).toBeVisible();
    await expect(page.locator('iframe')).toHaveCount(0);
    // The good news from before is gone.
    expect((await page.context().cookies()).filter(({ name }) => name.includes('depaper_download_'))).toEqual(
      [],
    );
    await expect(page.getByText(/^Your browser gets/)).toHaveCount(0);
  });
});

test('download waits for a check of the selection after a live change', async ({ page }) => {
  const say = await messages(page);
  await openDialog(page, [101, 102]);
  const send = dialog(page).getByRole('button', { name: 'Download' });
  await expect(send).toBeEnabled();
  let release = () => {};
  const held = new Promise<void>((done) => {
    release = done;
  });
  await page.route(/\/api\/documents\/\?.*\bfields=id$/, async (route) => {
    await held;
    await route.continue();
  });
  try {
    say({ type: 'document_updated', data: { document_id: 101, modified: '2026-03-01T10:00:00Z' } });
    await expect(send).toBeDisabled();
  } finally {
    release();
  }
  await expect(send).toBeEnabled();
});

test('a user who may only read can download, and nothing else', async ({ page }) => {
  // A live update can disable the button between the permission check and the click.
  await withoutLiveConnection(page);
  await asUser(page, {
    permissions: ['view_document', 'view_tag', 'view_uisettings'],
    ofServer: { ...serverSettings, email_enabled: false },
  });
  await page.goto('documents?id__in=101,102');
  await expect(page.locator('[data-document]')).toHaveCount(2);
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press('p');
  const own = bar(page, 'Actions');
  await expect(own.getByRole('button')).toHaveText(['Actions', '']);
  // The key opens the menu of the tags for others.
  await page.keyboard.press('t');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await own.getByRole('button', { name: 'Actions' }).click();
  await expect(page.getByRole('menuitem')).toHaveText(['Download …']);
  await page.getByRole('menuitem').click();
  expect((await save(page)).ids.sort()).toEqual([101, 102]);
});
