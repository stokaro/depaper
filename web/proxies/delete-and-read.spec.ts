import { randomBytes } from 'node:crypto';
import { expect, type Page, test } from '@playwright/test';
import { createPdf } from '../dev/pdf.ts';
import { Archive, button, cards } from './archive.ts';
import { headersOf } from './users.ts';

/** Deleting selected documents and reading them again, with the real server. The tests of `e2e` have the details. */
const base = 'http://localhost:9480';
const notice = (page: Page, text: RegExp) => page.getByRole('alertdialog').filter({ hasText: text });
const press = (page: Page, name: string) =>
  page.getByRole('alertdialog').getByRole('button', { name, exact: true }).click();
const inOrder = (ids: number[]) => ids.toSorted((one, other) => one - other);

/** Selects the whole list, and chooses an action. */
async function chooseForAll(page: Page, ids: readonly number[], action: RegExp): Promise<void> {
  await page.goto(`${base}/documents?id__in=${ids}`);
  await expect(cards(page)).toHaveCount(ids.length);
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press('a');
  await button(page, 'Actions').click();
  await page.getByRole('menuitem', { name: action }).click();
}

test('a whole list goes to the trash, and one click brings it back', async ({ page, request }) => {
  const archive = await Archive.open(page, request, base);
  const mark = randomBytes(4).toString('hex');
  const ids: number[] = [];
  for (const name of ['one', 'two', 'three'])
    ids.push(await archive.import(`${name}-${mark}.txt`, `${name} ${mark}`));
  const other = await archive.import(`other-${mark}.txt`, `Other ${mark}`);
  await chooseForAll(page, ids, /^Delete/);
  await expect(page.getByRole('alertdialog')).toContainText(/keeps a document for \W*30\W* days/);
  await press(page, 'Move to the trash');
  const done = notice(page, /3\W* documents are in the trash/);
  await expect(done).toBeVisible();
  const left = async () =>
    inOrder((await archive.list('documents', 'page_size=50')).map(({ id }: { id: number }) => id));
  expect(await left()).toEqual([other]);
  await done.getByRole('button', { name: 'Undo' }).click();
  await expect(notice(page, /3\W* documents restored/)).toBeVisible();
  expect(await left()).toEqual(inOrder([...ids, other]));
  await expect(cards(page)).toHaveCount(3);
});

test('documents are read again, and a corrected text is replaced', async ({ page, request }) => {
  const archive = await Archive.open(page, request, base);
  const mark = randomBytes(4).toString('hex');
  const one = await archive.import(`one-${mark}.pdf`, createPdf(`One ${mark}`, 'Anna', 1));
  const two = await archive.import(`two-${mark}.pdf`, createPdf(`Two ${mark}`, 'Anna', 1));
  const { content: before, versions } = await archive.read(one);
  await archive.change(one, { content: 'Corrected by hand', title: 'A title of the user' });
  await chooseForAll(page, [one, two], /^Read again/);
  await press(page, 'Read again');
  // These tasks belong to nobody, so everybody with the right to see tasks can follow them.
  await expect(notice(page, /2\W* documents were read again/)).toBeVisible({ timeout: 25_000 });
  const after = await archive.read(one);
  expect(after).toMatchObject({ content: before, title: 'A title of the user' });
  expect(after.versions).toHaveLength(versions.length);
});

test('one document is read again on its page, and the new text is there', async ({ page, request }) => {
  const archive = await Archive.open(page, request, base);
  const mark = randomBytes(4).toString('hex');
  const id = await archive.import(`one-${mark}.pdf`, createPdf(`One ${mark}`, 'Anna', 1));
  const { content: before } = await archive.read(id);
  await archive.change(id, { content: 'Corrected by hand' });
  await page.goto(`${base}/documents/${id}/content`);
  const field = page.getByRole('textbox', { name: 'Content' });
  await expect(field).toHaveValue('Corrected by hand');
  await button(page, 'Actions').click();
  await page.getByRole('menuitem', { name: /^Read again/ }).click();
  await press(page, 'Read again');
  await expect(notice(page, /1\W* document was read again/)).toBeVisible({ timeout: 25_000 });
  await expect(field).toHaveValue(before);
});

