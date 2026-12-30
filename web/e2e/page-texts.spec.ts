import type { Page, Route } from '@playwright/test';
import { allDocuments, asUser, documentCount, expect, ownArchive, test } from './test.ts';

/** The texts of a page or of a dialog come together with its script (#467). */

/** The texts that the page asks for, for example `en/settings/settings-page`, in the order of the requests. */
function askedTexts(page: Page): string[] {
  const asked: string[] = [];
  page.on('request', (request) => {
    const [, name] = /\/assets\/texts\/[^/]+\/(.+)\.json$/.exec(request.url()) ?? [];
    if (name) asked.push(name);
  });
  return asked;
}

const textsOf = (part: string) => `**/assets/texts/*/*/${part}.json`;
const stop = (route: Route) => route.abort();
const entry = (page: Page, name: string) => page.getByRole('navigation').getByRole('link', { name });

async function chooseGerman(page: Page) {
  await page.getByRole('button', { name: /your account/ }).click();
  await page.getByRole('menuitem', { name: /Language and dates/ }).click();
  await page.getByRole('button', { name: /Language$/ }).click();
  await page.getByRole('option', { name: /^Deutsch/ }).click();
}

test('the texts of a page come with the page, in one language', async ({ page }) => {
  const asked = askedTexts(page);
  await page.goto('dashboard');
  await expect(page.getByRole('heading', { name: 'Dashboard' })).toBeVisible();
  await expect(page.getByRole('navigation').getByRole('button', { name: /0\.1\.0/ })).toBeVisible();
  // The navigation and the first page can load in either order.
  expect([...asked].sort()).toEqual(['en/dashboard/dashboard-page', 'en/frame/version-button']);
  await entry(page, 'Settings').click();
  await expect(page.getByRole('heading', { name: 'Settings', level: 1 })).toBeVisible();
  expect(asked.slice(2)).toEqual(['en/settings/settings-page']);
});

test('a page waits for its texts', async ({ page }) => {
  let release = () => {};
  const held = new Promise<void>((done) => {
    release = done;
  });
  await page.route(textsOf('documents/list-page'), async (route) => {
    await held;
    await route.continue();
  });
  await page.goto('dashboard');
  const script = page.waitForResponse(/\/assets\/list-page-[^/]*\.js$/);
  await entry(page, 'Documents').click();
  await (await script).finished();
  await page.waitForTimeout(500);
  await expect(page.getByRole('heading', { name: 'Dashboard' })).toBeVisible();
  await expect(documentCount(page)).toHaveCount(0);
  release();
  await expect(documentCount(page)).toHaveText(allDocuments);
});

test.describe('in German', () => {
  test.use({ locale: 'de-DE' });

  test('nobody loads the English texts', async ({ page }) => {
    const asked = askedTexts(page);
    await page.goto('dashboard');
    await expect(page.getByRole('heading', { name: 'Übersicht' })).toBeVisible();
    await expect(page.getByRole('navigation').getByRole('button', { name: /0\.1\.0/ })).toBeVisible();
    expect(asked[0]).toBe('de/start');
    expect(asked.slice(1).sort()).toEqual(['de/dashboard/dashboard-page', 'de/frame/version-button']);
    await entry(page, 'Einstellungen').click();
    await expect(page.getByRole('heading', { name: 'Einstellungen', level: 1 })).toBeVisible();
    expect(asked.slice(3)).toEqual(['de/settings/settings-page']);
  });
});

