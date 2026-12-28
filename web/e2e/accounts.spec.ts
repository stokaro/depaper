import type { Locator, Page } from '@playwright/test';
import type { components } from '../src/api/schema.ts';
import { asUser, expect, ownArchive, sentChanges, test } from './test.ts';

type User = components['schemas']['User'];
type Group = components['schemas']['Group'];

const address = 'usersgroups';
const button = (place: Locator | Page, name: string | RegExp) =>
  place.getByRole('button', { name, exact: typeof name === 'string' });
const field = (place: Locator | Page, name: string) => place.getByRole('textbox', { name, exact: true });
/** The name of the row and the one of the column. */
const box = (page: Page, type: string, action: string) =>
  dialog(page).getByRole('checkbox', { name: new RegExp(`^\\W*${type}\\W*: \\W*${action}\\W*$`) });
const dialog = (page: Page) => page.getByRole('dialog', { name: /(user|group)$/ });
const press = (page: Page, type: string, action: string) =>
  box(page, type, action).locator('xpath=ancestor::label').click();
const row = (page: Page, name: string) => page.getByRole('row', { name: new RegExp(`^\\W*${name}\\b`) });
const notice = (page: Page, text: RegExp) => page.getByRole('alertdialog').filter({ hasText: text });
const save = (page: Page) => button(dialog(page), 'Save').click();

const user = async (page: Page, id: number): Promise<User> =>
  (await page.request.get(`api/users/${id}/`)).json();
const group = async (page: Page, id: number): Promise<Group> =>
  (await page.request.get(`api/groups/${id}/`)).json();
const named = async (page: Page, name: string): Promise<User | undefined> => {
  const { results }: { results: User[] } = await (await page.request.get('api/users/')).json();
  return results.find(({ username }) => username === name);
};
const change = async (page: Page, path: string, data: object) =>
  expect((await page.request.patch(`api/${path}/`, { data })).ok()).toBe(true);

async function edit(page: Page, name: string): Promise<void> {
  await page.goto(address);
  await button(row(page, name), /^Edit/).click();
  await expect(dialog(page).getByRole('textbox').first()).toHaveValue(name);
}
async function leaveGroup(page: Page, name: string): Promise<void> {
  await button(dialog(page), new RegExp(`${name}\\W*$`)).click();
}

/** Two users and two groups are there from the start: `bert` in Family, and `office` that is turned off. */
const [bert, office, family] = [2, 3, 2];
const manager = ['view_uisettings', 'view_user', 'add_user', 'change_user', 'delete_user', 'view_group'];

test.beforeEach(({ page }) => ownArchive(page));

test.describe('the page', () => {
  test.use({ expectedMessages: [/400/] });

  test('lists the users with their groups, and the groups', async ({ page }) => {
    await page.goto(address);
    await expect(row(page, 'anna')).toContainText('Anna Example');
    await expect(row(page, 'anna')).toContainText('Superuser');
    await expect(row(page, 'bert')).toContainText('Family');
    await expect(row(page, 'office')).toContainText('Turned off');
    const groups = page.getByRole('region', { name: 'Groups', exact: true });
    await expect(groups.getByRole('row')).toHaveCount(3);
  });

  test('shows only the list that somebody may see', async ({ page }) => {
    await asUser(page, { id: 50, permissions: ['view_uisettings', 'view_group'] });
    await page.goto(address);
    await expect(row(page, 'Family')).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Users', exact: true })).toHaveCount(0);
    await expect(button(page, /^(New|Edit|Delete)/)).toHaveCount(0);
  });

  test('says why the account of a superuser is closed for others', async ({ page }) => {
    await asUser(page, { id: 50, permissions: manager });
    await page.goto(address);
    await button(row(page, 'anna'), /^Edit/).press('Enter');
    await expect(notice(page, /Only a superuser can change or delete a superuser/)).toBeVisible();
    await expect(dialog(page)).toHaveCount(0);
  });

  test('deletes an account after a question', async ({ page }) => {
    await page.goto(address);
    await button(row(page, 'office'), /^Delete/).click();
    const question = page.getByRole('alertdialog', { name: 'Delete for good?' });
    await expect(question).toContainText('office');
    await button(question, 'Delete').click();
    await expect(notice(page, /Deleted: \W*office/)).toBeVisible();
    await expect(row(page, 'office')).toHaveCount(0);
  });

  test('says what still belongs to a user that stays', async ({ page }) => {
    await change(page, 'documents/101', { owner: bert });
    await page.goto(address);
    await button(row(page, 'bert'), /^Delete/).click();
    await button(page.getByRole('alertdialog', { name: 'Delete for good?' }), 'Delete').click();
    await expect(notice(page, /This user owns objects: document \(\d+\)/)).toBeVisible();
    await expect(row(page, 'bert')).toBeVisible();
  });
});

