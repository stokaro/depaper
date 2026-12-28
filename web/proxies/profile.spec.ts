import { type APIRequestContext, expect, type Page, test } from '@playwright/test';
import { button } from './archive.ts';
import { codeOf, headers, newUser, signIn } from './users.ts';

/** The dialog for the own account, with the real server. The tests of `e2e` have the details. */
const base = 'http://localhost:9480';
const dialog = (page: Page) => page.getByRole('dialog', { name: 'Your account' });
const part = (page: Page, name: string) => dialog(page).getByRole('region', { name });
const token = (page: Page) => part(page, 'API token');
const factor = (page: Page) => part(page, 'Second step of the sign-in');
const field = (page: Page, name: string) => dialog(page).getByLabel(name, { exact: true });

const statusWith = async (request: APIRequestContext, value: string) => {
  const own = { ...headers, Authorization: `Token ${value}` };
  return (await request.get(`${base}/api/ui_settings/`, { headers: own })).status();
};

async function open(page: Page) {
  await page.getByRole('button', { name: /your account/ }).click();
  await page.getByRole('menuitem', { name: 'Your account' }).click();
  await expect(field(page, 'First name')).toBeVisible();
}
const isInside = (page: Page) =>
  expect(page.getByRole('heading', { level: 1, name: 'Dashboard' })).toBeVisible();

async function giveCode(page: Page, code: string) {
  await page.getByLabel(/code/i).fill(code);
  await button(page, 'Continue').click();
}

test('a user without any right to accounts has a token, a second step and a new password', async ({
  page,
  request,
}) => {
  test.setTimeout(120_000);
  const user = await newUser(request, base, ['view_uisettings']);
  await page.goto(`${base}/dashboard`);
  await signIn(page, user);
  await isInside(page);

  await open(page);
  await expect(token(page)).toContainText('You have no token yet.');
  await button(token(page), 'Create a token').click();
  await expect(token(page)).toContainText('stops working at once');
  await button(token(page), 'Create a new token').click();
  await button(token(page), 'Show').click();
  await expect(button(token(page), 'Hide')).toBeVisible();
  const first = await field(page, 'Your token').inputValue();
  expect(await statusWith(request, first)).toBe(200);
  await button(token(page), 'Create a new token').click();
  await button(token(page), 'Create a new token').click();
  await expect(token(page)).toContainText('The new token works now.');
  const second = await field(page, 'Your token').inputValue();
  expect([await statusWith(request, first), await statusWith(request, second)]).toEqual([401, 200]);

  await button(factor(page), 'Set it up').click();
  const secret = ((await factor(page).locator('code').textContent()) ?? '').replace(/\s/g, '');
  await field(page, 'Code from the app').fill('000000');
  await button(factor(page), 'Turn it on').click();
  await expect(factor(page)).toContainText('This code is not right');
  await field(page, 'Code from the app').fill(codeOf(secret));
  await button(factor(page), 'Turn it on').click();
  const codes = factor(page).getByRole('list', { name: 'Recovery codes' }).getByRole('listitem');
  await expect(codes).toHaveCount(10);
  const recovery = await codes.allTextContents();
  await page.keyboard.press('Escape');

  // The next sign-in asks for a code, and each recovery code is good for one.
  await page.goto(`${base}/accounts/logout/`);
  await page.goto(`${base}/dashboard`);
  await signIn(page, user);
  await giveCode(page, recovery[0] ?? '');
  await isInside(page);

  await open(page);
  await expect(factor(page)).toContainText('It is on.');
  const password = `${user.password}-new`;
  await field(page, 'New password').fill(password);
  await field(page, 'Password again').fill(password);
  await button(dialog(page), 'Save').click();
  await expect(page).toHaveURL(/\/accounts\/login\//);
  await signIn(page, user);
  await expect(page.getByRole('alert')).toContainText('wrong');
  await signIn(page, { ...user, password });
  await giveCode(page, recovery[1] ?? '');
  await isInside(page);
});
