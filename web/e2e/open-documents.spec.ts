import type { Page } from '@playwright/test';
import { asUser, comeBack, expect, ownArchive, ownTag, requestsOf, sentChanges, test } from './test.ts';

const sidebar = (page: Page) => page.getByRole('region', { name: 'Open documents' });
const links = (page: Page) => sidebar(page).getByRole('link');
const title = (page: Page) => page.getByRole('textbox', { name: 'Title' });
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const dashboard = (page: Page) =>
  page.getByRole('navigation').getByRole('link', { name: 'Dashboard', exact: true });
const stored = (page: Page) => page.evaluate(() => JSON.stringify(sessionStorage));

test.beforeEach(async ({ page }) => {
  await ownArchive(page);
});

test('the tab keeps changed fields until save and closes a clean document without a question', async ({
  page,
}) => {
  await page.goto('documents/101/details');
  const changes = sentChanges(page);
  await title(page).fill('Unsaved winter note');
  await dashboard(page).click();
  await expect(page).toHaveURL(/\/dashboard$/);
  await expect(links(page)).toHaveAccessibleName(/unsaved changes/);
  await page.reload();
  await links(page).click();
  await expect(title(page)).toHaveValue('Unsaved winter note');
  await button(page, 'Save').click();
  await expect(links(page)).toHaveAccessibleName('Unsaved winter note');
  expect(changes).toEqual([{ title: 'Unsaved winter note' }]);
  await sidebar(page)
    .getByRole('button', { name: /^Close .*Unsaved winter note/ })
    .click();
  await expect(sidebar(page)).toHaveCount(0);
  await expect(page).toHaveURL(/\/documents\/?(\?.*)?$/);
});

test('a different user in the same tab cannot see an earlier draft', async ({ page }) => {
  await page.goto('documents/101/details');
  await title(page).fill('Only the first user');
  await dashboard(page).click();
  await expect.poll(() => stored(page)).toContain('Only the first user');
  await asUser(page, { id: 8801 });
  await page.reload();
  await expect(dashboard(page)).toBeVisible();
  await expect(sidebar(page)).toHaveCount(0);
  expect(await stored(page)).not.toContain('Only the first user');
});

test.describe('a draft without access', () => {
  test.use({ expectedMessages: [/status of 404/] });

  test('a sixth document cannot offer to save an inaccessible draft', async ({ page }) => {
    await page.goto('documents?sort=title');
    await page.locator('[data-document]').first().getByRole('link').first().click();
    await title(page).fill('My first draft');
    const id = Number(/documents\/(\d+)/.exec(page.url())?.[1]);
    await page.route(requestsOf(id), (route) => route.fulfill({ status: 404, json: {} }));
    await comeBack(page);
    await expect(title(page)).toHaveAttribute('readonly');
    const next = button(page, 'Next document');
    for (let count = 2; count <= 5; count++) {
      await next.click();
      await expect(links(page)).toHaveCount(count);
    }
    await next.click();
    await expect(page.getByRole('alertdialog')).toContainText('You can keep');
    await expect(button(page, 'Save and leave')).toHaveCount(0, { timeout: 3000 });
    await button(page, 'Stay here').click();
    await expect(links(page).last()).toHaveAccessibleName(/unsaved changes/);
  });
});

test('a sixth document waits for the oldest draft and can save it without changing the others', async ({
  page,
}) => {
  await page.goto('documents?sort=title');
  await page.locator('[data-document]').first().getByRole('link').first().click();
  await title(page).fill('Keep the oldest title');
  const first = page.url();
  const next = button(page, 'Next document');
  for (let count = 2; count <= 5; count++) {
    await next.click();
    await expect(links(page)).toHaveCount(count);
  }
  await expect(links(page).last()).toHaveAccessibleName(/unsaved changes/);
  const fifth = page.url();
  await next.click();
  const ask = page.getByRole('alertdialog');
  await expect(ask).toContainText('You can keep');
  await button(page, 'Stay here').click();
  await expect(page).toHaveURL(fifth);
  const changes = sentChanges(page);
  await next.click();
  await button(page, 'Save and leave').click();
  await expect(page).not.toHaveURL(fifth);
  await expect(links(page)).toHaveCount(5);
  await expect(links(page).last()).not.toHaveAccessibleName(/unsaved changes/);
  expect(changes).toEqual([{ title: 'Keep the oldest title' }]);
  await button(page, 'Close all documents').click();
  await expect(sidebar(page)).toHaveCount(0);
  await page.goto(first);
  await expect(title(page)).toHaveValue('Keep the oldest title');
});