test.describe('a user', () => {
  test.use({ expectedMessages: [/400/] });

  test('is active, and neither administrator nor superuser without another choice', async ({ page }) => {
    await page.goto(address);
    await button(page, 'New user').click();
    await expect(button(dialog(page), 'Create')).toHaveAttribute('aria-disabled', 'true');
    await field(dialog(page), 'User name').fill('  dora ');
    await button(dialog(page), 'Create').click();
    await expect(notice(page, /Created: \W*dora/)).toBeVisible();
    await expect(dialog(page)).toHaveCount(0);
    await expect(row(page, 'dora')).toBeVisible();
    expect(await named(page, 'dora')).toMatchObject({
      is_active: true,
      is_staff: false,
      is_superuser: false,
      user_permissions: [],
    });
  });

  test('has the rights of the groups at once, and they are locked', async ({ page }) => {
    await page.goto(address);
    await button(page, 'New user').click();
    const documents = box(page, 'Documents', 'View');
    await expect(documents).not.toBeChecked();
    await dialog(page).getByRole('combobox', { name: 'Groups' }).fill('fam');
    await page.getByRole('option', { name: 'Family' }).click();
    // The open list hides everything behind it.
    await page.keyboard.press('Escape');
    await expect(documents).toBeChecked();
    await expect(documents).toHaveAttribute('aria-readonly', 'true');
    await expect(documents).toHaveAccessibleDescription(/From the group \W*Family/);
    await expect(box(page, 'Documents', 'Add')).not.toBeChecked();
    await leaveGroup(page, 'Family');
    await expect(documents).not.toBeChecked();
    await expect(documents).not.toHaveAttribute('aria-readonly', 'true');
  });

  test('gets all rights for one type with one press, and the unknown right stays', async ({ page }) => {
    const sent = sentChanges(page);
    await edit(page, 'bert');
    await expect(dialog(page)).toContainText(/1\W* more right that is not in this table/);
    await press(page, 'Correspondents', 'All');
    await expect(box(page, 'Correspondents', 'Delete')).toBeChecked();
    await save(page);
    await expect(dialog(page)).toHaveCount(0);
    const { user_permissions } = await user(page, bert);
    expect(user_permissions.toSorted()).toEqual([
      'add_correspondent',
      'change_correspondent',
      'delete_correspondent',
      'view_correspondent',
      'view_session',
      'view_uisettings',
    ]);
    expect(Object.keys(sent[0] as object)).toEqual(['user_permissions']);
  });

  test('gets all rights below a heading with one press', async ({ page }) => {
    await edit(page, 'office');
    await press(page, 'Sharing', 'All');
    await expect(box(page, 'Sharing', 'All')).toBeChecked();
    for (const type of ['Share links', 'Share links for several documents']) {
      await expect(box(page, type, 'All')).toBeChecked();
    }
    await expect(box(page, 'Everything', 'All')).toHaveJSProperty('indeterminate', true);
    await save(page);
    await expect(dialog(page)).toHaveCount(0);
    const { user_permissions: own } = await user(page, office);
    const types = ['sharelink', 'sharelinkbundle'];
    expect(own.filter((code) => types.some((type) => code.endsWith(`_${type}`)))).toHaveLength(8);
  });

  test('sends nothing without a change', async ({ page }) => {
    const sent = sentChanges(page);
    await edit(page, 'bert');
    await save(page);
    await expect(dialog(page)).toHaveCount(0);
    expect(sent).toEqual([]);
  });

  test('has every right as a superuser, and the own ones come back afterward', async ({ page }) => {
    await edit(page, 'bert');
    const superuser = dialog(page).getByRole('checkbox', { name: 'Superuser' });
    await superuser.press('Space');
    await expect(box(page, 'Everything', 'All')).toBeChecked();
    await expect(box(page, 'Workflows', 'Delete')).toHaveAttribute('aria-readonly', 'true');
    await superuser.press('Space');
    await expect(box(page, 'Workflows', 'Delete')).not.toBeChecked();
    await expect(box(page, 'Settings of the interface', 'View')).toBeChecked();
  });

  test('keeps the right for the history when the server has none', async ({ page }) => {
    await change(page, 'users/2', { user_permissions: ['view_logentry'] });
    await asUser(page, { ofServer: { auditlog_enabled: false } });
    await edit(page, 'bert');
    await expect(dialog(page).getByRole('row', { name: /^History/ })).toHaveCount(0);
    await press(page, 'Tags', 'Add');
    await save(page);
    await expect(dialog(page)).toHaveCount(0);
    expect((await user(page, bert)).user_permissions).toEqual(['view_logentry', 'add_tag']);
  });

  test('shows the reason of the server at its field, and keeps the entries', async ({ page }) => {
    await edit(page, 'bert');
    await field(dialog(page), 'User name').fill('anna');
    await field(dialog(page), 'First name').fill('Bertram');
    await save(page);
    await expect(field(dialog(page), 'User name')).toHaveAccessibleDescription(/Another user has this name/);
    await expect(field(dialog(page), 'User name')).toBeFocused();
    await expect(dialog(page)).toContainText('Nothing was saved.');
    await expect(field(dialog(page), 'First name')).toHaveValue('Bertram');
    await field(dialog(page), 'User name').fill('bert');
    // The reason was about the name before.
    await expect(field(dialog(page), 'User name')).not.toHaveAttribute('aria-invalid', 'true');
    await expect(dialog(page)).not.toContainText('Nothing was saved.');
    const password = dialog(page).getByLabel('New password');
    await password.fill('********');
    await save(page);
    await expect(password).toHaveAccessibleDescription(/something else than asterisks/);
    await expect(password).toBeFocused();
    await password.fill('');
    await save(page);
    await expect(dialog(page)).toHaveCount(0);
  });

  test('loses the code of an app at once, after a second step', async ({ page }) => {
    const sent = sentChanges(page);
    await edit(page, 'office');
    await button(dialog(page), 'Turn the code off').press('Enter');
    await expect(button(dialog(page).getByRole('region', { name: /Second step/ }), 'Cancel')).toBeFocused();
    expect((await user(page, office)).is_mfa_enabled).toBe(true);
    await button(dialog(page), 'Turn the code off').press('Enter');
    await expect(dialog(page).getByText(/^The code is off/)).toBeFocused();
    expect((await user(page, office)).is_mfa_enabled).toBe(false);
    expect(sent).toEqual([]);
  });

  test('keeps the code of an app after a double click', async ({ page }) => {
    await edit(page, 'office');
    await button(dialog(page), 'Turn the code off').dblclick();
    await expect(dialog(page)).toContainText('has lost the phone');
    await button(dialog(page), 'Cancel').first().click();
    await expect(button(dialog(page), 'Turn the code off')).toBeFocused();
    expect((await user(page, office)).is_mfa_enabled).toBe(true);
  });

  test('hides a shown password when it goes to the server', async ({ page }) => {
    await edit(page, 'bert');
    const password = dialog(page).getByLabel('New password');
    await password.fill('********');
    await page.keyboard.press('Tab');
    const show = button(dialog(page), 'Show the password');
    if (await show.evaluate((one) => one === document.activeElement)) await page.keyboard.press('Enter');
    else await show.click();
    await expect(password).toHaveAttribute('type', 'text');
    // The dialog stays open, because these asterisks are no password.
    await save(page);
    await expect(dialog(page)).toContainText('something else than asterisks');
    await expect(password).toHaveAttribute('type', 'password');
    await expect(password).toHaveValue('********');
  });

  test('leads to the sign-in after a change of the own password', async ({ page }) => {
    await page.route('**/accounts/login/**', (route) => route.fulfill({ body: 'Sign in' }));
    await edit(page, 'anna');
    const password = dialog(page).getByLabel('New password');
    const show = button(dialog(page), 'Show the password');
    await password.fill('a lomg new password');
    // Nobody can see the mistake, until the text is shown. The cursor stays where it is.
    await expect(password).toHaveAttribute('type', 'password');
    await expect(show).toHaveAttribute('aria-pressed', 'false');
    await password.evaluate((field: HTMLInputElement) => field.setSelectionRange(4, 5));
    await show.click();
    await expect(show).toHaveAttribute('aria-pressed', 'true');
    await expect(password).toHaveAttribute('type', 'text');
    await expect(password).toBeFocused();
    await page.keyboard.type('n');
    await expect(password).toHaveValue('a long new password');
    await expect(dialog(page)).toContainText('This is your own password');
    await save(page);
    await expect(page).toHaveURL(/\/accounts\/login\/\?next=%2F.*usersgroups$/);
  });
});

