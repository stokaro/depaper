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
