import { randomBytes } from 'node:crypto';
import { expect, type Page, test } from '@playwright/test';
import { Archive, button } from './archive.ts';
import { headersOf, signIn } from './users.ts';

/** The page with all saved views, with the real server. The tests of `e2e` have the details. */
const base = 'http://localhost:9480';
const more = ['view', 'add', 'change', 'delete'].map((action) => `${action}_savedview`);
const card = (page: Page, name: string) => page.getByRole('region', { name, exact: true });
const saved = (page: Page) => page.getByText('Saved.', { exact: true });
const sidebar = (page: Page) => page.getByRole('navigation', { name: 'Main navigation' });
/** The names of the own views in the navigation, without their numbers. */
const namesOf = (page: Page, own: string) =>
  sidebar(page).getByRole('link', { name: own }).locator('[dir=auto]');

test('several views change together, and only what the user has changed', async ({ page, request }) => {
  const archive = await Archive.open(page, request, base, more);
  const own = randomBytes(4).toString('hex');
  const invoice = { rule_type: 48, value: 'invoice' };
  const filter_rules = [invoice];
  const bills = await archive.create('saved_views', { name: `Bills ${own}`, filter_rules, icon: 'receipt' });
  const taxes = await archive.create('saved_views', { name: `Taxes ${own}`, filter_rules });
  await page.goto(`${base}/savedviews`);
  await card(page, `Bills ${own}`).getByRole('textbox', { name: 'Name' }).fill(`My bills ${own}`);
  for (const name of ['Bills', 'Taxes'])
    await card(page, `${name} ${own}`)
      .getByRole('checkbox', { name: 'Show it in the sidebar' })
      .press('Space');
  const fields = card(page, `Taxes ${own}`);
  await fields.getByRole('option', { name: 'Title' }).press('Enter');
  await fields.getByRole('option', { name: 'Pages' }).press('Enter');
  await fields.getByRole('textbox', { name: 'Documents on the dashboard' }).fill('5');
  await button(page, `Move \u2068Taxes ${own}\u2069 up`).click();
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  const views = await archive.list('saved_views', 'page_size=50');
  const byId = (id: number) => views.find((one: { id: number }) => one.id === id);
  expect(byId(bills)).toMatchObject({
    name: `My bills ${own}`,
    icon: 'receipt',
    display_fields: null,
    filter_rules: [expect.objectContaining(invoice)],
  });
  expect(byId(taxes)).toMatchObject({ name: `Taxes ${own}`, page_size: 5 });
  expect(byId(taxes).display_fields.toSorted()).toEqual(['pagecount', 'title']);
  // The order is there after a reload too, so the server has it.
  await page.reload();
  await expect(namesOf(page, own)).toHaveText([`Taxes ${own}`, `My bills ${own}`]);
});

test('a refused view does not stop the others, and a deleted one is gone for everybody', async ({
  page,
  request,
  browser,
}) => {
  const otherPage = await browser.newPage();
  const bert = await Archive.open(otherPage, request, base, more);
  const archive = await Archive.open(page, request, base, [...more, 'view_user']);
  const own = randomBytes(4).toString('hex');
  const nobody = { users: [], groups: [] };
  const set_permissions = { view: { users: [bert.user.id], groups: [] }, change: nobody };
  for (const name of ['Bills', 'House', 'Taxes'])
    await archive.create('saved_views', { name: `${name} ${own}`, filter_rules: [], set_permissions });

  // The other user sees them, and can only choose their places.
  await otherPage.goto(`${base}/savedviews`);
  const theirs = card(otherPage, `Bills ${own}`);
  await expect(theirs).toContainText('You may not change this view.');
  await theirs.getByRole('checkbox', { name: 'Show it in the sidebar' }).press('Space');
  await button(otherPage, 'Save').click();
  await expect(saved(otherPage)).toBeVisible();
  await expect(sidebar(otherPage).getByRole('link', { name: `Bills ${own}` })).toBeVisible();

  await page.goto(`${base}/savedviews`);
  const nameIn = (name: string) => card(page, `${name} ${own}`).getByRole('textbox', { name: 'Name' });
  await nameIn('House').fill(`Taxes ${own}`);
  await nameIn('Taxes').fill(`Fees ${own}`);
  await button(page, 'Save').click();
  // The first name is free only after the second view has given it up.
  await expect(card(page, `House ${own}`)).toContainText('An object with this name');
  await expect(card(page, `Fees ${own}`)).toBeVisible();
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  await expect(card(page, `Taxes ${own}`)).toBeVisible();

  await card(page, `Bills ${own}`)
    .getByRole('button', { name: `Delete the view \u2068Bills ${own}\u2069` })
    .click();
  const question = page.getByRole('alertdialog', { name: 'Delete this view?' });
  await expect(question).toContainText('They lose it too:');
  await button(page, 'Delete').click();
  await expect(card(page, `Bills ${own}`)).toHaveCount(0);
  await otherPage.reload();
  await expect(card(otherPage, `Taxes ${own}`)).toBeVisible();
  await expect(sidebar(otherPage).getByRole('link', { name: `Bills ${own}` })).toHaveCount(0);
  await otherPage.close();
});

