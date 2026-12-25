import { createHash, randomBytes } from 'node:crypto';
import { expect, type Page, test } from '@playwright/test';
import { Archive } from './archive.ts';

/** The notes, the history, the file data and the duplicates of a document, with the rules of the real server. */
const base = 'http://localhost:9480';
const mark = () => randomBytes(4).toString('hex');
const more = [
  ...['view', 'add', 'delete'].map((action) => `${action}_note`),
  ...['view_logentry', 'view_customfield', 'add_customfield'],
];

const tab = (page: Page, name: string) =>
  page
    .getByRole('navigation', { name: 'Sections of the document' })
    .getByRole('link', { name: new RegExp(`^${name}`) });
const notes = (page: Page) => page.locator('[data-note]');
const entries = (page: Page) => page.getByRole('region', { name: 'History' }).getByRole('listitem');

async function addNote(page: Page, note: string): Promise<void> {
  await page.getByRole('textbox', { name: 'New note' }).fill(note);
  await page.getByRole('button', { name: 'Add note' }).click();
  await expect(page.getByRole('textbox', { name: 'New note' })).toHaveValue('');
}

test('a note, a new correspondent and a link are in the history', async ({ page, request }) => {
  const archive = await Archive.open(page, request, base, more);
  const own = mark();
  const correspondent = await archive.create('correspondents', { name: `Office ${own}` });
  const field = await archive.create('custom_fields', { name: `Website ${own}`, data_type: 'url' });
  const file = `A letter ${own}\n`;
  const id = await archive.import('letter.txt', file, { title: 'A letter' });

  await page.goto(`${base}/documents/${id}/notes`);
  await addNote(page, '**Paid** <b>x</b> [b](https://example.test) [c](javascript:alert(1))');
  await expect(notes(page)).toHaveText(
    /Paid <b>x<\/b> b \(https:\/\/example\.test\/\) \[c\]\(javascript:alert\(1\)\)/,
  );
  await expect(tab(page, 'Notes')).toHaveText(/1/);

  await archive.change(id, { correspondent });
  await archive.change(id, { custom_fields: [{ field, value: 'https://example.test/a:b' }] });
  await tab(page, 'History').click();
  await expect(entries(page).nth(0)).toContainText(`Website ${own}`);
  await expect(entries(page).nth(0)).toContainText('https://example.test/a:b');
  await expect(entries(page).nth(1)).toContainText('Anna');
  await expect(entries(page).nth(1)).toContainText(`Office ${own}`);
  await expect(entries(page).nth(2)).toContainText(/Anna.*Note added/);
  await expect(entries(page).last()).toContainText('Document created');
  await expect(entries(page).last()).not.toContainText('None');

  await tab(page, 'File data').click();
  const checksum = createHash('sha256').update(file).digest('hex');
  await expect(page.getByText(checksum)).toBeVisible();
});

test('two documents with the same file lead to each other', async ({ page, request }) => {
  const archive = await Archive.open(page, request, base, more);
  const file = `The same letter ${mark()}\n`;
  const first = await archive.import('first.txt', file, { title: 'The first one' });
  const second = await archive.import('second.txt', file, { title: 'The second one' });
  await page.goto(`${base}/documents/${first}/duplicates`);
  await page
    .getByRole('region', { name: 'Duplicates' })
    .getByRole('link', { name: 'The second one' })
    .click();
  await expect(page).toHaveURL(new RegExp(`/documents/${second}/details$`));
  await tab(page, 'Duplicates').click();
  await expect(page.getByRole('region', { name: 'Duplicates' }).getByRole('link')).toHaveText(
    'The first one',
  );
});

test('who shares a document does not share its history or the names of private tags', async ({
  page,
  request,
  browser,
}) => {
  const other = await browser.newPage();
  const reader = await Archive.open(other, request, base, more);
  const archive = await Archive.open(page, request, base, [...more, 'view_user']);
  const own = mark();
  const id = await archive.import('shared.txt', `Shared ${own}\n`, { title: 'Shared' });
  await archive.change(id, { tags: [await archive.createTag(`Private ${own}`)] });
  const both = { users: [reader.user.id], groups: [] };
  await archive.change(id, { set_permissions: { view: both, change: both } });

  await other.goto(`${base}/documents/${id}/history`);
  await expect(other).toHaveURL(new RegExp(`/documents/${id}/details$`));
  await expect(tab(other, 'Notes')).toBeVisible();
  await expect(tab(other, 'History')).toHaveCount(0);
  await expect(other.getByRole('button', { name: 'Owner and access' })).toHaveCount(0);
  await tab(other, 'Notes').click();
  await addNote(other, 'From somebody else');
  await page.goto(`${base}/documents/${id}/notes`);
  await expect(notes(page)).toContainText('From somebody else');

  // The new owner reads the history, and the tag of the owner before stays private.
  await archive.change(id, { owner: reader.user.id });
  await other.goto(`${base}/documents/${id}/history`);
  await expect(entries(other).filter({ hasText: 'Tags added' })).toContainText(/1\W* private or deleted tag/);
  await expect(entries(other).filter({ hasText: `Private ${own}` })).toHaveCount(0);
  await other.close();
});
