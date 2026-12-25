import { randomBytes } from 'node:crypto';
import { expect, type Page, test } from '@playwright/test';
import { Archive, button } from './archive.ts';
import { newUser, signIn } from './users.ts';

/** The lists of tags and correspondents, and their dialog, with the rules of the real server. */
const base = 'http://localhost:9480';
const mark = () => randomBytes(4).toString('hex');
/** The name of a row also has the tag above it. */
const row = (page: Page, name: string) =>
  page.getByRole('row', { name: new RegExp(`^${name}(?: below .*)?$`) });
const edit = (page: Page, name: string) =>
  page.getByRole('button', { name: new RegExp(`^Edit \\W*${name}`) });
const remove = (page: Page, name: string) =>
  page.getByRole('button', { name: new RegExp(`^Delete \\W*${name}`) });
const dialog = (page: Page, name: string) => page.getByRole('dialog', { name });

test('an older address opens the list after the sign-in', async ({ page, request }) => {
  const user = await newUser(request, base, ['view_uisettings', 'view_tag']);
  await page.goto(`${base}/tags`);
  await signIn(page, user);
  await expect(page).toHaveURL(/\/attributes\/tags$/);
  await expect(page.getByRole('heading', { level: 1, name: 'Tags' })).toBeVisible();
  // Other tests can have left tags without an owner on this server.
  await expect(page.getByText(/^(?:There are no tags yet\.|\W*\d+\W* tags?)$/)).toBeVisible();
});

test('a tag goes with everything below it, and the documents stay', async ({ page, request }) => {
  const archive = await Archive.open(page, request, base);
  const own = mark();
  // The tags of other tests can fill the first page.
  await page.goto(`${base}/attributes/tags?name=${own}`);
  // The next one is always below the one before.
  const names = ['House', 'Flat', 'Kitchen'].map((name) => `${name} ${own}`);
  for (const [index, name] of names.entries()) {
    await button(page, 'New tag').click();
    const creation = dialog(page, 'New tag');
    await creation.getByRole('textbox', { name: 'Name' }).fill(name);
    const above = names[index - 1];
    if (above) {
      await creation.getByRole('combobox', { name: 'Parent' }).fill(above);
      await creation.getByRole('combobox', { name: 'Parent' }).press('Enter');
    }
    await creation.getByRole('button', { name: 'Create' }).click();
    await expect(row(page, name)).toBeVisible();
  }
  const found = await archive.list('tags', `name__icontains=${own}`);
  const created = names.map((name) => found.find((tag: { name: string }) => tag.name === name));
  expect(created).toMatchObject([
    { name: names[0], owner: archive.user.id, matching_algorithm: 6, is_insensitive: true, parent: null },
    { name: names[1], parent: created[0].id },
    { name: names[2], parent: created[1].id },
  ]);
  const id = await archive.import('oven.txt', `Oven ${own}\n`, { title: 'Oven' });
  await archive.change(id, { tags: [created[2].id] });
  expect((await archive.read(id)).tags).toHaveLength(3);

  await page.goto(`${base}/attributes/tags?name=Flat+${own}`);
  await expect(row(page, `Flat ${own}`)).toBeVisible();
  await expect(row(page, `Kitchen ${own}`)).toBeVisible();
  await page.goto(`${base}/attributes/tags?name=${own}`);
  await expect(row(page, `Kitchen ${own}`)).toBeVisible();
  // The list on the screen does not have this one, so the server takes nothing.
  await archive.create('tags', { name: `Oven ${own}`, parent: created[2].id });
  await remove(page, `House ${own}`).click();
  const question = page.getByRole('alertdialog', { name: 'Delete for good?' });
  await expect(question).toContainText(/2\W* more tags/);
  await question.getByRole('button', { name: 'Delete' }).click();
  await expect(question).toContainText('Nothing is deleted yet.');
  await expect(question).toContainText(/3\W* more tags/);
  expect(await archive.list('tags', `name__icontains=${own}`)).toHaveLength(4);
  await question.getByRole('button', { name: 'Delete' }).click();
  await expect(page.getByText(/^No name contains/)).toBeVisible();
  expect(await archive.list('tags', `name__icontains=${own}`)).toEqual([]);
  expect(await archive.read(id)).toMatchObject({ title: 'Oven', tags: [] });
});

