import type { APIRequestContext, Page } from '@playwright/test';
import type { components } from '../src/api/schema.ts';
import {
  asUser,
  comeBack,
  documentsOfServer,
  expect,
  ownArchive,
  ownDocument,
  ownTag,
  requestsOf,
  sentChanges,
  shownDocuments,
  test,
  withoutLiveConnection,
} from './test.ts';
import { violations } from './violations.ts';

type Document = components['schemas']['Document'];

const title = (page: Page) => page.getByRole('textbox', { name: 'Title' });
const save = (page: Page) => page.getByRole('button', { name: 'Save', exact: true });

test.describe('a document', () => {
  test('is changed with the keyboard only', async ({ page, browserName }) => {
    // Safari stops at links with Tab only when Option is pressed too.
    const tab = browserName === 'webkit' ? 'Alt+Tab' : 'Tab';
    const changes = sentChanges(page);
    await page.goto(`documents/${ownDocument(12)}/details`);
    await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
    await page.keyboard.press(tab);
    await expect(page.getByRole('link', { name: 'Skip to the content' })).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(page.getByRole('main')).toBeFocused();

    const title = page.getByRole('textbox', { name: 'Title' });
    await expect(title).toBeVisible();
    for (
      let step = 0;
      step < 20 && !(await title.evaluate((field) => field === document.activeElement));
      step += 1
    ) {
      await page.keyboard.press(tab);
      // Firefox also stops at an area that scrolls, and nobody would know what that is.
      expect(await page.evaluate(() => document.activeElement?.tagName)).toMatch(/^(A|BUTTON|INPUT)$/);
    }
    await expect(title).toBeFocused();
    await page.keyboard.press('ControlOrMeta+a');
    await page.keyboard.type('Filed with the keyboard');
    await page.keyboard.press('Enter');
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Filed with the keyboard');
    await expect(page).toHaveTitle('Filed with the keyboard – Depaper');
    expect(changes).toEqual([{ title: 'Filed with the keyboard' }]);
  });

  test('is saved only after a change, and only with the changed fields', async ({ page, request }) => {
    const id = ownDocument(1);
    await request.patch(`api/documents/${id}/`, { data: { correspondent: null, tags: [1] } });
    const changes = sentChanges(page);
    await page.goto(`documents/${id}/details`);
    const save = page.getByRole('button', { name: 'Save', exact: true });
    const title = page.getByRole('textbox', { name: 'Title' });
    await expect(save).toBeDisabled();
    const before = await title.inputValue();
    await title.fill('Another title');
    await expect(save).toBeEnabled();
    await title.fill(before);
    await expect(save).toBeDisabled();

    const correspondent = page.getByRole('combobox', { name: 'Correspondent' });
    await correspondent.fill('cob');
    await page.getByRole('option', { name: 'Cobalt Telecom' }).click();
    await page.getByRole('combobox', { name: 'Tags' }).fill('War');
    await page.getByRole('option', { name: 'Warranty' }).click();
    await page.keyboard.press('Escape');
    await save.click();
    await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
    expect(changes).toHaveLength(1);
    expect(Object.keys(changes[0] as object).sort()).toEqual(['correspondent', 'tags']);
    expect(changes[0]).toMatchObject({ correspondent: 3 });
  });

  test('keeps entries inside the tab and asks before closing a changed document', async ({ page }) => {
    await page.goto('documents?sort=title');
    const titles = page.locator('[data-document]').getByRole('link', { name: /^Open (?!the file)/ });
    await titles.nth(0).click();
    const title = page.getByRole('textbox', { name: 'Title' });
    await expect(title).toBeVisible();
    await page.getByRole('navigation').getByRole('link', { name: 'Documents' }).click();
    await titles.nth(1).click();
    await expect(title).toBeVisible();
    const here = page.url();
    await title.fill('Not saved');

    const question = page.getByRole('alertdialog', { name: /^Close / });
    await page.getByRole('navigation').getByRole('link', { name: 'Dashboard' }).click();
    await expect(page).toHaveURL(/\/dashboard$/);
    await page.goBack();
    await expect(page).toHaveURL(here);
    await expect(title).toHaveValue('Not saved');
    await page.evaluate(() => history.go(-2));
    await expect(page).not.toHaveURL(here);
    await page.evaluate(() => history.go(2));
    await expect(title).toHaveValue('Not saved');
    const close = page.getByRole('button', { name: 'Back to the list', exact: true });
    await close.click();
    await question.getByRole('button', { name: 'Stay here' }).click();
    await expect(question).toHaveCount(0);
    await expect(page).toHaveURL(here);
    await expect(title).toHaveValue('Not saved');

    const browserAsks = async (leave: () => void) => {
      const dialog = page.waitForEvent('dialog');
      await page.evaluate(leave);
      expect((await dialog).type()).toBe('beforeunload');
      await (await dialog).dismiss();
      await expect(title).toHaveValue('Not saved');
    };
    await browserAsks(() => void setTimeout(() => location.reload()));
    await browserAsks(() => void setTimeout(() => location.assign('about:blank')));

    await close.click();
    await question.getByRole('button', { name: 'Discard changes and close' }).click();
    await expect(page).toHaveURL(/\/documents\?sort=title$/);
    await page.goBack();
    await expect(title).not.toHaveValue('Not saved');
    // Nothing is unsaved now, so nobody asks.
    await page.getByRole('navigation').getByRole('link', { name: 'Dashboard' }).click();
    await expect(page).toHaveURL(/\/dashboard$/);
  });

  test('keeps its date in every time zone', async ({ page, request }) => {
    const id = ownDocument(2);
    const { created }: Document = await (await request.get(`api/documents/${id}/`)).json();
    await page.goto(`documents/${id}/details`);
    const [year, month, day] = created.split('-');
    await expect(page.getByRole('textbox', { name: 'Date' })).toHaveValue(`${month}/${day}/${year}`);
  });

  test.describe('with a browser in Los Angeles', () => {
    test.use({ timezoneId: 'America/Los_Angeles' });

    test('gets a date that is the same in Tokyo', async ({ page, request, browser }) => {
      const id = ownDocument(111);
      await request.patch(`api/documents/${id}/`, { data: { created: '2020-05-06' } });
      const date = (page: Page) => page.getByRole('textbox', { name: 'Date' });
      await page.goto(`documents/${id}/details`);
      await date(page).fill('01012026');
      await save(page).click();
      await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
      const { created }: Document = await (await request.get(`api/documents/${id}/`)).json();
      expect(created).toBe('2026-01-01');

      const { baseURL, locale } = test.info().project.use;
      const tokyo = await browser.newContext({ baseURL, locale, timezoneId: 'Asia/Tokyo' });
      const other = await tokyo.newPage();
      for (const shown of [page, other]) {
        await shown.goto(`documents/${id}/details`);
        await expect(date(shown)).toHaveValue('01/01/2026');
      }
      await tokyo.close();
    });
  });

  test('shows the reason at the field when the server refuses a number', async ({ page, request }) => {
    const id = ownDocument(3);
    const { results } = await documentsOfServer(request, 'archive_serial_number__isnull=false');
    const taken = String(results[0]?.archive_serial_number);
    await page.goto(`documents/${id}/details`);
    const serial = page.getByRole('textbox', { name: 'Archive serial number' });
    await serial.fill(taken);
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(serial).toHaveAccessibleDescription(/has this number already/);
    await expect(page.getByRole('alert')).toContainText(/at the field: \W*Archive serial number/);
    await expect(serial).toHaveValue(taken);

    // The next number of the server helps, but another test can take it at the same moment.
    const control = page.getByRole('button', { name: 'Fill in the next free number' });
    await page.route('**/api/documents/next_asn/', (route) => route.abort());
    await control.click();
    await expect(page.getByRole('alertdialog')).toBeVisible();
    await expect(serial).toHaveValue(taken);
    await page.unroute('**/api/documents/next_asn/');
    await page.route('**/api/documents/next_asn/', async (route) => {
      expect(await (await route.fetch()).json()).toBeGreaterThan(Number(taken));
      await route.fulfill({ json: 900_000 + id });
    });
    const changes = sentChanges(page);
    await control.click();
    await expect(serial).toHaveValue(String(900_000 + id));
    expect(changes).toEqual([]);
    // The line about the server goes away, and the button moves up.
    await expect(page.getByText('Depaper tries again by itself.')).toHaveCount(0);
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
    await expect(serial).not.toHaveAccessibleDescription(/has this number already/);
  });

  test('gives up when the server says nothing before the save, and keeps the entries', async ({ page }) => {
    // The page waits 20 seconds for the newest state.
    test.slow();
    await ownArchive(page);
    await page.goto('documents/101/details');
    const title = page.getByRole('textbox', { name: 'Title' });
    await title.fill('Filed with a silent server');
    let isSilent = true;
    const changes = sentChanges(page);
    await page.route(requestsOf(101), async (route) => {
      if (!isSilent) await route.continue();
    });
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.getByRole('alert').filter({ hasText: 'Nothing was saved.' })).toBeVisible({
      timeout: 40_000,
    });
    await expect(title).toHaveValue('Filed with a silent server');
    expect(changes).toEqual([]);
    isSilent = false;
    await expect(page.getByText('Depaper tries again by itself.')).toHaveCount(0, { timeout: 30_000 });
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
  });

  test('keeps the entries when the server cannot be reached', async ({ page, request }) => {
    const id = ownDocument(4);
    await page.goto(`documents/${id}/details`);
    const title = page.getByRole('textbox', { name: 'Title' });
    await title.fill('Filed without a network');
    await page.route(requestsOf(), (route) => route.abort());
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.getByRole('alert').filter({ hasText: 'Your entries are still here.' })).toBeVisible();
    await expect(title).toHaveValue('Filed without a network');
    await page.unroute(requestsOf());
    // The line about the server goes away, and the button moves up.
    await expect(page.getByText('Depaper tries again by itself.')).toHaveCount(0);
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
    expect(await (await request.get(`api/documents/${id}/`)).json()).toMatchObject({
      title: 'Filed without a network',
    });
  });

  test('keeps what is typed while a save is running', async ({ page }) => {
    const id = ownDocument(5);
    const changes = sentChanges(page);
    await page.goto(`documents/${id}/details`);
    let answer = () => {};
    const waiting = new Promise<void>((resolve) => {
      answer = resolve;
    });
    await page.route(/api\/documents\/\d+\//, async (route) => {
      if (route.request().method() === 'PATCH') await waiting;
      await route.continue();
    });
    await page.getByRole('textbox', { name: 'Title' }).fill('First change');
    await page.getByRole('textbox', { name: 'Title' }).press('Enter');
    await expect(page.getByRole('button', { name: 'Saving' })).toBeVisible();
    const serial = page.getByRole('textbox', { name: 'Archive serial number' });
    await serial.fill(String(800000 + id));
    await serial.blur();
    answer();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('First change');
    await expect(serial).toHaveValue(String(800000 + id));
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
    expect(changes).toEqual([{ title: 'First change' }, { archive_serial_number: 800000 + id }]);
  });

  test('shows the saved value at once, and not the old one for a moment', async ({ page, request }) => {
    const id = ownDocument(92);
    const { title: old } = await (await request.get(`api/documents/${id}/`)).json();
    await page.goto(`documents/${id}/details`);
    await title(page).fill('Saved once');
    // Each value that React draws goes to the attribute too.
    await title(page).evaluate((field) => {
      const values: (string | null)[] = [];
      Object.assign(window, { values });
      new MutationObserver((changes) => values.push(...changes.map(({ oldValue }) => oldValue))).observe(
        field,
        {
          attributeFilter: ['value'],
          attributeOldValue: true,
        },
      );
    });
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
    await expect(title(page)).toHaveAttribute('value', 'Saved once');
    const values = await page.evaluate(() => (window as typeof window & { values: string[] }).values);
    expect(values).not.toContain(old);
  });

  test('keeps the entries when loading it again fails', async ({ page }) => {
    await page.goto(`documents/${ownDocument(8)}/details`);
    const title = page.getByRole('textbox', { name: 'Title' });
    await title.fill('Typed before the failure');
    await page.route('**/api/**', (route) => route.fulfill({ status: 400, json: {} }));
    const answer = page.waitForResponse(requestsOf());
    await comeBack(page);
    await answer;
    await page.unroute('**/api/**');
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
    await expect(title).toHaveValue('Typed before the failure');
  });

  test('takes over what somebody else has saved in another field', async ({ page, request }) => {
    const id = ownDocument(9);
    const changes = sentChanges(page);
    await page.goto(`documents/${id}/details`);
    await page.getByRole('textbox', { name: 'Date' }).fill('03/04/2001');
    // The page does not know this title when it saves.
    await request.patch(`api/documents/${id}/`, { data: { title: 'Title of somebody else' } });
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
    await expect(page.getByRole('textbox', { name: 'Title' })).toHaveValue('Title of somebody else');
    expect(changes).toEqual([{ created: expect.stringMatching(/^2001-/) }]);
    const stored: Document = await (await request.get(`api/documents/${id}/`)).json();
    expect(stored.title).toBe('Title of somebody else');
    expect(stored.created).toMatch(/^2001-/);
  });

  test('asks the user when somebody else has saved the same field', async ({ page, request }) => {
    const id = ownDocument(14);
    const changes = sentChanges(page);
    await page.goto(`documents/${id}/details`);
    const title = page.getByRole('textbox', { name: 'Title' });
    const save = page.getByRole('button', { name: 'Save', exact: true });
    await title.fill('Own title');
    await request.patch(`api/documents/${id}/`, { data: { title: 'Title of somebody else' } });
    await save.click();
    await expect(page.getByRole('alert')).toContainText(/Nothing was saved.*Title/);
    await expect(
      page.getByRole('group', { name: /Somebody else has saved: \W*Title of somebody else/ }),
    ).toBeFocused();
    await expect(title).toHaveValue('Own title');
    expect(changes).toEqual([]);
    await page.getByRole('button', { name: 'Keep my entry' }).click();
    await save.click();
    await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
    expect(changes).toEqual([{ title: 'Own title' }]);

    await title.fill('Another own title');
    await request.patch(`api/documents/${id}/`, { data: { title: 'Changed again' } });
    await comeBack(page);
    await page.getByRole('button', { name: 'Use this' }).click();
    await expect(title).toHaveValue('Changed again');
    await expect(save).toBeDisabled();
  });

  test('asks about a storage path that the page has loaded before the save', async ({ page, request }) => {
    const id = ownDocument(276);
    const paths = await (await request.get('api/storage_paths/')).json();
    const idOf = (name: string) => paths.results.find((path: { name: string }) => path.name === name).id;
    const put = (storage_path: number) => request.patch(`api/documents/${id}/`, { data: { storage_path } });
    await put(idOf('House'));
    const changes = sentChanges(page);
    await page.goto(`documents/${id}/details`);
    const path = page.getByRole('combobox', { name: 'Storage path' });
    await expect(path).toHaveValue('House');
    await path.fill('');
    await path.press('Tab');
    await put(idOf('By year'));
    await comeBack(page);
    const question = page.getByRole('group', { name: /Somebody else has saved: \W*By year/ });
    await expect(question).toBeVisible();
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.getByRole('alert')).toContainText(/Nothing was saved.*Storage path/);
    expect(changes).toEqual([]);
    await question.getByRole('button', { name: 'Use this' }).click();
    await expect(path).toHaveValue('By year');
  });

  test('keeps the entries when somebody else deletes it', async ({ page, request }) => {
    const id = ownDocument(15);
    await page.goto(`documents/${id}/details`);
    const title = page.getByRole('textbox', { name: 'Title' });
    await title.fill('Typed before the end');
    await request.delete(`api/documents/${id}/`);
    await comeBack(page);
    await expect(page.getByRole('alert').filter({ hasText: 'This document was deleted' })).toBeVisible();
    await expect(title).toHaveValue('Typed before the end');
    await expect(title).toHaveAttribute('readonly');
    await expect(page.getByRole('button', { name: 'Save', exact: true })).toHaveCount(0);
  });

  test('keeps a clean document open after a live deletion', async ({ page }) => {
    await ownArchive(page);
    const id = 101;
    const live = page.waitForEvent('websocket').then((socket) => socket.waitForEvent('framereceived'));
    await page.goto(`documents/${id}/details`);
    await live;
    await expect(title(page)).toBeVisible();
    expect((await page.request.delete(`api/documents/${id}/`)).ok()).toBe(true);
    await expect(page.getByRole('alert').filter({ hasText: 'This document was deleted' })).toBeVisible();
    await expect(page).toHaveURL(/\/documents\/101\/details$/);
    await expect(title(page)).toHaveAttribute('readonly');
    await expect(page.getByRole('button', { name: 'Download' })).toHaveCount(0);
    await page.getByRole('button', { name: 'Back to the list', exact: true }).click();
    await expect(page).toHaveURL(/\/documents$/);
  });

  test.describe('access while reading a document', () => {
    test.use({ expectedMessages: [/status of (404|500)/] });

    test('a missing document during Save locks the draft before the next poll', async ({ page }) => {
      await ownArchive(page);
      await page.goto('documents/101/details');
      await title(page).fill('My first edit');
      await page.route(requestsOf(101), (route) => route.fulfill({ status: 404, json: {} }));
      await save(page).click();
      await expect(title(page)).toHaveAttribute('readonly', { timeout: 5000 });
      await expect(title(page)).toHaveValue('My first edit');
      await expect(page.getByRole('button', { name: 'Download' })).toHaveCount(0);
    });

    test('keeps a conflict without offering to overwrite the draft during a loss of access', async ({
      page,
    }) => {
      await ownArchive(page);
      await page.goto('documents/101/details');
      await title(page).fill('My draft');
      await page.request.patch('api/documents/101/', { data: { title: 'The other entry' } });
      await comeBack(page);
      const take = page.getByRole('button', { name: 'Use this' });
      await expect(take).toBeVisible();
      await page.route(requestsOf(101), (route) => route.fulfill({ status: 404, json: {} }));
      await comeBack(page);
      await expect(title(page)).toHaveAttribute('readonly');
      await expect(take).toHaveCount(0, { timeout: 3000 });
      await page.unroute(requestsOf(101));
      await comeBack(page);
      await expect(take).toBeVisible();
      await expect(title(page)).toHaveValue('My draft');
    });

    test('keeps both drafts until access returns and ignores a temporary outage', async ({ page }) => {
      await ownArchive(page);
      await page.goto('documents/101/details');
      const notice = page.getByRole('alert').filter({ hasText: 'This document was deleted' });
      const download = page.getByRole('button', { name: 'Download' });
      await title(page).fill('My draft');
      await page
        .getByRole('link', { name: /^Notes/ })
        .first()
        .click();
      const note = page.getByRole('textbox', { name: 'New note' });
      await note.fill('Keep this too');
      const check = async (status: number) => {
        await page.route(requestsOf(101), (route) => route.fulfill({ status, json: {} }));
        const answer = page.waitForResponse(
          (response) => requestsOf(101).test(response.url()) && response.status() === status,
        );
        await comeBack(page);
        await answer;
        await page.unroute(requestsOf(101));
      };
      await check(500);
      await expect(notice).toHaveCount(0);
      await expect(download).toBeVisible();
      await check(404);
      await expect(notice).toBeVisible();
      await expect(note).toBeFocused();
      await expect(note).toHaveValue('Keep this too');
      await expect(note).toHaveAttribute('readonly');
      await expect(page.getByRole('button', { name: 'Add note' })).toHaveCount(0);
      await expect(download).toHaveCount(0);
      await expect(page.getByRole('button', { name: 'Print' })).toHaveCount(0);
      await check(500);
      await expect(notice).toBeVisible();
      await page.getByRole('link', { name: 'Details', exact: true }).click();
      await expect(title(page)).toHaveValue('My draft');
      await expect(title(page)).toHaveAttribute('readonly');
      await expect(save(page)).toHaveCount(0);
      await comeBack(page);
      await expect(download).toBeVisible();
      await expect(notice).toHaveCount(0);
      await expect(title(page)).toHaveValue('My draft');
      await save(page).click();
      await expect(save(page)).toBeDisabled();
      await page
        .getByRole('link', { name: /^Notes/ })
        .first()
        .click();
      await expect(note).toHaveValue('Keep this too');
      await expect(page.getByRole('button', { name: 'Add note' })).toBeEnabled();
    });
  });

  test('keeps a correspondent that the user may not see', async ({ page, request }) => {
    const id = ownDocument(10);
    await request.patch(`api/documents/${id}/`, { data: { correspondent: 999 } });
    await page.goto(`documents/${id}/details`);
    const correspondent = page.getByRole('combobox', { name: 'Correspondent' });
    await expect(correspondent).toHaveAccessibleDescription(/The present value is private/);
    await correspondent.fill('no such name');
    await correspondent.press('Escape');
    await expect(correspondent).toHaveValue('');
    await correspondent.fill('no');
    await correspondent.fill('');
    await correspondent.press('Tab');
    await expect(page.getByRole('button', { name: 'Save', exact: true })).toBeDisabled();
    await page.getByRole('textbox', { name: 'Title' }).fill('Only the title');
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
    expect(await (await request.get(`api/documents/${id}/`)).json()).toMatchObject({
      title: 'Only the title',
      correspondent: 999,
    });
  });

  test('keeps a tag that the user may not see', async ({ page, request }) => {
    const id = ownDocument(11);
    await request.patch(`api/documents/${id}/`, { data: { tags: [1, 999] } });
    const changes = sentChanges(page);
    await page.goto(`documents/${id}/details`);
    await expect(page.getByText(/\W*1\W* private tag/)).toBeVisible();
    await page.getByRole('combobox', { name: 'Tags' }).fill('War');
    await page.getByRole('option', { name: 'Warranty' }).click();
    await page.keyboard.press('Escape');
    await page.getByRole('button', { name: 'Remove Inbox' }).click();
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
    expect(changes).toEqual([{ tags: [999, 8], expected_removed_tags: [1] }]);
  });

  test('keeps a tag with a long name inside of its column', async ({ page, request }) => {
    const id = ownDocument(91);
    const name = `Test${'AboutTheGarden'.repeat(7)}`;
    const { id: tag } = await (
      await request.post('api/tags/', { data: { name: `${name} ${Math.random()}` } })
    ).json();
    await request.patch(`api/documents/${id}/`, { data: { tags: [tag] } });
    for (const width of [390, 1440]) {
      await page.setViewportSize({ width, height: 900 });
      await page.goto(`documents/${id}/details`);
      const entry = page.getByRole('grid', { name: 'Tags' }).getByRole('row', { name: /^TestAbout/ });
      await expect(entry).toBeVisible();
      const [form, place] = [await page.locator('form').boundingBox(), await entry.boundingBox()];
      const end = (box: typeof form) => (box?.x ?? 0) + (box?.width ?? 0);
      expect(end(place), `at ${width} pixels`).toBeLessThanOrEqual(end(form));
      // The button is still in reach.
      await entry.getByRole('button', { name: 'Remove' }).click({ trial: true });
    }
  });

  test('that does not exist says so', async ({ page }) => {
    await page.goto('documents/999999');
    await expect(page).toHaveURL(/\/paperless\/404$/);
    await expect(page.getByRole('heading', { name: 'Nothing is here' })).toBeVisible();
  });
  test.use({
    expectedMessages: [/400|404|Failed to load|access control|Failed to fetch|Load failed|NetworkError/],
  });
});

