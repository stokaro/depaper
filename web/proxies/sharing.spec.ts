import { randomBytes } from 'node:crypto';
import { type APIRequestContext, type Browser, expect, type Page, test } from '@playwright/test';
import { violations } from '../e2e/violations.ts';
import { Archive, button, cards, title } from './archive.ts';
import { headers as ofAdmin } from './users.ts';

/** Custom fields, tags with parents and the shared access, with the rules and the rights of the real server. */
const base = 'http://localhost:9480';
const fieldRights = ['view_customfield', 'add_customfield'];
const nameRights = ['view_user', 'view_group'];

const mark = () => randomBytes(4).toString('hex');
const saved = (page: Page) => page.getByText('Saved.', { exact: true });
const chosen = (page: Page, name: string) => page.getByRole('grid', { name, exact: true }).getByRole('row');
const access = (page: Page) => button(page, 'Owner and access');
const dialog = (page: Page) => page.getByRole('dialog', { name: /^Owner and access/ });

/** Another person with an own browser. */
async function another(browser: Browser, request: APIRequestContext, more: string[] = []) {
  const page = await browser.newPage();
  return { page, archive: await Archive.open(page, request, base, more) };
}

/** An administrator gives the user other rights than before. */
async function changeRights(request: APIRequestContext, user: number, user_permissions: string[]) {
  const answer = await request.patch(`${base}/api/users/${user}/`, {
    headers: ofAdmin,
    data: { user_permissions },
  });
  expect(answer.status()).toBe(200);
}

const share = (view: number[], change: number[]) => ({
  set_permissions: { view: { users: view, groups: [] }, change: { users: change, groups: [] } },
});

test('one field of each type keeps its value, and is null when it is emptied', async ({ page, request }) => {
  test.slow();
  const archive = await Archive.open(page, request, base, fieldRights);
  const own = mark();
  const target = await archive.import('target.txt', `Target ${own}\n`, { title: `Target ${own}` });
  const id = await archive.import('one.txt', `One ${own}\n`, { title: 'One' });
  const types = {
    string: 'K-1',
    longtext: 'The first line\nand the second one',
    url: 'https://example.test/contract',
    date: '9999-12-31',
    boolean: true,
    integer: 48_211,
    float: 12.75,
    monetary: 'EUR99.90',
    documentlink: [target],
  };
  const ids = new Map<string, number>();
  for (const data_type of Object.keys(types))
    ids.set(data_type, await archive.create('custom_fields', { name: `${data_type} ${own}`, data_type }));

  await page.goto(`${base}/documents/${id}/details`);
  const search = page.getByRole('searchbox', { name: /^Search in/ });
  await button(page, 'Add a field').click();
  for (const type of ids.keys()) {
    await search.fill(`${type} ${own}`);
    await search.press('Enter');
    await expect(search).toHaveValue('');
  }
  // The last one is new, and the page creates it.
  await search.fill(`select ${own}`);
  await page.getByRole('button', { name: /^Create/ }).click();
  const creation = page.getByRole('dialog', { name: 'New custom field' });
  await creation.getByRole('button', { name: /Type$/ }).click();
  await page.getByRole('option', { name: 'Choice' }).click();
  await creation.getByRole('textbox', { name: /^Choice \W*1\W*$/ }).fill('Open');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Paid');
  await button(page, 'Create').click();
  await expect(creation).toHaveCount(0);

  const field = (type: string) => page.getByRole('textbox', { name: `${type} ${own}`, exact: true });
  const choice = page.getByRole('combobox', { name: `select ${own}` });
  await choice.fill('paid');
  await choice.press('Enter');
  await field('string').fill('K-1');
  await field('longtext').fill(types.longtext);
  await field('url').fill(types.url);
  await field('date').fill('12/31/9999');
  await page.getByRole('checkbox', { name: `boolean ${own}` }).press('Space');
  await field('integer').fill('48,211');
  await field('float').fill('12.75');
  const currency = page.getByRole('textbox', { name: /^Currency:/ });
  await expect(currency).toHaveValue('USD');
  await currency.fill('eur');
  await field('monetary').fill('99.9');
  await page.getByRole('combobox', { name: `documentlink ${own}` }).fill(own);
  await page.getByRole('option', { name: `Target ${own}` }).click();
  await page.keyboard.press('Escape');
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();

  const valuesOf = async (document: number): Promise<Map<number, unknown>> => {
    const { custom_fields } = await archive.read(document);
    return new Map(custom_fields.map((one: { field: number; value: unknown }) => [one.field, one.value]));
  };
  const values = await valuesOf(id);
  for (const [type, value] of Object.entries(types))
    expect(values.get(ids.get(type) ?? 0), type).toEqual(value);
  expect(values.size).toBe(10);
  // The link is in both documents.
  expect((await valuesOf(target)).get(ids.get('documentlink') ?? 0)).toEqual([id]);
  await page.reload();
  await expect(field('monetary')).toHaveValue('99.90');
  await expect(field('date')).toHaveValue('12/31/9999');
  await expect(choice).toHaveValue('Paid');
  await expect(chosen(page, `documentlink ${own}`)).toHaveText([`Target ${own}`]);
  expect(await violations(page)).toEqual([]);

  // The list shows what the user switches on.
  await page.goto(`${base}/documents?title_search=One`);
  await button(page, 'Display').click();
  for (const type of ['monetary', 'select', 'documentlink'])
    await page.getByRole('menuitemcheckbox', { name: `${type} ${own}` }).click();
  await page.keyboard.press('Escape');
  await expect(cards(page)).toContainText('€99.90');
  await expect(cards(page)).toContainText('Paid');
  await expect(cards(page).getByRole('link', { name: `Target ${own}` })).toBeVisible();

  await page.goto(`${base}/documents/${id}/details`);
  for (const type of ['string', 'longtext', 'url', 'date', 'integer', 'float', 'monetary'])
    await field(type).fill('');
  for (const type of ['boolean', 'select'])
    await page.getByRole('button', { name: new RegExp(`^Empty the field: \\W*${type}`) }).click();
  await chosen(page, `documentlink ${own}`).getByRole('button', { name: 'Remove' }).click();
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  const empty = await valuesOf(id);
  expect(empty.size).toBe(10);
  // The server has two forms for no link.
  expect([...empty.values()].filter((value) => value !== null && String(value) !== '')).toEqual([]);
});