test('who may not see tasks learns that the end is not known', async ({ page, request }) => {
  const archive = await Archive.open(page, request, base, [], ['view_paperlesstask']);
  const mark = randomBytes(4).toString('hex');
  const id = await archive.import(`one-${mark}.pdf`, createPdf(`One ${mark}`, 'Anna', 1));
  const { content: before } = await archive.read(id);
  await archive.change(id, { content: 'Corrected by hand' });
  await chooseForAll(page, [id], /^Read again/);
  await press(page, 'Read again');
  await expect(notice(page, /Depaper cannot say here when that is/)).toBeVisible();
  await expect.poll(async () => (await archive.read(id)).content, { timeout: 25_000 }).toBe(before);
});

test('the server goes on with the readings when the browser is closed', async ({ page, request }) => {
  const archive = await Archive.open(page, request, base);
  const mark = randomBytes(4).toString('hex');
  const ids: number[] = [];
  for (const name of ['one', 'two'])
    ids.push(await archive.import(`${name}-${mark}.pdf`, createPdf(`${name} ${mark}`, 'Anna', 1)));
  const before = await Promise.all(ids.map(async (id) => (await archive.read(id)).content));
  for (const id of ids) await archive.change(id, { content: 'Corrected by hand' });
  await chooseForAll(page, ids, /^Read again/);
  const answer = page.waitForResponse(/\/api\/documents\/reprocess\/$/);
  await press(page, 'Read again');
  await answer;
  await page.close();
  await expect
    .poll(() => Promise.all(ids.map(async (id) => (await archive.read(id)).content)), { timeout: 25_000 })
    .toEqual(before);
});

test('another document in the list is a new question, and Undo leaves out what is back already', async ({
  page,
  request,
}) => {
  const archive = await Archive.open(page, request, base);
  const mark = randomBytes(4).toString('hex');
  const tag = await archive.createTag(`Old ${mark}`);
  const ids: number[] = [];
  for (const name of ['one', 'two', 'three', 'four'])
    ids.push(await archive.import(`${name}-${mark}.txt`, `${name} ${mark}`));
  const [one = 0, two = 0, three = 0, four = 0] = ids;
  for (const id of [one, two, three]) await archive.change(id, { tags: [tag] });
  await page.goto(`${base}/documents?tags__id__all=${tag}`);
  await expect(cards(page)).toHaveCount(3);
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press('a');
  await button(page, 'Actions').click();
  await page.getByRole('menuitem', { name: /^Delete/ }).click();
  const dialog = page.getByRole('alertdialog', { name: /^Delete \W*3\W* documents\?$/ });
  await expect(dialog.getByRole('button', { name: 'Move to the trash' })).toBeEnabled();
  // The number stays the same.
  await archive.change(two, { tags: [] });
  await archive.change(four, { tags: [tag] });
  await press(page, 'Move to the trash');
  await expect(dialog).toContainText(new RegExp(`New in the list: \\W*four-${mark}`));
  await expect(dialog).toContainText(new RegExp(`No longer in the list: \\W*two-${mark}`));
  const shown = async () =>
    inOrder((await archive.list('documents', 'page_size=50')).map(({ id }: { id: number }) => id));
  expect(await shown()).toEqual(ids);
  await press(page, 'Move to the trash');
  const done = notice(page, /3\W* documents are in the trash/);
  await expect(done).toBeVisible();
  expect(await shown()).toEqual([two]);
  const back = await request.post(`${base}/api/trash/`, {
    headers: headersOf(archive.user),
    data: { action: 'restore', documents: [three] },
  });
  expect(back.status()).toBe(200);
  await done.getByRole('button', { name: 'Undo' }).click();
  await expect(notice(page, /2\W* documents are back\. Not in the trash any more: \W*1/)).toBeVisible();
  expect(await shown()).toEqual(ids);
});

test('everything in the trash comes back with one button', async ({ page, request }) => {
  const archive = await Archive.open(page, request, base);
  const mark = randomBytes(4).toString('hex');
  const ids: number[] = [];
  for (const name of ['one', 'two']) ids.push(await archive.import(`${name}-${mark}.txt`, `${name} ${mark}`));
  for (const id of ids) {
    const answer = await request.delete(`${base}/api/documents/${id}/`, { headers: headersOf(archive.user) });
    expect(answer.status()).toBe(204);
  }
  await page.goto(`${base}/trash`);
  await button(page, 'Restore all').click();
  await expect(page.getByRole('alertdialog')).toContainText(/2\W* documents come back from the trash/);
  await press(page, 'Restore');
  await expect(notice(page, /2\W* documents restored/)).toBeVisible();
  await expect(page.getByText('The trash is empty.')).toBeVisible();
  const shown = (await archive.list('documents', 'page_size=50')).map(({ id }: { id: number }) => id);
  expect(inOrder(shown)).toEqual(inOrder(ids));
});