test.describe('one document after the other', () => {
  /** A list with three documents, and the first of them open. */
  const openFirst = async (page: Page, documents: [number, number, number], tag: number) => {
    await page.goto(`documents?tags__id__all=${tag}`);
    await expect.poll(() => shownDocuments(page)).toHaveLength(3);
    const ids = await shownDocuments(page);
    expect(ids.toSorted()).toEqual(documents.toSorted());
    await page.locator(`[data-document="${ids[0]}"]`).getByRole('link').first().click();
    await expect(page).toHaveURL(new RegExp(`/documents/${ids[0]}/details$`));
    return ids;
  };

  test('saves and goes on, and the last one leads back to the list', async ({ page, request }) => {
    const documents: [number, number, number] = [ownDocument(20), ownDocument(21), ownDocument(22)];
    const tag = await ownTag(request, documents);
    const ids = await openFirst(page, documents, tag);
    for (const [index, id] of ids.entries()) {
      const place = new RegExp(`^\\W*${index + 1}\\W* of \\W*3\\W*$`);
      await expect(page.getByText(place)).toBeVisible();
      await expect(page).toHaveURL(new RegExp(`/documents/${id}/details$`));
      await title(page).fill(`Number ${index + 1} of the test`);
      const name = index < 2 ? 'Save and open next' : 'Save and go to list';
      await page.getByRole('button', { name }).click();
    }
    await expect(page).toHaveURL(new RegExp(`/documents\\?tags__id__all=${tag}$`));
    await expect(page.getByText('Number 3 of the test').first()).toBeVisible();
    for (const [index, id] of ids.entries())
      expect(await (await request.get(`api/documents/${id}/`)).json()).toMatchObject({
        title: `Number ${index + 1} of the test`,
      });
  });

  test('goes on when the save takes the document out of the list', async ({ page, request }) => {
    const documents: [number, number, number] = [ownDocument(23), ownDocument(24), ownDocument(25)];
    const tag = await ownTag(request, documents);
    const ids = await openFirst(page, documents, tag);
    await page.getByRole('button', { name: /^Remove Zz/ }).click();
    await save(page).click();
    await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Next document' }).click();
    await expect(page).toHaveURL(new RegExp(`/documents/${ids[1]}/details$`));
    await expect(page.getByText(/^\W*1\W* of \W*2\W*$/)).toBeVisible();
  });

  test('keeps both changes and the section on the way to the next document and back', async ({
    page,
    request,
  }) => {
    const documents: [number, number, number] = [ownDocument(26), ownDocument(27), ownDocument(28)];
    const ids = await openFirst(page, documents, await ownTag(request, documents));
    await page.getByRole('link', { name: 'Content', exact: true }).click();
    const content = page.getByRole('textbox', { name: 'Content' });
    await content.fill('A corrected text');
    // Another section of the same document is no way out.
    await page.getByRole('link', { name: 'Details' }).click();
    await title(page).fill('Both are changed');
    await page.getByRole('link', { name: 'Content', exact: true }).click();
    await expect(content).toHaveValue('A corrected text');
    await page.getByRole('button', { name: 'Next document' }).click();
    await expect(page).toHaveURL(new RegExp(`/documents/${ids[1]}/content$`));
    await page.getByRole('button', { name: 'Previous document' }).click();
    await expect(content).toHaveValue('A corrected text');
    const changes = sentChanges(page);
    await save(page).click();
    await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
    expect(changes).toEqual([{ title: 'Both are changed', content: 'A corrected text' }]);
    await page.getByRole('button', { name: 'Next document' }).click();
    await expect(page).toHaveURL(new RegExp(`/documents/${ids[1]}/content$`));
    await page.getByRole('button', { name: 'Previous document' }).click();
    await expect(content).toHaveValue('A corrected text');
  });
});

