import { createHmac, randomBytes } from 'node:crypto';
import { type APIRequestContext, expect, type Page, test } from '@playwright/test';
import { button } from './archive.ts';
import { type Account, headers, headersOf, newUser, signIn } from './users.ts';

/** The page with the users and the groups, with the real server. The tests of `e2e` have the details. */
const base = 'http://localhost:9480';
const dialog = (page: Page) => page.getByRole('dialog', { name: /(user|group)$/ });
const row = (page: Page, name: string) => page.getByRole('row', { name: new RegExp(`^\\W*${name}\\b`) });
const box = (page: Page, type: string, action: string) =>
  dialog(page).getByRole('checkbox', { name: new RegExp(`^\\W*${type}\\W*: \\W*${action}\\W*$`) });
const press = (page: Page, type: string, action: string) =>
  box(page, type, action).locator('xpath=ancestor::label').click();
const field = (page: Page, name: string) => dialog(page).getByRole('textbox', { name, exact: true });
const newName = (start: string) => `${start}-${randomBytes(4).toString('hex')}`;

const change = async (request: APIRequestContext, path: string, data: object, as = headers) =>
  (await request.patch(`${base}/api/${path}/`, { headers: as, data })).status();
const read = async (request: APIRequestContext, path: string) =>
  (await request.get(`${base}/api/${path}`, { headers })).json();

/** A superuser of this test alone. */
async function open(page: Page, request: APIRequestContext): Promise<Account> {
  const user = await newUser(request, base, []);
  expect(await change(request, `users/${user.id}`, { is_superuser: true })).toBe(200);
  await page.goto(`${base}/usersgroups`);
  await signIn(page, user);
  await expect(row(page, user.username)).toBeVisible();
  return user;
}

/** The six digits that an app shows now for this secret in Base32. */
function codeOf(secret: string): string {
  const bits = [...secret].map((letter) =>
    'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'.indexOf(letter).toString(2).padStart(5, '0'),
  );
  const bytes = bits.join('').match(/.{8}/g) ?? [];
  const time = Buffer.alloc(8);
  time.writeBigUInt64BE(BigInt(Math.floor(Date.now() / 30_000)));
  const key = Buffer.from(bytes.map((byte) => Number.parseInt(byte, 2)));
  const hash = createHmac('sha1', key).update(time).digest();
  const start = (hash.at(-1) ?? 0) & 15;
  return String((hash.readUInt32BE(start) & 0x7fffffff) % 1_000_000).padStart(6, '0');
}

test('a user in a group has its rights, and unknown rights stay', async ({ page, request }) => {
  test.setTimeout(90_000);
  await open(page, request);
  const [group, name] = [newName('Group'), newName('dora')];
  await button(page, 'New group').click();
  await field(page, 'Name').fill(group);
  await press(page, 'Documents', 'View');
  await button(page, 'Create').click();
  await expect(row(page, group)).toBeVisible();

  await button(page, 'New user').click();
  await field(page, 'User name').fill(name);
  await dialog(page).getByRole('combobox', { name: 'Groups' }).fill(group);
  await page.getByRole('option', { name: group }).click();
  // The open list hides everything behind it.
  await page.keyboard.press('Escape');
  await expect(box(page, 'Documents', 'View')).toBeChecked();
  await expect(box(page, 'Documents', 'View')).toHaveAttribute('aria-readonly', 'true');
  await press(page, 'Tags', 'All');
  await button(page, 'Create').click();
  await expect(row(page, name)).toContainText(group);
  const [user] = (await read(request, `users/?username__iexact=${name}`)).results;
  expect(user).toMatchObject({
    is_active: true,
    is_staff: false,
    is_superuser: false,
    inherited_permissions: ['documents.view_document'],
  });
  expect(user.user_permissions.toSorted()).toEqual(['add_tag', 'change_tag', 'delete_tag', 'view_tag']);

  expect(await change(request, `users/${user.id}`, { user_permissions: ['view_session'] })).toBe(200);
  await button(row(page, name), /^Edit/).click();
  await expect(dialog(page)).toContainText(/1\W* more right that is not in this table/);
  await button(dialog(page), new RegExp(`${group}\\W*$`)).click();
  await expect(box(page, 'Documents', 'View')).not.toBeChecked();
  await press(page, 'Notes', 'View');
  await button(page, 'Save').click();
  await expect(dialog(page)).toHaveCount(0);
  const after = await read(request, `users/${user.id}/`);
  expect(after).toMatchObject({ groups: [], inherited_permissions: [] });
  expect(after.user_permissions.toSorted()).toEqual(['view_note', 'view_session']);
});

