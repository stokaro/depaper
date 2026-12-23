import type { Page } from '@playwright/test';
import { createPdf } from '../dev/pdf.ts';
import type { components } from '../src/api/schema.ts';
import { allDocuments, comeBack, expect, ownDocument, sentChanges, test } from './test.ts';

type Document = components['schemas']['Document'];

test.describe('the document list', () => {
  test('shows 10,000 documents and keeps only the visible rows in the page', async ({ page }) => {
    await page.goto('documents');
    await expect(page.getByRole('status')).toHaveText(allDocuments);
    const table = page.getByRole('grid', { name: 'Documents' });
    await expect(table).toHaveAttribute('aria-rowcount', '10001');
    expect(await table.getByRole('row').count()).toBeLessThan(80);

    await table.getByRole('row').nth(3).focus();
    await page.keyboard.press('End');
    await expect(table.locator('[aria-rowindex="10001"]')).toBeVisible();
    expect(await table.getByRole('row').count()).toBeLessThan(80);
  });

  test('sorts by a column and leaves the other parameters of the address alone', async ({ page }) => {
    await page.goto('documents?tags__id__all=3,4');
    const title = page.getByRole('columnheader', { name: 'Title' });
    await title.click();
    await expect(title).toHaveAttribute('aria-sort', 'ascending');
    await expect(page).toHaveURL(/\/paperless\/documents\?tags__id__all=3(,|%2C)4&sort=title$/);
    await title.click();
    await expect(page).toHaveURL(/&sort=title&reverse=1$/);
    await expect(page.getByRole('row').nth(1)).toContainText('Winter tires 2026');
    // The next press of Enter sorts again.
    await expect(title).toBeFocused();
  });

  test('shows the reason when loading fails, and tries again', async ({ page }) => {
    let fail = true;
    await page.route('**/api/documents/?*', (route) =>
      fail
        ? route.fulfill({ status: 400, json: { query: ['No such filter.'], detail: 'No.' } })
        : route.continue(),
    );
    await page.goto('documents');
    await expect(page.getByRole('alert')).toContainText('The server does not accept this.');
    // With several filters in the address, the user must see which one is meant.
    await expect(page.getByRole('alert')).toContainText('query: No such filter.');
    await expect(page.getByRole('alert')).not.toContainText('detail:');
    fail = false;
    await page.getByRole('button', { name: 'Try again' }).click();
    await expect(page.getByRole('status')).toHaveText(allDocuments);
  });

  test('stays when only the names of the correspondents are missing, and says so', async ({ page }) => {
    await page.route('**/api/correspondents/*', (route) => route.fulfill({ status: 400, json: {} }));
    await page.goto('documents');
    await expect(page.getByRole('status')).toHaveText(allDocuments);
    await expect(page.getByRole('alert')).toContainText('The server does not accept this.');
    await page.unroute('**/api/correspondents/*');
    await page.getByRole('button', { name: 'Try again' }).click();
    await expect(page.getByRole('alert')).toHaveCount(0);
    await expect(page.getByRole('row').nth(1).getByRole('gridcell').nth(0)).not.toBeEmpty();
  });
  test.use({ expectedMessages: [/400/] });
});