test.describe('a document of the list that is gone', () => {
  test.use({ expectedMessages: [/status of 40[34]/] });

  /** The address changes a moment before the page, and the old page takes no entry then. */
  const opened = async (page: Page, id: number | undefined) => {
    await expect(page).toHaveURL(new RegExp(`/documents/${id}/details$`));
    await expect(page.getByRole('button', { name: new RegExp(`^Copy the ID \\W*${id}`) })).toBeVisible();
  };
  const next = (page: Page) => page.getByRole('button', { name: 'Next document' });
  const previous = (page: Page) => page.getByRole('button', { name: 'Previous document' });
  const gone = (page: Page) => page.getByText('This document was deleted, or you may not see it anymore.');

  /** The list of these documents, with one of them open. Gives all in their order. */
  const openAt = async (page: Page, request: APIRequestContext, documents: number[], place: number) => {
    await page.goto(`documents?tags__id__all=${await ownTag(request, documents)}`);
    await expect.poll(() => shownDocuments(page)).toHaveLength(documents.length);
    const ids = await shownDocuments(page);
    // The page asks for its neighbors, and then for the state of the list. After that, it asks only from time
    // to time.
    const known = page
      .waitForResponse(/fields=id%2Cmodified/)
      .then(() => page.waitForResponse(/ordering=-modified/));
    await page
      .locator(`[data-document="${ids[place - 1]}"]`)
      .getByRole('link')
      .first()
      .click();
    await expect(page.getByText(new RegExp(`^\\W*${place}\\W* of \\W*${ids.length}\\W*$`))).toBeVisible();
    await known;
    return ids;
  };
  const remove = async (request: APIRequestContext, ...documents: (number | undefined)[]) => {
    for (const id of documents) expect((await request.delete(`api/documents/${id}/`)).ok()).toBe(true);
  };

  test('is left out by "next" and "previous", and the way back stays', async ({ page, request }) => {
    await withoutLiveConnection(page);
    const ids = await openAt(page, request, [45, 46, 47, 48, 49].map(ownDocument), 1);
    await remove(request, ids[1], ids[2]);
    // Even when the next file takes time, the page must start just one transition.
    const expected = ids[3];
    await page.evaluate((id) => {
      const Original = window.Request;
      window.Request = class extends Original {
        constructor(input: RequestInfo | URL, init?: RequestInit) {
          super(input, init);
          if (new URL(this.url).pathname.endsWith(`/documents/${id}/details`)) {
            const counter = document.documentElement.dataset;
            counter.starts = String(Number(counter.starts ?? 0) + 1);
          }
        }
      };
    }, expected);
    let resolve = () => {};
    const promise = new Promise<void>((done) => {
      resolve = done;
    });
    await page.route(requestsOf(expected), async (route) => {
      await promise;
      await route.continue();
    });
    const waiting = page.waitForRequest(requestsOf(expected));
    await next(page).click();
    await waiting;
    const starts = await page.evaluate(async () => {
      for (let frame = 0; frame < 5; frame++) await new Promise(requestAnimationFrame);
      return document.documentElement.dataset.starts;
    });
    resolve();
    expect(starts).toBe('1');
    await opened(page, ids[3]);
    await expect(page.getByText(/^\W*2\W* of \W*3\W*$/)).toBeVisible();
    await page.goBack();
    await opened(page, ids[0]);
    await page.goForward();
    await opened(page, ids[3]);
  });

  test('is left out on the way back too', async ({ page, request }) => {
    const ids = await openAt(page, request, [59, 77, 78, 79].map(ownDocument), 4);
    await remove(request, ids[2], ids[1]);
    await previous(page).click();
    await opened(page, ids[0]);
    await expect(previous(page)).toBeDisabled();
    await page.goBack();
    await opened(page, ids[3]);
  });

  test('is left out by a save, and after the last one comes the list', async ({ page, request }) => {
    const ids = await openAt(page, request, [50, 51, 52, 53].map(ownDocument), 1);
    await remove(request, ids[1]);
    await title(page).fill('Filed before the gap');
    await page.getByRole('button', { name: 'Save and open next' }).click();
    await opened(page, ids[2]);
    await remove(request, ids[3]);
    await title(page).fill('Filed at the end');
    // The page can know it already, because it asks for the list after each save.
    await page.getByRole('button', { name: /^Save and (open next|go to list)$/ }).click();
    await expect(page).toHaveURL(/\/documents\?tags__id__all=\d+$/);
    await expect.poll(() => shownDocuments(page)).toEqual([ids[0], ids[2]]);
  });

  test('takes "next" away when the page hears of it before the click', async ({ page, request }) => {
    const ids = await openAt(page, request, [244, 266, 267].map(ownDocument), 2);
    await remove(request, ids[2]);
    await expect(next(page)).toBeDisabled();
    await expect(page.getByText(/^\W*2\W* of \W*2\W*$/)).toBeVisible();
    await opened(page, ids[1]);
  });

  test('says so when nothing comes after it, and leads on', async ({ page, request }) => {
    // With the connection, the page can hear of it before the click.
    await withoutLiveConnection(page);
    const ids = await openAt(page, request, [54, 55, 56].map(ownDocument), 2);
    await remove(request, ids[2]);
    await next(page).click();
    await expect(gone(page)).toBeVisible();
    await expect(next(page)).toBeDisabled();
    expect(await violations(page)).toEqual([]);
    await page.goBack();
    // The user does not wait for the page.
    await expect(page).toHaveURL(new RegExp(`/documents/${ids[1]}/details$`));
    await page.goForward();
    await expect(gone(page)).toBeVisible();
    await previous(page).click();
    await opened(page, ids[1]);
    await remove(request, ids[0]);
    await page.getByRole('button', { name: 'Back to the list' }).click();
    await expect(page).toHaveURL(/\/documents\?tags__id__all=\d+$/);
  });

  test('says so when it was chosen in the list, and leads back there', async ({ page, request }) => {
    // With the connection, the list can lose the document before the click.
    await withoutLiveConnection(page);
    const documents = [57, 58].map(ownDocument);
    await page.goto(`documents?tags__id__all=${await ownTag(request, documents)}`);
    await expect.poll(() => shownDocuments(page)).toHaveLength(2);
    const [first, second] = await shownDocuments(page);
    await remove(request, first);
    await page.locator(`[data-document="${first}"]`).getByRole('link').first().click();
    await expect(gone(page)).toBeVisible();
    await page.goBack();
    await expect.poll(() => shownDocuments(page)).toEqual([second]);
    await page.goForward();
    await expect(gone(page)).toBeVisible();
    await page.getByRole('link', { name: 'Back to the documents' }).click();
    await expect.poll(() => shownDocuments(page)).toEqual([second]);
  });

  test('is also one that the user may not see anymore', async ({ page, request }) => {
    const ids = await openAt(page, request, [16, 17, 18].map(ownDocument), 1);
    const hidden = ids[1];
    await page.route(requestsOf(hidden), (route) => route.fulfill({ status: 404, json: {} }));
    // The server answers 403 here for a document that exists.
    await page.route(`**/api/documents/${hidden}/root/`, (route) => route.fulfill({ status: 403, json: {} }));
    await page.route(/api\/documents\/\?/, async (route) => {
      const answer = await route.fetch();
      const list = await answer.json();
      const results = list.results.filter(({ id }: Document) => id !== hidden);
      await route.fulfill({ response: answer, json: { ...list, count: list.count - 1, results } });
    });
    await next(page).click();
    await opened(page, ids[2]);
  });
});

