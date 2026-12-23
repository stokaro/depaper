import type { Page } from '@playwright/test';
import { createPdf } from '../dev/pdf.ts';
import type { components } from '../src/api/schema.ts';
import { expect, ownDocument, test } from './test.ts';

type Document = components['schemas']['Document'];

test.describe('a window between phone and desktop', () => {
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
      await expect(sections.getByRole('link', { name: 'Preview' })).toHaveCount(sideBySide ? 0 : 1);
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
    const body = Buffer.from(createPdf('With a note', 'Depaper', 1, { note: 'Paid on Monday.' }));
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
    await page.getByRole('button', { name: 'Save', exact: true }).click();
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