test('a tag that the user may not see stays private, and stays on the document', async ({
  page,
  request,
  browser,
}) => {
  const owner = await another(browser, request);
  const own = mark();
  const secret = await owner.archive.createTag(`Secret ${own}`);
  const parent = await owner.archive.create('tags', { name: `Parent ${own}`, owner: null });
  const child = await owner.archive.create('tags', { name: `Child ${own}`, owner: null, parent });
  const id = await owner.archive.import('shared.txt', `Shared ${own}\n`, { title: `Shared ${own}` });
  await owner.archive.change(id, { tags: [secret] });

  const answers: string[] = [];
  page.on('response', async (response) => {
    if (response.url().includes('/api/')) answers.push(await response.text().catch(() => ''));
  });
  const { user } = await Archive.open(page, request, base);
  await owner.archive.change(id, share([], [user.id]));
  await page.goto(`${base}/documents/${id}/details`);
  const hidden = chosen(page, 'Tags').filter({ hasText: /1\W* private tag/ });
  await expect(hidden).toBeVisible();
  const tags = page.getByRole('combobox', { name: 'Tags' });
  await tags.fill(`child ${own}`);
  await tags.press('Enter');
  await expect(chosen(page, 'Tags').filter({ hasText: `Parent ${own}` })).toBeVisible();
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  const sorted = async () =>
    (await owner.archive.read(id)).tags.sort((one: number, two: number) => one - two);
  expect(await sorted()).toEqual([secret, parent, child]);

  await hidden.getByRole('button', { name: 'Remove' }).click();
  const question = page.getByRole('alertdialog', { name: 'Remove what you cannot see?' });
  await question.getByRole('button', { name: 'Cancel' }).click();
  // The parent takes its child with it.
  await chosen(page, 'Tags')
    .filter({ hasText: `Parent ${own}` })
    .getByRole('button', { name: 'Remove' })
    .click();
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  expect(await sorted()).toEqual([secret]);
  await hidden.getByRole('button', { name: 'Remove' }).click();
  await question.getByRole('button', { name: 'Remove' }).click();
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  expect(await sorted()).toEqual([]);

  expect(answers.length).toBeGreaterThan(5);
  expect(answers.filter((answer) => answer.includes(`Secret ${own}`))).toEqual([]);
  expect(await page.content()).not.toContain(`Secret ${own}`);
  await owner.page.close();
});

test('a link to a document that the user may not see stays', async ({ page, request, browser }) => {
  const owner = await another(browser, request, fieldRights);
  const own = mark();
  const field = await owner.archive.create('custom_fields', {
    name: `Link ${own}`,
    data_type: 'documentlink',
  });
  const hidden = await owner.archive.import('hidden.txt', `Hidden ${own}\n`, { title: `Hidden ${own}` });
  const id = await owner.archive.import('shared.txt', `Shared ${own}\n`, { title: 'Shared' });
  await owner.archive.change(id, { custom_fields: [{ field, value: [hidden] }] });

  const archive = await Archive.open(page, request, base, fieldRights);
  await owner.archive.change(id, share([], [archive.user.id]));
  const mine = await archive.import('mine.txt', `Mine ${own}\n`, { title: `Mine ${own}` });
  await page.goto(`${base}/documents/${id}/details`);
  const links = chosen(page, `Link ${own}`);
  await expect(links).toHaveText([/1\W* document that is not available/]);
  await title(page).fill('Shared and changed');
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  const input = page.getByRole('combobox', { name: `Link ${own}` });
  await input.fill(own);
  await expect(page.getByRole('option')).toHaveText([`Mine ${own}`]);
  await page.getByRole('option').click();
  await page.keyboard.press('Escape');
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  const { title: name, custom_fields } = await owner.archive.read(id);
  expect(name).toBe('Shared and changed');
  expect(custom_fields[0].value.sort()).toEqual([hidden, mine].sort());
  await owner.page.close();
});