test('the keyboard goes from one document to the next with one button', async ({ page, request }) => {
  await page.goto(`documents?tags__id__all=${await ownTag(request, [96, 97, 98].map(ownDocument))}`);
  await expect.poll(() => shownDocuments(page)).toHaveLength(3);
  const ids = await shownDocuments(page);
  await page.locator(`[data-document="${ids[0]}"]`).getByRole('link').first().click();
  const next = page.getByRole('button', { name: 'Next document' });
  await next.focus();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(new RegExp(`/documents/${ids[1]}/details$`));
  await expect(page.getByText(/^\W*2\W* of \W*3\W*$/)).toBeVisible();
  await expect(next).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(new RegExp(`/documents/${ids[2]}/details$`));
  // The button is off at the last one, and the focus does not get lost with it.
  await expect(next).toBeDisabled();
  await expect(next).toBeFocused();
});

test('a click on "next" counts when the page changes in the middle of it', async ({ page, request }) => {
  await page.goto(`documents?tags__id__all=${await ownTag(request, [93, 94, 95].map(ownDocument))}`);
  await expect.poll(() => shownDocuments(page)).toHaveLength(3);
  const ids = await shownDocuments(page);
  await page.locator(`[data-document="${ids[0]}"]`).getByRole('link').first().click();
  const next = page.getByRole('button', { name: 'Next document' });
  let answer = () => {};
  const waiting = new Promise<void>((resolve) => {
    answer = resolve;
  });
  await page.route(requestsOf(ids[1]), async (route) => {
    await waiting;
    await route.continue();
  });
  await next.click();
  // The button is down while the page of the next document comes, and goes up after it.
  await next.hover();
  await page.mouse.down();
  answer();
  await expect(page).toHaveURL(new RegExp(`/documents/${ids[1]}/details$`));
  await expect(page.getByText(/^\W*2\W* of \W*3\W*$/)).toBeVisible();
  await page.mouse.up();
  await expect(page).toHaveURL(new RegExp(`/documents/${ids[2]}/details$`));
});

