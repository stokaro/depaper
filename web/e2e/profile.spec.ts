import type { Locator, Page } from '@playwright/test';
import { recoveryCodes, rightCode, secretOfApp } from '../dev/profile.ts';
import { expect, ownArchive, test } from './test.ts';

/** The dialog for the own account (#176). dev/profile.ts has the answers. */

const dialog = (page: Page) => page.getByRole('dialog', { name: 'Your account' });
const field = (page: Page, name: string) => dialog(page).getByLabel(name, { exact: true });
const button = (place: Page | Locator, name: string | RegExp) =>
  place.getByRole('button', { name, exact: typeof name === 'string' });
const save = (page: Page) => button(dialog(page), 'Save');
const token = (page: Page) => dialog(page).getByRole('region', { name: 'API token' });
const factor = (page: Page) => dialog(page).getByRole('region', { name: 'Second step of the sign-in' });
const old = 'a1b2c3d4e5f60718293a4b5c6d7e8f9001122334';

async function open(page: Page) {
  await page.goto('dashboard');
  await page.getByRole('button', { name: /your account/ }).click();
  await page.getByRole('menuitem', { name: 'Your account' }).click();
  await expect(field(page, 'First name')).toHaveValue('Anna');
}
/** What the server has now. */
const profile = async (page: Page) => (await page.request.get('api/profile/')).json();

test.beforeEach(({ page }) => ownArchive(page));

test('a new name is in the menu without a reload', async ({ page }) => {
  await open(page);
  await expect(field(page, 'User name')).toHaveValue('anna');
  await expect(field(page, 'User name')).toHaveAttribute('readonly', '');
  await field(page, 'First name').fill('Hanna');
  await save(page).click();
  await expect(dialog(page)).toHaveCount(0);
  await expect(page.getByRole('button', { name: /Hanna.*your account/ })).toBeVisible();
});

test.describe('a value that the server refuses', () => {
  test.use({ expectedMessages: [/400/] });

  test('has its reason at the field', async ({ page }) => {
    await open(page);
    await field(page, 'New password').fill('short');
    await field(page, 'Password again').fill('short');
    await save(page).click();
    await expect(dialog(page)).toContainText('A password needs at least 8 characters.');
    await expect(dialog(page)).toContainText('Nothing was saved.');
  });
});

test('the two password fields have separate switches and start hidden', async ({ page }) => {
  await open(page);
  const first = field(page, 'New password');
  await first.fill('**********');
  const repeated = field(page, 'Password again');
  await repeated.fill('**********');
  const show = button(dialog(page), 'Show the password');
  const repeat = button(dialog(page), 'Show the repeated password');
  await expect(show).toHaveCount(1);
  await expect(repeat).toHaveAttribute('aria-pressed', 'false');
  await show.click();
  await expect(first).toHaveAttribute('type', 'text');
  await expect(repeated).toHaveAttribute('type', 'password');
  await repeat.press('Enter');
  await expect(repeated).toHaveAttribute('type', 'text');
  await expect(repeat).toBeFocused();
});

test('a placeholder cannot be saved as a new password', async ({ page }) => {
  await open(page);
  for (const name of ['New password', 'Password again']) await field(page, name).fill('**********');
  await expect(save(page)).toBeDisabled();
  await expect(dialog(page)).toContainText('A password needs something else than asterisks.');
});

for (const part of ['profile', 'factor']) {
  test(`keeps the dialog open until the ${part} change is confirmed`, async ({ page }) => {
    await page.route('**/accounts/login/**', (route) => route.fulfill({ body: 'Sign in' }));
    await open(page);
    if (part === 'factor') {
      await button(factor(page), 'Set it up').click();
      await field(page, 'Code from the app').fill(rightCode);
    } else {
      for (const name of ['New password', 'Password again'])
        await field(page, name).fill('a new long password');
    }
    let release = () => {};
    const wait = new Promise<void>((done) => {
      release = done;
    });
    await page.route('**/api/profile/**', async (route) => {
      if (route.request().method() !== 'GET') await wait;
      await route.continue();
    });
    try {
      if (part === 'factor') await button(factor(page), 'Turn it on').click();
      else await save(page).click();
      await page.keyboard.press('Escape');
      await expect(dialog(page)).toBeVisible();
      await expect(button(dialog(page), 'Cancel').last()).toBeDisabled();
      if (part === 'factor') {
        await expect(save(page)).toBeDisabled();
        await expect(button(factor(page), 'Cancel')).toBeDisabled();
      }
    } finally {
      release();
    }
    if (part === 'factor') await expect(factor(page).getByRole('listitem')).toHaveCount(10);
    else await expect(page).toHaveURL(/\/accounts\/login\/\?next=/);
  });
}

