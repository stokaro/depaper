import { randomBytes } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import { expect, type Page, test } from '@playwright/test';
import { Archive, button, cards, count } from './archive.ts';
import { headers as ofAdmin } from './users.ts';

/** Changes of many documents, with the rules of the real server. The tests of `e2e` have the details. */
const base = 'http://localhost:9480';
const bar = (page: Page) => page.getByRole('region', { name: 'Change the selected documents' });
const menu = (page: Page) => page.getByRole('dialog', { name: /^Change for the selected documents/ });
const entry = (page: Page, name: string) => menu(page).getByRole('option', { name: new RegExp(name) });
const question = (page: Page, documents: number) =>
  page.getByRole('alertdialog', { name: new RegExp(`^Change \\W*${documents}\\W* documents?\\?$`) });
const done = (page: Page, documents: number) =>
  page
    .getByRole('alertdialog')
    .filter({ hasText: new RegExp(`change of \\W*${documents}\\W* documents? is done`) });

const openMenu = (page: Page, name: string) => bar(page).getByRole('button', { name, exact: true }).click();
async function openAccess(page: Page): Promise<void> {
  await openMenu(page, 'Actions');
  await page.getByRole('menuitem', { name: 'Owner and access' }).click();
}
const confirm = (page: Page, documents: number) =>
  question(page, documents).getByRole('button', { name: 'Change' }).click();

/** Imports documents, shows only them, and selects the page or the whole list. */
async function open(page: Page, archive: Archive, number: number, key: 'p' | 'a'): Promise<number[]> {
  const mark = randomBytes(4).toString('hex');
  const ids: number[] = [];
  for (let index = 0; index < number; index += 1)
    ids.push(await archive.import(`${mark}-${index}.txt`, `Bill ${index} of ${mark}\n`));
  await page.goto(`${base}/documents?id__in=${ids}`);
  await expect(cards(page)).toHaveCount(number);
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press(key);
  await expect(bar(page)).toBeVisible();
  return ids;
}

test('tags, a type and a field of many documents change, and everything else stays', async ({
  page,
  request,
}) => {
  const more = ['view', 'add', 'change'].map((action) => `${action}_customfield`);
  const archive = await Archive.open(page, request, base, more);
  const mark = randomBytes(4).toString('hex');
  const flat = await archive.createTag(`Flat ${mark}`);
  const kitchen = await archive.create('tags', { name: `Kitchen ${mark}`, parent: flat });
  const other = await archive.createTag(`Other ${mark}`);
  const type = await archive.create('document_types', { name: `Bill ${mark}` });
  const field = await archive.create('custom_fields', { name: `Amount ${mark}`, data_type: 'integer' });
  const [one = 0, two = 0, three = 0] = await open(page, archive, 3, 'p');
  await archive.change(one, { tags: [flat] });
  await archive.change(two, { tags: [other], custom_fields: [{ field, value: 5 }] });

  await openMenu(page, 'Tags');
  await expect(entry(page, `Flat ${mark}`)).toContainText('only some');
  await entry(page, `Kitchen ${mark}`).click();
  // The tag above it comes too, and the server does the same.
  await expect(entry(page, `Flat ${mark}`)).toContainText('add');
  await button(page, 'Apply').click();
  await expect(question(page, 3)).toContainText(`Flat ${mark}, Kitchen ${mark}`);
  await confirm(page, 3);
  await expect(done(page, 3)).toBeVisible();
  const tagsOf = async (id: number) => (await archive.read(id)).tags.toSorted();
  expect(await tagsOf(one)).toEqual([flat, kitchen].toSorted());
  expect(await tagsOf(two)).toEqual([flat, kitchen, other].toSorted());
  expect(await tagsOf(three)).toEqual([flat, kitchen].toSorted());
  // The open list has the new tags without a reload, and the selection stays.
  await expect(cards(page).filter({ hasText: `Kitchen ${mark}` })).toHaveCount(3);
  await expect(count(page)).toHaveText(/3.*selected$/);

  await openMenu(page, 'Document type');
  await entry(page, `Bill ${mark}`).click();
  await button(page, 'Apply').click();
  await confirm(page, 3);
  await expect(cards(page).filter({ hasText: `Bill ${mark}` })).toHaveCount(3);
  for (const id of [one, two, three]) expect((await archive.read(id)).document_type).toBe(type);

  await openMenu(page, 'Custom fields');
  await entry(page, `Amount ${mark}`).click();
  await button(page, 'Apply').click();
  const values = page.getByRole('dialog', { name: /^Change \W*3\W* documents\?$/ });
  await values.getByRole('textbox', { name: `Amount ${mark}` }).fill('7');
  await values.getByRole('button', { name: 'Change' }).click();
  await expect(values).toHaveCount(0);
  for (const id of [one, two, three])
    await expect.poll(async () => (await archive.read(id)).custom_fields).toEqual([{ field, value: 7 }]);
});