test.describe('a change of somebody else', () => {
  const content = (page: Page) => page.getByRole('textbox', { name: 'Content' });
  const section = (page: Page, name: string) => page.getByRole('link', { name, exact: true });
  const stored = async (request: APIRequestContext, id: number): Promise<Document> =>
    (await request.get(`api/documents/${id}/`)).json();

  /** The user has changed the text and looks at the other fields, while somebody else saves another text. */
  const openWithConflict = async (page: Page, request: APIRequestContext, id: number) => {
    await page.goto(`documents/${id}/content`);
    await content(page).fill('The own text');
    await section(page, 'Details').click();
    await request.patch(`api/documents/${id}/`, { data: { content: 'The text of somebody else' } });
    const answer = page.waitForResponse(requestsOf(id));
    await comeBack(page);
    await answer;
  };

  test('in the other section is named, and nothing replaces it without a decision', async ({
    page,
    request,
  }) => {
    const id = ownDocument(60);
    const changes = sentChanges(page);
    await openWithConflict(page, request, id);
    // The page says so before the user saves.
    await expect(page.getByRole('status').filter({ hasText: /Somebody else.*Content/ })).toBeVisible();
    for (const name of ['Save', 'Save and go to list', 'Save']) {
      await section(page, 'Details').click();
      await page.getByRole('button', { name, exact: true }).click();
      await expect(page).toHaveURL(new RegExp(`/documents/${id}/content$`));
      await expect(page.getByRole('alert').filter({ hasText: /Nothing was saved.*Content/ })).toBeVisible();
      await expect(
        page.getByRole('group', { name: /Somebody else has saved: \W*The text of somebody else/ }),
      ).toBeFocused();
    }
    expect(changes).toEqual([]);
    expect((await stored(request, id)).content).toBe('The text of somebody else');
    expect(await violations(page)).toEqual([]);
    await expect(content(page)).toHaveValue('The own text');

    await page.getByRole('button', { name: 'Keep my entry' }).click();
    await expect(page.getByRole('alert')).toHaveCount(0);
    await save(page).click();
    await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
    expect(changes).toEqual([{ content: 'The own text' }]);
  });

  test('is asked about again when it changes after the decision', async ({ page, request }) => {
    const id = ownDocument(61);
    const changes = sentChanges(page);
    await openWithConflict(page, request, id);
    await page.getByRole('button', { name: 'Show the field' }).click();
    await page.getByRole('button', { name: 'Keep my entry' }).click();
    await request.patch(`api/documents/${id}/`, { data: { content: 'A third text' } });
    await save(page).click();
    const question = page.getByRole('group', { name: /Somebody else has saved: \W*A third text/ });
    await expect(question).toBeFocused();
    expect(changes).toEqual([]);
    await question.getByRole('button', { name: 'Use this' }).click();
    await expect(content(page)).toHaveValue('A third text');
    await expect(save(page)).toBeDisabled();
  });

  test('shows the place where a long text differs', async ({ page, request }) => {
    const id = ownDocument(62);
    const long = 'the same words again and again '.repeat(40);
    await request.patch(`api/documents/${id}/`, { data: { content: `${long}and the end` } });
    await page.goto(`documents/${id}/content`);
    await content(page).fill(`${long}and my end`);
    await request.patch(`api/documents/${id}/`, { data: { content: `${long}and another end` } });
    await save(page).click();
    await expect(page.getByRole('group', { name: /Somebody else has saved/ })).toContainText(
      'and another end',
    );
  });
});

