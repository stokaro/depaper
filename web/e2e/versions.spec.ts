import type { Page } from '@playwright/test';
import {
  asUser,
  comeBack,
  expect,
  messages,
  ownArchive,
  requestsOf,
  test,
  withoutLiveConnection,
} from './test.ts';

const edit = 'A correction for the original file';
const content = (page: Page) => page.getByRole('textbox', { name: 'Content' });
const save = (page: Page) => page.getByRole('button', { name: 'Save', exact: true });
const stored = async (page: Page, version?: number) => {
  const answer = await page.request.get(`api/documents/101/${version ? `?version=${version}` : ''}`);
  expect(answer.ok()).toBe(true);
  return (await answer.json()).content as string;
};

async function upload(page: Page) {
  // The new file has the same recognized text, so a comparison of the words cannot catch the change.
  const document = { name: 'signed.pdf', mimeType: 'application/pdf', buffer: Buffer.from('new') };
  const upload = await page.request.post('api/documents/101/update_version/', { multipart: { document } });
  expect(upload.ok()).toBe(true);
  return (await upload.json()) as number;
}

test.beforeEach(({ page }) => ownArchive(page));

test.describe('while disconnected from the live server', () => {
  test.beforeEach(({ page }) => withoutLiveConnection(page));

  test('a correction goes to the version the user was reading when another one arrives', async ({ page }) => {
    await page.goto('documents/101/content');
    await content(page).fill(edit);
    const added = await upload(page);
    const before = await stored(page, added);
    const sent = page.waitForRequest((request) => request.method() === 'PATCH');
    await save(page).click();
    expect(new URL((await sent).url()).searchParams.get('version')).toBe('101');
    await expect.poll(() => stored(page, 101)).toBe(edit);
    expect(await stored(page, added)).toBe(before);
    await expect(content(page)).toHaveValue(before);
  });

  test('save and close remembers the file across a reload and a newer upload', async ({ page }) => {
    const first = await upload(page);
    await page.goto('documents/101/content');
    await content(page).fill(edit);
    await expect.poll(() => page.evaluate(() => JSON.stringify(sessionStorage))).toContain(edit);
    await upload(page);
    await page.reload();
    await expect(content(page)).toHaveValue(edit);
    await expect(page.getByText(/A newer file is available/)).toBeVisible();
    await page
      .getByRole('region', { name: 'Open documents' })
      .getByRole('button', { name: /^Close / })
      .click();
    await page.getByRole('button', { name: 'Save and close' }).click();
    await expect.poll(() => stored(page, first)).toBe(edit);
    expect(await stored(page)).not.toBe(edit);
    expect(await stored(page, 101)).not.toBe(edit);
  });

  test.describe('a concurrent change', () => {
    test.use({ expectedMessages: [/status of 409.*documents\/101\//] });
    test('a concurrent title change retries the text on the same file', async ({ page }) => {
      await page.goto('documents/101/content');
      await content(page).fill(edit);
      const versions: (string | null)[] = [];
      await page.route(requestsOf(101), async (route) => {
        if (route.request().method() !== 'PATCH') return route.continue();
        versions.push(new URL(route.request().url()).searchParams.get('version'));
        if (versions.length === 1) {
          await upload(page);
          await page.request.patch('api/documents/101/', { data: { title: 'The other title' } });
        }
        await route.continue();
      });
      await save(page).click();
      await expect.poll(() => stored(page, 101)).toBe(edit);
      expect(versions).toEqual(['101', '101']);
      expect(await stored(page)).not.toBe(edit);
      await expect(page.getByRole('heading', { level: 1 })).toHaveText('The other title');
    });
  });

  test.describe('a failed request for the file being edited', () => {
    test.use({
      expectedMessages: [/Failed to load resource.*(?:ERR_FAILED|404|access control).*documents\/101\//],
    });

    test('the same words in a new file do not confirm an unanswered save', async ({ page }) => {
      await page.goto('documents/101/content');
      await content(page).fill(edit);
      let interrupted = false;
      await page.route(requestsOf(101), async (route) => {
        if (route.request().method() !== 'PATCH' || interrupted) return route.continue();
        interrupted = true;
        await upload(page);
        await page.request.patch('api/documents/101/', { data: { content: edit } });
        await route.abort();
      });
      await save(page).click();
      await expect(page.getByText(/The server did not answer, so nobody knows/)).toBeVisible();
      expect(await stored(page, 101)).not.toBe(edit);
      await expect(content(page)).toHaveValue(edit);
      await save(page).click();
      await expect.poll(() => stored(page, 101)).toBe(edit);
    });

    test('a correction stays available to copy if its file disappears', async ({ page }) => {
      const earlier = await upload(page);
      await page.goto('documents/101/content');
      await content(page).fill(edit);
      await upload(page);
      await page.route(requestsOf(101), (route) =>
        new URL(route.request().url()).searchParams.get('version') === String(earlier)
          ? route.fulfill({ status: 404, json: {} })
          : route.continue(),
      );
      await comeBack(page);
      await expect(page.getByText(/This file version is no longer available/)).toBeVisible();
      await expect(save(page)).toHaveCount(0);
      await expect(content(page)).toHaveValue(edit);
      expect(await stored(page)).not.toBe(edit);
    });
  });

  test('a text correction during a title save stays on the first file', async ({ page }) => {
    await page.goto('documents/101/details');
    await page.getByRole('textbox', { name: 'Title' }).fill('Another title');
    let resume = () => {};
    const wait = new Promise<void>((resolve) => {
      resume = resolve;
    });
    await page.route(requestsOf(101), async (route) => {
      if (route.request().method() === 'GET') await wait;
      await route.continue();
    });
    const read = page.waitForRequest(requestsOf(101));
    await save(page).click();
    await read;
    try {
      await page.getByRole('link', { name: 'Content', exact: true }).click();
      await content(page).fill(edit);
      await upload(page);
      await page.request.patch('api/documents/101/', { data: { content: edit } });
    } finally {
      resume();
    }
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Another title');
    expect(await stored(page, 101)).not.toBe(edit);
    await expect(save(page)).toBeEnabled();
    await save(page).click();
    await expect.poll(() => stored(page, 101)).toBe(edit);
  });

  test('a draft from before version tracking stays available for copying', async ({ page }) => {
    await page.goto('documents/101/content');
    await content(page).fill(edit);
    await expect.poll(() => page.evaluate(() => JSON.stringify(sessionStorage))).toContain(edit);
    await upload(page);
    await page.evaluate(() => {
      const key = Object.keys(sessionStorage).find((key) => key.startsWith('depaper.open '));
      if (!key) throw new Error('No open document');
      const before = JSON.parse(sessionStorage.getItem(key) ?? '{}');
      delete before.documents[0].entries.textVersion;
      sessionStorage.setItem(key, JSON.stringify(before));
    });
    await page.reload();
    await expect(page.getByRole('heading', { name: /copy your unsaved entries/ })).toBeVisible();
    await expect(page.getByText(edit, { exact: true })).toBeVisible();
    await expect(save(page)).toHaveCount(0);
    await page
      .getByRole('region', { name: 'Open documents' })
      .getByRole('button', { name: /^Close / })
      .click();
    await expect(page.getByRole('alertdialog')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Save and close' })).toHaveCount(0);
  });

  test('undo after a refresh shows the new file without reusing a stale document', async ({ page }) => {
    await page.goto('documents/101/content');
    const before = await content(page).inputValue();
    await content(page).fill(edit);
    await upload(page);
    await page.request.patch('api/documents/101/', { data: { content: 'The signed version' } });
    await comeBack(page);
    await expect(page.getByText(/A newer file is available/)).toBeVisible();
    await expect(page.getByText(/This document changed on/)).toHaveCount(0);
    await content(page).fill(before);
    await expect(content(page)).toHaveValue('The signed version', { timeout: 3500 });
  });
});

test('a later live event survives the reply to a save of the previous file', async ({ page }) => {
  const tell = await messages(page);
  await page.goto('documents/101/content');
  await content(page).fill(edit);
  await page.route(requestsOf(101), async (route) => {
    if (route.request().method() !== 'PATCH') return route.continue();
    const response = await route.fetch();
    await upload(page);
    const latest = await page.request.patch('api/documents/101/', { data: { content: 'Added later' } });
    const data = { document_id: 101, modified: (await latest.json()).modified };
    tell({ type: 'document_updated', data });
    await route.fulfill({ response });
  });
  await save(page).click();
  await expect(content(page)).toHaveValue('Added later', { timeout: 4500 });
  expect(await stored(page, 101)).toBe(edit);
});

const versions = (page: Page) => page.getByRole('button', { name: /File versions/ });
const original = (page: Page) => page.getByRole('menuitemradio', { name: /Original/ });
const numbered = (page: Page, index: number) =>
  page.getByRole('menuitemradio', { name: `Version \u2068${index}\u2069` });
async function signed(page: Page) {
  const id = await upload(page);
  await page.request.patch('api/documents/101/', { data: { content: 'Signed by Morgan' } });
  return id;
}

test('combine as versions finds another document by title and leaves the open one out', async ({ page }) => {
  await page.request.patch('api/documents/101/', { data: { title: 'Renewal original' } });
  await page.request.patch('api/documents/102/', { data: { title: 'Renewal signed' } });
  await page.goto('documents/101/details');
  await versions(page).press('Enter');
  await page.getByRole('menuitem', { name: 'Add another document' }).press('Enter', { timeout: 3500 });
  const dialog = page.getByRole('dialog', { name: 'Add another document' });
  const field = dialog.getByRole('combobox');
  const confirm = dialog.getByRole('button', { name: 'Combine' });
  await expect(confirm).toBeDisabled();
  await field.fill('Renewal');
  await expect(page.getByRole('option', { name: /Renewal signed/ })).toBeVisible();
  await expect(page.getByRole('option', { name: /Renewal original/ })).toHaveCount(0);
  await page.getByRole('option', { name: /Renewal signed/ }).click();
  await dialog.getByRole('textbox', { name: /Version name/ }).fill('Signed copy');
  await expect(dialog).toContainText(/notes/);
  const sent = page.waitForRequest(/\/api\/documents\/merge_as_versions\/$/);
  await confirm.press('Enter');
  expect((await sent).postDataJSON()).toEqual({
    documents: [101, 102],
    root_document_id: 101,
    version_label: 'Signed copy',
    from_webui: true,
  });
  await expect(versions(page)).toHaveAccessibleName(/Signed copy/);
  await expect(page.getByRole('textbox', { name: 'Title', exact: true })).toHaveValue('Renewal original');
});

test('combine as versions checks for unsaved work on the document being added', async ({ page }) => {
  await page.request.patch('api/documents/102/', { data: { title: 'Renewal signed' } });
  await page.goto('documents/102/content');
  await content(page).fill(edit);
  await page.getByRole('link', { name: 'Dashboard', exact: true }).click();
  await expect(page.getByRole('region', { name: 'Open documents' }).getByRole('link')).toHaveAccessibleName(
    /unsaved changes/,
  );
  await page.goto('documents/101/content');
  await versions(page).click();
  await page.getByRole('menuitem', { name: 'Add another document' }).click();
  const dialog = page.getByRole('dialog', { name: 'Add another document' });
  await dialog.getByRole('combobox').fill('Renewal');
  await page.getByRole('option', { name: /Renewal signed/ }).click();
  await expect(dialog).toContainText('Save or discard');
  await expect(dialog.getByRole('button', { name: 'Combine' })).toBeDisabled();
});

test('combine as versions keeps lookalikes distinct and clears the old label when another file is chosen', async ({
  page,
}) => {
  for (const id of [102, 103])
    await page.request.patch(`api/documents/${id}/`, {
      data: { title: 'Renewal', created: '2025-03-14' },
    });
  await page.goto('documents/101/content');
  await versions(page).click();
  await page.getByRole('menuitem', { name: 'Add another document' }).click();
  const dialog = page.getByRole('dialog', { name: 'Add another document' });
  const field = dialog.getByRole('combobox');
  await field.fill('Renewal');
  await page.getByRole('option', { name: /102.*Renewal/ }).click({ timeout: 3000 });
  const name = dialog.getByRole('textbox', { name: /Version name/ });
  await name.fill('Signed');
  await field.fill('Renew');
  await page.getByRole('option', { name: /103.*Renewal/ }).click();
  await expect(field).toHaveValue(/103.*Renewal/);
  await expect(name).toHaveValue('');
});

test('combine as versions keeps a choice made while the server is working', async ({ page }) => {
  await signed(page);
  await page.request.patch('api/documents/102/', { data: { title: 'Renewal signed' } });
  await page.goto('documents/101/content');
  await versions(page).click();
  await page.getByRole('menuitem', { name: 'Add another document' }).click();
  const dialog = page.getByRole('dialog', { name: 'Add another document' });
  await dialog.getByRole('combobox').fill('Renewal');
  await page.getByRole('option', { name: /Renewal signed/ }).click();
  let release = () => {};
  const wait = new Promise<void>((done) => {
    release = done;
  });
  const started = page.waitForRequest('**/api/documents/merge_as_versions/');
  await page.route('**/api/documents/merge_as_versions/', async (route) => {
    await wait;
    await route.continue();
  });
  try {
    await dialog.getByRole('button', { name: 'Combine' }).click();
    await started;
    await page.keyboard.press('Escape');
    await versions(page).click();
    await original(page).click();
    await expect(versions(page)).toHaveAccessibleName(/Original/);
  } finally {
    release();
  }
  await expect(page.getByRole('alertdialog').filter({ hasText: /combined as versions/ })).toBeVisible();
  await expect(versions(page)).toHaveAccessibleName(/3.*Original/);
});

test.describe('upload a version', () => {
  const action = (page: Page) => page.getByRole('menuitem', { name: 'Upload a version' });
  const dialog = (page: Page) => page.getByRole('dialog', { name: 'Upload a version' });
  async function send(page: Page, name: string, label = '') {
    await versions(page).press('Enter');
    await action(page).press('Enter', { timeout: 3500 });
    const choose = page.waitForEvent('filechooser');
    await dialog(page).getByRole('button', { name: 'Choose a file' }).press('Enter');
    const chooser = await choose;
    expect(chooser.isMultiple()).toBe(false);
    await chooser.setFiles({ name, mimeType: 'application/pdf', buffer: Buffer.from('new') });
    await dialog(page).getByRole('textbox', { name: 'Version name' }).fill(label);
    await dialog(page).getByRole('button', { name: 'Upload', exact: true }).click();
    await expect(dialog(page)).toHaveCount(0);
  }

  test('the named file arrives after leaving the page', async ({ page }) => {
    await page.goto('documents/101/content');
    const sent = page.waitForRequest('**/api/documents/101/versions/add/');
    await send(page, 'slow-signed.pdf', 'Approved');
    expect((await sent).headers()['idempotency-key']).toBeTruthy();
    await versions(page).click();
    await expect(page.getByRole('menu')).toContainText('slow-signed.pdf');
    await page.keyboard.press('Escape');
    await page.getByRole('link', { name: 'Dashboard', exact: true }).click();
    await expect(page).toHaveURL(/dashboard$/);
    await page.goBack();
    await expect(versions(page)).toHaveAccessibleName(/Approved/, { timeout: 16000 });
    await versions(page).click();
    await expect(page.getByRole('menuitemradio', { name: /Approved/ })).toBeChecked();
    await expect(original(page)).toBeVisible();
  });

  test('a server failure leaves the existing version available', async ({ page }) => {
    await page.goto('documents/101/content');
    await send(page, 'damaged.pdf');
    await versions(page).click();
    await expect(page.getByRole('menu')).toContainText('the file is damaged');
    await expect(page.getByRole('menuitemradio')).toHaveCount(1);
    await expect(original(page)).toBeChecked();
  });

  test('an editor without task rights can see a version after the server takes it', async ({ page }) => {
    await signed(page);
    await asUser(page, { permissions: ['view_document', 'change_document', 'add_document'] });
    await page.goto('documents/101/content');
    await versions(page).click();
    await original(page).click();
    await expect(page.getByText(/You are viewing an earlier file/)).toBeVisible();
    await send(page, 'revision.pdf', 'Revision');
    await expect
      .poll(async () => (await (await page.request.get('api/documents/101/')).json()).versions.length)
      .toBe(3);
    await comeBack(page);
    await expect(versions(page)).toHaveAccessibleName(/Revision/, { timeout: 7200 });
    await expect(content(page)).toHaveValue('Signed by Morgan');
  });

  test('an upload from an earlier file shows the new version after success', async ({ page }) => {
    await signed(page);
    await page.goto('documents/101/content');
    await versions(page).click();
    await original(page).click();
    await expect(page.getByText(/You are viewing an earlier file/)).toBeVisible();
    await send(page, 'revision.pdf', 'Revision');
    await expect(versions(page)).toHaveAccessibleName(/Revision/);
    await expect(versions(page)).toContainText('3');
    await expect(page.getByText(/You are viewing an earlier file/)).toHaveCount(0);
    await expect(content(page)).toHaveValue('Signed by Morgan');
  });

  test.describe('an unsupported type', () => {
    test.use({ expectedMessages: [/Failed to load resource.*400.*documents\/101\/versions\/add\//] });
    test('a refused upload explains the problem and keeps the original', async ({ page }) => {
      await page.goto('documents/101/content');
      await send(page, 'unsupported.bin');
      await versions(page).click();
      await expect(page.getByRole('menu')).toContainText('This type of file cannot be imported.');
      await expect(page.getByRole('menuitemradio')).toHaveCount(1);
      await expect(original(page)).toBeChecked();
    });
  });

  test('a text correction stays on the earlier file during an upload', async ({ page }) => {
    await page.goto('documents/101/content');
    const words = await stored(page);
    await content(page).fill(edit);
    await send(page, 'signed.pdf');
    await expect(page.getByText(/A newer file is available/)).toBeVisible();
    await expect(content(page)).toHaveValue(edit);
    await save(page).click();
    await expect(content(page)).toHaveValue(words);
    expect(await stored(page, 101)).toBe(edit);
    expect(await stored(page)).toBe(words);
  });

  test('changing a document alone does not grant upload permission', async ({ page }) => {
    await asUser(page, { permissions: ['view_uisettings', 'view_document', 'change_document'] });
    await page.goto('documents/101/details');
    await versions(page).click();
    await expect(page.getByRole('menuitem', { name: 'Rename version' })).toBeVisible();
    await expect(action(page)).toHaveCount(0);
  });
});

test.describe('file menu', () => {
  test('changes the file by keyboard, keeps the title and remembers the file', async ({ page }) => {
    const first = await stored(page);
    const id = await signed(page);
    await page.goto('documents/101/details');
    const title = page.getByRole('textbox', { name: 'Title' });
    await title.fill('Both copies');
    await expect(versions(page)).toContainText('2');
    await versions(page).press('Enter');
    await expect(numbered(page, 1)).toBeFocused();
    await expect(numbered(page, 1)).toBeChecked();
    await expect(original(page)).toContainText('00000000');
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('Enter');
    await expect(page.getByText(/You are viewing an earlier file/)).toBeVisible();
    await expect(title).toHaveValue('Both copies');
    await versions(page).click();
    await expect(original(page)).toBeChecked();
    await expect(page.getByRole('menuitem', { name: 'Delete version' })).toHaveCount(0);
    await page.keyboard.press('Escape');
    await page.getByRole('button', { name: 'Download', exact: true }).click();
    await expect(page.getByRole('menuitem', { name: 'Original file' })).toHaveAttribute(
      'href',
      /version=101&original=true/,
    );
    await page.keyboard.press('Escape');
    await page.getByRole('link', { name: 'Content', exact: true }).click();
    await expect(content(page)).toHaveValue(first);
    await page.reload();
    await expect(content(page)).toHaveValue(first);
    await content(page).fill(edit);
    await versions(page).click();
    await numbered(page, 1).click();
    await page.getByRole('button', { name: 'Cancel' }).click();
    await expect(content(page)).toHaveValue(edit);
    await versions(page).click();
    await numbered(page, 1).click();
    await page.getByRole('button', { name: 'Discard text changes' }).click();
    await expect(content(page)).toHaveValue('Signed by Morgan');
    await expect(page.getByText(/You are viewing an earlier file/)).toHaveCount(0);
    await page.getByRole('link', { name: 'Details', exact: true }).click();
    await expect(title).toHaveValue('Both copies');
    expect(await stored(page, 101)).toBe(first);
    expect(await stored(page, id)).toBe('Signed by Morgan');
  });

  test('renames and clears a name without saving the form, then deletes only the selected version', async ({
    page,
  }) => {
    const first = await stored(page);
    await signed(page);
    await page.goto('documents/101/details');
    const title = page.getByRole('textbox', { name: 'Title' });
    await title.fill('My unsaved title');
    for (const name of ['Approved', '']) {
      await versions(page).click();
      await page.getByRole('menuitem', { name: 'Rename version' }).click();
      const ask = page.getByRole('dialog');
      await ask.getByRole('textbox', { name: 'Version name' }).fill(name);
      await ask.getByRole('button', { name: 'Save', exact: true }).click();
      await expect(ask).toHaveCount(0);
      await versions(page).click();
      await expect(page.getByRole('menuitemradio').first()).toContainText(name || 'Version \u20681\u2069');
      await page.keyboard.press('Escape');
      await expect(title).toHaveValue('My unsaved title');
      expect((await (await page.request.get('api/documents/101/')).json()).title).not.toBe(
        'My unsaved title',
      );
    }
    await versions(page).click();
    await page.getByRole('menuitem', { name: 'Delete version' }).click();
    await page.getByRole('alertdialog').getByRole('button', { name: 'Cancel' }).click();
    expect(await stored(page)).toBe('Signed by Morgan');
    await versions(page).click();
    await page.getByRole('menuitem', { name: 'Delete version' }).click();
    await page.getByRole('alertdialog').getByRole('button', { name: 'Move to the trash' }).click();
    await expect(page.getByRole('alertdialog')).toHaveCount(0);
    await expect(title).toHaveValue('My unsaved title');
    await page.getByRole('link', { name: 'Content', exact: true }).click();
    await expect(content(page)).toHaveValue(first);
    expect(await stored(page)).toBe(first);
  });

  test('a reader can choose a version without a change action', async ({ page }) => {
    await signed(page);
    await asUser(page, { permissions: ['view_uisettings', 'view_document'] });
    await page.goto('documents/101/content');
    await versions(page).click();
    await expect(page.getByRole('menuitem', { name: /Rename version|Delete version/ })).toHaveCount(0);
    await original(page).click();
    await expect(page.getByText(/You are viewing an earlier file/)).toBeVisible();
  });

  test('the original does not offer actions that would use the newest file', async ({ page }) => {
    await signed(page);
    await page.goto('documents/101/details');
    await versions(page).click();
    await original(page).click();
    await expect(page.getByText(/You are viewing an earlier file/)).toBeVisible();
    await expect(page.getByRole('button', { name: 'Share links' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Look for suggestions' })).toHaveCount(0);
    await upload(page);
    await comeBack(page);
    await expect(versions(page)).toContainText('3');
    await expect(page.getByText('This document changed. The latest version is now open.')).toHaveCount(0);
  });

  test('an editor without delete rights can name a version and cannot delete it', async ({ page }) => {
    await signed(page);
    await asUser(page, { permissions: ['view_uisettings', 'view_document', 'change_document'] });
    await page.goto('documents/101/content');
    await versions(page).click();
    await expect(page.getByRole('menuitem', { name: 'Rename version' })).toBeVisible();
    await expect(page.getByRole('menuitem', { name: 'Delete version' })).toHaveCount(0);
  });

  test.describe('missing earlier file', () => {
    test.use({ expectedMessages: [/Failed to load resource.*404.*documents\/101\//] });

    test('an earlier file stays open and paused when the whole document becomes unavailable', async ({
      page,
    }) => {
      const first = await stored(page);
      await signed(page);
      await page.goto('documents/101/content');
      await versions(page).click();
      await original(page).click();
      await expect(content(page)).toHaveValue(first);
      await page.route(requestsOf(101), (route) => route.fulfill({ status: 404, json: {} }));
      const checked = page.waitForResponse(
        (response) =>
          requestsOf(101).test(response.url()) &&
          !new URL(response.url()).searchParams.has('version') &&
          response.status() === 404,
      );
      await comeBack(page);
      await checked;
      await expect(page.getByText(/This document was deleted/)).toBeVisible({ timeout: 3000 });
      await expect(content(page)).toHaveValue(first);
      await expect(save(page)).toHaveCount(0);
      await page.unroute(requestsOf(101));
      await comeBack(page);
      await expect(page.getByText(/You are viewing an earlier file/)).toBeVisible();
      await expect(content(page)).toHaveValue(first);
    });
    test('a clean selection goes back to the latest file after removal, with numbers intact', async ({
      page,
    }) => {
      const middle = await signed(page);
      await upload(page);
      await page.request.patch('api/documents/101/', { data: { content: 'The last copy' } });
      await page.goto('documents/101/content');
      await versions(page).click();
      await numbered(page, 1).click();
      await expect(content(page)).toHaveValue('Signed by Morgan');
      await page.request.delete(`api/documents/101/versions/${middle}/`);
      await comeBack(page);
      await expect(content(page)).toHaveValue('The last copy');
      await versions(page).click();
      await expect(numbered(page, 2)).toBeChecked();
      await expect(numbered(page, 1)).toHaveCount(0);
    });
  });
});