test('a tag that somebody moves below the removed one does not go away without a question', async ({
  page,
  request,
}) => {
  const archive = await Archive.open(page, request, base);
  const mark = randomBytes(4).toString('hex');
  const [flat, car] = [await archive.createTag(`Flat ${mark}`), await archive.createTag(`Car ${mark}`)];
  const ids = await open(page, archive, 2, 'p');
  for (const id of ids) await archive.change(id, { tags: [flat, car] });
  // The list loads at most every five seconds, so the second change can wait.
  await expect(cards(page).filter({ hasText: `Car ${mark}` })).toHaveCount(2, { timeout: 15_000 });
  let sent = 0;
  page.on('request', (one) => {
    if (one.url().endsWith('/api/documents/bulk_edit/')) sent += 1;
  });
  await openMenu(page, 'Tags');
  await entry(page, `Flat ${mark}`).click();
  await button(page, 'Apply').click();
  await expect(question(page, 2)).not.toContainText(`Car ${mark}`);
  const answer = await request.patch(`${base}/api/tags/${car}/`, {
    headers: ofAdmin,
    data: { parent: flat },
  });
  expect(answer.status()).toBe(200);
  await confirm(page, 2);
  await expect(question(page, 2)).toContainText('Nothing has changed yet');
  await expect(question(page, 2)).toContainText(`Car ${mark}, Flat ${mark}`);
  expect(sent).toBe(0);
  for (const id of ids) expect((await archive.read(id)).tags.toSorted()).toEqual([flat, car].toSorted());
  await confirm(page, 2);
  await expect(done(page, 2)).toBeVisible();
  for (const id of ids) expect((await archive.read(id)).tags).toEqual([]);
});

test('a document that arrives before the confirmation is a new question, and one can stay out', async ({
  page,
  request,
}) => {
  const archive = await Archive.open(page, request, base);
  const mark = randomBytes(4).toString('hex');
  const inbox = await archive.createTag(`Inbox ${mark}`);
  const read = await archive.createTag(`Read ${mark}`);
  const type = await archive.create('document_types', { name: `Letter ${mark}` });
  const more = { tags: String(inbox) };
  const ids = [
    await archive.import('one.txt', `One ${mark}\n`, more),
    await archive.import('two.txt', `Two ${mark}\n`, more),
  ];
  await page.goto(`${base}/documents?tags__id__all=${inbox}`);
  await expect(cards(page)).toHaveCount(2);
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press('a');
  await openMenu(page, 'Tags');
  await entry(page, `Read ${mark}`).click();
  await button(page, 'Apply').click();
  await expect(question(page, 2).getByRole('button', { name: 'Change' })).toBeEnabled();
  ids.push(await archive.import('three.txt', `Three ${mark}\n`, more));
  await confirm(page, 2);
  await expect(question(page, 3)).toContainText(/Nothing has changed yet.*New in the list: \W*three\W/);
  for (const id of ids) expect((await archive.read(id)).tags).toEqual([inbox]);
  await confirm(page, 3);
  await expect(done(page, 3)).toBeVisible();
  for (const id of ids) expect((await archive.read(id)).tags).toContain(read);

  // The selection is still the whole list. Without one document, the request names the two others.
  const left = ids[1] ?? 0;
  // A place in the card where no control is.
  await page.locator(`[data-document="${left}"]`).click({ position: { x: 3, y: 12 } });
  await expect(count(page)).toHaveText(/2.*selected$/);
  await openMenu(page, 'Document type');
  await entry(page, `Letter ${mark}`).click();
  await button(page, 'Apply').click();
  const sent = page.waitForRequest(/\/bulk_edit\/$/);
  await confirm(page, 2);
  const { documents } = (await sent).postDataJSON();
  expect(documents.toSorted()).toEqual(ids.filter((id) => id !== left).toSorted());
  await expect(done(page, 2)).toBeVisible();
  for (const id of ids) expect((await archive.read(id)).document_type).toBe(id === left ? null : type);
});