test.describe('a document', () => {
  test('opens and is changed with the keyboard only', async ({ page, browserName }) => {
    // Safari stops at links with Tab only when Option is pressed too.
    const tab = browserName === 'webkit' ? 'Alt+Tab' : 'Tab';
    const changes = sentChanges(page);
    await page.goto('documents?sort=title');
    await expect(page.getByRole('status')).toHaveText(allDocuments);

    await page.keyboard.press(tab);
    await expect(page.getByRole('link', { name: 'Skip to the content' })).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(page.getByRole('main')).toBeFocused();
    await page.keyboard.press(tab);
    for (let row = 0; row < 3; row += 1) await page.keyboard.press('ArrowDown');
    await page.keyboard.press('Enter');
    await expect(page).toHaveURL(/\/documents\/\d+\/details$/);
    await expect(page.getByRole('main')).toBeFocused();

    const title = page.getByRole('textbox', { name: 'Title' });
    await expect(title).toBeVisible();
    for (
      let step = 0;
      step < 5 && !(await title.evaluate((field) => field === document.activeElement));
      step += 1
    ) {
      await page.keyboard.press(tab);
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
    const save = page.getByRole('button', { name: 'Save' });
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
    await expect(page.getByText('Saved.')).toBeVisible();
    expect(changes).toHaveLength(1);
    expect(Object.keys(changes[0] as object).sort()).toEqual(['correspondent', 'tags']);
    expect(changes[0]).toMatchObject({ correspondent: 3 });
  });

  test('asks before entries get lost, whatever way the user leaves', async ({ page }) => {
    await page.goto('documents?sort=title');
    const titles = page.getByRole('row').getByRole('link');
    await titles.nth(0).click();
    const title = page.getByRole('textbox', { name: 'Title' });
    await expect(title).toBeVisible();
    await page.getByRole('navigation').getByRole('link', { name: 'Documents' }).click();
    await titles.nth(1).click();
    await expect(title).toBeVisible();
    const here = page.url();
    await title.fill('Not saved');

    const question = page.getByRole('alertdialog', { name: 'Leave without saving?' });
    const stays = async () => {
      await expect(question).toBeVisible();
      await question.getByRole('button', { name: 'Stay here' }).click();
      await expect(question).toHaveCount(0);
      await expect(page).toHaveURL(here);
      await expect(title).toHaveValue('Not saved');
    };
    await page.getByRole('navigation').getByRole('link', { name: 'Dashboard' }).click();
    await stays();
    await page.evaluate(() => history.back());
    await stays();
    // The first document opens in the same page.
    await page.evaluate(() => history.go(-2));
    await stays();

    const browserAsks = async (leave: () => void) => {
      const dialog = page.waitForEvent('dialog');
      await page.evaluate(leave);
      expect((await dialog).type()).toBe('beforeunload');
      await (await dialog).dismiss();
      await expect(title).toHaveValue('Not saved');
    };
    await browserAsks(() => void setTimeout(() => location.reload()));
    await browserAsks(() => void setTimeout(() => location.assign('about:blank')));

    await page.getByRole('navigation').getByRole('link', { name: 'Dashboard' }).click();
    await question.getByRole('button', { name: 'Leave and discard' }).click();
    await expect(page).toHaveURL(/\/dashboard$/);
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
    const date = page.getByRole('group', { name: 'Date' });
    await expect(date).toContainText(`${month}/${day}/${year}`);
  });

  test('shows the reason at the field when the server refuses a number', async ({ page }) => {
    const id = ownDocument(3);
    await page.goto(`documents?sort=archive_serial_number`);
    const taken = await page.getByRole('row').nth(1).getByRole('gridcell').nth(4).textContent();
    await page.goto(`documents/${id}/details`);
    const serial = page.getByRole('textbox', { name: 'Archive serial number' });
    await serial.fill(taken ?? '');
    await page.getByRole('button', { name: 'Save' }).click();
    await expect(serial).toHaveAccessibleDescription(/has this number already/);
    await expect(serial).toHaveValue(taken ?? '');
    await serial.fill(String(900000 + id));
    await page.getByRole('button', { name: 'Save' }).click();
    await expect(page.getByText('Saved.')).toBeVisible();
    await expect(serial).not.toHaveAccessibleDescription(/has this number already/);
  });

  test('keeps the entries when the server cannot be reached', async ({ page, request }) => {
    const id = ownDocument(4);
    await page.goto(`documents/${id}/details`);
    const title = page.getByRole('textbox', { name: 'Title' });
    await title.fill('Filed without a network');
    await page.route('**/api/documents/*/', (route) => route.abort());
    await page.getByRole('button', { name: 'Save' }).click();
    await expect(page.getByRole('alert').filter({ hasText: 'Your entries are still here.' })).toBeVisible();
    await expect(title).toHaveValue('Filed without a network');
    await page.unroute('**/api/documents/*/');
    await page.getByRole('button', { name: 'Save' }).click();
    await expect(page.getByText('Saved.')).toBeVisible();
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
    await page.route('**/api/documents/*/', async (route) => {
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
    await page.getByRole('button', { name: 'Save' }).click();
    await expect(page.getByText('Saved.')).toBeVisible();
    expect(changes).toEqual([{ title: 'First change' }, { archive_serial_number: 800000 + id }]);
  });

  test('keeps the entries when loading it again fails', async ({ page }) => {
    await page.goto(`documents/${ownDocument(8)}/details`);
    const title = page.getByRole('textbox', { name: 'Title' });
    await title.fill('Typed before the failure');
    await page.route('**/api/**', (route) => route.fulfill({ status: 400, json: {} }));
    const answer = page.waitForResponse('**/api/documents/*/');
    await comeBack(page);
    await answer;
    await page.unroute('**/api/**');
    await page.getByRole('button', { name: 'Save' }).click();
    await expect(page.getByText('Saved.')).toBeVisible();
    await expect(title).toHaveValue('Typed before the failure');
  });

  test('shows what somebody else changed, and keeps the own entries', async ({ page, request }) => {
    const id = ownDocument(9);
    const changes = sentChanges(page);
    await page.goto(`documents/${id}/details`);
    const title = page.getByRole('textbox', { name: 'Title' });
    await title.fill('Own title');
    await request.patch(`api/documents/${id}/`, {
      data: { title: 'Title of somebody else', archive_serial_number: 700000 + id },
    });
    await comeBack(page);
    await expect(page.getByRole('textbox', { name: 'Archive serial number' })).toHaveValue(
      String(700000 + id),
    );
    await expect(title).toHaveValue('Own title');
    await page.getByRole('button', { name: 'Save' }).click();
    await expect(page.getByText('Saved.')).toBeVisible();
    expect(changes).toEqual([{ title: 'Own title' }]);
  });

  test('keeps a correspondent that the user may not see', async ({ page, request }) => {
    const id = ownDocument(10);
    await request.patch(`api/documents/${id}/`, { data: { correspondent: 999 } });
    await page.goto(`documents/${id}/details`);
    const correspondent = page.getByRole('combobox', { name: 'Correspondent' });
    await correspondent.fill('no such name');
    await correspondent.press('Tab');
    await expect(correspondent).toHaveValue('');
    await expect(page.getByRole('button', { name: 'Save' })).toBeDisabled();
  });

  test('keeps a tag that the user may not see', async ({ page, request }) => {
    const id = ownDocument(11);
    await request.patch(`api/documents/${id}/`, { data: { tags: [1, 999] } });
    const changes = sentChanges(page);
    await page.goto(`documents/${id}/details`);
    await page.getByRole('combobox', { name: 'Tags' }).fill('War');
    await page.getByRole('option', { name: 'Warranty' }).click();
    await page.keyboard.press('Escape');
    await page.getByRole('button', { name: 'Remove Inbox' }).click();
    await page.getByRole('button', { name: 'Save' }).click();
    await expect(page.getByText('Saved.')).toBeVisible();
    expect(changes).toEqual([{ tags: [999, 8] }]);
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

test.describe('a window between phone and desktop', () => {
  /** Text that ends in dots has more to show than its box is wide. */
  const cutCells = (page: Page) =>
    page
      .getByRole('gridcell')
      .locator('[dir=auto]')
      .evaluateAll((cells) => cells.filter((cell) => cell.scrollWidth > cell.clientWidth).length);
  const staysInWidth = (page: Page) =>
    expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);

  for (const { width, sideBySide } of [
    { width: 768, sideBySide: false },
    { width: 1151, sideBySide: false },
    { width: 1152, sideBySide: true },
  ]) {
    test(`shows a document at ${width} pixels`, async ({ page }) => {
      await page.setViewportSize({ width, height: 1024 });
      await page.goto(`documents/${ownDocument(12)}/details`);
      const title = page.getByRole('textbox', { name: 'Title' });
      await title.fill('Typed on a tablet');
      const sections = page.getByRole('navigation', { name: 'Sections of the document' });
      await expect(sections).toHaveCount(sideBySide ? 0 : 1);
      if (!sideBySide) await sections.getByRole('link', { name: 'Preview' }).click();

      const sheet = page.getByRole('region', { name: /^Page \W*1\W*$/ });
      await expect(sheet.getByText('This page belongs to a synthetic document').first()).toBeVisible();
      await expect(title).toBeVisible({ visible: sideBySide });
      expect((await sheet.boundingBox())?.width).toBeGreaterThan(400);
      await staysInWidth(page);

      if (!sideBySide) await sections.getByRole('link', { name: 'Details' }).click();
      await expect(title).toHaveValue('Typed on a tablet');
      await staysInWidth(page);
    });

    test(`shows the list at ${width} pixels, and long texts end in dots`, async ({ page }) => {
      await page.setViewportSize({ width, height: 1024 });
      await page.goto('documents');
      await expect(page.getByRole('status')).toHaveText(allDocuments);
      await staysInWidth(page);
      const table = page.getByRole('grid', { name: 'Documents' });
      await expect(table.getByRole('row').nth(1)).toBeVisible();
      expect(await cutCells(page)).toBeGreaterThan(0);
      const styles = await page
        .getByRole('gridcell')
        .locator('[dir=auto]')
        .evaluateAll((cells) =>
          cells.map((cell) => getComputedStyle(cell)).map((s) => `${s.display} ${s.textOverflow}`),
        );
      expect(new Set(styles)).toEqual(new Set(['block ellipsis']));
    });
  }
});

test.describe('the preview', () => {
  /** The first document of the archive with many pages. */
  const open = async (page: Page, request: import('@playwright/test').APIRequestContext) => {
    const answer = await request.get('api/documents/?ordering=-page_count&page_size=1');
    const document: Document = (await answer.json()).results[0];
    await page.goto(`documents/${document.id}/preview`);
    await expect(page.getByText(new RegExp(`^of \\W*${document.page_count}\\W*$`))).toBeVisible();
    return document;
  };

  test('has text that can be selected', async ({ page, request }) => {
    const { title } = await open(page, request);
    const line = page.getByRole('region', { name: /^Page \W*1\W*$/ }).getByText(title, { exact: true });
    await expect(line).toBeVisible();
    await line.click({ clickCount: 3 });
    const selected = await page.evaluate(() => getSelection()?.toString());
    expect(selected).toContain(title);
  });

  test('goes to a page and stays in the range', async ({ page, request }) => {
    const { page_count: pages } = await open(page, request);
    const number = page.getByRole('textbox', { name: 'Page' });
    await number.fill('15');
    await number.press('Enter');
    await expect(page.getByRole('region', { name: /^Page \W*15\W*$/ })).toBeInViewport({ ratio: 0.3 });
    await number.fill('99');
    await number.press('Enter');
    await expect(number).toHaveValue(String(pages));
    await expect(page.getByText(`Sheet ${pages} of ${pages}`)).toBeVisible();
  });

  test('changes the zoom, and only page width follows the window', async ({ page, request }) => {
    await open(page, request);
    const sheet = page.getByRole('region', { name: /^Page \W*1\W*$/ });
    const width = async () => Math.round((await sheet.boundingBox())?.width ?? 0);
    const choose = async (name: string) => {
      await page
        .getByRole('button', { name: /Zoom$/ })
        .filter({ hasText: /Page width|%/ })
        .click();
      await page.getByRole('option', { name }).click();
    };
    await choose('200%');
    const large = await width();
    await page.setViewportSize({ width: 1140, height: 720 });
    expect(await width()).toBe(large);
    await choose('Page width');
    const wide = await width();
    expect(wide).toBeLessThan(large);
    await page.setViewportSize({ width: 1040, height: 720 });
    await expect.poll(width).toBeLessThan(wide);
    await page.getByRole('button', { name: 'Zoom in' }).click();
    await expect.poll(width).toBeGreaterThan(wide);
  });

  test('finds and marks words', async ({ page, request }) => {
    await open(page, request);
    const field = page.getByRole('searchbox', { name: 'Find in the document' });
    await field.fill('INVENTED');
    await expect(page.locator('.textLayer .highlight').first()).toBeVisible();
    await expect(page.getByText(/^\S*1\S* of/)).toBeVisible();
    await field.press('Enter');
    await expect(page.getByText(/^\S*2\S* of/)).toBeVisible();
    await field.fill('no such word');
    await expect(page.getByText('No matches')).toBeVisible();
  });

  test('has the sign of a note, and the note opens', async ({ page }) => {
    const signs: string[] = [];
    page.on('response', async (response) => {
      if (response.url().includes('annotation-'))
        signs.push(`${response.status()} ${await response.headerValue('content-type')}`);
    });
    const body = Buffer.from(createPdf('With a note', 'Depaper', 1, 'Paid on Monday.'));
    await page.route('**/preview/', (route) => route.fulfill({ body, contentType: 'application/pdf' }));
    await page.goto(`documents/${ownDocument(13)}/preview`);
    const sign = page.locator('.textAnnotation img');
    await expect
      .poll(() => sign.evaluate((image: HTMLImageElement) => image.naturalWidth))
      .toBeGreaterThan(0);
    expect(signs).toEqual(['200 image/svg+xml']);
    await sign.click();
    await expect(page.getByText('Paid on Monday.')).toBeVisible();
  });

  test('can be used and left with the keyboard', async ({ page, request, browserName }) => {
    const tab = browserName === 'webkit' ? 'Alt+Tab' : 'Tab';
    await open(page, request);
    const pages = page.getByRole('group', { name: 'Pages of the document' });
    await page.getByRole('searchbox').focus();
    await page.keyboard.press(tab);
    await expect(pages).toBeFocused();
    await page.keyboard.press('End');
    await expect.poll(() => pages.evaluate((area) => area.scrollTop)).toBeGreaterThan(500);
    await page.keyboard.press(`Shift+${tab}`);
    await expect(pages).not.toBeFocused();
  });

  test('says when a file cannot be shown', async ({ page }) => {
    await page.route('**/preview/', (route) =>
      route.fulfill({ body: 'not a PDF', contentType: 'application/pdf' }),
    );
    await page.goto(`documents/${ownDocument(6)}/preview`);
    await expect(page.getByRole('alert')).toHaveText('This file cannot be shown.');
    await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
  });
});

test.describe('a preview that cannot start', () => {
  test.use({ expectedMessages: [/./] });

  test('leaves the fields and their entries alone', async ({ page }) => {
    const id = ownDocument(7);
    let answer = () => {};
    const waiting = new Promise<void>((resolve) => {
      answer = resolve;
    });
    await page.route('**/assets/pdf-viewer-*.js', async (route) => {
      await waiting;
      await route.abort();
    });
    await page.goto(`documents/${id}/details`);
    await page.getByRole('textbox', { name: 'Title' }).fill('Typed before the failure');
    answer();
    await expect(page.getByRole('alert')).toHaveText('This file cannot be shown.');
    await expect(page.getByRole('textbox', { name: 'Title' })).toHaveValue('Typed before the failure');
    await page.getByRole('button', { name: 'Save' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Typed before the failure');
  });
});

test.describe('an address without a page', () => {
  test.use({ expectedMessages: [/./] });

  test('says so and leads back', async ({ page }) => {
    await page.goto('no/such/page');
    await expect(page).toHaveURL(/\/paperless\/404$/);
    await page.getByRole('link', { name: 'Go to the dashboard' }).click();
    await expect(page.getByRole('heading', { name: 'Dashboard' })).toBeVisible();
  });

  test('or whose script cannot be loaded offers to load it again', async ({ page }) => {
    await page.route('**/assets/document-page-*.js', (route) => route.abort());
    await page.goto('documents/12/details');
    await expect(page.getByRole('alert')).toContainText('The connection may be down');
    await page.unroute('**/assets/document-page-*.js');
    await page.getByRole('button', { name: 'Load again' }).click();
    await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
  });
});
