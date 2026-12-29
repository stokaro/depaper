import type { Page } from '@playwright/test';
import { systemStatus } from '../dev/status.ts';
import { serverSettings } from '../dev/trash.ts';
import { asUser, expect, ownDocument, ownUser, test } from './test.ts';

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const box = (page: Page, name: string) => page.getByRole('checkbox', { name, exact: true });
const tab = (page: Page, name: string) =>
  page.getByRole('navigation', { name: 'Parts of the settings' }).getByRole('link', { name, exact: true });
const menu = (page: Page) => page.getByRole('navigation', { name: 'Main navigation' });
const color = (page: Page) => page.getByRole('textbox', { name: 'Color of buttons and links', exact: true });
const saved = (page: Page) => page.getByRole('status').filter({ hasText: /^Saved\.$/ });
const question = (page: Page) => page.getByRole('alertdialog', { name: 'Save your changes first?' });
const leaving = (page: Page) => page.getByRole('alertdialog', { name: 'Leave without saving?' });

/** Opens the page and waits until the form is there. */
const open = async (page: Page, address = 'settings') => {
  await page.goto(address);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Settings');
  await expect(page.locator('main form')).toBeVisible();
};
test('an old administration bookmark opens personal settings', async ({ page }) => {
  await open(page, 'admin/');
  await expect(page).toHaveURL(/\/settings\/?$/);
});

const pick = async (page: Page, field: string, option: string | RegExp) => {
  await page.getByRole('button', { name: new RegExp(`${field}$`) }).click();
  await page.getByRole('option', { name: option }).click();
};
/** The color of everything that can be pressed. */
const press = (page: Page) =>
  page.evaluate(() => document.documentElement.style.getPropertyValue('--press').slice(11, 18));

test('one save stores the changes of all parts, under the names that other clients know', async ({
  page,
}) => {
  const stored = await asUser(page, { settings: { x_other: { a: 1 } } });
  await open(page);
  await expect(button(page, 'Save')).toHaveAttribute('aria-disabled', 'true');
  await expect(button(page, 'Cancel')).toHaveAttribute('aria-disabled', 'true');
  await box(page, 'Show only the icons').press('Space');
  await tab(page, 'Documents').click();
  await question(page).getByRole('button', { name: 'Save later' }).click();
  await expect(page).toHaveURL(/\/settings\/documents$/);
  await pick(page, 'Documents on a page', '25');
  await tab(page, 'Permissions').click();
  await question(page).getByRole('button', { name: 'Save later' }).click();
  await button(page, 'Empty the field: \u2068Owner\u2069').click();
  await tab(page, 'Notifications').click();
  await question(page).getByRole('button', { name: 'Save later' }).click();
  await box(page, 'Tell me when a file is in the archive').press('Space');
  // Nobody is asked twice about the same changes.
  await tab(page, 'General').click();
  await question(page).getByRole('button', { name: 'Save later' }).click();
  await tab(page, 'Notifications').click();
  await expect(page).toHaveURL(/\/settings\/notifications$/);
  await expect(question(page)).toHaveCount(0);

  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  await expect(button(page, 'Save')).toHaveAttribute('aria-disabled', 'true');
  expect(stored.writes).toBe(1);
  expect(stored.settings).toEqual({
    x_other: { a: 1 },
    slim_sidebar: true,
    documentListSize: 25,
    permissions: { default_owner: null },
    notifications: { consumer_success: false },
  });

  await page.reload();
  await expect(box(page, 'Tell me when a file is in the archive')).not.toBeChecked();
  await tab(page, 'Permissions').click();
  await expect(page.getByRole('combobox', { name: 'Owner' })).toHaveValue('');
  await tab(page, 'Documents').click();
  await expect(page.getByRole('button', { name: /Documents on a page$/ })).toContainText('25');
  await tab(page, 'General').click();
  await expect(box(page, 'Show only the icons')).toBeChecked();
});