test('a live change keeps the draft and focus until the user loads the new version', async ({ page }) => {
  const live = page.waitForEvent('websocket').then((socket) => socket.waitForEvent('framereceived'));
  await page.goto('documents/101/details');
  await live;
  await title(page).fill('My own text');
  const change = await page.request.patch('api/documents/101/', { data: { title: 'The other version' } });
  expect(change.ok()).toBe(true);
  const load = button(page, 'Discard my changes and reload');
  await expect(load).toBeVisible();
  await expect(title(page)).toBeFocused();
  await expect(title(page)).toHaveValue('My own text');
  await load.click();
  await expect(title(page)).toHaveValue('The other version');
  await expect(load).toHaveCount(0);
  await expect(links(page)).toHaveAccessibleName('The other version');
});

const closeFirst = (page: Page) =>
  sidebar(page)
    .getByRole('button', { name: /^Close / })
    .last();
const note = (page: Page) => page.getByRole('textbox', { name: 'New note' });

/** Let the server receive the change, then hold the answer until the test releases it. */
async function delayed(page: Page, method = 'PATCH') {
  let release = () => {};
  let reached = () => {};
  const wait = new Promise<void>((done) => {
    release = done;
  });
  const ready = new Promise<void>((done) => {
    reached = done;
  });
  await page.route('**/api/documents/101/**', async (route) => {
    if (route.request().method() !== method) return route.continue();
    const response = await route.fetch();
    reached();
    await wait;
    await route.fulfill({ response });
  });
  return { ready, release };
}

test('the close question waits for the save, also when Escape is pressed', async ({ page }) => {
  await page.goto('documents/101/details');
  await title(page).fill('Saved from a question');
  const held = await delayed(page);
  await closeFirst(page).click();
  await button(page, 'Save and close').click();
  await held.ready;
  try {
    await page.keyboard.press('Escape');
    await expect(page.getByRole('alertdialog', { name: /^Close/ })).toBeVisible({ timeout: 3000 });
    await expect(button(page, 'Stay here')).toBeDisabled({ timeout: 1500 });
  } finally {
    held.release();
  }
  await expect(sidebar(page)).toHaveCount(0);
});

test('a late reply cannot erase a second draft of the same document', async ({ page }) => {
  await page.goto('documents/101/details');
  await title(page).fill('The first version');
  const held = await delayed(page);
  await button(page, 'Save').click();
  await held.ready;
  try {
    await dashboard(page).click();
    await links(page).click();
    await title(page).fill('A later edit');
    await dashboard(page).click();
  } finally {
    held.release();
  }
  await expect(page.getByText(/Saved: .*The first version/).first()).toBeVisible();
  await links(page).click();
  await expect(title(page)).toHaveValue('A later edit');
  await expect(button(page, 'Discard my changes and reload')).toHaveCount(0, { timeout: 1500 });
  await button(page, 'Save').click();
  await expect(links(page)).toHaveAccessibleName('A later edit', { timeout: 3000 });
});

test('a note that reached the server leaves the tab even after navigation', async ({ page }) => {
  await page.goto('documents/101/notes');
  await note(page).fill('Never send this twice');
  const held = await delayed(page, 'POST');
  await button(page, 'Add note').click();
  await held.ready;
  try {
    await dashboard(page).click();
    await expect(page).toHaveURL(/dashboard$/);
  } finally {
    held.release();
  }
  await expect(links(page)).not.toHaveAccessibleName(/unsaved changes/, { timeout: 3000 });
  await links(page).click();
  await page
    .getByRole('link', { name: /^Notes/ })
    .first()
    .click();
  await expect(note(page)).toHaveValue('');
  await expect(page.locator('[data-note]').filter({ hasText: 'Never send this twice' })).toHaveCount(1);
});