test('a document is shared to read, then to change, and the page offers only what the server allows', async ({
  page,
  request,
  browser,
}) => {
  const reader = await another(browser, request);
  const archive = await Archive.open(page, request, base, nameRights);
  const own = mark();
  const id = await archive.import('letter.txt', `Letter ${own}\n`, { title: `Letter ${own}` });
  await reader.page.goto(`${base}/documents/${id}/details`);
  await expect(title(reader.page)).toHaveCount(0);

  await page.goto(`${base}/documents/${id}/details`);
  const give = async (way: 'see' | 'change') => {
    await access(page).click();
    const users = dialog(page)
      .getByRole('group', { name: `Who may ${way} it` })
      .getByRole('combobox', { name: 'Users' });
    // All users of these tests have the first name Anna, so the list has their user names too.
    await users.fill(reader.archive.user.username);
    await users.press('Enter');
    await dialog(page).getByRole('button', { name: 'Save' }).click();
    await expect(dialog(page)).toHaveCount(0);
  };
  await give('see');
  await reader.page.goto(`${base}/documents/${id}/details`);
  await expect(title(reader.page)).toHaveAttribute('readonly');
  await expect(button(reader.page, 'Save')).toHaveCount(0);
  await give('change');
  await reader.page.reload();
  await title(reader.page).fill('Changed by the reader');
  await button(reader.page, 'Save').click();
  await expect(saved(reader.page)).toBeVisible();
  await expect(access(reader.page)).toHaveCount(0);
  await expect(button(reader.page, 'Delete this document')).toHaveCount(0);
  const shared = await archive.read(id);
  expect(shared.permissions.change.users).toEqual([reader.archive.user.id]);
  expect(shared.title).toBe('Changed by the reader');
  await reader.page.close();
});

test('a second session revokes and restores access while the editor keeps a draft', async ({
  page,
  request,
  browser,
}) => {
  test.slow();
  const owner = await another(browser, request, nameRights);
  try {
    const editor = await Archive.open(page, request, base);
    const id = await owner.archive.import('letter.txt', `Letter ${mark()}\n`, { title: 'First draft' });
    const viewers = [editor.user.id];
    await owner.archive.change(id, { owner: owner.archive.user.id, ...share(viewers, viewers) });
    await page.goto(`${base}/documents/${id}/details`);
    await title(page).fill('My draft across two sessions');
    await owner.archive.change(id, share([], []));
    const notice = page.getByRole('alert').filter({ hasText: 'This document was deleted' });
    // The periodic check must also work without a message to the former reader.
    await expect(notice).toBeVisible({ timeout: 35_000 });
    await expect(title(page)).toHaveValue('My draft across two sessions');
    await expect(title(page)).toHaveAttribute('readonly');
    await expect(button(page, 'Save')).toHaveCount(0);
    await expect(button(page, 'Download')).toHaveCount(0);
    await owner.archive.change(id, share(viewers, viewers));
    await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
    await expect(notice).toHaveCount(0, { timeout: 35_000 });
    await title(page).press('ControlOrMeta+s');
    await expect(saved(page)).toBeVisible();
    expect((await owner.archive.read(id)).title).toBe('My draft across two sessions');
  } finally {
    await owner.page.close();
  }
});

test('who may not see the users keeps the shared access of an own document', async ({
  page,
  request,
  browser,
}) => {
  const other = await another(browser, request);
  const archive = await Archive.open(page, request, base);
  const id = await archive.import('own.txt', `Own ${mark()}\n`, { title: 'Own' });
  await archive.change(id, share([other.archive.user.id], [other.archive.user.id]));
  const before = (await archive.read(id)).permissions;
  await page.goto(`${base}/documents/${id}/details`);
  await title(page).fill('Own and changed');
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  await access(page).click();
  await expect(dialog(page)).toContainText('You may not see the lists of users and groups.');
  await expect(dialog(page).getByText(/1\W* unknown user/)).toHaveCount(2);
  await dialog(page)
    .getByRole('button', { name: /^Empty the field: \W*Owner/ })
    .click();
  await dialog(page).getByRole('button', { name: 'Save' }).click();
  await expect(dialog(page)).toHaveCount(0);
  expect(await archive.read(id)).toMatchObject({
    title: 'Own and changed',
    owner: null,
    permissions: before,
  });
  // Everybody can see it now, and other tests begin with an empty list.
  await archive.change(id, { owner: archive.user.id });
  await other.page.close();
});

test('who gives the own document away reads that first, and the page closes when the access is gone', async ({
  page,
  request,
  browser,
}) => {
  const other = await another(browser, request);
  const archive = await Archive.open(page, request, base, nameRights);
  const own = mark();
  const [given, kept] = [
    await archive.import('given.txt', `Given ${own}\n`, { title: 'Given' }),
    await archive.import('kept.txt', `Kept ${own}\n`, { title: 'Kept' }),
  ];
  const giveAway = async (id: number) => {
    await page.goto(`${base}/documents/${id}/details`);
    await access(page).click();
    await expect(dialog(page).getByText('you may lose your own access')).toHaveCount(0);
    const owner = dialog(page).getByRole('combobox', { name: 'Owner' });
    await owner.fill(other.archive.user.username);
    await owner.press('Enter');
    await expect(dialog(page).getByText('you may lose your own access')).toBeVisible();
  };

  await giveAway(kept);
  const changers = dialog(page)
    .getByRole('group', { name: 'Who may change it' })
    .getByRole('combobox', { name: 'Users' });
  await changers.fill(archive.user.username);
  await changers.press('Enter');
  await dialog(page).getByRole('button', { name: 'Save' }).click();
  await expect(page.getByText(/^Access saved: \W*Kept/)).toBeVisible();
  await expect(dialog(page)).toHaveCount(0);
  await expect(access(page)).toHaveCount(0);
  await title(page).fill('Kept and changed');
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();

  await giveAway(given);
  await dialog(page).getByRole('button', { name: 'Save' }).click();
  await expect(page.getByText('Saved. You cannot see this document anymore.')).toBeVisible();
  await expect(page).toHaveURL(/\/documents$/);
  await expect(cards(page)).toHaveCount(1);
  await expect(cards(page)).toContainText('Kept and changed');
  await page.goto(`${base}/documents/${given}/details`);
  await expect(page.getByRole('heading', { name: 'Nothing is here' })).toBeVisible();
  expect((await other.archive.read(given)).owner).toBe(other.archive.user.id);
  await other.page.close();
});