test('the places from another device stay, and a deleted view does not come back', async ({
  page,
  request,
  browser,
}) => {
  const archive = await Archive.open(page, request, base, more);
  const own = randomBytes(4).toString('hex');
  const ids: number[] = [];
  for (const name of ['Bills', 'Rent', 'Taxes'])
    ids.push(await archive.create('saved_views', { name: `${name} ${own}`, filter_rules: [] }));
  const [bills = 0, rent = 0, taxes = 0] = ids;
  const choose = async (where: Page, name: string, place: 'in the sidebar' | 'on the dashboard') => {
    const box = card(where, `${name} ${own}`).getByRole('checkbox', { name: `Show it ${place}` });
    await box.press('Space');
  };
  await page.goto(`${base}/savedviews`);
  await choose(page, 'Bills', 'on the dashboard');
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();

  // A second browser of the same user. The first one does not hear of it.
  const second = await browser.newContext({ storageState: await page.context().storageState() });
  const other = await second.newPage();
  await other.goto(`${base}/savedviews`);
  await choose(other, 'Rent', 'in the sidebar');
  await button(other, 'Save').click();
  await expect(saved(other)).toBeVisible();
  await card(other, `Bills ${own}`)
    .getByRole('button', { name: `Delete the view \u2068Bills ${own}\u2069` })
    .click();
  await other.getByRole('alertdialog').getByRole('button', { name: 'Delete' }).click();
  await expect(card(other, `Bills ${own}`)).toHaveCount(0);

  await choose(page, 'Taxes', 'in the sidebar');
  await choose(page, 'Taxes', 'on the dashboard');
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  await page.reload();
  await expect(namesOf(page, own)).toHaveText([`Rent ${own}`, `Taxes ${own}`]);
  const settings = await page.evaluate(
    async (address) => (await fetch(address)).json(),
    `${base}/api/ui_settings/`,
  );
  const { sidebar_views_visible_ids, dashboard_views_visible_ids } = settings.settings.saved_views;
  expect(sidebar_views_visible_ids.toSorted()).toEqual([rent, taxes].toSorted());
  expect(dashboard_views_visible_ids).toEqual([taxes]);
  expect(bills).toBeGreaterThan(0);
  await second.close();
});

