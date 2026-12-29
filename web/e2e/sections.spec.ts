import { createHash } from 'node:crypto';
import type { Page } from '@playwright/test';
import { serverSettings } from '../dev/trash.ts';
import type { components } from '../src/api/schema.ts';
import { asUser, comeBack, expect, modKey, ownArchive, test } from './test.ts';

/** The notes, the history, the file data and the duplicates of a document. Each test has its own archive. */

/** A document without tags, owner and correspondent, in an own archive of 120 documents. */
const id = 101;
const address = `documents/${id}`;

const notes = (page: Page) => page.locator('[data-note]');
const sections = (page: Page) => page.getByRole('navigation', { name: 'Sections of the document' });
const newNote = (page: Page) => page.getByRole('textbox', { name: 'New note' });
const addNote = (page: Page) => page.getByRole('button', { name: 'Add note' });

const write = (page: Page, note: string, format = 'markdown') =>
  page.request.post(`api/documents/${id}/notes/`, { data: { note, format } });

type Entry = components['schemas']['LogEntry'];

/** Shows this history in place of the one of the server. */
const withHistory = (page: Page, entries: Partial<Entry>[]) =>
  page.route(`**/api/documents/${id}/history/`, (route) =>
    route.fulfill({
      json: entries.map((entry, index) => ({
        id: index + 1,
        timestamp: '2026-10-12T08:00:00Z',
        action: 'update',
        actor: null,
        changes: {},
        ...entry,
      })),
    }),
  );

test.beforeEach(({ page }) => ownArchive(page));