test('confirmation keeps spaces in a new password', async ({ page }) => {
  await open(page);
  await field(page, 'New password').fill('  a long new password ');
  await field(page, 'Password again').fill('a long new password');
  await expect(save(page)).toBeDisabled();
  await field(page, 'Password again').fill('  a long new password ');
  await expect(save(page)).toBeEnabled();
});

test('a new password is typed twice, and leads to the sign-in', async ({ page }) => {
  await page.route('**/accounts/login/**', (route) => route.fulfill({ body: 'Sign in' }));
  await open(page);
  await expect(field(page, 'Password again')).toHaveCount(0);
  await field(page, 'New password').fill('a long new password');
  await expect(save(page)).toHaveAttribute('aria-disabled', 'true');
  await field(page, 'Password again').fill('a long new passwort');
  await expect(dialog(page)).toContainText('This is not the same as above.');
  await expect(save(page)).toHaveAttribute('aria-disabled', 'true');
  await field(page, 'Password again').fill('a long new password');
  await expect(dialog(page)).toContainText('you sign in again with the new one');
  await expect(dialog(page)).toContainText('create a new token too, before you save');
  await save(page).click();
  await expect(page.getByText('Your new password is saved.')).toBeVisible();
  await expect(page).toHaveURL(/\/accounts\/login\/\?next=%2F.*dashboard$/);
});

test('a new mail address is typed twice, and an empty one is not', async ({ page }) => {
  await open(page);
  await field(page, 'Mail address').fill('anna@example.org');
  await expect(save(page)).toHaveAttribute('aria-disabled', 'true');
  await field(page, 'Mail address again').fill('anna@example.org');
  await save(page).click();
  await expect(dialog(page)).toHaveCount(0);
  expect((await profile(page)).email).toBe('anna@example.org');
  await open(page);
  await field(page, 'Mail address').fill('');
  await expect(field(page, 'Mail address again')).toHaveCount(0);
  await save(page).click();
  await expect(dialog(page)).toHaveCount(0);
  expect((await profile(page)).email).toBe('');
});

test('nobody can read the token before the press, and the page does not even have it', async ({ page }) => {
  const answers: string[] = [];
  page.on('response', async (response) => {
    if (response.url().includes('/api/profile/')) answers.push(await response.text().catch(() => ''));
  });
  await open(page);
  await expect(field(page, 'Your token')).not.toHaveValue(new RegExp(old));
  await expect.poll(() => answers.length).toBeGreaterThan(0);
  expect(answers.join()).not.toContain(old);
  await button(token(page), 'Show').click();
  await expect(field(page, 'Your token')).toHaveValue(old);
  await button(token(page), 'Hide').click();
  await expect(field(page, 'Your token')).not.toHaveValue(new RegExp(old));
  // Not in the address, not in a notice, and not in the storage of the browser.
  const places = await page.evaluate(() => [
    location.href,
    JSON.stringify(localStorage),
    JSON.stringify(sessionStorage),
    document.body.textContent,
  ]);
  expect(places.join()).not.toContain(old);
});

test('a copy needs no look at the token', async ({ page, context, browserName }) => {
  test.skip(browserName !== 'chromium', 'only Chromium lets a test read the clipboard');
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await open(page);
  await button(token(page), 'Copy').click();
  await expect(token(page)).toContainText('The token is in the clipboard.');
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(old);
  await expect(field(page, 'Your token')).not.toHaveValue(new RegExp(old));
});

test('a new token needs a second step, and the dialog stays open', async ({ page }) => {
  await open(page);
  await field(page, 'First name').fill('Typed before');
  await button(token(page), 'Create a new token').press('Enter');
  await expect(token(page)).toContainText('stops working at once');
  expect((await profile(page)).auth_token).toBe(old);
  await button(token(page), 'Cancel').press('Enter');
  await expect(token(page)).toBeFocused();
  await button(token(page), 'Create a new token').click();
  await button(token(page), 'Create a new token').click();
  await expect(token(page)).toContainText('The new token works now.');
  expect((await profile(page)).auth_token).toBe('new-token-number-1');
  await button(token(page), 'Show').click();
  await expect(field(page, 'Your token')).toHaveValue('new-token-number-1');
  await expect(field(page, 'First name')).toHaveValue('Typed before');
});