test.describe('an answer that comes when the user is already somewhere else', () => {
  /** Holds the answers to this method back until the returned function is called. */
  const hold = async (page: Page, address: string | RegExp, method: string, json?: object) => {
    let release = () => {};
    const waiting = new Promise<void>((resolve) => {
      release = resolve;
    });
    await page.route(address, async (route) => {
      if (route.request().method() !== method) return route.fallback();
      await waiting;
      await (json ? route.fulfill({ json }) : route.continue());
    });
    return async () => {
      const answer = page.waitForResponse((response) => response.request().method() === method);
      release();
      await (await answer).finished();
      // The page needs a moment to do something wrong.
      await page.waitForTimeout(500);
    };
  };
  const leave = async (page: Page) => {
    await page.getByRole('navigation').getByRole('link', { name: 'Documents', exact: true }).click();
    await expect(page.locator('[data-document]').first()).toBeVisible();
  };
  /** The user types on the page of another document, and must stay there with the entry. */
  const typesIn = async (page: Page, id: number) => {
    await page.locator(`[data-document="${id}"]`).getByRole('link').first().click();
    await title(page).fill('Typed on the other page');
  };
  const isUntouched = async (page: Page, id: number) => {
    await expect(page).toHaveURL(new RegExp(`/documents/${id}/details$`));
    await expect(title(page)).toHaveValue('Typed on the other page');
    // The page still asks before the entry gets lost.
    await page.getByRole('button', { name: 'Back to the list', exact: true }).click();
    await expect(page.getByRole('alertdialog', { name: /^Close / })).toBeVisible();
  };
  const openList = async (page: Page, request: APIRequestContext, documents: number[]) => {
    await page.goto(`documents?tags__id__all=${await ownTag(request, documents)}`);
    await expect.poll(() => shownDocuments(page)).toHaveLength(documents.length);
    return shownDocuments(page);
  };

  test('to a save does not move the page', async ({ page, request }) => {
    const [first, , third] = await openList(page, request, [63, 64, 65].map(ownDocument));
    await page.locator(`[data-document="${first}"]`).getByRole('link').first().click();
    const release = await hold(page, `**/api/documents/${first}/*`, 'PATCH');
    await title(page).fill('Saved late');
    await page.getByRole('button', { name: 'Save and open next' }).click();
    await leave(page);
    await typesIn(page, Number(third));
    await release();
    // The user has changed pages while the request was on its way.
    await expect(page.getByText(/^Saved: \W*Saved late/)).toBeVisible();
    await isUntouched(page, Number(third));
  });

  test('with the next document finds no text that was typed on the old page', async ({ page, request }) => {
    const [first, second] = await openList(page, request, [73, 74].map(ownDocument));
    await page.locator(`[data-document="${first}"]`).getByRole('link').first().click();
    const release = await hold(page, requestsOf(second), 'GET');
    await title(page).fill('Saved before the next one');
    await page.getByRole('button', { name: 'Save and open next' }).click();
    await expect(page.getByText(/^Saved: \W*Saved before the next one/)).toBeVisible();
    // The old page is still there. It must not take a text that nobody would save.
    await title(page).evaluate((field) => field.focus());
    await page.keyboard.type(' and more');
    await expect(title(page)).toHaveValue('Saved before the next one');
    await release();
    await expect(page).toHaveURL(new RegExp(`/documents/${second}/details$`));
    await title(page).fill('The next page takes text again');
  });

  test('with the next document closes the old page at once', async ({ page, request }) => {
    const [first, second] = await openList(page, request, [75, 76].map(ownDocument));
    await page.locator(`[data-document="${first}"]`).getByRole('link').first().click();
    await title(page).fill('Saved before the next one');
    // The address changes a moment before the page. A key can come between them.
    await page.evaluate(() => {
      const push = history.pushState;
      history.pushState = function (...step) {
        push.apply(this, step);
        const field = document.querySelector<HTMLInputElement>('form input');
        if (!field) return;
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set?.call(field, 'Too late');
        field.dispatchEvent(new Event('input', { bubbles: true }));
        document.body.dataset.kept = field.value;
      };
    });
    await page.getByRole('button', { name: 'Save and open next' }).click();
    await expect(page).toHaveURL(new RegExp(`/documents/${second}/details$`));
    expect(await page.evaluate(() => document.body.dataset.kept)).toBe('Saved before the next one');
  });

  test('to a save that takes the own access does not move the page', async ({ page, request }) => {
    const [first, , third] = await openList(page, request, [66, 67, 68].map(ownDocument));
    await page.locator(`[data-document="${first}"]`).getByRole('link').first().click();
    const release = await hold(page, `**/api/documents/${first}/*`, 'PATCH', { id: first });
    await title(page).fill('For somebody else');
    await save(page).click();
    await leave(page);
    await typesIn(page, Number(third));
    await release();
    await isUntouched(page, Number(third));
  });

  test('to a deletion does not move the page', async ({ page, request }) => {
    const [first, , third] = await openList(page, request, [69, 70, 71].map(ownDocument));
    await page.locator(`[data-document="${first}"]`).getByRole('link').first().click();
    const release = await hold(page, requestsOf(first), 'DELETE');
    await page.getByRole('button', { name: 'Delete this document' }).click();
    await page.getByRole('button', { name: 'Move to the trash' }).click();
    // The question covers the page, but the back button of the browser works.
    await page.goBack();
    await typesIn(page, Number(third));
    await release();
    await isUntouched(page, Number(third));
  });

  test('to a new name does not choose it after "cancel"', async ({ page, request }) => {
    const id = ownDocument(72);
    await request.patch(`api/documents/${id}/`, { data: { correspondent: null } });
    await page.goto(`documents/${id}/details`);
    const release = await hold(page, '**/api/correspondents/', 'POST');
    const correspondent = page.getByRole('combobox', { name: 'Correspondent' });
    await page.getByRole('button', { name: 'New correspondent' }).click();
    const name = page.getByRole('dialog').getByRole('textbox', { name: 'Name' });
    await name.fill(`Late ${Math.random()}`);
    await name.press('Enter');
    await page.getByRole('dialog').getByRole('button', { name: 'Cancel' }).click();
    await page.getByRole('button', { name: 'New document type' }).click();
    await name.fill('Half a name');
    await release();
    await expect(name).toHaveValue('Half a name');
    await page.keyboard.press('Escape');
    await expect(correspondent).toHaveValue('');
    await expect(save(page)).toBeDisabled();
  });

  test('to a click in the list wins over the text that was typed before', async ({ page, request }) => {
    const ids = await openList(page, request, [73, 74].map(ownDocument));
    const release = await hold(page, requestsOf(ids[0]), 'GET');
    // The mouse is there already, so that the click comes before the field sends its text.
    await page.locator(`[data-document="${ids[0]}"]`).getByRole('link').first().hover();
    await page.getByRole('searchbox', { name: 'Title and content' }).fill('something');
    await page.mouse.down();
    await page.mouse.up();
    // Longer than the field waits for the next key.
    await page.waitForTimeout(1000);
    await release();
    await expect(page).toHaveURL(new RegExp(`/documents/${ids[0]}/details$`));
  });
});