test('returning to the list after saving fields does not discard an unfinished note', async ({ page }) => {
  const tag = await ownTag(page.request, [101]);
  await page.goto(`documents?tags__id__all=${tag}`);
  await page.locator('[data-document="101"]').getByRole('link').first().click();
  await title(page).fill('New name');
  await page
    .getByRole('link', { name: /^Notes/ })
    .first()
    .click();
  await note(page).fill('Still writing');
  await page.getByRole('link', { name: 'Details', exact: true }).click();
  await button(page, 'Save and go to list').click({ timeout: 4000 });
  await expect(page.getByRole('alertdialog', { name: /^Close/ })).toBeVisible({ timeout: 3000 });
  await button(page, 'Stay here').click();
  await page
    .getByRole('link', { name: /^Notes/ })
    .first()
    .click();
  await expect(note(page)).toHaveValue('Still writing');
});

test('a second close all question includes every changed document', async ({ page }) => {
  await page.goto('documents?sort=title');
  await page.locator('[data-document]').first().getByRole('link').first().click();
  await title(page).fill('One');
  await button(page, 'Next document').click();
  await button(page, 'Close all documents').click();
  await button(page, 'Stay here').click();
  await title(page).fill('Two');
  await button(page, 'Close all documents').click();
  await expect(page.getByRole('alertdialog').getByRole('listitem')).toHaveCount(2, { timeout: 2500 });
});

test('ten quick saves never announce another editor', async ({ page }) => {
  const live = page.waitForEvent('websocket').then((socket) => socket.waitForEvent('framereceived'));
  await page.goto('documents/101/details');
  await live;
  const changes = sentChanges(page);
  for (let index = 1; index <= 10; index++) {
    const value = `My revision ${index}`;
    await title(page).fill(value);
    await button(page, 'Save').click();
    await expect(links(page)).toHaveAccessibleName(value);
    await expect(button(page, 'Discard my changes and reload')).toHaveCount(0);
    await expect(page.getByText('This document changed. The latest version is now open.')).toHaveCount(0);
  }
  expect(changes).toHaveLength(10);
});

test('a change during a save arrives after the reply without a false warning', async ({ page }) => {
  const live = page.waitForEvent('websocket').then((socket) => socket.waitForEvent('framereceived'));
  await page.goto('documents/101/details');
  await live;
  await title(page).fill('Original edit');
  const held = await delayed(page);
  const warning = button(page, 'Discard my changes and reload');
  await button(page, 'Save').click();
  await held.ready;
  try {
    await expect(links(page)).toHaveAccessibleName(/Original edit/);
    await expect(warning).toHaveCount(0);
    await expect(page.getByText('This document changed. The latest version is now open.')).toHaveCount(0);
    expect((await page.request.patch('api/documents/101/', { data: { title: 'After my save' } })).ok()).toBe(
      true,
    );
    await expect(links(page)).toHaveAccessibleName(/After my save/);
  } finally {
    held.release();
  }
  await expect(title(page)).toHaveValue('After my save');
  await expect(
    page.getByText('This document changed. The latest version is now open.').first(),
  ).toBeVisible();
});

test('sign out asks about a changed setting without any documents', async ({ page }) => {
  await asUser(page, { settings: {} });
  await page.goto('settings/notifications');
  await page
    .getByRole('checkbox', { name: 'Tell me when a file could not be added', exact: true })
    .press('Space');
  await page.getByRole('button', { name: /Anna/ }).click();
  await page.getByRole('menuitem', { name: 'Sign out' }).click();
  await expect(button(page, 'Stay here')).toBeVisible({ timeout: 3000 });
  await button(page, 'Stay here').click();
  await expect(page).toHaveURL(/settings\/notifications$/);
});