test('without a token, the dialog offers one', async ({ page }) => {
  await page.route('**/api/profile/?fields=*', async (route) => {
    const answer = await (await route.fetch()).json();
    await route.fulfill({
      json: { ...answer, ...('has_auth_token' in answer && { has_auth_token: false }) },
    });
  });
  await open(page);
  await expect(token(page)).toContainText('You have no token yet.');
  await expect(button(token(page), 'Show')).toHaveCount(0);
  await button(token(page), 'Create a token').click();
  await expect(token(page)).toContainText('stops working at once');
  await button(token(page), 'Create a new token').click();
  await expect(token(page)).toContainText('The new token works now.');
  await expect(field(page, 'Your token')).toBeVisible();
});

test('a late setup reply leaves focus in the field being edited', async ({ page }) => {
  await open(page);
  let release = () => {};
  const wait = new Promise<void>((done) => {
    release = done;
  });
  await page.route('**/api/profile/totp/', async (route) => {
    await wait;
    await route.continue();
  });
  const first = field(page, 'First name');
  try {
    await button(factor(page), 'Set it up').click();
    await first.fill('Edited');
  } finally {
    release();
  }
  await expect(field(page, 'Code from the app')).toBeVisible();
  await expect(first).toBeFocused();
});

test('only a right code turns the second step on, and the recovery codes come once', async ({ page }) => {
  await open(page);
  await button(factor(page), 'Set it up').press('Enter');
  await expect(factor(page).getByRole('img', { name: /^QR code/ })).toBeVisible();
  await expect(factor(page)).toContainText('JBSW Y3DP');
  // The whole setup works with the keyboard. Enter in the field does not save the form above.
  const code = field(page, 'Code from the app');
  await code.focus();
  await page.keyboard.type('000000');
  await page.keyboard.press('Enter');
  await expect(factor(page)).toContainText('This code is not right');
  expect((await profile(page)).is_mfa_enabled).toBe(false);
  await code.fill(`${rightCode.slice(0, 3)} ${rightCode.slice(3)}`);
  await page.keyboard.press('Enter');
  await expect(factor(page).getByRole('list', { name: 'Recovery codes' }).getByRole('listitem')).toHaveText(
    recoveryCodes,
  );
  await expect(factor(page)).toBeFocused();
  await expect(factor(page)).toContainText('Nobody can show them to you again.');
  expect((await profile(page)).is_mfa_enabled).toBe(true);

  await page.keyboard.press('Escape');
  await expect(dialog(page)).toHaveCount(0);
  await open(page);
  await expect(factor(page)).toContainText('It is on.');
  await expect(dialog(page)).not.toContainText(recoveryCodes[0] ?? '');
  await button(factor(page), 'Turn it off').click();
  await expect(factor(page)).toContainText('the password is enough to sign in');
  expect((await profile(page)).is_mfa_enabled).toBe(true);
  await button(factor(page), 'Turn it off').click();
  await expect(factor(page)).toContainText('It is off.');
  expect((await profile(page)).is_mfa_enabled).toBe(false);
});

test.describe('without an answer', () => {
  test.use({ expectedMessages: [/ERR_FAILED|NetworkError|Load failed|network|access control/i] });

  test('nobody takes a second step for off that is on', async ({ page }) => {
    await open(page);
    await button(factor(page), 'Set it up').click();
    await page.route('**/api/profile/totp/', async (route) => {
      await route.fetch();
      await route.abort();
    });
    await field(page, 'Code from the app').fill(rightCode);
    await button(factor(page), 'Turn it on').click();
    await expect(factor(page)).toContainText('your recovery codes did not arrive');
    await expect(button(factor(page), 'Turn it off')).toBeVisible();
  });
});

test('checks the second step after an incomplete reply', async ({ page }) => {
  await open(page);
  await button(factor(page), 'Set it up').click();
  await page.route('**/api/profile/totp/', async (route) => {
    await route.fetch();
    await route.fulfill({ status: 200, contentType: 'application/json', body: '{' });
  });
  await field(page, 'Code from the app').fill(rightCode);
  await button(factor(page), 'Turn it on').click();
  await expect(factor(page)).toContainText('your recovery codes did not arrive');
  await expect(button(factor(page), 'Turn it off')).toBeVisible();
});