test.describe('the rights of the user', () => {
  const reader = ['view_uisettings', 'view_document', 'view_correspondent', 'view_tag'];

  test('to read only: nothing can be changed', async ({ page }) => {
    await asUser(page, { permissions: reader });
    await page.goto(`documents/${ownDocument(30)}/details`);
    await expect(page.getByText('You can read this document, but not change it.')).toBeVisible();
    await expect(title(page)).toHaveAttribute('readonly');
    await expect(page.getByRole('combobox', { name: 'Correspondent' })).toHaveAttribute('readonly');
    for (const name of ['Save', 'Delete this document', 'New correspondent'])
      await expect(page.getByRole('button', { name, exact: true })).toHaveCount(0);
    await page.getByRole('link', { name: 'Content', exact: true }).click();
    await expect(page.getByRole('textbox', { name: 'Content' })).toHaveAttribute('readonly');
  });

  test('for one document: the server says that it may not be changed', async ({ page, request }) => {
    const id = ownDocument(31);
    const set_permissions = { view: { users: [1], groups: [] }, change: { users: [], groups: [] } };
    await request.patch(`api/documents/${id}/`, { data: { owner: 2, set_permissions } });
    const document = ['view', 'change', 'delete'].map((action) => `${action}_document`);
    await asUser(page, { permissions: ['view_uisettings', ...document] });
    await page.goto(`documents/${id}/details`);
    await expect(page.getByText('You can read this document, but not change it.')).toBeVisible();
    await expect(save(page)).toHaveCount(0);
  });

  test('without correspondents: the field is missing and its value stays', async ({ page, request }) => {
    const id = ownDocument(32);
    await request.patch(`api/documents/${id}/`, { data: { correspondent: 3 } });
    const changes = sentChanges(page);
    await asUser(page, { permissions: ['view_uisettings', 'view_document', 'change_document'] });
    await page.goto(`documents/${id}/details`);
    await expect(title(page)).toBeVisible();
    await expect(page.getByRole('combobox')).toHaveCount(0);
    await title(page).fill('Changed without the names');
    await title(page).press('Enter');
    await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
    expect(changes).toEqual([{ title: 'Changed without the names' }]);
    expect(await (await request.get(`api/documents/${id}/`)).json()).toMatchObject({ correspondent: 3 });
  });

  test('that end with a save: the page closes and says so', async ({ page }) => {
    const id = ownDocument(33);
    await page.goto(`documents/${id}/details`);
    // The user has lost the right to see documents since the page was loaded. The change is still allowed then,
    // and the server answers it with the ID alone.
    await page.route(`**/api/documents/${id}/*`, (route) =>
      route.request().method() === 'PATCH' ? route.fulfill({ json: { id } }) : route.fallback(),
    );
    await title(page).fill('For somebody else');
    await save(page).click();
    await expect(page).toHaveURL(/\/documents$/);
    await expect(page.getByText('Saved. You cannot see this document anymore.')).toBeVisible();
  });
});