test.describe('the look', () => {
  test('changes at once, and Cancel brings the saved one back', async ({ page }) => {
    await page.emulateMedia({ colorScheme: 'light' });
    const stored = await asUser(page, { settings: { theme: { color: '#7722aa' } } });
    await open(page);
    const dashboard = menu(page).getByRole('link', { name: 'Dashboard' });
    await expect(dashboard).toBeVisible();
    await box(page, 'Dashboard').press('Space');
    await expect(dashboard).toHaveCount(0);
    await box(page, 'Show only the icons').press('Space');
    await expect(menu(page).getByRole('link', { name: 'Mail' })).toHaveCSS('width', /^[34]\d/);
    await expect(box(page, 'Dark mode')).toHaveCount(0);
    await box(page, 'Use the light or dark mode of your system').press('Space');
    await box(page, 'Dark mode').press('Space');
    await expect(page.locator('html')).toHaveCSS('color-scheme', 'dark');
    await color(page).fill('#112233');
    expect(await press(page)).toBe('#112233');

    await button(page, 'Cancel').click();
    await expect(dashboard).toBeVisible();
    await expect(box(page, 'Dashboard')).toBeChecked();
    await expect(box(page, 'Dark mode')).toHaveCount(0);
    await expect(color(page)).toHaveValue('#7722aa');
    await expect(page.locator('html')).toHaveCSS('color-scheme', 'light dark');
    expect(await press(page)).toBe('#7722aa');
    await expect(button(page, 'Save')).toHaveAttribute('aria-disabled', 'true');
    expect(stored.writes).toBe(0);
  });

  test('is the saved one again after the user has left without saving', async ({ page }) => {
    await asUser(page, { settings: { theme: { color: '#7722aa' } } });
    await page.goto('dashboard');
    await menu(page).getByRole('link', { name: 'Settings' }).click();
    await color(page).fill('#aa1122');
    expect(await press(page)).toBe('#aa1122');
    await menu(page).getByRole('link', { name: 'Documents' }).click();
    await leaving(page).getByRole('button', { name: 'Stay here' }).click();
    await expect(color(page)).toHaveValue('#aa1122');
    await page.goBack();
    await leaving(page).getByRole('button', { name: 'Leave and discard' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Dashboard');
    expect(await press(page)).toBe('#7722aa');
    // Nothing is left of the entry.
    await menu(page).getByRole('link', { name: 'Settings' }).click();
    await expect(color(page)).toHaveValue('#7722aa');
  });

  test('of the navigation follows the last thing that the user does', async ({ page }) => {
    const stored = await asUser(page, { settings: {} });
    await open(page);
    await color(page).fill('#aa1122');
    await box(page, 'Show only the icons').press('Space');
    await button(page, 'Show the names of the pages').click();
    await expect(box(page, 'Show only the icons')).not.toBeChecked();
    await expect(menu(page).getByRole('link', { name: 'Dashboard' })).toHaveCSS('width', /^2\d\d/);
    // The other entry is still there, and still not saved.
    await expect(color(page)).toHaveValue('#aa1122');
    await expect.poll(() => stored.settings).toEqual({ slim_sidebar: false });
  });
});

for (const way of ['a reload', 'closing the tab']) {
  test(`the browser asks before ${way}`, async ({ page }) => {
    await asUser(page, { settings: {} });
    await open(page, 'settings/notifications');
    await box(page, 'Tell me when a file could not be added').press('Space');
    const asked = page.waitForEvent('dialog');
    if (way === 'a reload') void page.reload().catch(() => {});
    else void page.close({ runBeforeUnload: true });
    expect((await asked).type()).toBe('beforeunload');
    await (await asked).dismiss();
    await expect(box(page, 'Tell me when a file could not be added')).not.toBeChecked();
  });
}

test.describe('the question before another part', () => {
  test('can save at once, or stay', async ({ page }) => {
    const stored = await asUser(page, { settings: {} });
    await open(page, 'settings/documents');
    await box(page, 'Use notes').press('Space');
    await tab(page, 'General').click();
    await question(page).getByRole('button', { name: 'Stay here' }).click();
    await expect(page).toHaveURL(/\/settings\/documents$/);
    await expect(tab(page, 'General')).toBeFocused();
    await page.keyboard.press('Enter');
    await question(page).getByRole('button', { name: 'Save and go on' }).click();
    await expect(page).toHaveURL(/\/settings\/general$/);
    await expect(saved(page)).toBeVisible();
    expect(stored.settings).toEqual({ notes_enabled: false });
  });

  test('does not come without a change', async ({ page }) => {
    await asUser(page, { settings: {} });
    await open(page, 'settings/documents');
    await box(page, 'Use notes').press('Space');
    // The saved value is no change.
    await box(page, 'Use notes').press('Space');
    await expect(button(page, 'Save')).toHaveAttribute('aria-disabled', 'true');
    await tab(page, 'General').click();
    await expect(page).toHaveURL(/\/settings\/general$/);
  });
});

test.describe('the language', () => {
  test('changes at once, and a reload is offered after the save', async ({ page }) => {
    const stored = await asUser(page, { settings: {} });
    await open(page);
    await expect(page.getByText(/^Examples: \u2068\w{3} \d+, \d{4}/)).toBeVisible();
    await pick(page, 'Language', /^Deutsch/);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Einstellungen');
    await expect(page.getByText(/^Beispiele: \u2068\d\d\.\d\d\.\d{4}/)).toBeVisible();
    expect(stored.writes).toBe(0);
    await button(page, 'Speichern').click();
    await expect(page.getByText(/^Frühere Meldungen bleiben in der alten Sprache/)).toBeVisible();
    expect(stored.settings).toEqual({ language: 'de-de' });
    await button(page, 'Neu laden').click();
    await expect(page.getByText(/^Frühere Meldungen/)).toHaveCount(0);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Einstellungen');
    await page
      .getByRole('button', { name: /Datum$/ })
      .first()
      .click();
    const same = page.getByRole('option', { name: /^Wie die Sprache/ });
    await expect(same).toContainText(/\d\d\.\d\d\.\d{4}/);
  });

  test('of the dates and their length change the examples at once', async ({ page }) => {
    await asUser(page, { settings: {} });
    await open(page);
    await pick(page, 'Dates', /ISO 8601/);
    await expect(page.getByText(/^Examples: \u2068\d{4}-\d\d-\d\d\u2069/)).toBeVisible();
    await pick(page, 'Dates', /^Like the language/);
    await pick(page, 'Length of dates', /^Long/);
    await expect(page.getByText(/^Examples: \u2068[A-Z][a-z]{2,} \d+, \d{4}\u2069/)).toBeVisible();
    await button(page, 'Cancel').click();
    await expect(page.getByRole('button', { name: /Length of dates$/ })).toContainText('Medium');
  });

  test('without a translation says so, and stays stored', async ({ page }) => {
    const stored = await asUser(page, { settings: {} });
    await open(page);
    await page.getByRole('button', { name: /Language$/ }).click();
    await page
      .getByRole('group', { name: 'Not translated yet' })
      .getByRole('option', { name: /Tiếng Việt/ })
      .click();
    await expect(page.getByText('Depaper is not translated into this language yet.')).toBeVisible();
    await button(page, 'Save').click();
    await expect(saved(page)).toBeVisible();
    expect(stored.settings).toEqual({ language: 'vi-vn' });
    await page.reload();
    await expect(page.getByRole('button', { name: /Language$/ })).toContainText('Tiếng Việt');
    // Another setting does not touch it.
    await box(page, 'Show only the icons').press('Space');
    await button(page, 'Save').click();
    await expect.poll(() => stored.settings).toEqual({ language: 'vi-vn', slim_sidebar: true });
  });

  test('that another user has left behind goes, and comes back with Cancel', async ({
    page,
    context,
    baseURL,
  }) => {
    const stored = await asUser(page, { settings: {} });
    await context.addCookies([{ name: 'django_language', value: 'de-de', url: baseURL ?? '' }]);
    await page.goto('settings');
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Einstellungen');
    await pick(page, 'Sprache', /^Sprache des Browsers/);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Settings');
    await button(page, 'Cancel').click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Einstellungen');
    await pick(page, 'Sprache', /^Sprache des Browsers/);
    await button(page, 'Save').click();
    await expect(saved(page)).toBeVisible();
    expect(stored.settings).toEqual({ language: '' });
  });
});

test.describe('the color', () => {
  test('can be typed in several forms, chosen, left to chance and taken away', async ({ page }) => {
    const stored = await asUser(page, { settings: {} });
    await open(page);
    const field = color(page);
    await expect(field).toHaveValue('');
    await expect(button(page, 'Empty the field: \u2068Color of buttons and links\u2069')).toHaveCount(0);
    // The short form is on the way to each long one, so it waits for the end.
    await field.pressSequentially('#a27');
    expect(await press(page)).toBe('');
    await page.keyboard.press('Tab');
    await expect(field).toHaveValue('#aa2277');
    expect(await press(page)).toBe('#aa2277');
    await field.fill('7722AA');
    expect(await press(page)).toBe('#7722aa');
    await page.getByLabel('Pick from a palette').fill('#334455');
    await expect(field).toHaveValue('#334455');
    await button(page, 'Random color').click();
    await expect(field).toHaveValue(/^#[0-9a-f]{6}$/);
    await expect(field).not.toHaveValue('#334455');
    await button(page, 'Empty the field: \u2068Color of buttons and links\u2069').click();
    await expect(field).toBeFocused();
    await expect(field).toHaveValue('');
    expect(await press(page)).toBe('');
    await expect(button(page, 'Save')).toHaveAttribute('aria-disabled', 'true');
    await field.fill('#445566');
    await page.keyboard.press('Enter');
    await expect(saved(page)).toBeVisible();
    expect(stored.settings).toEqual({ theme: { color: '#445566' } });
  });

  test('that is none stops a save and gets the focus, also from another part', async ({ page }) => {
    const stored = await asUser(page, { settings: { theme: { color: '#7722aa' } } });
    await open(page);
    await color(page).fill('purple');
    await tab(page, 'Notifications').click();
    await question(page).getByRole('button', { name: 'Save later' }).click();
    await box(page, 'Tell me when a file is in the archive').press('Space');
    await button(page, 'Save').click();
    await expect(page).toHaveURL(/\/settings\/general$/);
    await expect(color(page)).toBeFocused();
    await expect(color(page)).toHaveValue('purple');
    await expect(page.getByRole('alert')).toContainText('Color of buttons and links');
    expect(stored.writes).toBe(0);
    // The interface has kept the color before it.
    expect(await press(page)).toBe('#7722aa');
    await color(page).fill('#112233');
    await button(page, 'Save').click();
    await expect(saved(page)).toBeVisible();
    expect(stored.settings).toEqual({
      theme: { color: '#112233' },
      notifications: { consumer_success: false },
    });
  });
});

test.describe('while a save is under way', () => {
  /** Holds each save back until the test lets it go. */
  const holdBack = async (page: Page) => {
    let release = () => {};
    const isReleased = new Promise<void>((done) => {
      release = done;
    });
    await page.route('**/api/ui_settings/', async (route) => {
      if (route.request().method() === 'POST') await isReleased;
      await route.fallback();
    });
    return () => release();
  };

  test('a choice that goes back to the former value is not lost', async ({ page }) => {
    const stored = await asUser(page, { settings: {} });
    await open(page);
    const release = await holdBack(page);
    await box(page, 'Show only the icons').press('Space');
    await button(page, 'Save').click();
    await expect(button(page, 'Saving')).toBeVisible();
    await box(page, 'Show only the icons').press('Space');
    release();
    await expect.poll(() => stored.settings).toEqual({ slim_sidebar: true });
    await expect(button(page, 'Save')).not.toHaveAttribute('aria-disabled');
    await expect(box(page, 'Show only the icons')).not.toBeChecked();
    await expect(saved(page)).toHaveCount(0);
    await button(page, 'Save').click();
    await expect(saved(page)).toBeVisible();
    expect(stored.settings).toEqual({ slim_sidebar: false });
  });

  test('another part opens without a question', async ({ page }) => {
    await asUser(page, { settings: {} });
    await open(page);
    const release = await holdBack(page);
    await box(page, 'Show only the icons').press('Space');
    await button(page, 'Save').click();
    await tab(page, 'Notifications').click();
    await expect(page).toHaveURL(/\/settings\/notifications$/);
    await expect(question(page)).toHaveCount(0);
    release();
    await expect(saved(page)).toBeVisible();
  });

  test('a user who leaves reads the result on the next page', async ({ page }) => {
    const stored = await asUser(page, { settings: {} });
    await open(page);
    const release = await holdBack(page);
    await box(page, 'Show only the icons').press('Space');
    await button(page, 'Save').click();
    await menu(page).getByRole('link', { name: 'Dashboard' }).click();
    await leaving(page).getByRole('button', { name: 'Leave and discard' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Dashboard');
    release();
    await expect(page.getByText('Your settings are saved.')).toBeVisible();
    await expect(button(page, 'Show the names of the pages')).toBeVisible();
    expect(stored.settings).toEqual({ slim_sidebar: true });
  });
});

test.describe('when no answer comes to a save', () => {
  test.use({
    expectedMessages: [/Failed to load|Failed to fetch|Load failed|NetworkError|access control/],
  });

  test('the page looks what the server has, and says that', async ({ page }) => {
    const stored = await asUser(page, { settings: { x_other: 1 } });
    await open(page);
    let silence: 'stored' | 'lost' = 'stored';
    await page.route('**/api/ui_settings/', async (route) => {
      if (route.request().method() !== 'POST') return route.fallback();
      if (silence === 'stored') stored.settings = route.request().postDataJSON().settings;
      await route.abort();
    });
    await box(page, 'Show only the icons').press('Space');
    await button(page, 'Save').click();
    await expect(saved(page)).toBeVisible();
    expect(stored.settings).toEqual({ x_other: 1, slim_sidebar: true });

    silence = 'lost';
    await box(page, 'Show only the icons').press('Space');
    await button(page, 'Save').click();
    await expect(page.getByRole('alert').filter({ hasText: 'Nothing was saved.' })).toBeVisible();
    await expect(box(page, 'Show only the icons')).not.toBeChecked();
    await button(page, 'Cancel').click();
    await expect(box(page, 'Show only the icons')).toBeChecked();
  });
});

test.describe('when the server refuses a save', () => {
  test.use({ expectedMessages: [/status of (?:403|500)/] });

  test('at another place, the settings page can save the choice', async ({ page }) => {
    const stored = await asUser(page, { settings: {} });
    let isRefused = true;
    await page.route('**/api/ui_settings/', (route) =>
      route.request().method() === 'POST' && isRefused
        ? route.fulfill({ status: 500, json: {} })
        : route.fallback(),
    );
    await page.goto('dashboard');
    await button(page, 'Show only the icons').click();
    await expect(page.getByText('Your choice could not be saved.').first()).toBeVisible();
    await menu(page).getByRole('link', { name: 'Settings' }).click();
    await expect(box(page, 'Show only the icons')).toBeChecked();
    isRefused = false;
    await button(page, 'Save').click();
    await expect(saved(page)).toBeVisible();
    expect(stored.settings).toEqual({ slim_sidebar: true });
  });

  test('the entries stay, the reason is there, and Cancel still works', async ({ page }) => {
    const stored = await asUser(page, { settings: { theme: { color: '#7722aa' } } });
    await open(page);
    await color(page).fill('#112233');
    let status = 500;
    await page.route('**/api/ui_settings/', (route) =>
      route.request().method() === 'POST' && status !== 200
        ? route.fulfill({ status, json: {} })
        : route.fallback(),
    );
    await button(page, 'Save').click();
    await expect(page.getByRole('alert')).toContainText('The server has a problem.');
    await expect(page.getByRole('alert')).toContainText('Nothing was saved. Your entries are still here.');
    await expect(color(page)).toHaveValue('#112233');
    // The button goes away with its message, and the keyboard goes on at the one for the same thing.
    await button(page, 'Try again').press('Enter');
    await expect(button(page, 'Save')).toBeFocused();
    await expect(page.getByRole('alert')).toContainText('The server has a problem.');
    status = 200;
    await button(page, 'Try again').press('Enter');
    await expect(saved(page)).toBeVisible();
    await expect(button(page, 'Save')).toBeFocused();
    expect(stored.settings).toEqual({ theme: { color: '#112233' } });

    status = 500;
    await color(page).fill('#445566');
    await button(page, 'Save').click();
    await expect(page.getByRole('alert')).toContainText('The server has a problem.');
    // The next message replaces it, and it does not come back when the field is right again.
    await color(page).fill('purple');
    await button(page, 'Save').click();
    await expect(page.getByRole('alert')).toContainText('Complete these fields first');
    await color(page).fill('#445566');
    await expect(page.getByRole('alert')).toHaveCount(0);
    await button(page, 'Cancel').click();
    await expect(page.getByRole('alert')).toHaveCount(0);
    await expect(color(page)).toHaveValue('#112233');
    expect(await press(page)).toBe('#112233');
  });

  test('because the right is gone, the reason and the way back stay', async ({ page }) => {
    const all = await (await page.request.get('api/ui_settings/')).json();
    const rights = { now: all.permissions as string[] };
    await page.route('**/api/ui_settings/', (route) => {
      if (route.request().method() === 'GET') {
        return route.fulfill({ json: { ...all, settings: {}, permissions: rights.now } });
      }
      rights.now = ['view_uisettings', 'change_uisettings'];
      return route.fulfill({ status: 403, json: { detail: 'You need the permission.' } });
    });
    await open(page);
    await color(page).fill('#112233');
    await button(page, 'Save').click();
    await expect(page.getByRole('alert')).toContainText('You do not have the right to do this.');
    await expect(page.getByText(/You can see your settings, but not change them/)).toBeVisible();
    await expect(button(page, 'Save')).toHaveAttribute('aria-disabled', 'true');
    await button(page, 'Cancel').press('Enter');
    await expect(color(page)).toHaveValue('');
    await expect(button(page, 'Save')).toHaveCount(0);
    await expect(page.getByRole('main')).toBeFocused();
  });
});

test.describe('a user without the right', () => {
  test('to save sees the settings and why they cannot be changed', async ({ page }) => {
    await asUser(page, { permissions: ['view_uisettings'], settings: { theme: { color: '#7722aa' } } });
    await open(page, 'settings/general');
    await expect(page.getByText(/not change them.*add_uisettings/)).toBeVisible();
    await expect(button(page, 'Save')).toHaveCount(0);
    await expect(color(page)).toHaveAttribute('readonly', '');
    await expect(page.getByLabel('Pick from a palette')).toBeDisabled();
    await expect(page.getByRole('button', { name: /Language$/ })).toBeDisabled();
    // Only entries that this user has in the navigation can be hidden.
    await expect(page.getByRole('group', { name: 'Visible entries' }).getByRole('checkbox')).toHaveCount(2);
    await box(page, 'Dashboard').press('Space');
    await expect(box(page, 'Dashboard')).toBeChecked();
    await tab(page, 'Permissions').click();
    await expect(page.getByRole('combobox', { name: 'Owner' })).toHaveAttribute('readonly', '');
    await tab(page, 'Documents').click();
    await expect(page.getByRole('button', { name: /Documents on a page$/ })).toBeDisabled();
    // The page of a document has no names for this user.
    const fields = page.getByRole('group', { name: 'Visible fields' });
    await expect(fields.getByRole('checkbox')).toHaveCount(1);
    await expect(fields.getByRole('checkbox', { name: 'Archive serial number' })).toBeVisible();
  });

  test('to change the settings comes to a part only with its address', async ({ page }) => {
    await asUser(page, { permissions: ['view_uisettings', 'add_uisettings'] });
    await page.goto('settings');
    await expect(page).toHaveURL(/\/dashboard$/);
    await expect(
      page.getByText(/You do not have the right to open this page: .Settings/).first(),
    ).toBeVisible();
    await open(page, 'settings/notifications');
    await box(page, 'Tell me when a file is in the archive').press('Space');
    await button(page, 'Save').click();
    await expect(saved(page)).toBeVisible();
  });
});

test.describe('new objects', () => {
  test('have the chosen owner and access', async ({ page, context }) => {
    await ownUser(context);
    await open(page, 'settings/permissions');
    await expect(page.getByText(/^New objects that you create here/)).toBeVisible();
    await expect(page.getByText('An object without an owner is open to everybody.')).toBeVisible();
    const viewers = page.getByRole('group', { name: 'Who may see it' });
    const field = viewers.getByRole('combobox', { name: 'Users' });
    await field.fill('bert');
    await page.keyboard.press('Enter');
    await expect(viewers.getByRole('row', { name: 'bert' })).toBeVisible();
    await button(page, 'Save').click();
    await expect(saved(page)).toBeVisible();
    const { settings } = await (await page.request.get('api/ui_settings/')).json();
    // The user is the owner without a choice, and the page does not store one.
    expect(settings).toEqual({
      ...serverSettings,
      whats_new: { last_seen_version: serverSettings.depaper_version },
      permissions: { default_view_users: [2] },
    });

    await page.goto(`documents/${ownDocument(278)}/details`);
    await button(page, 'New tag').click();
    const name = `Zz ${Math.random()}`;
    await page.getByRole('dialog', { name: 'New tag' }).getByRole('textbox', { name: 'Name' }).fill(name);
    const creation = page.waitForRequest((request) => /\/api\/tags\/$/.test(request.url()));
    await button(page, 'Create').click();
    const { user } = await (await page.request.get('api/ui_settings/')).json();
    expect((await creation).postDataJSON()).toMatchObject({
      name,
      owner: user.id,
      set_permissions: { view: { users: [2], groups: [] }, change: { users: [], groups: [] } },
    });
    await expect(page.getByRole('row', { name })).toBeVisible();
  });

  test('have the choice that was made last, also on another device, and the dialog names the owner', async ({
    page,
  }) => {
    const stored = await asUser(page, { settings: { permissions: { default_view_users: [2, 3] } } });
    const create = async () => {
      await button(page, 'New tag').click();
      const dialog = page.getByRole('dialog', { name: 'New tag' });
      await dialog.getByRole('textbox', { name: 'Name' }).fill(`Zz ${Math.random()}`);
      return dialog;
    };
    const sent = async () => {
      const creation = page.waitForRequest((request) => /\/api\/tags\/$/.test(request.url()));
      await button(page, 'Create').click();
      const { name: _name, ...access } = (await creation).postDataJSON();
      await expect(page.getByRole('dialog', { name: 'New tag' })).toHaveCount(0);
      return access;
    };
    await page.goto(`documents/${ownDocument(279)}/details`);
    await expect(await create()).not.toContainText(/gets no owner|belongs to somebody else/);
    // Another device takes the access away from one of the two.
    stored.settings = { permissions: { default_view_users: [3] } };
    expect(await sent()).toMatchObject({ set_permissions: { view: { users: [3] } } });
    stored.settings = { permissions: { default_owner: null } };
    const withNobody = await create().then(sent);
    expect(withNobody.owner).toBe(null);
    expect(withNobody).not.toHaveProperty('set_permissions');
    await expect(await create()).toContainText('it gets no owner. Everybody');
    await button(page, 'Cancel').click();
    stored.settings = { permissions: { default_owner: 2 } };
    const withBert = await create().then(sent);
    expect(withBert.owner).toBe(2);
    expect(withBert).not.toHaveProperty('set_permissions');
    await expect(await create()).toContainText('it belongs to somebody else');
    // An administrator deletes the account of this owner. The server then removes the choice.
    stored.settings = { permissions: {} };
    const withoutChoice = await sent();
    expect(withoutChoice.owner).toBe(1);
    expect(withoutChoice).not.toHaveProperty('set_permissions');
    await expect(await create()).not.toContainText(/gets no owner|belongs to somebody else/);
  });

  test('need a name that exists', async ({ page }) => {
    const stored = await asUser(page, { is_superuser: false, settings: {} });
    await open(page, 'settings/permissions');
    const owner = page.getByRole('combobox', { name: 'Owner' });
    // Without a choice, new objects belong to their author.
    await expect(owner).toHaveValue('Anna Example');
    await owner.fill('Nobody');
    await page.keyboard.press('Tab');
    await button(page, 'Save').click();
    await expect(owner).toBeFocused();
    await expect(page.getByRole('alert')).toContainText('Complete these fields first: \u2068Owner\u2069');
    expect(stored.writes).toBe(0);
    await owner.fill('bert');
    await page.keyboard.press('Enter');
    await expect(page.getByText('you may lose your own access')).toBeVisible();
    await button(page, 'Save').click();
    await expect.poll(() => stored.settings).toEqual({ permissions: { default_owner: 2 } });
    // The own name is a choice again now.
    await owner.fill('Anna');
    await page.keyboard.press('Enter');
    await button(page, 'Save').click();
    await expect.poll(() => stored.settings).toEqual({ permissions: { default_owner: 1 } });
  });
});

test.describe('the check for new versions', () => {
  const field = (page: Page) => page.getByRole('button', { name: /Look for new versions$/ });

  test('stays undecided until the user decides, and has an address', async ({ page }) => {
    const stored = await asUser(page, { settings: {} });
    await open(page, 'settings#update-checking');
    await expect(page.getByRole('region', { name: 'New versions of Depaper' })).toBeFocused();
    await expect(field(page)).toBeInViewport();
    await expect(field(page)).toContainText('Not decided');
    await expect(page.getByText(/asks GitHub for the latest Depaper release/)).toBeVisible();
    await box(page, 'Show only the icons').press('Space');
    await button(page, 'Save').click();
    await expect(saved(page)).toBeVisible();
    expect(stored.settings).toEqual({ slim_sidebar: true });
    await pick(page, 'Look for new versions', /^No$/);
    await button(page, 'Save').click();
    await expect
      .poll(() => stored.settings)
      .toEqual({ slim_sidebar: true, update_checking: { enabled: false } });
  });

  test('names the answer of the administrator', async ({ page }) => {
    await asUser(page, { settings: { update_checking: { backend_setting: true } } });
    await open(page);
    await expect(field(page)).toContainText('Like the server: \u2068Yes\u2069');
  });
});

test('the source of suggestions is there only with AI', async ({ page }) => {
  const stored = await asUser(page, { settings: { ai_enabled: false } });
  await open(page, 'settings/documents');
  await expect(box(page, 'Ask for suggestions when you open a document from the inbox')).toBeVisible();
  const source = page.getByRole('button', { name: /Source of the suggestions$/ });
  await expect(source).toHaveCount(0);
  stored.settings = { ai_enabled: true, document_editing: { suggestion_source: 'both' } };
  await page.reload();
  await expect(source).toContainText('Both');
});

test('the keys without Ctrl can be switched off here too', async ({ page }) => {
  const stored = await asUser(page, { settings: {} });
  await open(page);
  await box(page, 'Use single letters and signs as keys').press('Space');
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  expect(stored.settings).toEqual({ depaper: { single_keys: false } });
  await page.keyboard.press('h');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Settings');
});

test('hidden fields go away from the page of a document', async ({ page }) => {
  const stored = await asUser(page, {
    settings: { document_details: { hidden_fields: ['later', 'tags'] } },
  });
  await open(page, 'settings/documents');
  await expect(box(page, 'Tags')).not.toBeChecked();
  await box(page, 'Storage path').press('Space');
  await box(page, 'Tags').press('Space');
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  // Another client knows more fields than Depaper.
  expect(stored.settings).toEqual({ document_details: { hidden_fields: ['storage_path', 'later'] } });
  await page.goto('documents/12/details');
  await expect(page.getByRole('combobox', { name: 'Tags' })).toBeVisible();
  await expect(page.getByRole('combobox', { name: 'Storage path' })).toHaveCount(0);
});

test('an unknown part leads to the first one', async ({ page }) => {
  await page.goto('settings/no-such-part');
  await expect(page).toHaveURL(/\/settings\/general$/);
  await expect(tab(page, 'General')).toHaveAttribute('aria-current', 'page');
});

test('a change in another tab appears, and is not undone by a save', async ({ context }) => {
  await ownUser(context);
  const [first, second] = [await context.newPage(), await context.newPage()];
  await open(first, 'settings/notifications');
  await open(second, 'settings/notifications');
  await box(first, 'Tell me when a file is in the archive').press('Space');
  await box(second, 'Tell me when a file could not be added').press('Space');
  await button(first, 'Save').click();
  await expect(saved(first)).toBeVisible();
  await expect(box(second, 'Tell me when a file is in the archive')).not.toBeChecked();
  await button(second, 'Save').click();
  await expect(saved(second)).toBeVisible();
  const { settings } = await (await second.request.get('api/ui_settings/')).json();
  expect(settings).toEqual({
    ...serverSettings,
    whats_new: { last_seen_version: serverSettings.depaper_version },
    notifications: { consumer_success: false, consumer_failed: false },
  });
});

test.describe('the state of the server', () => {
  const state = (page: Page) => page.getByRole('button', { name: /^State of the server/ });
  const dialog = (page: Page) => page.getByRole('dialog', { name: 'State of the server' });
  const line = (page: Page, name: string) => dialog(page).getByRole('listitem').filter({ hasText: name });
  /** The answer of the server, with some changes. */
  const answer = (page: Page, change: (status: ReturnType<typeof systemStatus>) => void) =>
    page.route('**/api/status/', (route) => {
      const status = systemStatus();
      change(status);
      return route.fulfill({ json: status });
    });
  const isFine = ({ tasks, depaper }: ReturnType<typeof systemStatus>) => {
    Object.assign(tasks, { classifier_status: 'OK', classifier_error: null });
    Object.assign(tasks, { sanity_check_status: 'OK', sanity_check_error: null });
    depaper.folders = depaper.folders.map((folder) => ({ ...folder, status: 'OK', error: null }));
  };

  test('is a mark on the button, and the dialog names the problem', async ({ page }) => {
    await answer(page, isFine);
    await open(page);
    await expect(state(page)).toHaveAccessibleName(/Everything works\.$/);
    await answer(page, (status) => {
      isFine(status);
      Object.assign(status.tasks, { celery_status: 'ERROR', celery_error: 'No background task starts.' });
    });
    await expect(state(page)).toHaveAccessibleName(/There is a problem\.$/, { timeout: 12_000 });
    await state(page).click();
    await expect(line(page, 'Queue')).toContainText('No background task starts.');
    await expect(line(page, 'Queue')).toContainText('Problem');
    await expect(line(page, 'Search index')).toContainText('Works');
  });

  test('follows a check that a superuser has started, without a reload', async ({ page }) => {
    let step: 'new' | 'started' | 'success' = 'new';
    await answer(page, ({ tasks }) => {
      if (step !== 'success') return;
      const sanity_check_last_run = new Date().toISOString();
      Object.assign(tasks, { sanity_check_status: 'OK', sanity_check_error: null, sanity_check_last_run });
    });
    await page.route('**/api/tasks/run/', (route) => {
      expect(route.request().postDataJSON()).toEqual({ task_type: 'sanity_check' });
      step = 'started';
      return route.fulfill({ json: { task_id: 'check-1' } });
    });
    await page.route(/\/api\/tasks\/\?.*task_id=check-1/, (route) =>
      route.fulfill({ json: { count: 1, next: null, previous: null, results: [{ status: step }] } }),
    );
    await open(page);
    await state(page).click();
    await expect(line(page, 'Check of the files')).toContainText('The files have not been checked yet.');
    const start = line(page, 'Check of the files').getByRole('button', {
      name: /^(?:Start now|Is running): /,
    });
    await start.click();
    await expect(start).toHaveText('Is running');
    await page.keyboard.press('Escape');
    await expect(dialog(page)).toHaveCount(0);
    await state(page).click();
    await expect(start).toBeDisabled();
    await expect(start).toHaveText('Is running');
    step = 'success';
    await expect(line(page, 'Check of the files')).toContainText('Works');
    await expect(start).toHaveText('Start now');
  });

  test('shows the broker choice and outstanding migrations on demand', async ({ page }) => {
    await answer(page, ({ database }) => {
      database.migration_status.unapplied_migrations = ['0019_example', '0020_another'];
    });
    await open(page);
    await state(page).click();
    await expect(dialog(page)).toContainText('Message broker');
    await expect(dialog(page)).toContainText('Not needed');
    await expect(dialog(page).getByText('0019_example')).not.toBeVisible();
    await dialog(page).getByText('Pending migrations').click();
    for (const name of ['0019_example', '0020_another']) {
      await expect(dialog(page).getByText(name)).toBeVisible();
    }
  });

  test.describe('when a request fails', () => {
    test.use({ expectedMessages: [/status of (?:403|500|504)/] });

    test('a lost start reply warns about another job', async ({ page }) => {
      await page.route('**/api/tasks/run/', (route) => route.fulfill({ status: 504, json: {} }));
      await open(page);
      await state(page).click();
      const check = line(page, 'Check of the files');
      await check.getByRole('button', { name: /^Start now/ }).click();
      await expect(page.getByText(/Check the task list before starting it again/)).toBeVisible();
    });

    test('a failed task lookup offers a retry without starting another check', async ({ page }) => {
      await page.route('**/api/tasks/run/', (route) => route.fulfill({ json: { task_id: 'check-2' } }));
      let failed = true;
      await page.route(/\/api\/tasks\/\?.*task_id=check-2/, (route) =>
        failed
          ? route.fulfill({ status: 500, json: {} })
          : route.fulfill({ json: { count: 1, results: [{ status: 'success' }] } }),
      );
      await open(page);
      await state(page).click();
      const check = line(page, 'Check of the files');
      await check.getByRole('button', { name: /^Start now/ }).click();
      await expect(check).toContainText('The task status is unknown.');
      await expect(check.getByRole('button', { name: /^Start now/ })).toHaveCount(0);
      failed = false;
      await check.getByRole('button', { name: /Try again/ }).click();
      await expect(check.getByRole('button', { name: /^Start now/ })).toBeEnabled();
    });

    test('a failed refresh takes precedence over an old good answer', async ({ page }) => {
      await answer(page, isFine);
      await open(page);
      await expect(state(page)).toHaveAccessibleName(/Everything works\.$/);
      await page.route('**/api/status/', (route) => route.fulfill({ status: 500, json: {} }));
      await state(page).click();
      await expect(dialog(page)).toContainText('The states below are from the last answer.');
      await page.keyboard.press('Escape');
      await expect(state(page)).toHaveAccessibleName(/There is a problem\.$/);
    });

    test('closes an open status when the server withdraws access', async ({ page }) => {
      await asUser(page, { permissions: ['view_uisettings', 'view_system_monitoring'] });
      await page.goto('dashboard');
      const account = page.getByRole('button', { name: /your account/ });
      await account.click();
      const entry = page.getByRole('menuitem', { name: 'State of the server' });
      await entry.click();
      await expect(line(page, 'Check of the files')).toBeVisible();
      await asUser(page, { permissions: ['view_uisettings'] });
      let requests = 0;
      await page.route('**/api/status/', (route) =>
        route.fulfill({ status: ++requests === 1 ? 403 : 500, json: {} }),
      );
      await expect(dialog(page)).toHaveCount(0, { timeout: 12_000 });
      await account.click();
      await expect(entry).toHaveCount(0);
      expect(requests).toBe(1);
    });

    test('the monitoring right alone opens a read-only status', async ({ page }) => {
      await page.addInitScript(() => {
        Object.defineProperty(navigator, 'clipboard', {
          value: { writeText: async () => Promise.reject(new Error('Denied')) },
        });
      });
      await asUser(page, { permissions: ['view_system_monitoring'] });
      await page.route('**/api/ui_settings/', (route) => route.fulfill({ status: 403, json: {} }));
      await page.goto('settings');
      await expect(page.getByText(/view_uisettings/)).toBeVisible();
      await state(page).click({ timeout: 7_000 });
      await expect(line(page, 'Check of the files')).toBeVisible();
      await expect(page.getByRole('button', { name: /^Start now/ })).toHaveCount(0);
      await expect(menu(page)).toHaveCount(0);
      await button(page, 'Copy for an error report').click();
      await expect(page.getByText('The browser did not copy the report.')).toBeVisible();
    });

    test('a temporary error keeps a read-only monitor open', async ({ page }) => {
      await asUser(page, { permissions: ['view_system_monitoring'] });
      await page.route('**/api/ui_settings/', (route) => route.fulfill({ status: 403, json: {} }));
      await page.goto('settings');
      await expect(state(page)).toBeVisible();
      await page.route('**/api/status/', (route) => route.fulfill({ status: 500, json: {} }));
      await state(page).click();
      await expect(dialog(page)).toContainText('The states below are from the last answer.');
      await expect(dialog(page).getByRole('button', { name: 'Try again' })).toBeVisible();
    });
  });

  test('goes into an error report as JSON', async ({ page }) => {
    await page.addInitScript(() => {
      Object.defineProperty(navigator, 'clipboard', {
        value: { writeText: async (text: string) => void Object.assign(window, { copied: text }) },
      });
    });
    await open(page);
    await state(page).click();
    await button(page, 'Copy for an error report').click();
    const copied = await page.evaluate(() => (window as unknown as { copied: string }).copied);
    const report = JSON.parse(copied);
    expect(report.depaper_version).toBe('0.1.0');
    expect(report.live_connection).toMatch(/^(?:OK|WARNING)$/);
  });

  test('is for people who watch the system, and only a superuser starts something', async ({ page }) => {
    await asUser(page, { permissions: ['view_uisettings', 'change_uisettings'] });
    await open(page);
    await expect(state(page)).toHaveCount(0);
    // Without the right for the settings, there is no such page. The user menu leads there too.
    await asUser(page, { permissions: ['view_uisettings', 'view_system_monitoring'] });
    await page.goto('dashboard');
    await page.getByRole('button', { name: /your account/ }).click();
    await page.getByRole('menuitem', { name: 'State of the server' }).click();
    await expect(line(page, 'Check of the files')).toBeVisible();
    await expect(page.getByRole('button', { name: /^Start now/ })).toHaveCount(0);
  });

  test('says that the page is older than the server', async ({ page }) => {
    await answer(page, (status) => Object.assign(status, { depaper_version: '0.2.0' }));
    await open(page);
    await state(page).click();
    await expect(dialog(page)).toContainText(/version \W*0\.2\.0\W* now, and this page is from \W*0\.1\.0/);
  });
});
