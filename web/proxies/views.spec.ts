import { randomBytes } from 'node:crypto';
import { expect, type Page, test } from '@playwright/test';
import { filtersFrom } from '../src/documents/list-address.ts';
import { type Rule, readRules } from '../src/views/rules.ts';
import { Archive, button, cards } from './archive.ts';
import { headersOf } from './users.ts';

/** Saved views with the real server. The tests of `e2e` have the details of the page. */
const base = 'http://localhost:9480';
const more = ['view', 'add', 'change', 'delete'].map((action) => `${action}_savedview`);
const rule = (rule_type: number, value: string | null): Rule => ({ rule_type, value });
const mark = (page: Page) => page.getByRole('main').getByText('Changed', { exact: true });
const views = (page: Page) => page.getByRole('main').getByRole('button', { name: /^Saved views/ });
const dialog = (page: Page) => page.getByRole('dialog', { name: 'Save the list as a view' });
const titles = (page: Page) =>
  cards(page).evaluateAll((all) => all.map((one) => Number(one.dataset.document)));

async function choose(page: Page, name: string | RegExp): Promise<void> {
  await views(page).click();
  await page.getByRole('menuitem', { name }).click();
}

test('a list becomes a view, opens from the sidebar, and changes only when the user saves it', async ({
  page,
  request,
}) => {
  const archive = await Archive.open(page, request, base, more);
  const own = randomBytes(4).toString('hex');
  const tag = await archive.createTag(`Taxes ${own}`);
  const other = await archive.createTag(`House ${own}`);
  const one = await archive.import('one.txt', `One ${own}\n`, { title: 'B one' });
  const two = await archive.import('two.txt', `Two ${own}\n`, { title: 'A two' });
  await archive.import('three.txt', `Three ${own}\n`, { title: 'C three' });
  await archive.change(one, { tags: [tag] });
  await archive.change(two, { tags: [tag, other] });
  await page.goto(`${base}/documents?tags__id__all=${tag}&sort=title`);
  await expect(cards(page)).toHaveCount(2);
  await choose(page, /^Save as a new view/);
  await expect(dialog(page).getByRole('textbox', { name: 'Name' })).toHaveValue(`Taxes ${own}`);
  await dialog(page).getByRole('checkbox', { name: 'Show it in the sidebar' }).press('Space');
  await dialog(page).getByRole('button', { name: 'Save', exact: true }).click();
  await expect(dialog(page)).toHaveCount(0);
  await page
    .getByRole('navigation', { name: 'Main navigation' })
    .getByRole('link', { name: `Taxes ${own}` })
    .click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(`Taxes ${own}`);
  await expect.poll(() => titles(page)).toEqual([two, one]);
  const [view] = await archive.list('saved_views', '');
  expect(view).toMatchObject({
    filter_rules: [rule(6, String(tag))],
    sort_field: 'title',
    owner: archive.user.id,
  });

  // The same name once more is refused, and the entries stay.
  await choose(page, /^Save as a new view/);
  await dialog(page).getByRole('button', { name: 'Save', exact: true }).click();
  await expect(dialog(page).getByRole('textbox', { name: 'Name' })).toHaveAccessibleDescription(
    /exists already/,
  );
  await dialog(page).getByRole('button', { name: 'Cancel' }).click();

  await page.getByRole('radio', { name: 'Table' }).click();
  await expect(mark(page)).toBeVisible();
  await page.reload();
  await expect(mark(page)).toBeVisible();
  await page.getByRole('link', { name: /, to the dashboard$/ }).click();
  await button(page, 'Save and leave').click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Dashboard');
  const [saved] = await archive.list('saved_views', '');
  expect(saved).toMatchObject({
    filter_rules: view.filter_rules,
    sort_field: 'title',
    display_mode: 'table',
  });

  // Without the tag, the rule stays and finds nothing. The user decides what happens with it.
  const headers = headersOf(archive.user);
  expect((await request.delete(`${base}/api/tags/${tag}/`, { headers })).status()).toBe(204);
  await page.goto(`${base}/view/${view.id}`);
  await expect(page.getByText('names a tag that was deleted or that you may not see')).toBeVisible();
  await expect(cards(page)).toHaveCount(0);
  await page.getByRole('button', { name: /^Remove it from the filter/ }).click();
  await expect(cards(page)).toHaveCount(3);
  await choose(page, 'Save the view');
  await expect(mark(page)).toHaveCount(0);
  expect((await archive.list('saved_views', ''))[0].filter_rules).toEqual([]);

  expect((await request.delete(`${base}/api/saved_views/${view.id}/`, { headers })).status()).toBe(204);
  await page.goto(`${base}/view/${view.id}`);
  await expect(page).toHaveURL(/\/404$/);
});