test.describe('without the texts', () => {
  test.use({ expectedMessages: [/Failed to load|Failed to fetch|Load failed|NetworkError/] });

  test('of a page, a message offers to load it again', async ({ page }) => {
    await page.route(textsOf('documents/document-page'), stop);
    await page.goto('documents/12/details');
    await expect(page.getByRole('alert')).toContainText('The connection may be down');
    await page.unroute(textsOf('documents/document-page'));
    await page.getByRole('button', { name: 'Load again' }).click();
    await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
  });

  test('of a part, only this one is missing, and the next try brings it', async ({ page }) => {
    await page.route(textsOf('documents/sections/notes'), stop);
    await page.goto('documents/12/notes');
    const failed = page.getByText('This part of the page did not load.');
    await expect(failed).toBeVisible();
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
    await page.unroute(textsOf('documents/sections/notes'));
    await page.getByRole('button', { name: 'Try again' }).click();
    await expect(failed).toHaveCount(0);
    await expect(page.getByRole('textbox', { name: 'New note' })).toBeVisible();
  });

  test('of a dialog, a message says so, and it opens at the next try', async ({ page }) => {
    await page.route(textsOf('keys/keyboard-dialog'), stop);
    await page.goto('documents');
    await expect(documentCount(page)).toHaveText(allDocuments);
    // The page begins in the search field, where this is a letter.
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await page.keyboard.press('?');
    await expect(page.getByText('This dialog could not be loaded.')).toBeVisible();
    await page.unroute(textsOf('keys/keyboard-dialog'));
    await page.keyboard.press('?');
    await expect(page.getByRole('dialog', { name: 'Keyboard' })).toBeVisible();
  });

  test('of a new language, the page stays as it is and says so', async ({ page }) => {
    await page.route('**/assets/texts/*/de/**', stop);
    await asUser(page, {});
    await page.goto('dashboard');
    await chooseGerman(page);
    await expect(page.getByText('The new language could not be loaded.')).toBeVisible();
    await expect(page.locator('html')).toHaveAttribute('lang', 'en-US');
    await page.unroute('**/assets/texts/*/de/**');
    await page.reload();
    await expect(page.locator('html')).toHaveAttribute('lang', 'de-DE');
    await expect(entry(page, 'Dokumente')).toBeVisible();
  });
});

test('a provider return loads the texts of the open mailbox in each chosen language', async ({
  page,
  context,
}) => {
  await ownArchive(page);
  await asUser(context, {});
  const data = { username: '', imap_server: 'imap.gmail.com', account_type: 2, is_token: true };
  expect((await page.request.patch('api/mail_accounts/1/', { data })).ok()).toBe(true);
  const asked = askedTexts(page);
  await page.goto('dashboard');
  await expect(page.getByRole('heading', { name: 'Dashboard' })).toBeVisible();
  expect(asked.filter((path) => path.includes('/mail/'))).toEqual([]);

  await page.goto('mail?oauth_success=1&account_id=1');
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByText(/stops automatic renewal/)).toBeVisible();
  expect(asked).toContain('en/mail/account-dialog');
  expect(asked.some((path) => path.startsWith('de/'))).toBe(false);
  await dialog.getByRole('textbox', { name: 'User name', exact: true }).fill('anna@example.org');
  const other = await context.newPage();
  await other.goto('dashboard');
  await chooseGerman(other);
  await expect(dialog.getByRole('textbox', { name: 'Benutzername', exact: true })).toHaveValue(
    'anna@example.org',
  );
  await expect(dialog.getByText(/endet die automatische Verlängerung/)).toBeVisible();
  expect(asked).toContain('de/mail/account-dialog');
  expect(asked.some((path) => path.endsWith('/mail/rule-dialog'))).toBe(false);
});

test('a new language from another tab reaches the page and its open dialog', async ({ context }) => {
  await asUser(context, {});
  const [page, other] = [await context.newPage(), await context.newPage()];
  await page.goto('attributes/tags');
  await page.getByRole('button', { name: 'New tag' }).click();
  await page.getByRole('dialog').getByRole('textbox', { name: 'Name' }).fill('Typed before');
  await other.goto('dashboard');
  await chooseGerman(other);
  await expect(page.locator('html')).toHaveAttribute('lang', 'de-DE');
  const dialog = page.getByRole('dialog', { name: 'Neues Schlagwort' });
  await expect(dialog.getByRole('textbox', { name: 'Name' })).toHaveValue('Typed before');
});
