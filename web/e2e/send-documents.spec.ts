import type { Locator, Page } from '@playwright/test';
import { serverSettings } from '../dev/trash.ts';
import type { components } from '../src/api/schema.ts';
import { asUser, documentCount, expect, ownArchive, test } from './test.ts';

type Mail = components['schemas']['EmailDocumentsRequest'];

/** Documents without an owner, and without an archive version. */
const three = [101, 102, 103];
/** A place in a row where no control is. */
const free = { position: { x: 3, y: 12 } };

const bar = (page: Page) => page.getByRole('region', { name: 'Change the selected documents' });
const writing = (page: Page) => page.getByRole('dialog', { name: /by e-mail$/ });
const field = (dialog: Locator, name: string) => dialog.getByRole('textbox', { name, exact: true });
const archive = (dialog: Locator) => dialog.getByRole('checkbox', { name: /^Send the archive versions?$/ });
const button = (dialog: Locator, name: string) => dialog.getByRole('button', { name, exact: true });
const notice = (page: Page, text: RegExp) => page.getByRole('alertdialog').filter({ hasText: text });

/** The mails that the page sends. */
function mailsOf(page: Page): Mail[] {
  const sent: Mail[] = [];
  page.on('request', (request) => {
    if (request.url().endsWith('/api/documents/email/')) sent.push(request.postDataJSON());
  });
  return sent;
}

async function select(page: Page, ids: readonly number[]): Promise<void> {
  await page.goto(`documents?id__in=${ids.join()}`);
  for (const id of ids) await page.locator(`[data-document="${id}"]`).click(free);
  await expect(documentCount(page)).toHaveText(new RegExp(`^\\W*${ids.length}\\W.*selected$`));
}

async function openForSelection(page: Page): Promise<void> {
  await bar(page).getByRole('button', { name: 'Actions', exact: true }).click();
  await page.getByRole('menuitem', { name: 'Send by e-mail …' }).click();
}

async function openForDocument(page: Page, id: number, section = 'details'): Promise<void> {
  await page.goto(`documents/${id}/${section}`);
  await page.getByRole('button', { name: 'Actions', exact: true }).click();
  await page.getByRole('menuitem', { name: 'Send by e-mail …' }).click();
}

async function write(dialog: Locator, addresses = 'ada@example.org'): Promise<void> {
  await field(dialog, 'To').fill(addresses);
  await field(dialog, 'Subject').fill('The contract');
  await field(dialog, 'Message').fill('Hello,\n\nAda');
}

/** Another version of the file, which has an archive version. */
async function addArchive(page: Page, id: number): Promise<void> {
  const document = { name: 'archived.pdf', mimeType: 'application/pdf', buffer: Buffer.from('%PDF-1.4') };
  const answer = await page.request.post(`api/documents/${id}/update_version/`, { multipart: { document } });
  expect(answer.ok()).toBe(true);
}

test.beforeEach(({ page }) => ownArchive(page));

test('sends the selected documents, and they stay selected', async ({ page }) => {
  for (const id of three) await addArchive(page, id);
  const sent = mailsOf(page);
  await select(page, three);
  await openForSelection(page);
  const dialog = writing(page);
  await expect(dialog).toHaveAccessibleName(/^Send \W*3\W* documents by e-mail$/);
  await expect(dialog.getByRole('list', { name: 'The documents' }).getByRole('listitem')).toHaveCount(3);
  await expect(field(dialog, 'To')).toBeFocused();
  await expect(button(dialog, 'Send')).toBeDisabled();
  await write(dialog, 'ada@example.org, bert@example.org');
  await expect(archive(dialog)).toBeChecked();
  // Two clicks are one mail.
  await button(dialog, 'Send').dblclick();
  await expect(notice(page, /The e-mail with \W*3\W* documents is sent/)).toBeVisible();
  await expect(dialog).toHaveCount(0);
  expect(sent).toEqual([
    {
      documents: expect.arrayContaining(three),
      addresses: 'ada@example.org, bert@example.org',
      subject: 'The contract',
      message: 'Hello,\n\nAda',
      use_archive_version: true,
    },
  ]);
  await expect(documentCount(page)).toHaveText(/^\W*3\W.*selected$/);
});