test.describe('notes', () => {
  test('show their style, and nothing in them can do anything', async ({ page }) => {
    await write(page, 'As it was\n  typed **here**', 'plain');
    await write(
      page,
      [
        '**Paid** <b>x</b> [b](https://example.test)',
        '[no link](javascript:alert(1)) ![a picture](https://foreign.test/a.png)',
        '<img src="https://foreign.test/b.png" onerror="alert(1)"><script>alert(1)</script>',
        '# A heading',
      ].join('\n\n'),
    );
    await page.goto(`${address}/notes`);
    const [first, second] = [notes(page).nth(0), notes(page).nth(1)];
    // The newest one is the first.
    await expect(first.getByText('Paid', { exact: true })).toHaveCSS('font-weight', /^[6-9]/);
    await expect(first).toContainText('Paid <b>x</b>');
    const link = first.getByRole('link', { name: 'b (https://example.test/)' });
    await expect(link).toHaveAttribute('href', 'https://example.test/');
    await expect(link).toHaveAttribute('target', '_blank');
    await expect(first).toContainText('[no link](javascript:alert(1))');
    // A picture is a link that nobody has to follow, and so is an address without a style.
    await expect(first.getByRole('link')).toHaveCount(3);
    await expect(first.getByRole('link').last()).toHaveAttribute('href', 'https://foreign.test/b.png');
    // The check of all tests fails if the browser asks another server for a picture.
    await expect(first.locator('img, script')).toHaveCount(0);
    await expect(first).toContainText('<script>alert(1)</script>');
    await expect(first.getByRole('heading', { name: 'A heading', level: 3 })).toBeVisible();
    await expect(second.getByText('typed **here**')).toHaveText('As it was\n  typed **here**', {
      useInnerText: true,
    });
    await expect(second).toContainText('Anna Example');
  });

  test('can be added with the keyboard, and their number changes at once', async ({ page }) => {
    const send = `${await modKey(page)}+Enter`;
    await page.goto(`documents?id__in=${id}`);
    const card = page.locator(`[data-document="${id}"]`);
    await expect(card).toBeVisible();
    await expect(card.getByText(/^\W*\d+\W* notes?$/)).toHaveCount(0);
    await card.getByRole('link').first().click();
    await sections(page)
      .getByRole('link', { name: /^Notes/ })
      .press('Enter');
    await expect(page.getByText('Nobody has written a note about this document yet.')).toBeVisible();
    await expect(addNote(page)).toHaveAttribute('aria-disabled', 'true');
    await newNote(page).focus();
    await newNote(page).fill('  \n ');
    await page.keyboard.press(send);
    await newNote(page).fill('Call **the bank**');
    // The preview is one of two choices, and the arrows go from one to the other.
    await page.getByRole('radio', { name: 'Write' }).press('ArrowRight');
    await page.getByRole('radio', { name: 'Preview' }).press('Space');
    await expect(page.locator('strong').getByText('the bank')).toBeVisible();
    await page.keyboard.press(send);
    await expect(notes(page)).toHaveCount(1);
    await expect(notes(page)).toContainText('Call the bank');
    await expect(newNote(page)).toHaveValue('');
    await expect(sections(page).getByRole('link', { name: /^Notes \(\W*1\W*\)$/ })).toBeVisible();
    await page.getByRole('button', { name: 'Back to the list' }).click();
    await expect(card.getByText(/^\W*1\W* note$/).first()).toBeAttached();
  });

  test('can be deleted after a question', async ({ page }) => {
    // A link is no place for the focus. Enter would open a foreign page.
    for (const note of ['one https://example.test', 'two', 'three']) await write(page, note);
    await page.goto(`${address}/notes`);
    const button = notes(page).filter({ hasText: 'two' }).getByRole('button', {
      name: 'Delete note',
    });
    await button.press('Enter');
    const question = page.getByRole('alertdialog', { name: 'Delete this note?' });
    await expect(question).toContainText('Anna Example');
    await question.getByRole('button', { name: 'Cancel' }).press('Enter');
    await expect(button).toBeFocused();
    await button.press('Enter');
    await question.getByRole('button', { name: 'Delete note' }).press('Enter');
    await expect(notes(page)).toHaveCount(2);
    await expect(notes(page).last().getByRole('button', { name: 'Delete note' })).toBeFocused();
    await expect(sections(page).getByRole('link', { name: /^Notes \(\W*2\W*\)$/ })).toBeVisible();
  });

  test('keep the focus on a button when somebody else deletes one', async ({ page }) => {
    const ids: number[] = [];
    for (const note of ['one https://example.test', 'two https://example.test', 'three']) {
      const answer = await write(page, note);
      ids.push((await answer.json()).at(-1).id);
    }
    await page.goto(`${address}/notes`);
    const deleteAsOther = async (note: number | undefined) => {
      await page.request.delete(`api/documents/${id}/notes/?id=${note}`);
      await page.evaluate(() => window.dispatchEvent(new Event('visibilitychange')));
    };
    await notes(page).filter({ hasText: 'three' }).getByRole('button', { name: 'Delete note' }).focus();
    await deleteAsOther(ids[2]);
    await expect(notes(page)).toHaveCount(2);
    await expect(
      notes(page).filter({ hasText: 'two' }).getByRole('button', { name: 'Delete note' }),
    ).toBeFocused();
    await notes(page).filter({ hasText: 'two' }).getByRole('link').focus();
    await deleteAsOther(ids[1]);
    await expect(notes(page)).toHaveCount(1);
    await expect(notes(page).getByRole('button', { name: 'Delete note' })).toBeFocused();
  });

  test('are added once, also after two quick presses', async ({ page }) => {
    const sent: string[] = [];
    page.on('request', (request) => {
      if (request.method() === 'POST' && request.url().endsWith('/notes/')) sent.push(request.url());
    });
    await page.goto(`${address}/notes`);
    for (const [index, note] of ['First', 'Second'].entries()) {
      await newNote(page).fill(note);
      await addNote(page).evaluate((button: HTMLElement) => {
        button.click();
        button.click();
      });
      await expect(newNote(page)).toHaveValue('');
      await expect(notes(page)).toHaveCount(index + 1);
      expect(sent).toHaveLength(index + 1);
    }
  });

  test.describe('without an answer', () => {
    test.use({ expectedMessages: [/Failed to load|NetworkError|access control|network error|cannot|500/i] });

    test('stay in their field', async ({ page }) => {
      await page.goto(`${address}/notes`);
      await newNote(page).fill('Do not lose this');
      await page.route('**/notes/', (route) => route.abort());
      await addNote(page).click();
      await expect(page.getByText(/^The server did not answer, so nobody knows yet/)).toBeVisible();
      await expect(newNote(page)).toHaveValue('Do not lose this');
      await page.unroute('**/notes/');
      await page.route('**/notes/', (route) => route.fulfill({ status: 500, json: {} }));
      await addNote(page).click();
      await expect(page.getByText('Your note is not added. The text is still in the field.')).toBeVisible();
      await expect(newNote(page)).toHaveValue('Do not lose this');
      await page.unroute('**/notes/');
      await addNote(page).click();
      await expect(notes(page)).toHaveCount(1);
      await expect(newNote(page)).toHaveValue('');
      await expect(page.getByText('Your note is not added')).toHaveCount(0);
    });

    test('are there once, if the server has them', async ({ page }) => {
      await page.goto(`${address}/notes`);
      await newNote(page).fill('The answer gets lost');
      await page.route('**/notes/', async (route) => {
        await route.fetch();
        await route.abort();
      });
      await addNote(page).click();
      // The page asks for the document again and finds the note there.
      await expect(notes(page)).toHaveCount(1);
      await expect(newNote(page)).toHaveValue('');
      await expect(page.getByText(/nobody knows yet/)).toHaveCount(0);
    });
  });

  test('do not get lost while the user looks at something else', async ({ page }) => {
    await page.goto(`${address}/notes`);
    await newNote(page).fill('Half of a thought');
    await sections(page).getByRole('link', { name: 'Details' }).click();
    await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
    await sections(page)
      .getByRole('link', { name: /^Notes/ })
      .click();
    await expect(newNote(page)).toHaveValue('Half of a thought');
    await page.getByRole('button', { name: 'Back to the list' }).click();
    const question = page.getByRole('alertdialog', { name: /^Close/ });
    await question.getByRole('button', { name: 'Stay here' }).click();
    await expect(newNote(page)).toHaveValue('Half of a thought');
  });

  test('and the fields are saved apart from each other', async ({ page }) => {
    await page.goto(`${address}/details`);
    await page.getByRole('textbox', { name: 'Title' }).fill('With a note');
    await sections(page)
      .getByRole('link', { name: /^Notes/ })
      .click();
    await newNote(page).fill('First the note');
    await addNote(page).click();
    await expect(notes(page)).toHaveCount(1);
    await newNote(page).fill('Not ready');
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
    await expect(page.getByRole('heading', { level: 1 })).toContainText('With a note');
    await expect(newNote(page)).toHaveValue('Not ready');
  });

  test('of others come while the page is open, and the own text stays', async ({ page }) => {
    await page.goto(`${address}/notes`);
    await newNote(page).fill('My own');
    await write(page, 'From another window');
    await page.evaluate(() => window.dispatchEvent(new Event('visibilitychange')));
    await expect(notes(page)).toContainText('From another window');
    await expect(newNote(page)).toHaveValue('My own');
  });

  test('that are very long do not stop the page', async ({ page }) => {
    await write(page, `${'- '.repeat(10_000)}deep`);
    await write(page, `**long** ${'word [a](https://example.test/) '.repeat(3200)}`);
    await page.goto(`${address}/notes`);
    const long = notes(page).first();
    await expect(long.getByText('long', { exact: true })).toBeVisible();
    expect(await long.getByRole('link').count()).toBeLessThan(200);
    await long.getByRole('button', { name: 'Show the whole note' }).click();
    await expect(long.getByRole('link')).toHaveCount(3200);
    await long.getByRole('button', { name: 'Show less' }).click();
    await expect(notes(page).last().getByRole('listitem')).toHaveCount(8);
  });

  test('need rights', async ({ page }) => {
    await write(page, 'For everybody');
    const permissions = ['view_uisettings', 'view_document', 'view_note', 'change_document'];
    await asUser(page, { id: 2, permissions: [...permissions, 'add_note'] });
    await page.goto(`${address}/notes`);
    await expect(notes(page)).toBeVisible();
    await expect(newNote(page)).toBeVisible();
    await expect(page.getByRole('button', { name: 'Delete note' })).toHaveCount(0);
    await asUser(page, { id: 2, permissions: [...permissions, 'delete_note'] });
    await page.reload();
    await expect(page.getByRole('button', { name: 'Delete note' })).toBeVisible();
    await expect(newNote(page)).toHaveCount(0);
    // Whoever may only read the document may not write about it either.
    const reader = ['view_uisettings', 'view_document', 'view_note', 'add_note', 'delete_note'];
    await asUser(page, { id: 2, permissions: reader });
    await page.reload();
    await expect(notes(page)).toBeVisible();
    await expect(newNote(page)).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'Delete note' })).toHaveCount(0);
  });

  test.describe('without the right anymore', () => {
    test.use({ expectedMessages: [/403/] });

    test('keep a text that somebody has written', async ({ page }) => {
      const permissions = ['view_uisettings', 'view_document', 'view_note', 'change_document'];
      const gone = page.getByText(/^You cannot add notes to this document anymore/);
      await asUser(page, { id: 2, permissions: [...permissions, 'add_note'] });
      await page.goto(`${address}/notes`);
      await newNote(page).fill('Half of a thought');
      // An administrator takes the right away meanwhile.
      await asUser(page, { id: 2, permissions });
      await page.route('**/notes/', (route) => route.fulfill({ status: 403, json: { detail: 'No.' } }));
      await addNote(page).press('Enter');
      await expect(gone).toBeVisible();
      await expect(addNote(page)).toHaveCount(0);
      await expect(newNote(page)).toHaveValue('Half of a thought');
      await expect(newNote(page)).toHaveAttribute('readonly', '');
      await expect(newNote(page)).toBeFocused();
      // The text still counts as an entry that is not saved.
      await page.getByRole('button', { name: 'Back to the list' }).click();
      const question = page.getByRole('alertdialog', { name: /^Close/ });
      await question.getByRole('button', { name: 'Stay here' }).click();

      // With the right, it goes on where it was.
      await asUser(page, { id: 2, permissions: [...permissions, 'add_note'] });
      await page.unroute('**/notes/');
      await comeBack(page);
      await addNote(page).click();
      await expect(notes(page)).toHaveText([/Half of a thought/]);
      await expect(gone).toHaveCount(0);
    });

    for (const typed of ['Half of a thought', ''])
      test(`${typed ? 'stay' : 'go away'} when the document gets another owner`, async ({ page }) => {
        const permissions = ['view_uisettings', 'view_document', 'view_note', 'change_document', 'add_note'];
        await asUser(page, { permissions });
        await page.goto(`${address}/notes`);
        await newNote(page).fill(typed);
        const nobody = { users: [], groups: [] };
        const set_permissions = { view: { users: [1], groups: [] }, change: nobody };
        await page.request.patch(`api/documents/${id}/`, { data: { owner: 3, set_permissions } });
        await comeBack(page);
        await expect(addNote(page)).toHaveCount(0);
        await expect(newNote(page)).toHaveCount(typed ? 1 : 0);
        if (typed) await expect(newNote(page)).toHaveValue(typed);
        // The keyboard has a place in the page in both cases.
        await expect(page.locator('body')).not.toBeFocused();
      });
  });
});