test('what the user arranges in the navigation is there in another browser', async ({
  page,
  request,
  browser,
}) => {
  const archive = await Archive.open(page, request, base, [...more, 'view_mailaccount']);
  const own = randomBytes(4).toString('hex');
  const names = ['Bills', 'Rent', 'Taxes'].map((name) => `${name} ${own}`);
  const ids = [];
  for (const name of names) ids.push(await archive.create('saved_views', { name, filter_rules: [] }));
  await page.goto(`${base}/savedviews`);
  for (const name of names)
    await card(page, name).getByRole('checkbox', { name: 'Show it in the sidebar' }).press('Space');
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();

  await button(page, 'Arrange the navigation').click();
  const dialog = page.getByRole('dialog', { name: 'Arrange the navigation' });
  const up = dialog.getByRole('button', { name: new RegExp(`^Move \\W*Taxes ${own}\\W* up$`) });
  await up.click();
  await up.click();
  await dialog.getByText('Mail', { exact: true }).click();
  await button(page, 'Close').click();
  const order = [`Taxes ${own}`, `Bills ${own}`, `Rent ${own}`];
  await expect(namesOf(page, own)).toHaveText(order);
  await expect(sidebar(page).getByText(/^Version \W*\d+\.\d+\.\d+/)).toBeVisible();

  const other = await (await browser.newContext()).newPage();
  // The last change can still be on its way.
  await expect(async () => {
    await other.goto(`${base}/dashboard`);
    if (await other.getByRole('textbox', { name: /user name/i }).isVisible())
      await signIn(other, archive.user);
    await expect(namesOf(other, own)).toHaveText(order, { timeout: 2000 });
    await expect(sidebar(other).getByRole('link', { name: 'Mail' })).toHaveCount(0, { timeout: 2000 });
  }).toPass();
  await other.goto(`${base}/mail`);
  await expect(other.getByRole('heading', { name: 'Mail', level: 1 })).toBeVisible();
  await other.context().close();
});

test('the numbers in the navigation follow the documents and the failed tasks', async ({ page, request }) => {
  // The page asks seldom, and the test waits for four answers.
  test.setTimeout(90_000);
  const archive = await Archive.open(page, request, base, [...more, 'change_paperlesstask']);
  const own = randomBytes(4).toString('hex');
  const view = (name: string, rule_type: number, value: string) =>
    archive.create('saved_views', { name: `${name} ${own}`, filter_rules: [{ rule_type, value }] });
  // The title, all words anywhere, and a tag that nobody has.
  await view('Title', 0, `bill ${own}`);
  await view('Words', 49, `copper ${own}`);
  await view('Tag', 6, String(await archive.createTag(`Unused ${own}`)));
  await archive.import(`bill ${own} one.txt`, `copper ${own}\n`);
  await page.goto(`${base}/savedviews`);
  for (const name of ['Title', 'Words', 'Tag'])
    await card(page, `${name} ${own}`)
      .getByRole('checkbox', { name: 'Show it in the sidebar' })
      .press('Space');
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  const entry = (name: string, count: number) =>
    sidebar(page).getByRole('link', { name: new RegExp(`^${name} ${own}\\W*${count}\\W* documents?$`) });
  await expect(entry('Title', 1)).toBeVisible();
  await expect(entry('Words', 1)).toBeVisible();
  await expect(entry('Tag', 0)).toBeVisible();
  const second = await archive.import(`bill ${own} two.txt`, `nothing special ${own}\n`);
  await expect(entry('Title', 2)).toBeVisible({ timeout: 15_000 });
  await expect(entry('Words', 1)).toBeVisible();
  await archive.remove(second);
  // The page waits at least five seconds after its last question.
  await expect(entry('Title', 1)).toBeVisible({ timeout: 15_000 });

  const headers = headersOf(archive.user);
  // The begin of the file is right, so the server takes it, and finds out later that it is broken.
  const buffer = Buffer.from(`%PDF-1.7\n${own}\n`);
  const document = { name: `${own}.pdf`, mimeType: 'application/pdf', buffer };
  const upload = await request.post(`${base}/api/documents/post_document/`, {
    headers,
    multipart: { document },
  });
  expect(upload.status()).toBe(200);
  const failed = sidebar(page).getByRole('link', { name: /^Tasks.*1\W* needs attention$/ });
  await expect(failed).toBeVisible({ timeout: 15_000 });
  const [task] = await archive.list('tasks', `task_id=${await upload.json()}`);
  const seen = await request.post(`${base}/api/tasks/acknowledge/`, { headers, data: { tasks: [task.id] } });
  expect(seen.ok()).toBe(true);
  // No message tells of this, but the next import does.
  await archive.import(`another ${own}.txt`, `another one ${own}\n`);
  await expect(failed).toHaveCount(0, { timeout: 15_000 });
});