test('entries that are not saved never go away with the document without a clear answer', async ({
  page,
  request,
  browser,
}) => {
  test.slow();
  const other = await another(browser, request);
  const archive = await Archive.open(page, request, base, [...nameRights, 'delete_document']);
  const own = mark();
  const question = dialog(page).getByRole('alert').filter({ hasText: 'other entries that are not saved' });
  const noAccess = page.getByText('Saved. You cannot see this document anymore.');
  const begin = async (name: string) => {
    const id = await archive.import(`${name}.txt`, `${name} ${own}\n`, { title: name });
    await page.goto(`${base}/documents/${id}/details`);
    await title(page).fill(`${name} and changed`);
    return id;
  };
  const giveAway = async () => {
    await access(page).click();
    const owner = dialog(page).getByRole('combobox', { name: 'Owner' });
    await owner.fill(other.archive.user.username);
    await owner.press('Enter');
    await dialog(page).getByRole('button', { name: 'Save', exact: true }).click();
    await expect(question).toBeVisible();
  };
  const state = async (id: number) => {
    const { title, owner } = await other.archive.read(id);
    return { title, owner };
  };
  const owner = other.archive.user.id;

  const first = await begin('First');
  await giveAway();
  expect((await archive.read(first)).owner).toBe(archive.user.id);
  await question.getByRole('button', { name: 'Save the entries first' }).click();
  await expect(noAccess).toBeVisible();
  await expect(page).toHaveURL(/\/documents$/);
  expect(await state(first)).toEqual({ title: 'First and changed', owner });

  const second = await begin('Second');
  await giveAway();
  await question.getByRole('button', { name: 'Go on and lose the entries' }).click();
  await expect(noAccess).toBeVisible();
  await expect(page).toHaveURL(/\/documents$/);
  expect(await state(second)).toEqual({ title: 'Second', owner });

  // An administrator takes the document away. Nobody has asked this user.
  const third = await begin('Third');
  const taken = await request.patch(`${base}/api/documents/${third}/`, { headers: ofAdmin, data: { owner } });
  expect(taken.status()).toBe(200);
  await button(page, 'Save').click();
  await expect(page.getByRole('alert').first()).toBeVisible();
  await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange', { bubbles: true })));
  await expect(page.getByText(/Your entries are still on this page/)).toBeVisible();
  await expect(title(page)).toHaveValue('Third and changed');
  expect(await state(third)).toEqual({ title: 'Third', owner });
  await other.page.close();
});

test('a private tag above a visible one comes back with "keep", and the page does not call the other one new', async ({
  page,
  request,
  browser,
}) => {
  const owner = await another(browser, request);
  const own = mark();
  const top = await owner.archive.createTag(`Top ${own}`);
  const secret = await owner.archive.create('tags', {
    name: `Secret ${own}`,
    owner: owner.archive.user.id,
    parent: top,
  });
  const bird = await owner.archive.create('tags', { name: `Bird ${own}`, owner: null, parent: secret });
  const id = await owner.archive.import('bird.txt', `Bird ${own}\n`, { title: `Bird ${own}` });
  await owner.archive.change(id, { tags: [bird] });
  const { user } = await Archive.open(page, request, base);
  await owner.archive.change(id, share([], [user.id]));
  const sorted = async () =>
    (await owner.archive.read(id)).tags.sort((one: number, two: number) => one - two);
  expect(await sorted()).toEqual([top, secret, bird]);

  await page.goto(`${base}/documents/${id}/details`);
  const hidden = chosen(page, 'Tags').filter({ hasText: /2\W* private tags/ });
  const remove = async () => {
    await hidden.getByRole('button', { name: 'Remove' }).click();
    const asked = page.getByRole('alertdialog', { name: 'Remove what you cannot see?' });
    await asked.getByRole('button', { name: 'Remove' }).click();
  };
  const question = page.getByRole('group', { name: new RegExp(`^\\W*Bird ${own}\\W* belongs to`) });
  await remove();
  await expect(question).toContainText(/1\W* private tag\W*, which you have removed/);
  await question.getByRole('button', { name: 'Keep all of them' }).click();
  await expect(hidden).toBeVisible();
  await expect(button(page, 'Save')).toBeDisabled();

  await remove();
  await question.getByRole('button', { name: 'Remove all of them' }).click();
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  expect(await sorted()).toEqual([]);
  expect(await page.content()).not.toContain(`Secret ${own}`);
  await owner.page.close();
});