test('a shared view stays as it is, and the list of the other user becomes an own view', async ({
  page,
  request,
  browser,
}) => {
  const otherPage = await browser.newPage();
  const bert = await Archive.open(otherPage, request, base, more);
  await otherPage.close();
  const archive = await Archive.open(page, request, base, more);
  const own = randomBytes(4).toString('hex');
  const id = await bert.create('saved_views', {
    name: `Shared ${own}`,
    // The tag is hidden and the similarity rule has an invalid document ID.
    filter_rules: [rule(18, 'true'), rule(17, String(await bert.createTag(`Secret ${own}`))), rule(21, 'x')],
    set_permissions: { view: { users: [archive.user.id], groups: [] }, change: { users: [], groups: [] } },
  });
  await archive.import('one.txt', `One ${own}\n`);
  await page.goto(`${base}/view/${id}`);
  await expect(cards(page)).toHaveCount(1);
  await expect(page.getByText('cannot use one rule of this view yet')).toBeVisible();
  await expect(page.getByText('names a tag that was deleted or that you may not see')).toBeVisible();
  await page.getByRole('radio', { name: 'Large cards' }).click();
  await expect(page.getByText('You may not change this view.')).toBeVisible();
  await choose(page, /^Save as a new view/);
  await dialog(page).getByRole('textbox', { name: 'Name' }).fill(`Mine ${own}`);
  await dialog(page).getByRole('button', { name: 'Save', exact: true }).click();
  await expect(dialog(page)).toHaveCount(0);
  const [shared] = await bert.list('saved_views', '');
  expect(shared.display_mode).toBeNull();
  const mine = (await archive.list('saved_views', '')).find(
    ({ name }: { name: string }) => name === `Mine ${own}`,
  );
  expect(mine).toMatchObject({
    filter_rules: shared.filter_rules,
    display_mode: 'largeCards',
    owner: archive.user.id,
  });
});

test('a view with an older and a newer rule for one day shows the same documents after a save', async ({
  page,
  request,
}) => {
  const archive = await Archive.open(page, request, base, more);
  const own = randomBytes(4).toString('hex');
  for (const [name, created] of [
    ['march', '2024-03-15'],
    ['june', '2024-06-15'],
  ] as const) {
    const id = await archive.import(`${name}-${own}.txt`, `${name} ${own}`);
    await archive.change(id, { title: `${name} ${own}`, created });
  }
  const filter_rules = [
    { rule_type: 9, value: '2024-05-02' },
    { rule_type: 44, value: '2024-02-29' },
  ];
  const id = await archive.create('saved_views', { name: `Since May ${own}`, filter_rules });
  await page.goto(`${base}/view/${id}`);
  await expect(cards(page)).toHaveText([new RegExp(`june ${own}`)]);
  await page.getByRole('radio', { name: 'Table' }).click();
  await expect(mark(page)).toBeVisible();
  await choose(page, 'Save the view');
  await expect(mark(page)).toHaveCount(0);
  await page.reload();
  await expect(cards(page)).toHaveText([new RegExp(`june ${own}`)]);
  const [view] = await archive.list('saved_views', 'page_size=50');
  expect(view.filter_rules).toEqual(filter_rules.map((one) => expect.objectContaining(one)));
});

test('the server takes the filter of each kind of rule, and finds the right days', async ({
  page,
  request,
}) => {
  const archive = await Archive.open(page, request, base, more);
  const id = await archive.import('one.txt', 'A letter from May\n');
  await archive.change(id, { created: '2024-05-01' });
  const count = async (...rules: Rule[]) => {
    const { filters, unusable } = readRules(rules);
    expect(unusable, JSON.stringify(rules)).toEqual([]);
    const query = new URLSearchParams(filters);
    // What the page would send for this address.
    expect(filtersFrom(query)).toEqual(filters);
    const answer = await request.get(`${base}/api/documents/?${query}`, { headers: headersOf(archive.user) });
    expect(answer.status(), `${query}`).toBe(200);
    return (await answer.json()).count;
  };
  const texts = [0, 1, 19, 20, 36, 47, 48, 49];
  const days = [8, 9, 13, 14, 15, 16, 43, 44, 45, 46];
  const answers = [5, 7, 18, 34, 41, 50];
  /** #208 and #190 */
  const waiting = [21, 42];
  for (let type = 0; type <= 50; type += 1) {
    if (waiting.includes(type)) continue;
    if (answers.includes(type)) for (const value of ['true', 'false', '1']) await count(rule(type, value));
    else await count(rule(type, texts.includes(type) ? 'letter' : days.includes(type) ? '2024-05-01' : '3'));
  }
  for (const type of [3, 4, 25]) {
    expect(await count(rule(type, null))).toBe(1);
    expect(await count(rule(type, '-1'))).toBe(0);
  }
  // "Before" and "after" leave the day out. "Up to" and "from" have it.
  for (const [type, found] of [
    [8, 0],
    [9, 0],
    [43, 1],
    [44, 1],
  ] as const)
    expect(await count(rule(type, '2024-05-01')), `rule ${type}`).toBe(found);
  expect(await count(rule(8, '2024-05-02'))).toBe(1);
  expect(await count(rule(9, '2024-04-30'))).toBe(1);
  expect(await count(rule(7, 'false'))).toBe(1);
  expect(await count(rule(0, 'letter'), rule(48, 'one'))).toBe(0);
});