test('signing out in another tab removes the list from memory and storage', async ({ page }) => {
  await page.goto('documents/101/details');
  await title(page).fill('Private draft');
  await dashboard(page).click();
  await expect.poll(() => stored(page)).toContain('Private draft');
  await page.evaluate(() => {
    const channel = new BroadcastChannel('depaper /paperless/');
    channel.postMessage('signed-out');
    channel.close();
  });
  await expect(sidebar(page)).toHaveCount(0, { timeout: 3000 });
  expect(await stored(page)).not.toContain('Private draft');
});

test('a storage limit preserves the previous drafts and warns about changes in memory', async ({ page }) => {
  await page.goto('documents/101/details');
  await title(page).fill('Saved in this tab');
  await expect.poll(() => stored(page)).toContain('Saved in this tab');
  await page.evaluate(() => {
    const set = Storage.prototype.setItem;
    Storage.prototype.setItem = function (key, value) {
      if (key.startsWith('depaper.open ') && value.includes('Over the limit'))
        throw new DOMException('Full', 'QuotaExceededError');
      return set.call(this, key, value);
    };
  });
  await title(page).fill('Over the limit');
  await expect(page.getByText(/This tab cannot store/).first()).toBeVisible({ timeout: 3000 });
  await expect(title(page)).toHaveValue('Over the limit');
  expect(await stored(page)).toContain('Saved in this tab');
  await title(page).fill('Small again');
  await expect.poll(() => stored(page)).toContain('Small again');
});

test('the sidebar returns to the list the document came from', async ({ page }) => {
  const tag = await ownTag(page.request, [101]);
  const path = `documents?tags__id__all=${tag}`;
  await page.goto(path);
  await page.locator('[data-document="101"]').getByRole('link').first().click();
  await expect(title(page)).toBeVisible();
  await page.goto('documents?sort=title');
  await links(page).click();
  await expect(title(page)).toBeVisible();
  await closeFirst(page).click();
  await expect(page).toHaveURL(new RegExp(`tags__id__all=${tag}$`), { timeout: 3000 });
});

test.describe('a missing document or a refused account', () => {
  test.use({
    expectedMessages: [/403|404|Failed to load|access control|Failed to fetch|Load failed|NetworkError/],
  });

  test('a successful save that ends read access keeps an unfinished note', async ({ page }) => {
    await page.goto('documents/101/notes');
    await note(page).fill('Keep this private draft');
    await page.getByRole('link', { name: 'Details', exact: true }).click();
    let saved = false;
    await page.route('**/api/documents/101/*', (route) => {
      if (route.request().method() === 'PATCH') {
        saved = true;
        return route.fulfill({ json: { id: 101 } });
      }
      return saved ? route.fulfill({ status: 404, json: {} }) : route.fallback();
    });
    await title(page).fill('Already saved');
    await button(page, 'Save').click();
    await expect(page.getByText('Saved. You cannot see this document anymore.')).toBeVisible();
    await expect(links(page)).toHaveAccessibleName(/unsaved changes/);
    await page
      .getByRole('link', { name: /^Notes/ })
      .first()
      .click();
    await expect(note(page)).toHaveValue('Keep this private draft');
    await expect.poll(() => stored(page)).toContain('Keep this private draft');
    await expect.poll(() => stored(page)).not.toContain('Already saved');
    await page.reload();
    await expect(page.getByText('Keep this private draft', { exact: true })).toBeVisible({ timeout: 3500 });
  });

  test('a refused account leaves no readable drafts in the browser', async ({ page }) => {
    await page.goto('documents/101/details');
    await title(page).fill('Private text');
    await dashboard(page).click();
    await expect.poll(() => stored(page)).toContain('Private text');
    await page.route('**/api/ui_settings/', (route) => route.fulfill({ status: 403, json: {} }));
    await page.reload();
    await expect.poll(() => stored(page), { timeout: 3000 }).not.toContain('Private text');
  });

  test('after a reload only my own edits remain available to copy', async ({ page }) => {
    await page.goto('documents/101/details');
    await title(page).fill('My recoverable title');
    await dashboard(page).click();
    await expect.poll(() => stored(page)).toContain('My recoverable title');
    expect((await page.request.delete('api/documents/101/')).ok()).toBe(true);
    await page.reload();
    await links(page).click();
    await expect(page.getByText('My recoverable title', { exact: true })).toBeVisible({ timeout: 3000 });
    await closeFirst(page).click();
    await button(page, 'Discard changes and close').click();
    await expect(sidebar(page)).toHaveCount(0);
  });
});