test('sections that the user may not see are missing, and their addresses lead to the details', async ({
  page,
}) => {
  const permissions = ['view_uisettings', 'view_document', 'change_document', 'delete_note'];
  const isAt = async (section: string) => {
    await expect(page).toHaveURL(new RegExp(`/${address}/${section}$`));
    await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
  };
  await asUser(page, { id: 2, permissions, ofServer: serverSettings });
  for (const section of ['notes', 'history', 'duplicates']) {
    await page.goto(`${address}/${section}`);
    await isAt('details');
  }
  await expect(sections(page).getByRole('link', { name: /Notes|History|Duplicates/ })).toHaveCount(0);

  // The history is off on the server, and the user does not use notes.
  const settings = { notes_enabled: false };
  // The account changes here. The old rights cookie would still read the
  // live update below as user 2, who loses access when the owner changes.
  await page.goto('about:blank');
  await page.context().clearCookies({ name: 'test_rights' });
  await asUser(page, { settings, ofServer: { ...serverSettings, auditlog_enabled: false } });
  await page.goto(`${address}/history`);
  await isAt('details');
  await expect(sections(page).getByRole('link', { name: 'File data' })).toBeVisible();
  await expect(sections(page).getByRole('link', { name: /Notes|History/ })).toHaveCount(0);

  // Somebody else shares this document. That shows its present state, and not its history or its access.
  const set_permissions = { change: { users: [3] } };
  await page.request.patch(`api/documents/${id}/`, { data: { owner: 1, set_permissions } });
  const all = [...permissions, 'view_note', 'view_logentry'];
  // Finish the administrator page before its requests can use the next account's rights.
  await page.goto('about:blank');
  await asUser(page, { id: 3, permissions: all, ofServer: serverSettings });
  await page.goto(`${address}/permissions`);
  await isAt('details');
  await expect(sections(page).getByRole('link', { name: /^Notes/ })).toBeVisible();
  await expect(sections(page).getByRole('link', { name: 'History' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Owner and access' })).toHaveCount(0);
});

test.describe('the history', () => {
  test('shows who changed what, with names', async ({ page }) => {
    await page.request.patch(`api/documents/${id}/`, { data: { title: 'A letter' } });
    await page.goto(`${address}/history`);
    const entries = page.getByRole('region', { name: 'History' }).getByRole('listitem');
    await expect(entries.first()).toContainText(/Title\W*A letter\W*Before: \W*Delivery note/);
    await expect(entries.first()).toContainText('Anna Example');
    await expect(entries.last()).toContainText('Document created');
    await expect(entries.last()).toContainText('Automatic, or by a deleted user');
    await expect(entries.last()).not.toContainText('None');
    // The own change of the correspondent, with its name.
    await sections(page).getByRole('link', { name: 'Details' }).click();
    await page.getByRole('combobox', { name: 'Correspondent' }).focus();
    await page.getByRole('combobox', { name: 'Correspondent' }).fill('Fjord Bank');
    await page.keyboard.press('Enter');
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
    await sections(page).getByRole('link', { name: 'History' }).click();
    await expect(entries.first()).toContainText(/Anna Example.*Correspondent\W*Fjord Bank/);
  });

  test('has words for private and long values', async ({ page }) => {
    const link = `https://example.test/${'a'.repeat(60)}:b`;
    await withHistory(page, [
      { changes: { correspondent: ['None', '4711'] }, actor: { id: 77, username: '' } },
      { changes: { tags: { type: 'm2m', operation: 'add', objects: ['Car'], hidden: 1 } } },
      { changes: { custom_fields: { type: 'custom_field', field: 'Website', value: link } } },
      { changes: { custom_fields: { type: 'custom_field', field: '', value: '' } } },
      { changes: { content: ['None', 'word '.repeat(500)] } },
    ]);
    await page.goto(`${address}/history`);
    const entries = page.getByRole('region', { name: 'History' }).getByRole('listitem');
    await expect(entries.nth(0)).toContainText(/Private or deleted user.*Gone or private \(ID \W*4711\W*\)/);
    await expect(entries.nth(1)).toContainText(/Tags added\W*Car, \W*1\W* private or deleted tag/);
    await expect(entries.nth(2)).toContainText(link);
    await expect(entries.nth(3)).toContainText('A private custom field');
    expect((await entries.nth(4).innerText()).length).toBeLessThan(250);
  });

  test('stays quick with 10,000 entries', async ({ page }) => {
    await withHistory(
      page,
      Array.from({ length: 10_000 }, (_, index) => ({ changes: { title: ['None', `Title ${index}`] } })),
    );
    await page.goto(`${address}/history`);
    const entries = page.getByRole('region', { name: 'History' }).getByRole('listitem');
    await expect(entries).toHaveCount(50);
    await page.getByRole('button', { name: /^Show older entries \(\W*9,950\W* more\)$/ }).click();
    await expect(entries).toHaveCount(100);
    await expect(entries.nth(99)).toContainText('Title 99');
  });

  test.describe('that does not load', () => {
    test.use({ expectedMessages: [/500/] });

    test('has an own error, and the rest of the page works', async ({ page }) => {
      const failing = `**/api/documents/${id}/history/`;
      await page.route(failing, (route) => route.fulfill({ status: 500, json: {} }));
      await page.goto(`${address}/history`);
      const retry = page.getByRole('button', { name: 'Try again' });
      // The page asks several times before it gives up.
      await expect(retry).toBeVisible({ timeout: 30_000 });
      await sections(page).getByRole('link', { name: 'File data' }).click();
      await expect(page.getByText('SHA-256', { exact: true })).toBeVisible();
      await sections(page).getByRole('link', { name: 'History' }).click();
      await page.unroute(failing);
      await expect(page.getByRole('region', { name: 'History' }).getByRole('listitem')).toHaveCount(1, {
        timeout: 30_000,
      });
    });
  });
});

test('the file data name the checksum of the original, and barcodes', async ({ page, context }) => {
  await page.route(`**/api/documents/${id}/metadata/?version=${id}`, async (route) => {
    const answer = await (await route.fetch()).json();
    const barcodes = [
      { page: 1, format: 'QR', value: 'ASN00042' },
      { page: 2, format: 'QR', value: 'https://example.test' },
      { page: 2, format: 'QR', value: 'javascript:alert(1)' },
    ];
    await route.fulfill({ json: { ...answer, barcodes } });
  });
  await page.goto(`${address}/metadata`);
  const data = page.getByRole('region', { name: 'File data' });
  const file = await (await page.request.get(`api/documents/${id}/download/?original=true`)).body();
  const checksum = createHash('sha256').update(file).digest('hex');
  await expect(data.getByText(checksum)).toBeVisible();
  await data.getByText('Properties inside the original').click();
  await expect(data.getByText('Depaper test files')).toBeVisible();

  const codes = data.getByRole('table', { name: 'Barcodes' });
  await expect(codes.getByRole('link')).toHaveCount(1);
  await expect(codes.getByRole('link')).toHaveAttribute('href', 'https://example.test/');
  await expect(codes.getByRole('link')).toHaveAttribute('target', '_blank');
  await expect(codes.getByRole('button', { name: /^Copy/ })).toHaveCount(3);
  // Only Chromium lets a test read the clipboard.
  if (test.info().project.name !== 'chromium') return;
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await codes
    .getByRole('row', { name: /ASN00042/ })
    .getByRole('button')
    .click();
  await expect(page.getByText(/^In the clipboard: \W*ASN00042/)).toBeVisible();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe('ASN00042');
});

test('a document without barcodes has no table for them', async ({ page }) => {
  await page.goto(`${address}/metadata`);
  await expect(page.getByText('SHA-256', { exact: true })).toBeVisible();
  await expect(page.getByRole('table')).toHaveCount(0);
});

test('documents with the same file lead to each other', async ({ page }) => {
  const copies = [
    { id: 102, title: 'The same again', deleted_at: null },
    { id: 103, title: 'Thrown away', deleted_at: '2026-10-12T08:00:00Z' },
  ];
  await page.route(new RegExp(`/api/documents/${id}/\\?`), async (route) => {
    const answer = await (await route.fetch()).json();
    await route.fulfill({ json: { ...answer, duplicate_documents: copies } });
  });
  await page.goto(`${address}/duplicates`);
  const copy = page.getByRole('region', { name: 'Duplicates' }).getByRole('listitem');
  await expect(copy.nth(1)).toContainText(/Thrown away.*In the trash/);
  await expect(copy.nth(1).getByRole('link')).toHaveAttribute('href', /\/trash$/);
  await copy.nth(0).getByRole('link', { name: 'The same again' }).click();
  await expect(page).toHaveURL(/\/documents\/102\/details$/);
  await expect(sections(page).getByRole('link', { name: 'Details' })).toBeVisible();
  await expect(sections(page).getByRole('link', { name: 'Duplicates' })).toHaveCount(0);

  await asUser(page, { id: 2, permissions: ['view_uisettings', 'view_document'] });
  await page.goto(`${address}/duplicates`);
  await expect(copy.nth(1)).toContainText(/Thrown away.*In the trash/);
  await expect(copy.nth(1).getByRole('link')).toHaveCount(0);
});

test('the address of the permissions opens their dialog', async ({ page }) => {
  await page.goto(`${address}/permissions`);
  const dialog = page.getByRole('dialog', { name: /^Owner and access/ });
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(page).toHaveURL(new RegExp(`/${address}/details$`));
  await expect(dialog).toHaveCount(0);
});
