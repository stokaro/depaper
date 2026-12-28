import { randomBytes } from 'node:crypto';
import { type Browser, expect, type Page, test } from '@playwright/test';
import { Archive, button, cards } from './archive.ts';

/** Links that the interface makes, opened by somebody without an account. The tests of `e2e` have the details. */
const base = 'http://localhost:9480';
const more = ['sharelink', 'sharelinkbundle'].flatMap((kind) =>
  ['view', 'add', 'delete'].map((action) => `${action}_${kind}`),
);

/** The browser refuses the clipboard, so that each browser shows the address in the same field. */
async function newAddress(page: Page, open: () => Promise<void>): Promise<string> {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'clipboard', { value: undefined });
    Object.defineProperty(Document.prototype, 'execCommand', { value: () => false });
  });
  await open();
  await button(page, 'Create and copy').click();
  return page.getByRole('textbox', { name: 'Address of the link' }).inputValue();
}

/** What somebody without a session gets. */
async function visit(browser: Browser, address: string) {
  const context = await browser.newContext();
  const answer = await context.request.get(address);
  const file = await answer.body();
  await context.close();
  return { address: answer.url(), type: answer.headers()['content-type'], file };
}

test('a visitor reads the file of a link until somebody deletes it', async ({ page, request, browser }) => {
  const archive = await Archive.open(page, request, base, more);
  const text = `Bill ${randomBytes(4).toString('hex')}\n`;
  const id = await archive.import('bill.txt', text);
  const address = await newAddress(page, async () => {
    await page.goto(`${base}/documents/${id}/details`);
    await button(page, 'Share links').click();
    await page.getByText('Archive version', { exact: true }).click();
  });
  expect(address).toMatch(/^http:\/\/localhost:9480\/share\/\w{50}$/);
  expect((await visit(browser, address)).file.toString()).toBe(text);

  await page.getByRole('button', { name: /^Delete the link: / }).click();
  await button(page, 'Delete the link').click();
  await expect(page.getByText('There is no link yet.')).toBeVisible();
  const { address: end, file } = await visit(browser, address);
  expect(end).toContain('/accounts/login/');
  expect(file.toString()).toContain('This share link does not work.');

  // Somebody with a session does not see the page for the sign-in.
  await page.goto(address);
  await expect(page.getByText('The share link does not work.')).toBeVisible();
});

test('a visitor gets many documents as one file, when the server has packed them', async ({
  page,
  request,
  browser,
}) => {
  const archive = await Archive.open(page, request, base, more);
  const ids = [
    await archive.import('one.txt', `One ${randomBytes(4).toString('hex')}\n`),
    await archive.import('two.txt', `Two ${randomBytes(4).toString('hex')}\n`),
  ];
  const address = await newAddress(page, async () => {
    await page.goto(`${base}/documents?id__in=${ids}`);
    await expect(cards(page)).toHaveCount(2);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await page.keyboard.press('p');
    await button(page, 'Actions').click();
    await page.getByRole('menuitem', { name: 'Share as one link …' }).click();
  });
  await expect(page.getByRole('dialog').getByRole('listitem')).toContainText('Ready', { timeout: 60_000 });
  const { type, file } = await visit(browser, address);
  expect(type).toBe('application/zip');
  expect(file.subarray(0, 4).toString('latin1')).toBe('PK\x03\x04');

  // The page with all links has both kinds, in the order of the server.
  for (const document of ids) await archive.create('share_links', { document });
  await page.goto(`${base}/share-links`);
  const rows = page.getByRole('grid', { name: 'Share links' }).getByRole('row');
  await expect(rows).toHaveCount(3);
  await page.getByRole('columnheader', { name: 'Title' }).click();
  await expect(rows).toContainText(['Title', 'one', 'two']);
  await page.getByRole('link', { name: 'Several documents' }).click();
  await expect(rows).toContainText(['State', /Ready.*2\W* documents/]);
  await page.getByRole('button', { name: /^Delete the link: / }).click();
  await button(page, 'Delete the link').click();
  await expect(page.getByText('There is no link to several documents.')).toBeVisible();
  expect((await visit(browser, address)).address).toContain('/accounts/login/');
});
