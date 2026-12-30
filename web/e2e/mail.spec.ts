import type { Locator, Page } from '@playwright/test';
import type { components } from '../src/api/schema.ts';
import { asUser, expect, ownArchive, test } from './test.ts';

type MailAccount = components['schemas']['MailAccount'];
type MailRule = components['schemas']['MailRule'];

const button = (place: Locator | Page, name: string | RegExp) =>
  place.getByRole('button', { name, exact: typeof name === 'string' });
const field = (place: Locator | Page, name: string) => place.getByRole('textbox', { name, exact: true });
const dialog = (page: Page) => page.getByRole('dialog', { name: /mail (account|rule)$/ });
const row = (page: Page, name: string) => page.getByRole('row', { name: new RegExp(`^\\W*${name}\\b`) });
const notice = (page: Page, text: RegExp) => page.getByRole('alertdialog').filter({ hasText: text });
/** A field with a fixed number of choices. */
const choose = async (page: Page, now: string, next: string) => {
  await button(dialog(page), new RegExp(`^${now}`)).click();
  await page.getByRole('option', { name: next, exact: true }).click();
};
const pick = async (page: Page, name: string, value: string) => {
  await page.getByRole('combobox', { name, exact: true }).fill(value);
  await page.getByRole('option', { name: value }).click();
};

const accounts = async (page: Page): Promise<MailAccount[]> =>
  (await (await page.request.get('api/mail_accounts/')).json()).results;
const rules = async (page: Page): Promise<MailRule[]> =>
  (await (await page.request.get('api/mail_rules/')).json()).results;

/** The bodies of the requests for mail objects, in their order. */
function sent(page: Page): { method: string; path: string; data: Record<string, unknown> }[] {
  const all: { method: string; path: string; data: Record<string, unknown> }[] = [];
  page.on('request', (request) => {
    const path = /\/api\/((?:mail|processed)_\w+\/.*)$/.exec(request.url())?.[1];
    if (path && request.method() !== 'GET')
      all.push({ method: request.method(), path, data: request.postDataJSON() ?? {} });
  });
  return all;
}

test.beforeEach(async ({ page }) => {
  await ownArchive(page);
});