test.describe('the own account', () => {
  const warning = 'only somebody else can give them back';

  test('warns a superuser who gives the rank away', async ({ page }) => {
    await edit(page, 'anna');
    await expect(dialog(page)).not.toContainText(warning);
    const superuser = dialog(page).getByRole('checkbox', { name: 'Superuser' });
    await superuser.press('Space');
    await expect(dialog(page).getByRole('status').filter({ hasText: warning })).toBeInViewport();
    await superuser.press('Space');
    await expect(dialog(page)).not.toContainText(warning);
  });

  test('warns when rights go with a group or from the table', async ({ page }) => {
    await change(page, `users/${bert}`, { user_permissions: manager });
    await asUser(page, { id: bert, permissions: [...manager, 'view_tag'] });
    await edit(page, 'bert');
    await press(page, 'Users', 'Delete');
    await expect(dialog(page)).toContainText(warning);
    await press(page, 'Users', 'Delete');
    await expect(dialog(page)).not.toContainText(warning);
    await leaveGroup(page, 'Family');
    await expect(dialog(page)).toContainText(warning);
    await edit(page, 'office');
    await press(page, 'Users', 'All');
    await press(page, 'Users', 'All');
    await expect(dialog(page)).not.toContainText(warning);
  });
});

test.describe('somebody with fewer rights', () => {
  test.beforeEach(({ page }) => asUser(page, { id: 50, permissions: [...manager, 'view_tag'] }));

  test('gives only own rights, and cannot change the rank', async ({ page }) => {
    await edit(page, 'bert');
    await expect(dialog(page).getByRole('checkbox', { name: 'Superuser' })).toHaveAttribute(
      'aria-readonly',
      'true',
    );
    await expect(box(page, 'Workflows', 'View')).toHaveAttribute('aria-readonly', 'true');
    await expect(box(page, 'Settings of the interface', 'View')).not.toHaveAttribute('aria-readonly', 'true');
    await press(page, 'Users', 'All');
    await expect(box(page, 'Users', 'Delete')).toBeChecked();
    await expect(button(dialog(page), 'Turn the code off')).toHaveCount(0);
    await save(page);
    await expect(dialog(page)).toHaveCount(0);
  });

  test('sees the rights from groups without the right to see groups', async ({ page }) => {
    await asUser(page, { id: 50, permissions: ['view_uisettings', 'view_user', 'change_user'] });
    await edit(page, 'bert');
    await expect(box(page, 'Tags', 'View')).toBeChecked();
    await expect(box(page, 'Tags', 'View')).toHaveAccessibleDescription('From a group');
    await expect(dialog(page)).toContainText(/1\W* unknown group/);
  });
});