test('retry checks the second step without repeating the change', async ({ page }) => {
  await open(page);
  await button(factor(page), 'Set it up').click();
  let changes = 0;
  await page.route('**/api/profile/totp/', async (route) => {
    changes++;
    await route.fetch();
    await route.fulfill({ status: 200, contentType: 'application/json', body: '{' });
  });
  await page.route(
    '**/api/profile/?fields=*',
    (route) => route.fulfill({ status: 200, contentType: 'application/json', body: '{' }),
    { times: 1 },
  );
  await field(page, 'Code from the app').fill(rightCode);
  await button(factor(page), 'Turn it on').click();
  await expect(button(factor(page), 'Turn it on')).toHaveCount(0);
  await button(factor(page), 'Try again').click();
  await expect(factor(page)).toContainText('your recovery codes did not arrive');
  expect(changes).toBe(1);
});

test('a provider ID can differ from its label and server policy can disable passwords', async ({ page }) => {
  await page.route('**/api/profile/?fields=*', async (route) => {
    const response = await route.fetch();
    const profile = await response.json();
    const fields = new URL(route.request().url()).searchParams.get('fields') ?? '';
    const policy = fields.includes('password_sign_in_enabled') ? { password_sign_in_enabled: false } : {};
    await route.fulfill({
      json: {
        ...profile,
        ...policy,
        has_usable_password: true,
        social_accounts: [
          { id: 1, provider: 'office', name: 'Anna' },
          { id: 2, provider: 'previous', name: 'Anna' },
        ],
      },
    });
  });
  await page.route('**/api/profile/social_account_providers/', (route) =>
    route.fulfill({
      json: [{ name: 'The mill', login_url: '/paperless/accounts/oidc/office/login/?process=connect' }],
    }),
  );
  await open(page);
  const links = dialog(page).getByRole('region', { name: 'Connected accounts' });
  await expect(links.getByRole('link')).toHaveCount(0);
  await expect(button(links, /Disconnect.*The mill/)).toBeDisabled();
  await expect(button(links, /Disconnect.*previous/)).toBeEnabled();
  await expect(links).toContainText('Password sign-in is disabled');
});

test('connected accounts require confirmation and the last sign-in stays', async ({ page }) => {
  const accounts = [
    { id: 1, provider: 'Work', name: 'Anna' },
    { id: 2, provider: 'Home', name: 'A. Test' },
  ];
  await page.route('**/api/profile/?fields=*', async (route) => {
    const response = await route.fetch();
    const profile = await response.json();
    if (!new URL(route.request().url()).searchParams.get('fields')?.includes('social_accounts')) {
      await route.fulfill({ json: profile });
      return;
    }
    await route.fulfill({ json: { ...profile, social_accounts: accounts, has_usable_password: false } });
  });
  await page.route('**/api/profile/social_account_providers/', (route) =>
    route.fulfill({
      json: ['Work', 'Home', 'Club'].map((name) => ({
        name,
        login_url: `/paperless/accounts/oidc/${name}/login/?process=connect`,
      })),
    }),
  );
  await page.route('**/api/profile/disconnect_social_account/', (route) => {
    expect(route.request().postDataJSON()).toEqual({ id: 2 });
    accounts.pop();
    return route.fulfill({ json: 2 });
  });
  await open(page);
  const links = dialog(page).getByRole('region', { name: 'Connected accounts' });
  await expect(links).toContainText('A. Test');
  await expect(links.getByRole('link', { name: /Connect.*Club/ })).toHaveAttribute(
    'href',
    '/paperless/accounts/oidc/Club/login/?process=connect',
  );
  await expect(links.getByRole('link', { name: /Connect.*Home/ })).toHaveCount(0);
  await button(links, /Disconnect.*Home/).press('Enter');
  await button(links, 'Cancel').click();
  expect(accounts).toHaveLength(2);
  await button(links, /Disconnect.*Home/).click();
  await button(links, 'Disconnect').press('Enter');
  await expect(links).not.toContainText('A. Test');
  await expect(links.getByRole('link', { name: /Connect.*Home/ })).toBeVisible();
  await expect(button(links, /Disconnect.*Work/)).toBeDisabled();
  await expect(links).toContainText('Set a password before disconnecting your only account.');
  expect(accounts).toHaveLength(1);
  await field(page, 'First name').fill('Edited');
  await expect(links.getByRole('link')).toHaveCount(0);
  await expect(links).toContainText('Save or discard your changes before connecting an account.');
});

test('there is nothing about other services on a server without them', async ({ page }) => {
  await open(page);
  await expect(dialog(page).getByRole('region')).toHaveCount(2);
  expect(secretOfApp).toHaveLength(32);
});