test('the access of many documents is added or replaced, and only the owner changes it', async ({
  page,
  request,
  browser,
}) => {
  const [otherPage, thirdPage] = [await browser.newPage(), await browser.newPage()];
  const bert = await Archive.open(otherPage, request, base);
  const clara = await Archive.open(thirdPage, request, base);
  const archive = await Archive.open(page, request, base, ['view_user', 'view_group']);
  const [one = 0, two = 0] = await open(page, archive, 2, 'p');
  const nobody = { users: [], groups: [] };
  await archive.change(one, {
    set_permissions: { view: { users: [bert.user.id], groups: [] }, change: nobody },
  });
  const access = page.getByRole('dialog', { name: /^Owner and access of/ });
  const share = async (user: string) => {
    const users = access
      .getByRole('group', { name: 'Who may see it' })
      .getByRole('combobox', { name: 'Users' });
    // All users of these tests have the same first name, so the list has their user names too.
    await users.fill(user);
    await users.press('Enter');
  };
  const give = async (user: string) => {
    const owner = access.getByRole('combobox', { name: 'Owner' });
    await owner.fill(user);
    await owner.press('Enter');
  };
  const viewers = async (id: number) => (await archive.read(id)).permissions.view.users.toSorted();

  await openAccess(page);
  await share(clara.user.username);
  await button(page, 'Save').click();
  await expect(access).toHaveCount(0);
  await expect.poll(() => viewers(two)).toEqual([clara.user.id]);
  expect(await viewers(one)).toEqual([bert.user.id, clara.user.id].toSorted());
  // Nobody has chosen an owner, so it stays.
  expect((await archive.read(one)).owner).toBe(archive.user.id);

  await openAccess(page);
  await access.getByRole('checkbox', { name: /^Keep the present access/ }).press('Space');
  await share(bert.user.username);
  await give(archive.user.username);
  await button(page, 'Save').click();
  await expect(access).toHaveCount(0);
  await expect.poll(() => viewers(two)).toEqual([bert.user.id]);
  expect(await viewers(one)).toEqual([bert.user.id]);

  // With the present access, only a document without an owner gets the new one.
  await archive.change(two, { owner: null });
  await openAccess(page);
  await give(clara.user.username);
  await button(page, 'Save').click();
  await expect(access).toHaveCount(0);
  await expect.poll(async () => (await clara.read(two)).owner).toBe(clara.user.id);
  expect((await archive.read(one)).owner).toBe(archive.user.id);

  // Bert may only look. The button says so, and the server says it to everybody who asks in another way.
  const own = await bert.import('own.txt', `Of Bert ${randomBytes(4).toString('hex')}\n`);
  await otherPage.goto(`${base}/documents?id__in=${[one, own]}`);
  await expect(cards(otherPage)).toHaveCount(2);
  await otherPage.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await otherPage.keyboard.press('p');
  const tags = bar(otherPage).getByRole('button', { name: 'Tags', exact: true });
  await expect(tags).toHaveAttribute('aria-disabled', 'true');
  await expect(tags).toHaveAccessibleDescription(/./);
  await otherPage.close();
  await thirdPage.close();
});

test('a document that belongs to somebody else in the meantime stops the whole change', async ({
  page,
  request,
  browser,
}) => {
  const otherPage = await browser.newPage();
  const bert = await Archive.open(otherPage, request, base);
  await otherPage.close();
  const archive = await Archive.open(page, request, base, ['view_user', 'view_group']);
  const [one = 0, two = 0] = await open(page, archive, 2, 'p');
  await openAccess(page);
  const access = page.getByRole('dialog', { name: /^Owner and access of/ });
  const users = access
    .getByRole('group', { name: 'Who may see it' })
    .getByRole('combobox', { name: 'Users' });
  await users.fill(bert.user.username);
  await users.press('Enter');
  const own = { users: [archive.user.id], groups: [] };
  await archive.change(one, { owner: bert.user.id, set_permissions: { view: own, change: own } });
  await button(page, 'Save').click();
  await expect(access.getByRole('alert')).toContainText('You do not have the right to do this.');
  await expect(access).toContainText(bert.user.username);
  expect((await archive.read(two)).permissions.view.users).toEqual([]);
  expect((await bert.read(one)).permissions.view.users).toEqual([archive.user.id]);
});

test('the files of many documents come as one ZIP file', async ({ page, request }) => {
  const archive = await Archive.open(page, request, base);
  const ids = await open(page, archive, 3, 'p');
  await openMenu(page, 'Actions');
  await page.getByRole('menuitem', { name: 'Download' }).click();
  const dialog = page.getByRole('dialog', { name: /^Download/ });
  const saving = page.waitForEvent('download');
  await button(dialog, 'Download').click();
  const content = (await readFile(await (await saving).path())).toString('latin1');
  for (const [index] of ids.entries()) expect(content).toContain(`Bill ${index} of `);
  await expect(count(page)).toHaveText(/3.*selected$/);
});