test('who sees a tag of somebody else only looks, and who may change it cannot share or delete it', async ({
  page,
  request,
  browser,
}) => {
  const other = await browser.newPage();
  const reader = await Archive.open(other, request, base);
  const archive = await Archive.open(page, request, base, ['view_user', 'view_group']);
  const own = mark();
  const name = `Shared ${own}`;
  const id = await archive.createTag(name);
  const share = async (way: 'see' | 'change') => {
    await page.goto(`${base}/attributes/tags?name=${own}`);
    await edit(page, name).click();
    const form = dialog(page, 'Edit the tag');
    await form.getByText('Owner and access').click();
    const users = form
      .getByRole('group', { name: `Who may ${way} it` })
      .getByRole('combobox', { name: 'Users' });
    // All users of these tests have the first name Anna, so the list has their user names too.
    await users.fill(reader.user.username);
    await users.press('Enter');
    await form.getByRole('button', { name: 'Save' }).click();
    await expect(form).toHaveCount(0);
  };
  await other.goto(`${base}/attributes/tags?name=${own}`);
  await expect(other.getByText(/^No name contains/)).toBeVisible();

  await share('see');
  await other.reload();
  await expect(row(other, name)).toBeVisible();
  for (const control of [edit(other, name), remove(other, name)]) {
    await expect(control).toHaveAttribute('aria-disabled', 'true');
    await expect(control).toHaveAccessibleDescription(/^This entry belongs to somebody else/);
  }

  await share('change');
  await other.reload();
  await expect(remove(other, name)).toHaveAttribute('aria-disabled', 'true');
  await edit(other, name).click();
  const form = dialog(other, 'Edit the tag');
  await expect(form.getByText('Owner and access')).toHaveCount(0);
  await form.getByRole('textbox', { name: 'Name' }).fill(`${name} and changed`);
  await form.getByRole('button', { name: 'Save' }).click();
  await expect(row(other, `${name} and changed`)).toBeVisible();
  const both = { users: [reader.user.id], groups: [] };
  const [after] = await archive.list('tags', `id__in=${id}&full_perms=true`);
  expect(after).toMatchObject({
    name: `${name} and changed`,
    owner: archive.user.id,
    permissions: { view: both, change: both },
  });
  await other.close();
});

test('the reasons of the server stand at the fields', async ({ page, request }) => {
  const archive = await Archive.open(page, request, base);
  const own = mark();
  await archive.create('correspondents', { name: `Office ${own}` });
  await page.goto(`${base}/attributes/correspondents?name=${own}`);
  await button(page, 'New correspondent').click();
  const creation = dialog(page, 'New correspondent');
  const name = creation.getByRole('textbox', { name: 'Name' });
  await name.fill(`Office ${own}`);
  await creation.getByRole('button', { name: 'Create' }).click();
  await expect(name).toHaveAccessibleDescription(/name/);
  await name.fill(`Another office ${own}`);
  await creation.getByRole('button', { name: /Automatic assignment/ }).click();
  await page.getByRole('option', { name: 'Regular expression' }).click();
  const pattern = creation.getByRole('textbox', { name: 'Pattern' });
  await pattern.fill('(');
  await creation.getByRole('button', { name: 'Create' }).click();
  await expect(pattern).toHaveAccessibleDescription(/regular expression/);
  await pattern.fill('office|bureau');
  await creation.getByRole('button', { name: 'Create' }).click();
  await expect(creation).toHaveCount(0);
  await expect(row(page, `Another office ${own}`)).toBeVisible();
  expect(await archive.list('correspondents', `name__iexact=Another office ${own}`)).toMatchObject([
    { matching_algorithm: 4, match: 'office|bureau', owner: archive.user.id },
  ]);
});