test('a new password of the own account leads to the sign-in, and only it works', async ({
  page,
  request,
}) => {
  const user = await open(page, request);
  await button(row(page, user.username), /^Edit/).click();
  await dialog(page).getByLabel('New password').fill('12345678');
  await button(page, 'Save').click();
  await expect(dialog(page)).toContainText('digits');
  await expect(dialog(page)).toContainText('Nothing was saved.');
  const password = randomBytes(12).toString('hex');
  await dialog(page).getByLabel('New password').fill(password);
  await button(page, 'Save').click();
  await expect(page).toHaveURL(/\/accounts\/login\//);
  await signIn(page, user);
  await expect(page.getByRole('alert')).toContainText('wrong');
  await signIn(page, { ...user, password });
  await expect(page).toHaveURL(`${base}/usersgroups`);
  await expect(row(page, user.username)).toBeVisible();
});

test('without the code of an app, the password is enough again', async ({ page, request, browser }) => {
  await open(page, request);
  const other = await newUser(request, base, ['view_uisettings']);
  const own = { headers: headersOf(other) };
  const { secret } = await (await request.get(`${base}/api/profile/totp/`, own)).json();
  const turnOn = await request.post(`${base}/api/profile/totp/`, {
    ...own,
    data: { secret, code: codeOf(secret) },
  });
  expect(await turnOn.json()).toMatchObject({ success: true });

  await page.reload();
  await button(row(page, other.username), /^Edit/).click();
  await button(dialog(page), 'Turn the code off').press('Enter');
  await expect(dialog(page)).toContainText('has lost the phone');
  await button(dialog(page), 'Turn the code off').press('Enter');
  await expect(dialog(page).getByText(/^The code is off/)).toBeVisible();
  const phone = await (await browser.newContext({ locale: 'en-US' })).newPage();
  await phone.goto(`${base}/dashboard`);
  await signIn(phone, other);
  await expect(phone.getByRole('heading', { level: 1, name: 'Dashboard' })).toBeVisible();
});

test('a user who is no superuser finds the rank locked, also in a request', async ({ page, request }) => {
  const rights = ['view_uisettings', 'view_user', 'change_user', 'add_user'];
  const manager = await newUser(request, base, rights);
  const other = await newUser(request, base, []);
  await page.goto(`${base}/usersgroups`);
  await signIn(page, manager);
  await button(row(page, other.username), /^Edit/).click();
  await expect(dialog(page).getByRole('checkbox', { name: 'Superuser' })).toHaveAttribute(
    'aria-readonly',
    'true',
  );
  await expect(box(page, 'Tags', 'View')).toHaveAttribute('aria-readonly', 'true');
  await field(page, 'Last name').fill('Oak');
  await button(page, 'Save').click();
  await expect(dialog(page)).toHaveCount(0);
  expect((await read(request, `users/${other.id}/`)).last_name).toBe('Oak');
  const wanted = { is_superuser: true };
  expect(await change(request, `users/${other.id}`, wanted, headersOf(manager))).toBe(403);

  const name = newName('dora');
  await button(page, 'New user').click();
  await field(page, 'User name').fill(name);
  await button(page, 'Create').click();
  await expect(row(page, name)).toBeVisible();
});