test.describe('two people at once', () => {
  test('a right that somebody else gives stays', async ({ page }) => {
    await edit(page, 'bert');
    await change(page, 'users/2', { user_permissions: ['view_uisettings', 'view_session', 'add_tag'] });
    await press(page, 'Notes', 'View');
    await save(page);
    await expect(dialog(page)).toHaveCount(0);
    expect((await user(page, bert)).user_permissions.toSorted()).toEqual([
      'add_tag',
      'view_note',
      'view_session',
      'view_uisettings',
    ]);
  });

  test('a name that somebody else has changed is a question', async ({ page }) => {
    await edit(page, 'bert');
    await field(dialog(page), 'First name').fill('Bertram');
    await change(page, 'users/2', { first_name: 'Berta' });
    await save(page);
    await expect(dialog(page)).toContainText(/First name\W*: \W*Berta/);
    expect((await user(page, bert)).first_name).toBe('Berta');
    await button(dialog(page), 'Keep my entry').click();
    await save(page);
    await expect(dialog(page)).toHaveCount(0);
    expect((await user(page, bert)).first_name).toBe('Bertram');
  });
});

test.describe('an answer that gets lost', () => {
  test.use({ expectedMessages: [/ERR_FAILED|NetworkError|access control|network/i] });

  test('is a success when the server has the change', async ({ page }) => {
    await edit(page, 'bert');
    await page.route('**/api/users/2/', async (route) => {
      if (route.request().method() !== 'PATCH') return route.fallback();
      await route.fetch();
      await route.abort();
    });
    await field(dialog(page), 'Last name').fill('Oak');
    await save(page);
    await expect(notice(page, /Saved: \W*bert/)).toBeVisible();
    expect((await user(page, bert)).last_name).toBe('Oak');
  });

  test('leaves a password open, because nobody can read it', async ({ page }) => {
    await edit(page, 'bert');
    const passwords: unknown[] = [];
    let isLost = true;
    await page.route('**/api/users/2/', async (route) => {
      if (route.request().method() !== 'PATCH') return route.fallback();
      passwords.push(route.request().postDataJSON());
      if (!isLost) return route.fallback();
      await route.fetch();
      await route.abort();
    });
    await dialog(page).getByLabel('New password').fill('a long new password');
    await field(dialog(page), 'Last name').fill('Oak');
    await save(page);
    await expect(dialog(page)).toContainText('nobody knows yet whether it has your changes');
    isLost = false;
    // The server has "Oak" from this person, so it is no change of somebody else.
    await field(dialog(page), 'Last name').fill('Elm');
    await save(page);
    await expect(dialog(page)).toHaveCount(0);
    expect(passwords).toEqual([
      { password: 'a long new password', last_name: 'Oak' },
      { password: 'a long new password', last_name: 'Elm' },
    ]);
  });

  test('a second press sends nothing more', async ({ page }) => {
    await edit(page, 'bert');
    const sent = sentChanges(page);
    await page.route('**/api/users/2/', async (route) => {
      if (route.request().method() === 'PATCH') await new Promise((done) => setTimeout(done, 300));
      await route.fallback();
    });
    await field(dialog(page), 'Last name').fill('Oak');
    // Both come before the page has drawn anything new.
    await button(dialog(page), 'Save').evaluate((save: HTMLElement) => {
      save.click();
      save.click();
    });
    await expect(dialog(page)).toHaveCount(0);
    expect(sent).toHaveLength(1);
  });
});