test('one document leaves with the keyboard only, and its history says so', async ({ page }) => {
  await page.goto('documents/101/history');
  const history = page.getByRole('region', { name: 'History' });
  await expect(history).toBeVisible();
  const actions = page.getByRole('button', { name: 'Actions', exact: true });
  await actions.focus();
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter');
  const dialog = writing(page);
  await expect(dialog).toHaveAccessibleName(/^Send \W*1\W* document by e-mail$/);
  await page.keyboard.type('ada@example.org');
  await page.keyboard.press('Tab');
  await page.keyboard.type('Rent');
  // Enter in a field does not send.
  await page.keyboard.press('Enter');
  await page.keyboard.press('Tab');
  await page.keyboard.type('Hello');
  await expect(button(dialog, 'Send')).toBeEnabled();
  // The switch for the archive version says no, and takes the focus all the same.
  await page.keyboard.press('Tab');
  await expect(archive(dialog)).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(button(dialog, 'Send')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(dialog).toHaveCount(0);
  await expect(actions).toBeFocused();
  await expect(history).toContainText('Sent by e-mail to');
  await expect(history).toContainText('ada@example.org');
});

test('a document without an archive version sends the originals', async ({ page }) => {
  await addArchive(page, 101);
  const sent = mailsOf(page);
  await select(page, [101, 102]);
  await openForSelection(page);
  const dialog = writing(page);
  await expect(dialog).toContainText('Not every document has an archive version');
  await expect(archive(dialog)).not.toBeChecked();
  await write(dialog);
  await button(dialog, 'Send').click();
  await expect(dialog).toHaveCount(0);
  expect(sent.map(({ use_archive_version }) => use_archive_version)).toEqual([false]);
});

test('the whole list leaves without the documents that are taken out', async ({ page }) => {
  const sent = mailsOf(page);
  const sixty = Array.from({ length: 60 }, (_, index) => index + 1);
  await page.goto(`documents?id__in=${sixty.join()}`);
  await expect(page.locator('[data-document]').first()).toBeVisible();
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press('a');
  const [first] = await page.locator('[data-document]').all();
  const kept = Number(await first?.getAttribute('data-document'));
  await first?.click(free);
  await openForSelection(page);
  await expect(writing(page).getByRole('listitem')).toHaveCount(10);
  await expect(writing(page)).toContainText(/and \W*49\W* more/);
  await write(writing(page));
  await button(writing(page), 'Send').click();
  await expect(writing(page)).toHaveCount(0);
  const [mail] = sent;
  expect(mail?.documents.toSorted((one, other) => one - other)).toEqual(sixty.filter((id) => id !== kept));
});

test('the mail limit holds when the list grows while the question opens', async ({ page }) => {
  const ids = Array.from({ length: 100 }, (_, index) => index + 1);
  await page.goto(`documents?id__in=${ids.join()}`);
  await expect(page.locator('[data-document]').first()).toBeVisible();
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press('a');
  await page.route(/\/api\/documents\/\?.*page_size=25000/, (route) => {
    const url = new URL(route.request().url());
    url.searchParams.set('id__in', [...ids, 101].join());
    return route.continue({ url: url.href });
  });
  await openForSelection(page);
  const dialog = writing(page);
  await write(dialog);
  await expect(dialog).toHaveAccessibleName(/101/);
  await expect(dialog).toContainText(/One e-mail can have \W*100\W* documents at most/);
  await expect(button(dialog, 'Send')).toBeDisabled();
});

test.describe('a mail that does not leave', () => {
  test.use({ expectedMessages: [/400|429|500|504/] });

  for (const answer of ['failure', 'incomplete']) {
    test(`checks the attachments again after a response with ${answer} data`, async ({ page }) => {
      const sent = mailsOf(page);
      await select(page, three);
      let ready = false;
      await page.route('**/api/documents/?*', async (route) => {
        const fields = new URL(route.request().url()).searchParams.get('fields');
        if (ready || !fields?.includes('archived_file_name')) return route.continue();
        if (answer === 'failure') {
          // Leave the retry to the user. Background recovery can otherwise replace the button during the click.
          return route.fulfill({
            status: 500,
            headers: { 'Retry-After': '60' },
            json: { detail: 'No answer.' },
          });
        }
        const response = await route.fetch();
        const body = await response.json();
        await route.fulfill({ response, json: { ...body, results: body.results.slice(1) } });
      });
      await openForSelection(page);
      const dialog = writing(page);
      await write(dialog);
      await expect(button(dialog, 'Try again')).toBeVisible();
      await expect(button(dialog, 'Send')).toBeDisabled();
      expect(sent).toHaveLength(0);
      ready = true;
      await button(dialog, 'Try again').click();
      await expect(dialog.getByRole('listitem')).toHaveCount(3);
      await expect(field(dialog, 'Subject')).toHaveValue('The contract');
      await expect(archive(dialog)).not.toBeChecked();
      await button(dialog, 'Send').click();
      await expect(dialog).toHaveCount(0);
      expect(sent.map(({ use_archive_version }) => use_archive_version)).toEqual([false]);
    });
  }

  test('shows the server limit for all attachments together and keeps the message', async ({ page }) => {
    const reason = 'These documents are too large for a mail. All files together can have up to 100 MiB.';
    await page.route('**/api/documents/email/', (route) =>
      route.fulfill({ status: 400, json: { documents: [reason] } }),
    );
    await select(page, three);
    await openForSelection(page);
    const dialog = writing(page);
    await write(dialog);
    await button(dialog, 'Send').click();
    await expect(dialog.getByRole('alert')).toContainText(reason);
    await expect(field(dialog, 'To')).toHaveValue('ada@example.org');
    await expect(field(dialog, 'Subject')).toHaveValue('The contract');
    await expect(field(dialog, 'Message')).toHaveValue('Hello,\n\nAda');
  });

  test('keeps everything that the user has written', async ({ page }) => {
    await openForDocument(page, 101);
    const dialog = writing(page);
    await write(dialog, 'ada@example.org, bad');
    await button(dialog, 'Send').click();
    await expect(field(dialog, 'To')).toHaveAccessibleDescription(/“bad” is not a mail address/);
    await expect(field(dialog, 'Subject')).toHaveValue('The contract');
    await expect(field(dialog, 'Message')).toHaveValue('Hello,\n\nAda');
    // The reason is about the entry of before.
    await field(dialog, 'To').click();
    await field(dialog, 'To').fill('refused@example.org');
    await expect(dialog.getByText('is not a mail address')).toHaveCount(0);

    // The mail server refuses it, and the next try works.
    await button(dialog, 'Send').click();
    await expect(dialog.getByRole('alert')).toContainText('The mail was not sent.');
    await field(dialog, 'To').click();
    await field(dialog, 'To').fill('many@example.org');
    await button(dialog, 'Send').click();
    await expect(dialog.getByRole('alert')).toContainText(/You can send this e-mail in \W*3\W* minutes/);
    await field(dialog, 'To').click();
    await field(dialog, 'To').fill('ada@example.org');
    await expect(field(dialog, 'Message')).toHaveValue('Hello,\n\nAda');
    await button(dialog, 'Send').click();
    await expect(dialog).toHaveCount(0);
  });

  test('says where to look when nobody knows whether it has left', async ({ page }) => {
    await openForDocument(page, 101);
    const dialog = writing(page);
    await write(dialog, 'away@example.org');
    await button(dialog, 'Send').click();
    await expect(dialog.getByRole('alert')).toContainText('may send a second copy');
    await expect(field(dialog, 'To')).toHaveValue('away@example.org');
  });

  test('an incomplete reply after sending warns about a second copy', async ({ page }) => {
    await page.route('**/api/documents/email/', (route) =>
      route.fulfill({ status: 200, contentType: 'application/json', body: '{' }),
    );
    await openForDocument(page, 101);
    const dialog = writing(page);
    await write(dialog, 'ada@example.org');
    await button(dialog, 'Send').click();
    await expect(dialog.getByRole('alert')).toContainText('may send a second copy');
    await expect(field(dialog, 'To')).toHaveValue('ada@example.org');
  });

  for (const [address, result] of [
    ['ada@example.org', 'document is sent'],
    ['bad-private-address', 'document was not sent'],
    ['incomplete@example.org', 'may send a second copy'],
  ] as const) {
    test(`the notification list gets the result for ${address} without the address`, async ({ page }) => {
      let release = () => {};
      const wait = new Promise<void>((done) => {
        release = done;
      });
      await page.route('**/api/documents/email/', async (route) => {
        await wait;
        if (address === 'incomplete@example.org') {
          await route.fulfill({ status: 200, contentType: 'application/json', body: '{' });
          return;
        }
        await route.continue();
      });
      await openForDocument(page, 101);
      const dialog = writing(page);
      await write(dialog, address);
      await button(dialog, 'Send').click();
      const list = page.getByRole('dialog', { name: 'Notifications' });
      try {
        await button(dialog, 'Close').click();
        await page.getByRole('button', { name: /^Notifications/ }).click();
        await expect(list).toBeVisible();
      } finally {
        release();
      }
      await expect(list).toContainText(result);
      await expect(list).not.toContainText(address);
    });
  }

  test('tells it with a notice after the dialog is closed', async ({ page }) => {
    await openForDocument(page, 101);
    const dialog = writing(page);
    await write(dialog, 'slow@example.org');
    await button(dialog, 'Send').click();
    await expect(dialog).toContainText('on its way to the mail server');
    await button(dialog, 'Close').click();
    await expect(dialog).toHaveCount(0);
    await expect(notice(page, /The e-mail with \W*1\W* document is sent/)).toBeVisible();
  });
});

test('nobody sees the function without a mail server', async ({ page }) => {
  await asUser(page, { id: 1, ofServer: { ...serverSettings, email_enabled: false } });
  await select(page, three);
  await bar(page).getByRole('button', { name: 'Actions', exact: true }).click();
  await expect(page.getByRole('menuitem', { name: 'Read again …' })).toBeVisible();
  await expect(page.getByRole('menuitem', { name: 'Send by e-mail …' })).toHaveCount(0);
});

test('a reader can send or download the selection when mail is configured', async ({ page }) => {
  const permissions = ['view_uisettings', 'view_document'];
  await asUser(page, { id: 7, permissions, ofServer: serverSettings });
  await select(page, three);
  const actions = page.getByRole('region', { name: 'Actions' });
  await button(actions, 'Actions').click();
  await expect(page.getByRole('menuitem')).toHaveText(['Download …', 'Send by e-mail …']);
  await page.getByRole('menuitem', { name: 'Send by e-mail …' }).click();
  await expect(writing(page).getByRole('listitem')).toHaveCount(3);
});

test('somebody who may only read a document can send it', async ({ page }) => {
  const permissions = ['view_uisettings', 'view_document'];
  await asUser(page, { id: 7, permissions, ofServer: serverSettings });
  await page.goto('documents/101/details');
  await page.getByRole('button', { name: 'Actions', exact: true }).click();
  await expect(page.getByRole('menuitem', { name: 'Read again …' })).toHaveCount(0);
  await page.getByRole('menuitem', { name: 'Send by e-mail …' }).click();
  await write(writing(page));
  await button(writing(page), 'Send').click();
  await expect(notice(page, /document is sent/)).toBeVisible();
});