test('a document is deleted after a question', async ({ page, request }) => {
  const [id, other] = [ownDocument(35), ownDocument(36)];
  const tag = await ownTag(request, [id, other]);
  await page.goto(`documents?tags__id__all=${tag}`);
  await page.locator(`[data-document="${id}"]`).getByRole('link').first().click();
  await title(page).fill('An entry that nobody needs');
  await page.getByRole('button', { name: 'Delete this document' }).click();
  const question = page.getByRole('alertdialog', { name: 'Delete this document?' });
  await question.getByRole('button', { name: 'Cancel' }).click();
  expect((await request.get(`api/documents/${id}/`)).status()).toBe(200);
  await page.getByRole('button', { name: 'Delete this document' }).click();
  await question.getByRole('button', { name: 'Move to the trash' }).click();
  await expect(page).toHaveURL(new RegExp(`/documents\\?tags__id__all=${tag}$`));
  await expect.poll(() => shownDocuments(page)).toEqual([other]);
  expect((await request.get(`api/documents/${id}/`)).status()).toBe(404);
  await page.getByRole('alertdialog').getByRole('button', { name: 'Undo' }).click();
  await expect.poll(() => shownDocuments(page)).toEqual(expect.arrayContaining([id, other]));
  expect((await request.get(`api/documents/${id}/`)).status()).toBe(200);
});

test('a new correspondent is made beside the field and chosen', async ({ page, request }) => {
  const id = ownDocument(37);
  // Two people can have the same name for a correspondent, but one of them cannot have it twice.
  const taken = `Office ${id} ${Math.random()}`;
  await request.post('api/correspondents/', { data: { name: taken, owner: 1 } });
  await page.goto(`documents/${id}/details`);
  await title(page).fill('With a new correspondent');
  await page.getByRole('button', { name: 'New correspondent' }).click();
  const dialog = page.getByRole('dialog', { name: 'New correspondent' });
  const name = `Lighthouse ${id} ${Math.random()}`;
  await dialog.getByRole('textbox', { name: 'Name' }).fill(taken);
  await page.keyboard.press('Enter');
  await expect(dialog.getByRole('textbox', { name: 'Name' })).toHaveAccessibleDescription(/already/);
  await dialog.getByRole('textbox', { name: 'Name' }).fill(name);
  await page.keyboard.press('Enter');
  await expect(dialog).toHaveCount(0);
  await expect(page.getByRole('combobox', { name: 'Correspondent' })).toHaveValue(name);
  await expect(title(page)).toHaveValue('With a new correspondent');
  await save(page).click();
  await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
  await expect(page.getByRole('link', { name: /^Documents with .*in a new tab$/ }).first()).toHaveAttribute(
    'href',
    /\/paperless\/documents\?correspondent__id__in=\d+$/,
  );
});
test.use({ expectedMessages: [/400|404/] });

test('the files can be downloaded', async ({ page }) => {
  const id = ownDocument(38);
  await page.goto(`documents/${id}/details`);
  await page.getByRole('button', { name: 'Download' }).click();
  const file = `/paperless/api/documents/${id}/download/?version=${id}`;
  await expect(page.getByRole('menuitem', { name: 'Original file' })).toHaveAttribute(
    'href',
    `${file}&original=true`,
  );
  await expect(page.getByRole('menuitem', { name: /storage path/ })).toHaveAttribute(
    'href',
    `${file}&follow_formatting=true`,
  );
});