test.describe('connecting a mail provider', () => {
  const links = {
    gmail_oauth_url: 'https://accounts.google.com/o/oauth2/v2/auth?state=first',
    outlook_oauth_url: 'https://login.microsoftonline.com/common/oauth2/v2.0/authorize?state=one',
  };

  test('uses fresh settings for each connection', async ({ page }) => {
    await page.request.post('api/ui_settings/', { data: { settings: links } });
    await page.goto('mail');
    const google = button(page, 'Connect Gmail');
    await expect(google).toBeVisible();
    await expect(button(page, 'Connect Outlook')).toBeVisible();
    await page.request.post('api/ui_settings/', { data: { settings: {} } });
    await page.route('https://accounts.google.com/**', (route) => route.abort());
    await google.click();
    await expect(notice(page, /could not connect/i)).toBeVisible();
    await expect(page).toHaveURL(/\/mail$/);
  });

  test('shows only configured providers with the right to add accounts', async ({ page }) => {
    const settings = { ...links, gmail_oauth_url: 'https://other.example.org/' };
    await page.request.post('api/ui_settings/', { data: { settings } });
    await page.goto('mail');
    await expect(button(page, 'Connect Outlook')).toBeVisible();
    await expect(button(page, 'Connect Gmail')).toHaveCount(0);
    await asUser(page, { permissions: ['view_uisettings', 'view_mailaccount'] });
    await page.reload();
    await expect(page.getByRole('heading', { name: 'Mail accounts' })).toBeVisible();
    await expect(button(page, 'Connect Outlook')).toHaveCount(0);
  });

  test('stays on the next page when the provider link comes late', async ({ page }) => {
    await page.request.post('api/ui_settings/', { data: { settings: links } });
    await page.goto('mail');
    const google = button(page, 'Connect Gmail');
    await expect(google).toBeVisible();
    const heard = page.waitForRequest('**/api/ui_settings/');
    let release = () => {};
    const held = new Promise<void>((done) => {
      release = done;
    });
    await page.route('https://accounts.google.com/**', (route) => route.fulfill({ body: 'Test provider' }));
    await page.route('**/api/ui_settings/', async (route) => {
      await held;
      await route.continue();
    });
    await google.click();
    await heard;
    await page.getByRole('link', { name: 'Dashboard', exact: true }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Dashboard');
    const reply = page.waitForResponse('**/api/ui_settings/');
    release();
    await (await reply).finished();
    await page.waitForLoadState('networkidle');
    await expect(page).toHaveURL(/\/dashboard$/);
  });

  test('reports a refusal just once', async ({ page }) => {
    await page.goto('mail?oauth_success=0&other=keep');
    const message = notice(page, /could not connect/i);
    await expect(message).toBeVisible();
    await expect(page).toHaveURL(/\/mail\?other=keep$/);
    await page.reload();
    await expect(button(page, 'New mail account')).toBeVisible();
    await expect(message).toHaveCount(0);
  });

  test('opens the returned account to enter the address', async ({ page }) => {
    const data = { username: '', imap_server: 'imap.gmail.com', account_type: 2, is_token: true };
    expect((await page.request.patch('api/mail_accounts/1/', { data })).ok()).toBe(true);
    const requests = sent(page);
    await page.goto('mail?oauth_success=1&account_id=1');
    await expect(dialog(page)).toBeVisible();
    await expect(field(dialog(page), 'Name')).toHaveValue('Home invoices');
    await expect(page).toHaveURL(/\/mail$/);
    await expect(dialog(page).getByText(/stops automatic renewal/)).toBeVisible();
    const user = field(dialog(page), 'User name');
    await expect(user).toHaveValue('');
    await user.fill('anna@example.org');
    await button(dialog(page), 'Save').click();
    await expect(dialog(page)).toHaveCount(0);
    expect(requests.at(-1)?.data).toEqual({ username: 'anna@example.org' });
    await page.reload();
    await expect(button(page, 'New mail account')).toBeVisible();
    await expect(dialog(page)).toHaveCount(0);
  });
});

test.describe('a mail account', () => {
  test.use({ expectedMessages: [/400/] });

  test('is tried before it is stored', async ({ page }) => {
    const requests = sent(page);
    await page.goto('mail');
    await button(page, 'New mail account').click();
    const test_ = button(dialog(page), 'Test the connection');
    await expect(test_).toHaveAttribute('aria-disabled', 'true');
    await field(dialog(page), 'Mail server').fill('imap.example.org');
    await field(dialog(page), 'User name').fill('anna@example.org');
    await field(dialog(page), 'Password').fill('wrong');
    const show = button(dialog(page), 'Show the password');
    await show.click();
    await expect(field(dialog(page), 'Password')).toHaveAttribute('type', 'text');
    // No name yet. The test needs none.
    await test_.click();
    await expect(dialog(page).getByText('did not accept the user name or the password')).toBeVisible();
    await expect(show).toHaveAttribute('aria-pressed', 'false');
    await expect(field(dialog(page), 'Password')).toHaveAttribute('type', 'password');
    await field(dialog(page), 'Password').fill('right');
    // The old result says nothing about the new password.
    await expect(dialog(page).getByText('did not accept')).toHaveCount(0);
    await test_.click();
    await expect(dialog(page).getByText('The connection works.')).toBeVisible();
    expect(requests.map(({ path }) => path)).toEqual(['mail_accounts/test/', 'mail_accounts/test/']);
    expect(await accounts(page)).toHaveLength(3);

    await field(dialog(page), 'Name').fill('My mailbox');
    await button(dialog(page), 'Create').click();
    await expect(row(page, 'My mailbox')).toBeVisible();
    expect(requests.at(-1)?.data).toEqual({
      name: 'My mailbox',
      imap_server: 'imap.example.org',
      imap_port: 993,
      imap_security: 2,
      username: 'anna@example.org',
      password: 'right',
      is_token: false,
      character_set: 'UTF-8',
    });
  });

  test('keeps its password, and nobody can read it', async ({ page }) => {
    const requests = sent(page);
    await page.goto('mail');
    await button(page, /^Edit \W*Home invoices/).click();
    const password = field(dialog(page), 'Password');
    await expect(password).toHaveValue('');
    await expect(password).toHaveAttribute('placeholder', '••••••••••');
    // Nobody can read the stored one.
    const show = button(dialog(page), 'Show the password');
    await expect(show).toHaveCount(0);
    await password.fill('x');
    await expect(show).toBeVisible();
    await show.click();
    await expect(password).toHaveAttribute('type', 'text');
    await password.fill('');
    await expect(show).toHaveCount(0);
    await expect(password).toHaveAttribute('type', 'password');
    await password.fill('y');
    await expect(show).toHaveAttribute('aria-pressed', 'false');
    await password.fill('');
    await button(dialog(page), 'Test the connection').click();
    await expect(dialog(page).getByText('The connection works.')).toBeVisible();
    // The asterisks say that the stored one counts.
    expect(requests.at(-1)?.data).toMatchObject({ id: 1, password: '**********' });
    await field(dialog(page), 'Name').fill('Renamed');
    await button(dialog(page), 'Save').click();
    await expect(row(page, 'Renamed')).toBeVisible();
    expect(requests.at(-1)).toMatchObject({ method: 'PATCH', data: { name: 'Renamed' } });
    expect(Object.keys(requests.at(-1)?.data ?? {})).toEqual(['name']);
  });

  test('wants its password again for another server', async ({ page }) => {
    const requests = sent(page);
    await page.goto('mail');
    await button(page, /^Edit \W*Home invoices/).click();
    await field(dialog(page), 'Mail server').fill('imap.example.net');
    await expect(dialog(page).getByText(/^The stored password belongs to the old server/)).toBeVisible();
    await expect(button(dialog(page), 'Test the connection')).toHaveAttribute('aria-disabled', 'true');
    await button(dialog(page), 'Save').click();
    await expect(dialog(page).getByText('Enter the password.')).toBeVisible();
    expect(requests).toEqual([]);
    await field(dialog(page), 'Password').fill('new');
    await button(dialog(page), 'Save').click();
    await expect(dialog(page)).toHaveCount(0);
    expect(requests.at(-1)?.data).toEqual({ imap_server: 'imap.example.net', password: 'new' });
  });

  test('rechecks the destination of a new password before saving', async ({ page }) => {
    const requests = sent(page);
    await page.goto('mail');
    await button(page, /^Edit \W*Home invoices/).click();
    await field(dialog(page), 'Password').fill('new');
    await page.request.patch('api/mail_accounts/1/', { data: { imap_server: 'other.example.org' } });
    await button(dialog(page), 'Save').click();
    await expect(dialog(page).getByText(/Read the note beside the button/)).toBeVisible();
    await expect(field(dialog(page), 'Mail server')).toHaveValue('other.example.org');
    expect(requests).toEqual([]);
  });

  test('gets the usual port with another encryption', async ({ page }) => {
    await page.goto('mail');
    await button(page, 'New mail account').click();
    await expect(field(dialog(page), 'Port')).toHaveValue('993');
    await choose(page, 'TLS from the start', 'STARTTLS');
    await expect(field(dialog(page), 'Port')).toHaveValue('143');
    await field(dialog(page), 'Port').fill('1143');
    await choose(page, 'STARTTLS', 'None');
    await expect(field(dialog(page), 'Port')).toHaveValue('1143');
    await expect(dialog(page).getByText(/^Everybody in the network can then read/)).toBeVisible();
    await field(dialog(page), 'Mail server').fill('anna@example.org');
    await expect(dialog(page).getByText(/^This looks like a mail address/)).toBeVisible();
  });

  test('goes with its rules after a question that names them', async ({ page }) => {
    await page.goto('mail');
    await button(page, /^Delete \W*Home invoices/).click();
    const question = page.getByRole('alertdialog', { name: 'Delete for good?' });
    await expect(question).toContainText('Home invoices');
    await expect(question.getByRole('listitem')).toHaveText(['Invoices of the bank', 'Everything else']);
    await button(question, 'Cancel').click();
    expect(await accounts(page)).toHaveLength(3);
    await button(page, /^Delete \W*Home invoices/).click();
    await button(question, 'Delete').click();
    await expect(row(page, 'Home invoices')).toHaveCount(0);
    await expect(row(page, 'Invoices of the bank')).toHaveCount(0);
    await expect(row(page, 'Scans')).toBeVisible();
    // The keyboard goes on beside the entry that is gone.
    await expect(page.locator('main table').first().locator('button:focus')).toHaveCount(1);
  });

  test('warns about the rules even while their list is loading', async ({ page }) => {
    let release = () => {};
    const waiting = new Promise<void>((done) => {
      release = done;
    });
    await page.route('**/api/mail_rules/?*', async (route) => {
      await waiting;
      await route.fallback();
    });
    try {
      await page.goto('mail');
      await button(page, /^Delete \W*Home invoices/).click();
      const question = page.getByRole('alertdialog', { name: 'Delete for good?' });
      await expect(question).toContainText('All rules of this account go too');
    } finally {
      release();
    }
  });

  test('says that the rules of other users go too', async ({ page }) => {
    const see = ['view_uisettings', 'view_mailaccount', 'delete_mailaccount'];
    await asUser(page, { id: 1, permissions: see, is_superuser: false });
    await page.goto('mail');
    await button(page, /^Delete \W*Home invoices/).click();
    const question = page.getByRole('alertdialog', { name: 'Delete for good?' });
    await expect(question).toContainText('All rules of this account go too, also those that you cannot see.');
  });

  test('fetches its mails at once, if there is a rule for it', async ({ page }) => {
    const requests = sent(page);
    await page.goto('mail');
    // Playwright waits for a button that is enabled.
    await button(page, /^Fetch the mails of \W*Scanner in the office/).press('Enter');
    await expect(notice(page, /has no rule that is on/)).toBeVisible();
    expect(requests).toEqual([]);
    await button(page, /^Fetch the mails of \W*Home invoices/).click();
    await expect(notice(page, /Depaper fetches the mails of/).getByRole('link')).toHaveAttribute(
      'href',
      /\/tasks$/,
    );
    expect(requests.map(({ path }) => path)).toEqual(['mail_accounts/1/process/']);
  });
});

test.describe('a mail rule', () => {
  test('needs only a name and an account', async ({ page }) => {
    const requests = sent(page);
    await page.goto('mail');
    await button(page, 'New mail rule').click();
    await expect(button(dialog(page), 'Create')).toHaveAttribute('aria-disabled', 'true');
    await field(dialog(page), 'Name').fill('My rule');
    await button(dialog(page), 'Create').click();
    await expect(dialog(page).getByText('Choose a mail account.')).toBeVisible();
    expect(requests).toEqual([]);
    await pick(page, 'Mail account', 'Home invoices');
    await button(dialog(page), 'Create').click();
    await expect(row(page, 'My rule')).toBeVisible();
    expect(requests.at(-1)?.data).toEqual({
      name: 'My rule',
      account: 1,
      enabled: true,
      order: 0,
      stop_processing: false,
      folder: 'INBOX',
      maximum_age: 30,
      filter_from: null,
      filter_to: null,
      filter_subject: null,
      filter_body: null,
      consumption_scope: 1,
      attachment_type: 1,
      pdf_layout: 0,
      filter_attachment_filename_include: null,
      filter_attachment_filename_exclude: null,
      action: 3,
      action_parameter: null,
      assign_title_from: 1,
      assign_tags: [],
      assign_document_type: null,
      assign_correspondent_from: 1,
      assign_correspondent: null,
      assign_owner_from_rule: true,
    });
  });

  test('that moves mails needs a folder', async ({ page }) => {
    const requests = sent(page);
    await page.goto('mail');
    await button(page, /^Edit \W*Invoices of the bank/).click();
    await expect(dialog(page).getByText(/^This rule takes only unread mails/)).toBeVisible();
    await choose(page, 'Mark it as read', 'Move it to a folder');
    const folder = field(dialog(page), 'Folder for these mails');
    await expect(folder).toBeVisible();
    await button(dialog(page), 'Save').click();
    await expect(folder).toHaveAccessibleDescription(/This action needs an entry here/);
    expect(requests).toEqual([]);
    await folder.fill('Archive/2026');
    await button(dialog(page), 'Save').click();
    await expect(dialog(page)).toHaveCount(0);
    expect(requests.at(-1)?.data).toEqual({ action: 2, action_parameter: 'Archive/2026' });
  });

  test('keeps focus in the rules after deleting the first rule', async ({ page }) => {
    await page.goto('mail');
    await button(page, /^Delete \W*Invoices of the bank/).click();
    await button(page.getByRole('alertdialog', { name: 'Delete for good?' }), 'Delete').click();
    await expect(row(page, 'Invoices of the bank')).toHaveCount(0);
    await expect(row(page, 'Everything else').locator('button:focus')).toHaveCount(1);
  });

  test('returns to New mail rule when the last visible rule is deleted', async ({ page }) => {
    await page.route('**/api/mail_rules/?*', async (route) => {
      const results = (await rules(page)).filter(({ id }) => id === 1);
      await route.fulfill({ json: { count: results.length, next: null, previous: null, results } });
    });
    await page.goto('mail');
    await button(page, /^Delete \W*Invoices of the bank/).click();
    await button(page.getByRole('alertdialog', { name: 'Delete for good?' }), 'Delete').click();
    await expect(row(page, 'Invoices of the bank')).toHaveCount(0);
    await expect(button(page, 'New mail rule')).toBeFocused();
  });

  test('says what "delete" does, and when it empties a folder', async ({ page }) => {
    await page.goto('mail');
    await button(page, /^Edit \W*Invoices of the bank/).click();
    await choose(page, 'Mark it as read', 'Delete the mail');
    await expect(
      dialog(page).getByText(/The text of the mail and all other files are gone then/),
    ).toBeVisible();
    const all = dialog(page).getByText(/this rule deletes every mail in the folder/);
    // The rule has a condition.
    await expect(all).toHaveCount(0);
    await field(dialog(page), 'Sender').fill('');
    await expect(all).toContainText('Mails without a file stay.');
    await choose(page, 'The files in the mail', 'The mail itself');
    await expect(all).toContainText(/that is not older than \W*30\W* days/);
    await expect(all).not.toContainText('stay');
    await field(dialog(page), 'Highest age in days').fill('0');
    await expect(all).toContainText(/in the folder \W*INBOX\W*\.$/);
    await expect(dialog(page).getByText(/when the archive has the whole mail/)).toBeVisible();
    // A mail has pages, and no names of files.
    await expect(field(dialog(page), 'Only files with these names')).toHaveCount(0);
    await expect(button(dialog(page), /^As the server is set/)).toBeVisible();
  });

  /** The box in the list, and the way to press it. */
  const box = (page: Page, name: string) =>
    page.getByRole('checkbox', { name: new RegExp(`^\\W*${name}\\W* is on$`) });
  const turn = (page: Page, name: string) => box(page, name).locator('xpath=ancestor::label').click();
  const enabled = async (page: Page, id: number) => (await rules(page)).find((one) => one.id === id)?.enabled;

  test('is turned on and off in the list', async ({ page }) => {
    const requests = sent(page);
    await page.goto('mail');
    await expect(row(page, 'Invoices of the bank')).toContainText('Mark it as read');
    await expect(box(page, 'Invoices of the bank')).toBeChecked();
    await turn(page, 'Invoices of the bank');
    await expect(box(page, 'Invoices of the bank')).not.toBeChecked();
    await expect.poll(() => enabled(page, 1)).toBe(false);
    expect(requests.map(({ data }) => data)).toEqual([{ enabled: false }]);
    // It has a condition, so nobody has to be asked.
    await turn(page, 'Invoices of the bank');
    await expect.poll(() => enabled(page, 1)).toBe(true);
  });

  test('that empties its folder is turned on only after a question', async ({ page }) => {
    await page.request.patch('api/mail_rules/2/', { data: { action: 1, consumption_scope: 2 } });
    const requests = sent(page);
    await page.goto('mail');
    await expect(row(page, 'Everything else')).toContainText('Delete the mail');
    await turn(page, 'Everything else');
    const question = page.getByRole('alertdialog', { name: 'Turn this rule on?' });
    await expect(question).toContainText(
      /deletes every mail in the folder \W*INBOX\W* that is not older than \W*30/,
    );
    await button(question, 'Cancel').click();
    await expect(box(page, 'Everything else')).not.toBeChecked();
    expect(requests).toEqual([]);
    await turn(page, 'Everything else');
    await button(question, 'Turn it on').click();
    await expect.poll(() => enabled(page, 2)).toBe(true);
    // Nobody is asked before a rule stops.
    await turn(page, 'Everything else');
    await expect.poll(() => enabled(page, 2)).toBe(false);
  });

  test('rechecks the rule before enabling it and after confirmation', async ({ page }) => {
    await page.request.patch('api/mail_rules/2/', { data: { action: 3 } });
    await page.goto('mail');
    await expect(row(page, 'Everything else')).toContainText('Mark it as read');
    await expect(box(page, 'Everything else')).not.toBeChecked();
    const requests = sent(page);
    await page.request.patch('api/mail_rules/2/', { data: { action: 1, consumption_scope: 2 } });
    await turn(page, 'Everything else');
    const question = page.getByRole('alertdialog', { name: 'Turn this rule on?' });
    await expect(question).toContainText(/deletes every mail in the folder \W*INBOX/);
    await page.request.patch('api/mail_rules/2/', { data: { folder: 'Receipts', maximum_age: 0 } });
    await button(question, 'Turn it on').click();
    await expect(question).toContainText('Receipts');
    expect(requests).toEqual([]);
    // Two quick clicks at the same place count as one. Confirm the new question by keyboard.
    await button(question, 'Turn it on').press('Enter');
    await expect.poll(() => enabled(page, 2)).toBe(true);
    expect(requests.map(({ data }) => data)).toEqual([{ enabled: true }]);
  });

  test('takes the last press, also while the server works', async ({ page }) => {
    const requests = sent(page);
    let release = () => {};
    const waiting = new Promise<void>((done) => {
      release = done;
    });
    await page.route('**/api/mail_rules/1/', async (route) => {
      await waiting;
      await route.fallback();
    });
    await page.goto('mail');
    await turn(page, 'Invoices of the bank');
    await expect(box(page, 'Invoices of the bank')).not.toBeChecked();
    await turn(page, 'Invoices of the bank');
    await turn(page, 'Invoices of the bank');
    await turn(page, 'Invoices of the bank');
    await expect(box(page, 'Invoices of the bank')).toBeChecked();
    release();
    await expect
      .poll(() => requests.map(({ data }) => data))
      .toEqual([{ enabled: false }, { enabled: true }]);
    await expect.poll(() => enabled(page, 1)).toBe(true);
    await expect(box(page, 'Invoices of the bank')).toBeChecked();
  });

  test.describe('when the server fails', () => {
    test.use({ expectedMessages: [/./] });

    test('shows the answer to the change, also if the list does not load', async ({ page }) => {
      await page.goto('mail');
      await expect(box(page, 'Invoices of the bank')).toBeChecked();
      let failures = 0;
      await page.route('**/api/mail_rules/?*', (route) => {
        failures += 1;
        return route.fulfill({ status: 500, json: {} });
      });
      await turn(page, 'Invoices of the bank');
      await expect.poll(() => failures).toBeGreaterThan(0);
      expect(await enabled(page, 1)).toBe(false);
      await expect(box(page, 'Invoices of the bank')).not.toBeChecked();
    });

    test('says that nobody knows the state without an answer', async ({ page }) => {
      await page.goto('mail');
      await expect(box(page, 'Invoices of the bank')).toBeChecked();
      await page.route('**/api/mail_rules/**', async (route) => {
        if (route.request().method() === 'PATCH') await route.fetch();
        await route.abort('connectionreset');
      });
      await turn(page, 'Invoices of the bank');
      await expect(row(page, 'Invoices of the bank')).toContainText('Nobody knows whether this rule is on');
      await page.unrouteAll({ behavior: 'ignoreErrors' });
      await expect(row(page, 'Invoices of the bank')).not.toContainText('Nobody knows', { timeout: 40_000 });
      await expect(box(page, 'Invoices of the bank')).not.toBeChecked();
    });
  });

  test('stops when somebody else makes it delete everything', async ({ page }) => {
    await page.request.patch('api/mail_rules/1/', { data: { filter_from: null } });
    const requests = sent(page);
    await page.goto('mail');
    await button(page, /^Edit \W*Invoices of the bank/).click();
    await choose(page, 'The files in the mail', 'The mail itself');
    // Another person, who sees no danger either.
    await page.request.patch('api/mail_rules/1/', { data: { action: 1 } });
    await button(dialog(page), 'Save').click();
    await expect(dialog(page).getByText(/Read the note beside the button/)).toBeVisible();
    await expect(dialog(page).getByText(/this rule deletes every mail in the folder/)).toBeVisible();
    expect(requests).toEqual([]);
    await button(dialog(page), 'Save').click();
    await expect(dialog(page)).toHaveCount(0);
    expect(requests.map(({ data }) => data)).toEqual([{ consumption_scope: 2 }]);
  });

  test('can be copied', async ({ page }) => {
    await page.goto('mail');
    await button(page, /^Copy \W*Invoices of the bank/).click();
    await expect(page.getByRole('dialog', { name: 'New mail rule' })).toBeVisible();
    await expect(field(dialog(page), 'Name')).toHaveValue(/^Copy of \W?Invoices of the bank/);
    await expect(field(dialog(page), 'Sender')).toHaveValue('bank.example.org');
    await field(dialog(page), 'Name').fill('The other bank');
    await button(dialog(page), 'Create').click();
    await expect(row(page, 'The other bank')).toBeVisible();
    const [first, , , copy] = await rules(page);
    expect(copy).toMatchObject({ filter_from: first?.filter_from, assign_tags: first?.assign_tags });
  });

  test('belongs to somebody, and others can use it', async ({ page }) => {
    const requests = sent(page);
    await page.goto('mail');
    await button(page, /^Owner and access: \W*Invoices of the bank/).click();
    const access = page.getByRole('dialog', { name: /^Owner and access/ });
    await expect(access.getByText(/^Whoever may see this rule/)).toBeVisible();
    await access.getByRole('combobox', { name: 'Users' }).first().fill('bert');
    await page.getByRole('option', { name: 'bert' }).click();
    await page.keyboard.press('Escape');
    await button(access, 'Save').click();
    await expect(access).toHaveCount(0);
    expect(requests.at(-1)).toMatchObject({
      path: 'mail_rules/1/',
      data: { set_permissions: { view: { users: [2] } } },
    });
  });
});

test.describe('the processed mails', () => {
  const open = async (page: Page) => {
    await page.goto('mail');
    await button(page, /^Processed mails of \W*Invoices of the bank/).click();
    const list = page.getByRole('dialog', { name: /^Processed mails of/ });
    await expect(list).toBeVisible();
    return list;
  };

  test('are on two pages, with their results', async ({ page }) => {
    const list = await open(page);
    // The first row has the titles.
    await expect(list.getByRole('row')).toHaveCount(51);
    await expect(list.getByText(/^\W?60\W? mails$/)).toBeVisible();
    await expect(list.getByText('Failed').first()).toBeVisible();
    await expect(list.getByText('Nothing to import').first()).toBeVisible();
    await button(list, 'Next page').click();
    await expect(list.getByRole('row')).toHaveCount(11);
    await expect(list.getByText('No subject')).toHaveCount(1);
  });

  test('without a date say so, and a long reason opens', async ({ page }) => {
    const list = await open(page);
    await expect(list.getByText('No date')).toHaveCount(1);
    const reason = list.locator('details').first();
    await expect(reason.getByText('The mail stays on the server.')).toBeHidden();
    await reason.locator('summary').click();
    await expect(reason.getByText('The mail stays on the server.')).toBeVisible();
    // The press opens the text, and does not choose the row.
    await expect(button(list, 'Delete the records')).toHaveAttribute('aria-disabled', 'true');
  });

  test('can be forgotten, after a question', async ({ page }) => {
    // Firefox can still count two clicks as one double click after a slow redraw.
    const requests = sent(page);
    const list = await open(page);
    await list.getByRole('row').nth(1).getByRole('checkbox').locator('xpath=ancestor::label').click();
    // The second click of a double click does not answer the question.
    await button(list, 'Delete the records').dblclick();
    await expect(list.getByText(/Depaper can then take the mail again/)).toBeVisible();
    await expect(button(list, 'Cancel')).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(button(list, 'Delete the records')).toBeFocused();
    expect(requests).toEqual([]);
    await page.keyboard.press('Enter');
    await button(list, 'Delete').click();
    await expect(list.getByText(/^\W?59\W? mails$/)).toBeVisible();
    expect(requests).toHaveLength(1);
    expect(requests[0]?.path).toBe('processed_mail/bulk_delete/');
  });
});

test.describe('without all rights', () => {
  const see = ['view_uisettings', 'view_mailaccount', 'view_mailrule'];

  test('nobody can change what is only shared', async ({ page }) => {
    const change = ['add', 'change', 'delete'].flatMap((action) => [
      `${action}_mailaccount`,
      `${action}_mailrule`,
    ]);
    await asUser(page, { id: 1, permissions: [...see, ...change], is_superuser: false });
    await page.goto('mail');
    // The account of somebody else. One sentence is the reason for all of them.
    for (const name of ['Edit', 'Delete', 'Fetch the mails of', 'Owner and access:'])
      await expect(button(page, new RegExp(`^${name} \\W*Accounting`))).toHaveAttribute(
        'aria-disabled',
        'true',
      );
    await expect(button(page, /^Edit \W*Home invoices/)).not.toHaveAttribute('aria-disabled', 'true');
    await expect(page.getByRole('checkbox', { name: /^\W*Scans\W* is on$/ })).toBeDisabled();
  });

  test('a reader has no buttons', async ({ page }) => {
    await asUser(page, { permissions: ['view_uisettings', 'view_mailaccount'] });
    await page.goto('mail');
    await expect(row(page, 'Home invoices')).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Mail rules' })).toHaveCount(0);
    await expect(page.locator('main').getByRole('button')).toHaveCount(0);
  });
});

for (const [width, height] of [
  [320, 508],
  [390, 508],
  [844, 190],
] as const) {
  test(`a mail rule leaves each field and its buttons free at ${width} by ${height}`, async ({ page }) => {
    await page.request.patch('api/mail_rules/1/', { data: { filter_from: null, action: 1 } });
    await page.goto('mail');
    await button(page, /^Edit \W*Invoices of the bank/).click();
    await page.setViewportSize({ width, height });
    const sheet = dialog(page);
    const save = button(sheet, 'Save');
    await expect(sheet.getByText(/this rule deletes every mail in the folder/)).toBeVisible();
    const inputs = sheet.locator('input:visible:not([type="checkbox"])');
    expect(await inputs.count()).toBeGreaterThanOrEqual(11);
    for (const input of await inputs.all()) {
      await input.focus();
      await expect(input).toBeFocused();
      await expect(input).toBeInViewport({ ratio: 0.99 });
      expect(
        await input.evaluate((field) => {
          const { left, top, bottom, width } = field.getBoundingClientRect();
          return [top + 3, bottom - 3].every((y) => document.elementFromPoint(left + width / 2, y) === field);
        }),
      ).toBe(true);
      await expect(save).toBeInViewport({ ratio: 0.99 });
      await expect(button(sheet, 'Cancel')).toBeInViewport({ ratio: 0.99 });
    }
  });
}