test('a direct sixth address also asks before dropping the oldest draft', async ({ page }) => {
  for (const id of [101, 102, 103, 104, 105]) {
    await page.goto(`documents/${id}/details`);
    await expect(title(page)).toBeVisible();
    if (id === 101) await title(page).fill('My first title');
    await expect(links(page)).toHaveCount(id - 100);
  }
  await page.goto('documents/106/details');
  await expect(page.getByRole('alertdialog', { name: /^Close/ })).toBeVisible({ timeout: 3000 });
  await button(page, 'Stay here').click();
  await expect(title(page)).toHaveValue('My first title');
  await expect(links(page)).toHaveCount(5);
  await page.goto('documents/106/details');
  await button(page, 'Save and close').click();
  await expect(title(page)).toBeVisible();
  await expect(page).toHaveURL(/106\/details$/);
  await expect(links(page)).toHaveCount(5);
  expect((await (await page.request.get('api/documents/101/')).json()).title).toBe('My first title');
});

test('returning before the reply does not offer a second copy of the note', async ({ page }) => {
  await page.goto('documents/101/notes');
  await note(page).fill('Send this once');
  const held = await delayed(page, 'POST');
  await button(page, 'Add note').click();
  await held.ready;
  try {
    await dashboard(page).click();
    await links(page).click();
    await page
      .getByRole('link', { name: /^Notes/ })
      .first()
      .click();
    await expect(button(page, 'Add note')).toBeDisabled({ timeout: 2000 });
  } finally {
    held.release();
  }
  await expect(note(page)).toHaveValue('', { timeout: 3000 });
  await expect(links(page)).not.toHaveAccessibleName(/unsaved changes/);
});

test.describe('a lost reply when closing a document', () => {
  test.use({
    expectedMessages: [/Failed to load|access control|Failed to fetch|Load failed|NetworkError|aborted/],
  });

  test('finds a saved note before offering to send it again', async ({ page }) => {
    await page.goto('documents/101/notes');
    await note(page).fill('Sent once');
    let posts = 0;
    await page.route('**/notes/', async (route) => {
      if (route.request().method() !== 'POST') return route.continue();
      posts++;
      await route.fetch();
      await route.abort();
    });
    await closeFirst(page).click();
    await button(page, 'Save and close').click();
    await expect(sidebar(page)).toHaveCount(0, { timeout: 4000 });
    expect(posts).toBe(1);
    const document = await (await page.request.get('api/documents/101/')).json();
    expect(document.notes).toHaveLength(1);
  });
});

test('a damaged stored list leaves the documents accessible', async ({ page }) => {
  await page.goto('documents/101/details');
  await expect(links(page)).toHaveCount(1);
  await expect.poll(() => stored(page)).toContain('depaper.open');
  await page.evaluate(() => {
    const key = Object.keys(sessionStorage).find((key) => key.startsWith('depaper.open '));
    if (!key) throw new Error('No open document');
    const before = JSON.parse(sessionStorage.getItem(key) ?? '{}');
    sessionStorage.setItem(
      key,
      JSON.stringify({ ...before, documents: [{ id: 101, title: 'Bad', entries: {} }] }),
    );
  });
  await page.reload();
  await expect(title(page)).toBeVisible();
  await expect(links(page)).toHaveCount(1);
  await expect(links(page)).not.toHaveAccessibleName(/unsaved changes/);
});