test('tags that the server keeps, and tags that come while the user edits, are never a silent surprise', async ({
  page,
  request,
  browser,
}) => {
  test.slow();
  const ben = await another(browser, request);
  const own = mark();
  const tag = (name: string, more: object = {}) =>
    ben.archive.create('tags', { name: `${name} ${own}`, owner: null, ...more });
  const [parent, single, moved] = [await tag('Parent'), await tag('Single'), await tag('Moved')];
  const secret = await tag('Secret', { owner: ben.archive.user.id, parent });
  const id = await ben.archive.import('tags.txt', `Tags ${own}\n`, { title: `Tags ${own}` });
  const { user } = await Archive.open(page, request, base);
  await ben.archive.change(id, { ...share([], [user.id]), tags: [secret, single] });

  const chip = (name: string) => chosen(page, 'Tags').filter({ hasText: `${name} ${own}` });
  const remove = (name: string) => chip(name).getByRole('button', { name: 'Remove' }).click();
  const save = async () => {
    await button(page, 'Save').click();
    await expect(saved(page)).toBeVisible();
  };
  const sorted = async () => (await ben.archive.read(id)).tags.sort((one: number, two: number) => one - two);
  await page.goto(`${base}/documents/${id}/details`);
  await remove('Parent');
  await expect(chip('Parent')).toHaveCount(0);
  await save();
  const stays = page.getByText(/^\W*Parent \w+\W* stays, because a tag that you cannot see belongs to it\.$/);
  await expect(stays).toBeVisible();
  await expect(chip('Parent')).toBeVisible();
  expect(await sorted()).toEqual([parent, single, secret]);
  expect(await page.content()).not.toContain(`Secret ${own}`);

  // The private tag is gone, and another one comes that this page has never heard of.
  await ben.archive.change(id, { tags: [parent, single] });
  await page.reload();
  await remove('Parent');
  const child = await tag('Child', { parent });
  await ben.archive.change(id, { tags: [parent, single, child] });
  await button(page, 'Save').click();
  const question = page.getByRole('group', { name: /^New in the meantime/ });
  await expect(question).toBeFocused();
  await expect(question).toContainText(new RegExp(`Child ${own}.*belongs to.*Parent ${own}`));
  expect(await sorted()).toEqual([parent, single, child]);
  await question.getByRole('button', { name: 'Keep all of them' }).click();
  await expect(chip('Parent')).toBeVisible();
  await remove('Parent');
  await save();
  expect(await sorted()).toEqual([single]);

  // The page knows both tags, but not that one of them belongs to the other one now.
  const left = page.getByRole('group', {
    name: new RegExp(`^New in the meantime: \\W*Moved ${own}\\W* belongs to`),
  });
  const place = async (tag: number, parent: number | null) => {
    const answer = await request.patch(`${base}/api/tags/${tag}/`, { headers: ofAdmin, data: { parent } });
    expect(answer.status()).toBe(200);
  };
  for (const pause of [0, 300, 3000]) {
    // Reload keeps a draft. Finish the previous conflict before making another one.
    if (pause > 0) {
      await left.getByRole('button', { name: 'Keep all of them' }).click();
      await expect(chip('Parent')).toBeVisible();
    }
    await place(moved, null);
    await ben.archive.change(id, { tags: [parent, single, moved] });
    await page.reload();
    await expect(chip('Moved')).toBeVisible();
    const asked = page.waitForResponse(/\/api\/tags\//);
    await remove('Parent');
    await asked;
    await place(moved, parent);
    await page.waitForTimeout(pause);
    await button(page, 'Save').click();
    await expect(left).toBeFocused();
    await expect(left).toContainText(`Parent ${own}`);
    expect(await sorted()).toEqual([parent, single, moved]);
  }
  await left.getByRole('button', { name: 'Remove all of them' }).click();
  await save();
  await expect(chip('Moved')).toHaveCount(0);
  await expect(page.getByText(/^Removed together/)).toHaveCount(0);
  expect(await sorted()).toEqual([single]);
  await ben.page.close();
});

/** How the page hears of a change of somebody else before the save, if it hears of it at all. */
const ways = [
  { name: 'at the same moment', pause: 0, isLive: true },
  { name: '300 ms before the save', pause: 300, isLive: true },
  { name: '3 seconds before the save', pause: 3000, isLive: true },
  { name: 'without the live connection', pause: 0, isLive: false },
  { name: 'without the live connection, but loaded again', pause: 3000, isLive: false },
];

/** Without the live connection, the page loads the document every 30 seconds, and when its window is used again. */
async function hear(page: Page, { pause, isLive }: (typeof ways)[number]) {
  if (!isLive && pause) await page.evaluate(() => window.dispatchEvent(new Event('visibilitychange')));
  await page.waitForTimeout(pause);
}

for (const way of ways)
  test(`a tag that comes ${way.name} does not go away without a question`, async ({
    page,
    request,
    browser,
  }) => {
    test.slow();
    const ben = await another(browser, request);
    const own = mark();
    const tag = (name: string, more: object = {}) =>
      ben.archive.create('tags', { name: `${name} ${own}`, owner: null, ...more });
    const [parent, single] = [await tag('Parent'), await tag('Single')];
    const id = await ben.archive.import('tags.txt', `Tags ${own}\n`, { title: `Tags ${own}` });
    const { user } = await Archive.open(page, request, base);
    await ben.archive.change(id, { ...share([], [user.id]), tags: [parent, single] });
    const sent: unknown[] = [];
    page.on('request', (one) => {
      if (one.method() === 'PATCH') sent.push(one.postDataJSON());
    });
    if (!way.isLive) await page.routeWebSocket(/\/ws\/status\/(?:\?imports=1)?$/, (socket) => socket.close());
    const chip = (name: string) => chosen(page, 'Tags').filter({ hasText: `${name} ${own}` });
    const remove = (name: string) => chip(name).getByRole('button', { name: 'Remove' }).click();
    const sorted = async () =>
      (await ben.archive.read(id)).tags.sort((one: number, two: number) => one - two);
    const question = page.getByRole('group', { name: /^New in the meantime/ });

    await page.goto(`${base}/documents/${id}/details`);
    await remove('Parent');
    const child = await tag('Child', { parent });
    await ben.archive.change(id, { tags: [parent, single, child] });
    await hear(page, way);
    if (way.pause === 3000) {
      // Everybody may see the new tag, so it has its name. The question is there before the save.
      await expect(chip('Child')).toBeVisible();
      await expect(question).toBeVisible();
    }
    await button(page, 'Save').click();
    await expect(question).toBeFocused();
    await expect(question).toContainText(new RegExp(`Child ${own}.*belongs to.*Parent ${own}`));
    await expect(page.getByText(/private tag/)).toHaveCount(0);
    expect(sent).toEqual([]);
    await question.getByRole('button', { name: 'Keep all of them' }).click();
    await expect(chip('Parent')).toBeVisible();
    expect(await sorted()).toEqual([parent, single, child]);

    // The other answer, with one more tag.
    await remove('Parent');
    const last = await tag('Last', { parent });
    await ben.archive.change(id, { tags: [parent, single, child, last] });
    await hear(page, way);
    await button(page, 'Save').click();
    await expect(question).toBeFocused();
    expect(sent).toEqual([]);
    await question.getByRole('button', { name: 'Remove all of them' }).click();
    await button(page, 'Save').click();
    await expect(saved(page)).toBeVisible();
    expect(await sorted()).toEqual([single]);
    await expect(page.getByText(/^Removed together/)).toHaveCount(0);

    // A tag that the user may not see does not go away. The server keeps the ones above it too.
    await ben.archive.change(id, { tags: [parent, single] });
    await page.reload();
    await remove('Parent');
    const secret = await tag('Secret', { owner: ben.archive.user.id, parent });
    await ben.archive.change(id, { tags: [parent, single, secret] });
    await hear(page, way);
    await button(page, 'Save').click();
    await expect(saved(page)).toBeVisible();
    await expect(
      page.getByText(/^\W*Parent \w+\W* stays, because a tag that you cannot see belongs to it\.$/),
    ).toBeVisible();
    expect(await sorted()).toEqual([parent, single, secret]);
    expect(await page.content()).not.toContain(`Secret ${own}`);
    await ben.page.close();
  });

for (const way of ways.filter(({ pause }) => pause !== 300))
  test(`two people change the same fields, and one hears it ${way.name}: the page asks`, async ({
    page,
    request,
    browser,
  }) => {
    test.slow();
    const rights = [...nameRights, 'view_customfield'];
    const ben = await another(browser, request, rights);
    const own = mark();
    const named = (kind: 'correspondents' | 'document_types' | 'tags', name: string) =>
      ben.archive.create(kind, { name: `${name} ${own}`, owner: null });
    const made = await request.post(`${base}/api/custom_fields/`, {
      headers: ofAdmin,
      data: { name: `Note ${own}`, data_type: 'string' },
    });
    const { id: field } = await made.json();
    const id = await ben.archive.import('fields.txt', `Fields ${own}\n`, { title: `First ${own}` });
    const { user } = await Archive.open(page, request, base, rights);
    const number = Number.parseInt(own.slice(0, 6), 16) + 1;
    await ben.archive.change(id, {
      ...share([], [user.id]),
      correspondent: await named('correspondents', 'Bank'),
      document_type: await named('document_types', 'Bill'),
      created: '2020-01-01',
      archive_serial_number: number,
      custom_fields: [{ field, value: 'first' }],
    });
    const sent: unknown[] = [];
    page.on('request', (one) => {
      if (one.method() === 'PATCH') sent.push(one.postDataJSON());
    });
    if (!way.isLive) await page.routeWebSocket(/\/ws\/status\/(?:\?imports=1)?$/, (socket) => socket.close());
    await page.goto(`${base}/documents/${id}/details`);
    const mine = {
      Title: 'Mine',
      Date: '05/06/2019',
      'Archive serial number': String(number + 1),
      [`Note ${own}`]: 'mine',
    };
    for (const [name, value] of Object.entries(mine))
      await page.getByRole('textbox', { name, exact: true }).fill(value);
    const emptied = ['Correspondent', 'Document type'];
    for (const name of emptied) {
      const choice = page.getByRole('combobox', { name, exact: true });
      await choice.fill('');
      await choice.press('Tab');
    }

    // All of these names are newer than the page.
    const theirs = {
      title: 'Theirs',
      created: '2021-02-03',
      archive_serial_number: number + 2,
      correspondent: await named('correspondents', 'Shop'),
      document_type: await named('document_types', 'Letter'),
      custom_fields: [{ field, value: 'theirs' }],
      // The user does not touch this one.
      tags: [await named('tags', 'Fresh')],
    };
    await ben.archive.change(id, theirs);
    await hear(page, way);
    await button(page, 'Save').click();
    const stops = page.getByRole('alert').filter({ hasText: 'Nothing was saved. Decide first what to keep' });
    for (const name of [...Object.keys(mine), ...emptied]) await expect(stops).toContainText(name);
    await expect(stops).not.toContainText('Tags');
    await expect(chosen(page, 'Tags').filter({ hasText: `Fresh ${own}` })).toBeVisible();
    const question = (words: string) =>
      page.getByRole('group').filter({ hasText: new RegExp(`^Somebody else has saved: \\W*${words}`) });
    for (const name of ['Shop', 'Letter']) await expect(question(`${name} ${own}`)).toBeVisible();
    await expect(page.getByText(/private/i)).toHaveCount(0);
    expect(sent).toEqual([]);
    expect(await ben.archive.read(id)).toMatchObject(theirs);

    for (const words of ['Theirs', 'theirs'])
      await question(words).getByRole('button', { name: 'Keep my entry' }).click();
    const others = page.getByRole('group').filter({ hasText: /^Somebody else has saved/ });
    await expect(others).toHaveCount(4);
    while (await others.count()) await others.first().getByRole('button', { name: 'Use this' }).click();
    await button(page, 'Save').click();
    await expect(saved(page)).toBeVisible();
    const kept = { title: 'Mine', custom_fields: [{ field, value: 'mine' }] };
    expect(await ben.archive.read(id)).toMatchObject({ ...theirs, ...kept });
    expect(sent).toEqual([kept]);
    await ben.page.close();
  });

test('a new tag has the access of the settings, and a new document does not', async ({
  page,
  request,
  browser,
}) => {
  const ben = await another(browser, request);
  const own = mark();
  const archive = await Archive.open(page, request, base, nameRights);
  const id = await archive.import('first.txt', `First ${own}\n`, { title: 'First' });

  await page.goto(`${base}/settings/permissions`);
  const viewers = page.getByRole('group', { name: 'Who may see it' });
  await viewers.getByRole('combobox', { name: 'Users' }).fill(ben.archive.user.username);
  await page.keyboard.press('Enter');
  await expect(viewers.getByRole('row')).toHaveCount(1);
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();

  await page.goto(`${base}/documents/${id}/details`);
  await button(page, 'New tag').click();
  const creation = page.getByRole('dialog', { name: 'New tag' });
  await creation.getByRole('textbox', { name: 'Name' }).fill(`Tag ${own}`);
  await button(page, 'Create').click();
  await expect(chosen(page, 'Tags')).toContainText(`Tag ${own}`);
  const list = await ben.archive.list('tags', `name__iexact=Tag ${own}`);
  expect(list).toMatchObject([{ owner: archive.user.id, user_can_change: false }]);

  const file = { name: 'second.txt', mimeType: 'text/plain', buffer: Buffer.from(`Second ${own}\n`) };
  await page.locator('input[type=file]').setInputFiles(file);
  const link = page.getByRole('region', { name: 'Import status' }).getByRole('link');
  await expect(link).toBeVisible({ timeout: 60_000 });
  const second = Number(/\/documents\/(\d+)\//.exec((await link.getAttribute('href')) ?? '')?.[1]);
  const nobody = { users: [], groups: [] };
  expect(await archive.read(second)).toMatchObject({
    owner: archive.user.id,
    permissions: { view: nobody, change: nobody },
  });
  expect(await ben.archive.list('documents', `id__in=${second}`)).toEqual([]);
  await ben.page.close();
});

test('an entry in a deleted field stays to copy, the rest is saved, and a lost answer is no failure', async ({
  page,
  request,
}) => {
  const archive = await Archive.open(page, request, base, [...fieldRights, 'delete_customfield']);
  const own = mark();
  const field = async (name: string) => {
    const id = await archive.create('custom_fields', { name: `${name} ${own}`, data_type: 'string' });
    return { id, name: `${name} ${own}`, input: page.getByRole('textbox', { name: `${name} ${own}` }) };
  };
  const [old, added, kept] = [await field('Old'), await field('Added'), await field('Kept')];
  const id = await archive.import('fields.txt', `Fields ${own}\n`, { title: 'Fields' });
  await archive.change(id, { custom_fields: [old, kept].map(({ id }) => ({ field: id, value: 'before' })) });
  await page.goto(`${base}/documents/${id}/details`);
  await button(page, 'Add a field').click();
  const search = page.getByRole('searchbox', { name: /^Search in/ });
  await search.fill(added.name);
  await expect(page.getByRole('option')).toHaveCount(1);
  await search.press('Enter');
  await page.keyboard.press('Escape');
  for (const { input } of [old, added, kept]) await input.fill('mine');
  for (const { id } of [old, added]) {
    const answer = await request.delete(`${base}/api/custom_fields/${id}/`, { headers: ofAdmin });
    expect(answer.status()).toBe(204);
  }
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  expect((await archive.read(id)).custom_fields).toEqual([{ field: kept.id, value: 'mine' }]);
  await expect(page.getByText(/^These custom fields were deleted: /)).toBeVisible();
  for (const { input } of [old, added]) {
    await expect(input).toHaveValue('mine');
    await expect(input).toHaveAttribute('readonly');
  }

  const document = new RegExp(`/api/documents/${id}/\\?`);
  await page.route(document, async (route) => {
    if (route.request().method() !== 'PATCH') return route.fallback();
    await route.fetch();
    await route.abort();
  });
  await title(page).fill(`Arrived ${own}`);
  await button(page, 'Save').click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(`Arrived ${own}`);
  await expect(saved(page)).toBeVisible();
  await expect(page.getByText(/nobody knows yet/)).toHaveCount(0);
  expect((await archive.read(id)).title).toBe(`Arrived ${own}`);
});

test('a right that goes away while the user is signed in gives a message, and its button goes', async ({
  page,
  request,
}) => {
  const archive = await Archive.open(page, request, base);
  const id = await archive.import('right.txt', `Right ${mark()}\n`, { title: 'Right' });
  await page.goto(`${base}/documents/${id}/details`);
  await expect(button(page, 'Delete this document')).toBeVisible();
  await changeRights(request, archive.user.id, ['view_uisettings', 'view_document', 'view_tag']);
  await button(page, 'Delete this document').click();
  const question = page.getByRole('alertdialog', { name: 'Delete this document?' });
  await question.getByRole('button', { name: 'Move to the trash' }).click();
  await expect(question.getByRole('alert')).toContainText(/right/);
  await question.getByRole('button', { name: 'Cancel' }).click();
  await expect(button(page, 'Delete this document')).toHaveCount(0);
  await expect(button(page, 'Save')).toHaveCount(0);
  await expect(title(page)).toHaveAttribute('readonly');
  expect((await archive.read(id)).title).toBe('Right');
});

test('the custom field menu shows the same documents as the API and saves the relative day', async ({
  page,
  request,
}) => {
  test.slow();
  await page.setViewportSize({ width: 1550, height: 950 });
  const archive = await Archive.open(page, request, base, [
    ...fieldRights,
    'view_savedview',
    'add_savedview',
    'change_savedview',
  ]);
  const own = mark();
  const amount = await archive.create('custom_fields', { name: `Total ${own}`, data_type: 'monetary' });
  const paid = await archive.create('custom_fields', { name: `Paid ${own}`, data_type: 'boolean' });
  const day = await archive.create('custom_fields', { name: `Due ${own}`, data_type: 'date' });
  const ids: number[] = [];
  for (const [index, price] of ['EUR12.50', 'EUR4.50', 'EUR13.00'].entries()) {
    const id = await archive.import('bill.txt', `Invoice ${index} ${own}\n`, { title: `Invoice ${index}` });
    ids.push(id);
    const date = new Date(Date.now() - index * 24 * 86400000).toISOString().slice(0, 10);
    await archive.change(id, {
      custom_fields: [
        { field: amount, value: price },
        { field: paid, value: index !== 2 },
        { field: day, value: date },
      ],
    });
  }
  await page.reload();
  const panel = page.getByRole('dialog', { name: 'Custom fields' });
  const open = () => button(page.getByRole('region', { name: 'Filters' }), 'Custom fields').click();
  const choose = async (current: string, next: string) => {
    await panel
      .getByRole('button', { name: new RegExp(current) })
      .first()
      .click();
    await page.getByRole('option', { name: next, exact: true }).click();
  };
  const same = async (parts: unknown[], matches: number[]) => {
    const query = JSON.stringify(parts);
    await expect.poll(() => new URL(page.url()).searchParams.get('custom_field_query')).toBe(query);
    const asked = await archive.list(
      'documents',
      new URLSearchParams({ custom_field_query: query }).toString(),
    );
    expect(asked.map((item: { id: number }) => item.id).sort()).toEqual([...matches].sort());
    await expect
      .poll(() =>
        cards(page).evaluateAll((items) =>
          items.map((item) => Number(item.getAttribute('data-document'))).sort(),
        ),
      )
      .toEqual([...matches].sort());
  };
  await open();
  await choose('Choose a field', `Total ${own}`);
  await same(['OR', [[amount, 'exists', true]]], ids);
  await choose('Has the field', 'At least');
  await panel.getByRole('textbox', { name: `Total ${own}` }).fill('10');
  await button(panel, 'Add a condition').click();
  await choose('Choose a field', `Paid ${own}`);
  await choose('Has the field', 'Equals');
  await choose('Choose a value', 'Yes');
  await choose('Any condition', 'All conditions');
  await same(
    [
      'AND',
      [
        [amount, 'gte', '10.00'],
        [paid, 'exact', true],
      ],
    ],
    ids.slice(0, 1),
  );
  expect(await violations(page)).toEqual([]);
  await page.keyboard.press('Escape');
  const inside = ['OR', [[day, 'gte', '30 days ago']]];
  const query = JSON.stringify(['AND', [inside]]);
  await page.goto(`${base}/documents?${new URLSearchParams({ custom_field_query: query })}`);
  await open();
  await choose('All conditions', 'Not');
  await same(['NOT', inside], ids.slice(2));
  await choose('Not', 'All conditions');
  await same(['AND', [inside]], ids.slice(0, 2));
  await page.keyboard.press('Escape');
  await page
    .getByRole('main')
    .getByRole('button', { name: /^Saved views/ })
    .click();
  await page.getByRole('menuitem', { name: /^Save as a new view/ }).click();
  const dialog = page.getByRole('dialog', { name: 'Save the list as a view' });
  await dialog.getByRole('textbox', { name: 'Name' }).fill('Recent bills');
  await button(dialog, 'Save').click();
  await expect(dialog).toHaveCount(0);
  const [view] = await archive.list('saved_views', '');
  expect(view.filter_rules).toMatchObject([{ rule_type: 42, value: query }]);
  await page.goto(`${base}/view/${view.id}`);
  await expect(cards(page)).toHaveCount(2);
});