test.describe('a group', () => {
  test.use({ expectedMessages: [/400/] });

  test('gives its rights, and a change is in the dialog of its users', async ({ page }) => {
    await edit(page, 'Family');
    await expect(box(page, 'Tags', 'View')).toBeChecked();
    await press(page, 'Custom fields', 'View');
    await save(page);
    await expect(dialog(page)).toHaveCount(0);
    expect((await group(page, family)).permissions).toContain('view_customfield');
    await button(row(page, 'bert'), /^Edit/).click();
    await expect(box(page, 'Custom fields', 'View')).toBeChecked();
  });

  test('is created with a name that no other one has', async ({ page }) => {
    await page.goto(address);
    await button(page, 'New group').click();
    await field(dialog(page), 'Name').fill('Family');
    await button(dialog(page), 'Create').click();
    await expect(field(dialog(page), 'Name')).toHaveAccessibleDescription(/Another group has this name/);
    await field(dialog(page), 'Name').fill('Guests');
    await press(page, 'Everything', 'All');
    await button(dialog(page), 'Create').click();
    await expect(row(page, 'Guests')).toBeVisible();
    expect((await group(page, 3)).permissions).toHaveLength(21 * 4 + 2);
  });
});

test('the keyboard reaches each box with the arrow keys, and Tab leaves the table', async ({ page }) => {
  await edit(page, 'bert');
  await dialog(page).getByRole('combobox', { name: 'Groups' }).focus();
  // One press leaves the list of groups, and the next one is in the table.
  await expect(async () => {
    await page.keyboard.press('Tab');
    await expect(dialog(page).getByRole('row', { name: 'Everything' })).toBeFocused({ timeout: 100 });
  }).toPass();
  for (let presses = 0; presses < 2; presses += 1) await page.keyboard.press('ArrowRight');
  await expect(box(page, 'Everything', 'All')).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(box(page, 'Documents and labels', 'All')).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(box(page, 'Documents', 'All')).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowRight');
  await expect(box(page, 'Notes', 'Add')).toBeFocused();
  await page.keyboard.press('Space');
  await expect(box(page, 'Notes', 'Add')).toBeChecked();
  await page.keyboard.press('Tab');
  await expect(dialog(page).getByRole('grid').locator(':focus')).toHaveCount(0);
  await expect(dialog(page).locator(':focus')).toHaveCount(1);
});
