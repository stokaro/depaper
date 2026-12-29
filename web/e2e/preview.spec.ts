import { randomBytes } from 'node:crypto';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import type { APIRequestContext, Page } from '@playwright/test';
import { sample } from '../dev/files.ts';
import { createPdf } from '../dev/pdf.ts';
import type { components } from '../src/api/schema.ts';
import { asUser, comeBack, expect, ownDocument, requestsOf, test } from './test.ts';
import { violations } from './violations.ts';

type Document = components['schemas']['Document'];

const preview = (page: Page) => page.getByRole('region', { name: 'Preview', exact: true });
const pages = (page: Page) => page.getByRole('group', { name: 'Pages of the document' });
const sheet = (page: Page, number: number) =>
  page.getByRole('region', { name: new RegExp(`^Page \\W*${number}\\W*$`) });

/** Answers each request for a preview with this file. */
const serve = (page: Page, body: string | Uint8Array, contentType = 'application/pdf') =>
  page.route('**/preview/*', (route) => route.fulfill({ body: Buffer.from(body), contentType }));

/** The color in the middle of each quarter of a picture: top left, top right, bottom left, bottom right. */
const quarters = (page: Page, selector: string) =>
  page.evaluate((wanted) => {
    const source = document.querySelector<HTMLCanvasElement | HTMLImageElement>(wanted);
    if (!source) return [];
    const canvas = document.createElement('canvas');
    canvas.width = 8;
    canvas.height = 8;
    const context = canvas.getContext('2d');
    context?.drawImage(source, 0, 0, 8, 8);
    const near = (value = 0) => (value > 180 ? 2 : value > 100 ? 1 : 0);
    const names: Record<string, string> = {
      222: 'white',
      '000': 'black',
      200: 'red',
      '010': 'green',
      '002': 'blue',
    };
    return [
      [2, 2],
      [6, 2],
      [2, 6],
      [6, 6],
    ].map(([x = 0, y = 0]) => {
      const color = [...(context?.getImageData(x, y, 1, 1).data ?? [])].slice(0, 3);
      return names[color.map(near).join('')] ?? color.join(' ');
    });
  }, selector);

/** The first document of the archive with many pages. */
const openLong = async (page: Page, request: APIRequestContext) => {
  const answer = await request.get('api/documents/?ordering=-page_count&page_size=1');
  const document: Document = (await answer.json()).results[0];
  await page.goto(`documents/${document.id}/preview`);
  await expect(page.getByText(new RegExp(`^of \\W*${document.page_count}\\W*$`))).toBeVisible();
  return document;
};

test.describe('document access in the preview', () => {
  test.use({ expectedMessages: [/status of 404/] });
  test('an archived file is not checked again until access returns', async ({ page }) => {
    const id = sample('hostilePdf');
    let hasAccess = true;
    let checks = 0;
    await page.route(requestsOf(id), async (route) => {
      if (!hasAccess) return route.fulfill({ status: 404, json: {} });
      const doc: Document = await (await route.fetch()).json();
      await route.fulfill({
        json: { ...doc, versions: [{ ...doc.versions[0], has_archive_version: true }] },
      });
    });
    await page.route('**/preview/*', async (route) => {
      const head = route.request().method() === 'HEAD';
      if (head) checks++;
      await route.fulfill({
        headers: { 'Depaper-File-Mark': 'same' },
        ...(head ? {} : { body: Buffer.from(createPdf('Kept', 'Depaper', 1)) }),
        contentType: 'application/pdf',
      });
    });
    await page.goto(`documents/${id}/preview`);
    const kept = sheet(page, 1).getByText('Kept', { exact: true });
    await expect(kept).toBeVisible();
    const before = checks;
    hasAccess = false;
    await comeBack(page);
    const notice = page.getByRole('alert').filter({ hasText: 'This document was deleted' });
    await expect(notice).toBeVisible();
    const answer = page.waitForResponse(requestsOf(id));
    await comeBack(page);
    await answer;
    await expect(kept).toBeVisible();
    expect(checks).toBe(before);
    hasAccess = true;
    await comeBack(page);
    await expect(notice).toHaveCount(0);
    await expect.poll(() => checks).toBeGreaterThan(before);
  });

  test('a late image error after access loss makes no diagnostic request', async ({ page }) => {
    const id = sample('picture');
    await page.goto(`documents/${id}/preview`);
    const picture = preview(page).getByRole('img', { name: 'A document with the file picture' });
    await expect(picture).toBeVisible();
    const element = await picture.elementHandle();
    await page.route(requestsOf(id), (route) => route.fulfill({ status: 404, json: {} }));
    await comeBack(page);
    await expect(page.getByRole('alert').filter({ hasText: 'This document was deleted' })).toBeVisible();
    const ranges: string[] = [];
    await page.route('**/preview/*', (route) => {
      ranges.push(route.request().headers().range ?? 'all');
      return route.fallback();
    });
    await element.dispatchEvent('error');
    const answer = page.waitForResponse(requestsOf(id));
    await comeBack(page);
    await answer;
    expect(ranges).toEqual([]);
  });

  test('a PDF keeps the visible page and stops loading until access returns', async ({ page, request }) => {
    let visits = 0;
    await page.route('**/preview/*', (route) => {
      visits++;
      return route.fallback();
    });
    const { id } = await openLong(page, request);
    const first = page.locator('.page[data-page-number="1"] canvas').first();
    const area = await pages(page).elementHandle();
    await expect(first).toBeVisible();
    await page.getByRole('link', { name: 'File data', exact: true }).click();
    await expect(page).toHaveURL(/\/metadata$/);
    await page.route(requestsOf(id), (route) => route.fulfill({ status: 404, json: {} }));
    await comeBack(page);
    const notice = page.getByRole('alert').filter({ hasText: 'This document was deleted' });
    await expect(notice).toBeVisible();
    const before = visits;
    await expect(page.getByRole('toolbar', { name: 'Preview tools' })).toHaveCount(0);
    await expect(first).toBeVisible();
    await area.evaluate((scroller) => {
      scroller.scrollTop = scroller.scrollHeight;
    });
    await comeBack(page);
    await expect(first).toBeAttached();
    expect(visits).toBe(before);
    await page.unroute(requestsOf(id));
    await comeBack(page);
    await expect(notice).toHaveCount(0);
    await expect(preview(page).getByRole('toolbar')).toBeVisible();
    await expect(first).toBeVisible();
  });
});

test('a title refresh finds the preview without adding it to ordinary lists', async ({ request }) => {
  const id = sample('picture');
  const all = async (filter: string) => {
    const response = await request.get(`api/documents/?fields=id,title&page_size=100${filter}`);
    expect(response.ok()).toBe(true);
    return response.json();
  };
  const before = await all('');
  const named = await all(`&id__in=${id}`);
  expect(named.results).toMatchObject([{ id, title: 'A document with the file picture' }]);
  expect((await all('')).count).toBe(before.count);
});

test.describe('the pages of a PDF', () => {
  test('has text that can be selected', async ({ page, request }) => {
    const { title } = await openLong(page, request);
    const line = page.getByRole('region', { name: /^Page \W*1\W*$/ }).getByText(title, { exact: true });
    await expect(line).toBeVisible();
    await line.click({ clickCount: 3 });
    const selected = await page.evaluate(() => getSelection()?.toString());
    expect(selected).toContain(title);
    // The text lies exactly on the picture of the page, or the marks would be beside the words.
    const drawing = await sheet(page, 1).locator('canvas').boundingBox();
    const letters = await sheet(page, 1).locator('.textLayer').boundingBox();
    for (const side of ['x', 'y', 'width', 'height'] as const) {
      expect(Math.abs((drawing?.[side] ?? 0) - (letters?.[side] ?? 99))).toBeLessThan(1.5);
    }
  });

  test('goes to a page and stays in the range', async ({ page, request }) => {
    const { page_count: pages } = await openLong(page, request);
    const number = page.getByRole('textbox', { name: 'Page' });
    await number.fill('15');
    await number.press('Enter');
    await expect(page.getByRole('region', { name: /^Page \W*15\W*$/ })).toBeInViewport({ ratio: 0.3 });
    await number.fill('99');
    await number.press('Enter');
    await expect(number).toHaveValue(String(pages));
    await expect(page.getByText(`Sheet ${pages} of ${pages}`)).toBeVisible();
  });

  test('Whole page fits the current page after scrolling and resizing', async ({ page, request }) => {
    await openLong(page, request);
    const number = page.getByRole('textbox', { name: 'Page' });
    await number.fill('3');
    await number.press('Enter');
    const drawing = sheet(page, 3).locator('canvas');
    await expect(drawing).toBeInViewport();
    const scroll = () =>
      pages(page).evaluate((area) => {
        area.scrollTop += 110;
      });
    await scroll();
    await expect(number).toHaveValue('3');
    await page.getByRole('button', { name: /Zoom$/ }).filter({ hasText: 'Page width' }).click();
    await page.getByRole('option', { name: 'Whole page' }).click();
    await expect(drawing).toBeInViewport({ ratio: 1 });
    await scroll();
    await expect(drawing).not.toBeInViewport({ ratio: 1 });
    await page.setViewportSize({ width: 1280, height: 660 });
    await expect(drawing).toBeInViewport({ ratio: 1 });
    await expect(number).toHaveValue('3');
  });

  test('changes the zoom, and only page width follows the window', async ({ page, request }) => {
    await openLong(page, request);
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
    await openLong(page, request);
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
    await page.route('**/preview/*', (route) => route.fulfill({ body, contentType: 'application/pdf' }));
    await page.goto(`documents/${ownDocument(1)}/preview`);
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
    await openLong(page, request);
    const pages = page.getByRole('group', { name: 'Pages of the document' });
    const number = page.getByRole('textbox', { name: 'Page' });
    await number.focus();
    await page.keyboard.press('ArrowUp');
    await expect(sheet(page, 2)).toBeInViewport({ ratio: 0.3 });
    const width = async () => (await sheet(page, 2).boundingBox())?.width ?? 0;
    const before = await width();
    await page.getByRole('button', { name: 'Zoom in' }).focus();
    await page.keyboard.press('Enter');
    await expect.poll(width).toBeGreaterThan(before);
    await page.getByRole('main').getByRole('searchbox').focus();
    await page.keyboard.press(tab);
    await expect(pages).toBeFocused();
    await page.keyboard.press('End');
    await expect.poll(() => pages.evaluate((area) => area.scrollTop)).toBeGreaterThan(500);
    await page.keyboard.press(`Shift+${tab}`);
    await expect(pages).not.toBeFocused();
  });
});

test.describe('each kind of file', () => {
  const open = (page: Page, name: Parameters<typeof sample>[0]) =>
    page.goto(`documents/${sample(name)}/preview`);

  test('a text and a table are shown as text', async ({ page }) => {
    await open(page, 'text');
    await expect(preview(page).locator('pre')).toContainText(
      '<b>Not bold</b> <script>alert(1)</script> Grüße, 你好',
    );
    await open(page, 'table');
    await expect(preview(page).locator('pre')).toHaveText('day,amount\n2026-03-02,"12,50"\n');
    expect(await violations(page)).toEqual([]);
  });

  test('of a long text, only the beginning is loaded', async ({ page }) => {
    await open(page, 'longText');
    await expect(preview(page).getByText('Here you see only its beginning.')).toBeVisible();
    await expect(preview(page).locator('pre')).toContainText('Paid on Monday');
    await expect(preview(page).locator('pre')).not.toContainText('The last line');
    await expect(preview(page).getByRole('link', { name: 'Download the file' })).toHaveAttribute(
      'href',
      `/paperless/api/documents/${sample('longText')}/download/?version=${sample('longText')}`,
    );
    expect(await violations(page)).toEqual([]);
  });

  test('a picture fits the width', async ({ page }) => {
    await open(page, 'picture');
    const picture = preview(page).getByRole('img', { name: 'A document with the file picture' });
    await expect.poll(async () => (await picture.boundingBox())?.width).toBeGreaterThan(500);
    const [area, box] = [await pages(page).boundingBox(), await picture.boundingBox()];
    expect(box?.width).toBeLessThanOrEqual(area?.width ?? 0);
    expect((box?.width ?? 0) / (box?.height ?? 1)).toBeCloseTo(4 / 3, 1);
    expect(await violations(page)).toEqual([]);
  });

  test('a file that no browser may or can show has a link instead', async ({ page }) => {
    for (const name of ['html', 'mail', 'unknownPicture'] as const) {
      await open(page, name);
      await expect(preview(page).getByText('There is no preview for this type of file.')).toBeVisible();
      await expect(preview(page).getByRole('link', { name: 'Download the file' })).toBeVisible();
    }
    expect(await violations(page)).toEqual([]);
  });

  test('a mail with an archive file shows the archive file', async ({ page }) => {
    await page.route(requestsOf(sample('mail')), async (route) => {
      const document = await (await route.fetch()).json();
      const versions = [{ ...document.versions[0], has_archive_version: true }];
      await route.fulfill({ json: { ...document, archived_file_name: 'mail.pdf', versions } });
    });
    await serve(page, createPdf('Archived mail', 'Depaper', 1));
    await open(page, 'mail');
    await expect(sheet(page, 1).getByText('Archived mail')).toBeVisible();
  });

  test('a TIFF file has all its pages, with each usual compression', async ({ page }) => {
    test.slow();
    const folder = join(import.meta.dirname, '../dev/tiff');
    const colors = ['red', 'green', 'blue', 'white'];
    const paper = ['black', 'white', 'white', 'black'];
    // The picture lies on its side.
    const turned = ['blue', 'red', 'white', 'green'];
    const blackAndWhite = ['fill-order', 'g3-1d', 'g3-2d', 'g4', 'packbits', 'pages'];
    for (const file of readdirSync(folder)) {
      const name = file.replace('.tif', '');
      await serve(page, readFileSync(join(folder, file)), 'image/tiff');
      await open(page, 'tiff');
      const expected = name === 'turned' ? turned : blackAndWhite.includes(name) ? paper : colors;
      await expect.poll(() => quarters(page, '.page canvas'), name).toEqual(expected);
      await expect(page.locator('.page')).toHaveCount(name === 'pages' ? 3 : 1);
    }
  });
});

test.describe('a file from a stranger', () => {
  // The fixture fails a test that asks another server for something, or that leaves a refusal in the console.
  test('runs no script and loads nothing from elsewhere', async ({ page, context }) => {
    const opened: string[] = [];
    context.on('page', (other) => opened.push(other.url()));
    page.on('dialog', (dialog) => opened.push(dialog.message()));
    for (const name of ['hostilePdf', 'svg', 'html', 'mail', 'text'] as const) {
      await page.goto(`documents/${sample(name)}/preview`);
      await expect(preview(page).getByText('Loading')).toBeHidden();
      if (name === 'hostilePdf') await expect(sheet(page, 1).getByText('Hostile')).toBeVisible();
      if (name === 'svg') await expect(preview(page).getByRole('img')).toBeVisible();
      await page.waitForTimeout(500);
      await expect(page).toHaveTitle(/^A document with the file/);
      expect(await page.locator('[data-ran]').count()).toBe(0);
    }
    expect(opened).toEqual([]);
  });

  test('has links that open in a new tab, and no form', async ({ page }) => {
    await page.goto(`documents/${sample('hostilePdf')}/preview`);
    const links = sheet(page, 1).locator('a[href]');
    await expect(links).toHaveCount(1);
    await expect(links).toHaveAttribute('href', 'https://foreign.test/link');
    await expect(links).toHaveAttribute('target', '_blank');
    await expect(links).toHaveAttribute('rel', 'noopener noreferrer nofollow');
    await expect(sheet(page, 1).locator('button, input, select, textarea, form')).toHaveCount(0);
    // The other link and the button of the form do nothing.
    await sheet(page, 1).click({ position: { x: 80, y: 200 } });
    await expect(page).toHaveURL(/\/preview$/);
  });
});

test.describe('a protected file', () => {
  const right = randomBytes(6).toString('hex');
  const file = createPdf('Payslip', 'Depaper', 2, { phrase: right });

  test('asks for the password each time, and keeps it to itself', async ({ page }) => {
    const sent: string[] = [];
    page.on('request', (request) => sent.push(`${request.url()} ${request.postData()}`));
    await serve(page, file);
    await page.goto(`documents/${ownDocument(3)}/preview`);
    const field = preview(page).getByLabel('Password of the file');
    await expect(field).toHaveAttribute('type', 'password');
    expect(await violations(page)).toEqual([]);

    await field.fill('wrong');
    await field.press('Enter');
    await expect(preview(page).getByText('This password is wrong. Try again.').first()).toBeVisible();
    await expect(field).toBeFocused();
    await expect(field).toHaveValue('');
    expect(await violations(page)).toEqual([]);

    await field.fill(right);
    await field.press('Enter');
    await expect(sheet(page, 1).getByText('Payslip')).toBeVisible();
    await expect(field).toBeHidden();
    await expect(pages(page)).toBeFocused();

    expect(sent.filter((request) => request.includes(right))).toEqual([]);
    const stored = await page.evaluate(() =>
      JSON.stringify([{ ...localStorage }, { ...sessionStorage }, document.cookie]),
    );
    expect(stored).not.toContain(right);
    await page.reload();
    await expect(field).toBeVisible();
  });

  test('prints with the password of the viewer, or asks for it', async ({ page }) => {
    await catchPrint(page);
    await serve(page, file);
    // On a narrow page the preview is not open yet, so nobody has asked.
    await page.setViewportSize({ width: 700, height: 800 });
    await page.goto(`documents/${ownDocument(4)}/details`);
    await page.getByRole('button', { name: 'Print' }).click();
    const field = page.getByRole('dialog', { name: 'Print' }).getByLabel('Password of the file');
    await field.fill('wrong');
    await field.press('Enter');
    await expect(
      page.getByRole('dialog').getByText('This password is wrong. Try again.').first(),
    ).toBeVisible();
    await field.fill(right);
    await field.press('Enter');
    await expect.poll(() => printed(page)).toBe(2);

    await page.getByRole('link', { name: 'Preview' }).click();
    await expect(sheet(page, 1).getByText('Payslip')).toBeVisible();
    await page.getByRole('button', { name: 'Print' }).click();
    await expect.poll(() => printed(page)).toBe(4);
  });
});

test('a password for the printer opens the preview too', async ({ page }) => {
  await catchPrint(page);
  const phrase = randomBytes(6).toString('hex');
  await serve(page, createPdf('Payslip', 'Depaper', 2, { phrase }));
  await page.goto(`documents/${ownDocument(4)}/preview`);
  await expect(preview(page).getByLabel('Password of the file')).toBeVisible();
  const print = page.getByRole('button', { name: 'Print' });
  await print.click();
  const field = page.getByRole('dialog', { name: 'Print' }).getByLabel('Password of the file');
  await field.fill(phrase);
  await field.press('Enter');
  await expect.poll(() => printed(page)).toBe(2);
  await expect(sheet(page, 1).getByText('Payslip')).toBeVisible();
  await expect(preview(page).getByLabel('Password of the file')).toHaveCount(0);
  await expect(print).toBeFocused();
});

/** The dialog of a browser would stop the test. The page then counts the sheets of paper. */
const catchPrint = (page: Page) =>
  page.addInitScript(() => {
    const counter = window as typeof window & { sheets: number };
    counter.sheets = 0;
    window.print = () => {
      counter.sheets += document.querySelectorAll('body > [class*="_area_"] :is(img, pre)').length;
    };
  });
const printed = (page: Page) => page.evaluate(() => (window as typeof window & { sheets: number }).sheets);

test.describe('printing', () => {
  test('has all pages, and nothing else of the interface', async ({ page, browserName }) => {
    await catchPrint(page);
    await serve(page, createPdf('Contract', 'Depaper', 20));
    await page.goto(`documents/${ownDocument(5)}/preview`);
    await page.getByRole('button', { name: 'Print' }).click();
    await expect.poll(() => printed(page)).toBe(20);
    await expect(page.getByRole('button', { name: 'Print' })).toBeEnabled();

    // The window is the paper, so this is A4.
    await page.setViewportSize({ width: 794, height: 1124 });
    await page.emulateMedia({ media: 'print' });
    await expect(page.getByRole('heading', { level: 1 })).toBeHidden();
    const pictures = page.locator('body > [class*="_area_"] img');
    await expect(pictures).toHaveCount(20);
    const [first, last] = [await pictures.first().boundingBox(), await pictures.last().boundingBox()];
    expect((first?.height ?? 0) / (first?.width ?? 1)).toBeCloseTo(842 / 595, 1);
    expect(last?.y).toBeGreaterThan(first?.y ?? 0);
    if (browserName === 'chromium') {
      for (const format of ['A4', 'Letter']) {
        const pdf = (await page.pdf({ format, preferCSSPageSize: false })).toString('latin1');
        expect(pdf.match(/\/Type \/Page\b/g)).toHaveLength(20);
      }
    }
    await page.emulateMedia({ media: null });
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
    // The pictures need much memory, so they do not stay.
    await page.keyboard.press('Shift');
    await expect(pictures).toHaveCount(0);
  });

  for (const [name, size, paper] of [
    ['an A4 page', [595, 842], [816, 1056]],
    ['an A4 page on its side', [842, 595], [1056, 816]],
    ['a long receipt', [226, 990], [816, 1056]],
  ] as const) {
    test(`shows the whole height of ${name} on Letter paper`, async ({ page }) => {
      await catchPrint(page);
      const file = Buffer.from(createPdf('Receipt', 'Depaper', 2)).toString('latin1');
      // The same number of characters, because the table of the file counts them.
      const box = `[0 0 ${size.join(' ')}]`;
      await serve(page, Buffer.from(file.replaceAll('[0 0 595 842]', box), 'latin1'));
      await page.goto(`documents/${ownDocument(5)}/preview`);
      await page.getByRole('button', { name: 'Print' }).click();
      await expect.poll(() => printed(page)).toBe(2);
      // A sheet is as large as the window, because the page is as large as the paper then.
      await page.setViewportSize({ width: paper[0], height: paper[1] });
      await page.emulateMedia({ media: 'print' });
      const pictures = page.locator('body > [class*="_area_"] img');
      for (const [index, picture] of (await pictures.all()).entries()) {
        const { bottom, right, fit } = await picture.evaluate((one) => {
          const place = one.getBoundingClientRect();
          const sheet = one.parentElement?.getBoundingClientRect() ?? place;
          return {
            bottom: sheet.bottom - place.bottom,
            right: sheet.right - place.right,
            fit: getComputedStyle(one).objectFit,
          };
        });
        expect(bottom, `sheet ${index + 1}`).toBeGreaterThanOrEqual(-0.5);
        expect(right, `sheet ${index + 1}`).toBeGreaterThanOrEqual(-0.5);
        expect(fit).toBe('contain');
      }
    });
  }

  test.describe('in dark mode', () => {
    // In WebKit, each screenshot of Playwright adds an empty style, and the policy refuses it.
    test.use({ colorScheme: 'dark', expectedMessages: [/^Refused to apply a stylesheet/] });

    test('is black on white', async ({ page }) => {
      await catchPrint(page);
      await page.goto(`documents/${sample('text')}/preview`);
      await page.getByRole('button', { name: 'Print' }).click();
      await expect.poll(() => printed(page)).toBe(1);
      await page.emulateMedia({ media: 'print' });
      // The lower half of the sheet has no letters. A screenshot is the only way to see what is behind them.
      const { width, height } = page.viewportSize() ?? { width: 0, height: 0 };
      const empty = await page.screenshot({
        clip: { x: width / 2, y: height - 40, width: 20, height: 20 },
      });
      const color = await page.evaluate(
        async (bytes) => {
          const picture = await createImageBitmap(new Blob([new Uint8Array(bytes)]));
          const context = new OffscreenCanvas(1, 1).getContext('2d');
          context?.drawImage(picture, 0, 0, 1, 1);
          return [...(context?.getImageData(0, 0, 1, 1).data ?? [])];
        },
        [...empty],
      );
      expect(color).toEqual([255, 255, 255, 255]);
    });
  });

  test('works for a picture, a text and a TIFF file', async ({ page }) => {
    await catchPrint(page);
    for (const [name, sheets] of [
      ['picture', 1],
      ['text', 1],
      ['tiff', 3],
    ] as const) {
      await page.goto(`documents/${sample(name)}/preview`);
      await page.getByRole('button', { name: 'Print' }).click();
      await expect.poll(() => printed(page), name).toBe(sheets);
    }
    await page.goto(`documents/${sample('html')}/preview`);
    await expect(preview(page).getByText('There is no preview')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Print' })).toHaveCount(0);
  });

  test('says when it fails, and can be stopped', async ({ page }) => {
    await catchPrint(page);
    await page.goto(`documents/${sample('longText')}/preview`);
    await page.getByRole('button', { name: 'Print' }).click();
    const alarm = page.getByRole('alertdialog');
    await expect(alarm).toContainText('cannot be printed');
    await page.goto(`documents/${sample('slowPdf')}/preview`);
    await page.getByRole('button', { name: 'Print' }).click();
    await page.getByRole('button', { name: 'Stop printing' }).click();
    await expect(page.getByRole('button', { name: 'Print', exact: true })).toBeVisible();
    await page.waitForTimeout(1000);
    expect(await printed(page)).toBe(0);
    await expect(alarm).toHaveCount(0);
  });
});

test.describe('the preferences', () => {
  test('choose the zoom at the start', async ({ page, request }) => {
    await asUser(page, { settings: { document_details: { pdf_viewer_zoom_setting: 'page-fit' } } });
    await openLong(page, request);
    await expect(
      preview(page).getByRole('button', { name: /Zoom$/ }).filter({ hasText: 'Whole page' }),
    ).toBeVisible();
    // Around the drawing is an invisible border, which may lie outside.
    const drawing = sheet(page, 1).locator('canvas');
    await expect(drawing).toBeInViewport({ ratio: 1 });
    const [area, first] = [await pages(page).boundingBox(), await drawing.boundingBox()];
    expect(first?.height).toBeLessThanOrEqual(area?.height ?? 0);
    expect(first?.height).toBeGreaterThan((area?.height ?? 0) * 0.9);
  });

  test('show the thumbnail while the file is on its way, or not', async ({ page }) => {
    let answer = () => {};
    const waiting = new Promise<void>((resolve) => {
      answer = resolve;
    });
    await page.route('**/preview/*', async (route) => {
      await waiting;
      await route.fulfill({
        body: Buffer.from(createPdf('Late', 'Depaper', 1)),
        contentType: 'application/pdf',
      });
    });
    await page.goto(`documents/${ownDocument(6)}/preview`);
    const thumbnail = preview(page).locator('img[src*="/thumb/"]');
    await expect(thumbnail).toBeVisible();
    await expect(preview(page).getByText('Loading')).toBeVisible();
    answer();
    await expect(sheet(page, 1).getByText('Late')).toBeVisible();
    await expect(thumbnail).toHaveCount(0);

    await asUser(page, { settings: { document_editing: { overlay_thumbnail: false } } });
    const asked: string[] = [];
    page.on('request', (request) => request.url().includes('/thumb/') && asked.push(request.url()));
    await page.reload();
    await expect(sheet(page, 1).getByText('Late')).toBeVisible();
    expect(asked).toEqual([]);
  });
});

test.describe('a new version of the file', () => {
  const word = (page: Page, text: string) => preview(page).getByText(text, { exact: true });

  test('refreshes a rebuilt archive on the same page without reloading on a rename', async ({ page }) => {
    const id = sample('hostilePdf');
    let mark = 'First';
    let title = 'One';
    const checks: string[] = [];
    let reads = 0;
    await page.route(requestsOf(id), async (route) => {
      const doc: Document = await (await route.fetch()).json();
      await route.fulfill({
        json: {
          ...doc,
          title,
          archived_file_name: 'file.pdf',
          versions: [{ ...doc.versions[0], has_archive_version: true }],
        },
      });
    });
    await page.route('**/preview/*', async (route) => {
      const request = route.request();
      const head = request.method() === 'HEAD';
      if (head) checks.push(new URL(request.url()).searchParams.get('version') ?? '');
      else reads++;
      await route.fulfill({
        headers: { 'Depaper-File-Mark': mark, ETag: `"${title}-${mark}"` },
        ...(head ? {} : { body: Buffer.from(createPdf(mark, 'Depaper', 8)) }),
        contentType: 'application/pdf',
      });
    });
    await page.goto(`documents/${id}/preview`);
    const number = page.getByRole('textbox', { name: 'Page' });
    await expect(sheet(page, 1).getByText('First', { exact: true })).toBeVisible();
    await number.fill('6');
    await number.press('Enter');
    await expect(sheet(page, 6).getByText('First', { exact: true })).toBeInViewport();
    const before = checks.length;
    title = 'Two';
    await comeBack(page);
    await expect.poll(() => checks.length).toBeGreaterThan(before);
    expect(checks.at(-1)).toBe(String(id));
    mark = 'Rebuilt';
    await comeBack(page);
    await expect(sheet(page, 6).getByText('Rebuilt', { exact: true })).toBeInViewport();
    expect(reads).toBe(2);
  });

  test('downloads and file data name the version in the preview', async ({ page }) => {
    const id = sample('hostilePdf');
    let version = id + 500;
    await page.route(requestsOf(id), async (route) => {
      const doc: Document = await (await route.fetch()).json();
      const file = { ...doc.versions[0], id: version, is_root: false, has_archive_version: true };
      await route.fulfill({ json: { ...doc, versions: [file, ...doc.versions] } });
    });
    await serve(page, createPdf('On screen', 'Depaper', 1));
    let finish = () => {};
    const wait = new Promise<void>((done) => {
      finish = done;
    });
    await page.route(`**/api/documents/${id}/metadata/*`, async (route) => {
      const file = new URL(route.request().url()).searchParams.get('version');
      if (file === String(id + 501)) await wait;
      const response = await (await route.fetch()).json();
      await route.fulfill({ json: { ...response, original_filename: `file-${file}.pdf` } });
    });
    await page.goto(`documents/${id}/metadata`);
    const name = page.getByText(`file-${version}.pdf`, { exact: true });
    await expect(name).toBeVisible();
    await page.getByRole('button', { name: 'Download' }).click();
    const url = `/paperless/api/documents/${id}/download/?version=${version}`;
    const item = (name: string | RegExp) => page.getByRole('menuitem', { name });
    await expect(item('Archive file (PDF)')).toHaveAttribute('href', url);
    await expect(item('Original file')).toHaveAttribute('href', `${url}&original=true`);
    await expect(item(/storage path/)).toHaveAttribute('href', `${url}&follow_formatting=true`);
    await page.keyboard.press('Escape');
    // The modification time has not changed, but this is another version.
    version++;
    const next = page.waitForRequest(`**/api/documents/${id}/metadata/?version=${version}`);
    await comeBack(page);
    await next;
    await expect(name).toHaveCount(0);
    finish();
    await expect(page.getByText(`file-${version}.pdf`, { exact: true })).toBeVisible();
  });

  test('takes the place of the old one on an open page, with its own kind', async ({ page }) => {
    const id = sample('hostilePdf');
    const original = { id, mime_type: 'application/pdf', has_archive_version: true };
    const versions = [original];
    await page.route(requestsOf(id), async (route) => {
      const document: Document = await (await route.fetch()).json();
      const [first] = document.versions;
      const json = {
        ...document,
        archived_file_name: 'first.pdf',
        versions: versions.map((version) => ({ ...first, ...version })),
      };
      await route.fulfill({ json });
    });
    await page.route('**/preview/*', (route) => {
      const version = new URL(route.request().url()).searchParams.get('version');
      if (version === String(id)) {
        return route.fulfill({
          body: Buffer.from(createPdf('Draft', 'Depaper', 1)),
          contentType: 'application/pdf',
        });
      }
      return route.fulfill({ body: 'The signed one', contentType: 'text/plain; charset=utf-8' });
    });
    await page.goto(`documents/${id}/details`);
    await expect(word(page, 'Draft')).toBeVisible();
    const archive = page.getByRole('menuitem', { name: 'Archive file (PDF)' });
    const download = page.getByRole('button', { name: 'Download' });
    await download.click();
    await expect(archive).toBeVisible();
    await page.keyboard.press('Escape');

    versions.unshift({ id: id + 5000, mime_type: 'text/plain', has_archive_version: false });
    await comeBack(page);
    await expect(preview(page).getByText('The signed one')).toBeVisible();
    await expect(page.locator('.page')).toHaveCount(0);
    await download.click();
    await expect(page.getByRole('menuitem', { name: 'Original file' })).toBeVisible();
    await expect(archive).toHaveCount(0);
    await page.keyboard.press('Escape');

    // Nobody can print a mail without an archive file.
    await expect(page.getByRole('button', { name: 'Print' })).toBeVisible();
    versions.unshift({ id: id + 6000, mime_type: 'message/rfc822', has_archive_version: false });
    await comeBack(page);
    await expect(preview(page).getByRole('link', { name: 'Download the file' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Print' })).toHaveCount(0);
  });

  /** The newest version of the document has so many pages. */
  const withVersions = async (page: Page, id: number) => {
    const counts = [20];
    const newest = () => id + counts.length - 1;
    await page.route(requestsOf(id), async (route) => {
      const document: Document = await (await route.fetch()).json();
      const versions = counts.map((_, index) => ({ ...document.versions[0], id: id + index })).reverse();
      await route.fulfill({ json: { ...document, versions } });
    });
    await page.route('**/preview/*', (route) => {
      const version = Number(new URL(route.request().url()).searchParams.get('version'));
      const body = Buffer.from(createPdf(`Version ${version - id}`, 'Depaper', counts[version - id] ?? 1));
      return route.fulfill({ body, contentType: 'application/pdf' });
    });
    return { add: (pages: number) => void counts.push(pages), newest };
  };

  test('opens at the page of the old one, or at its last page', async ({ page }) => {
    const id = sample('hostilePdf');
    const versions = await withVersions(page, id);
    await page.goto(`documents/${id}/preview`);
    const number = page.getByRole('textbox', { name: 'Page' });
    await expect(page.getByText(/^of \W*20\W*$/)).toBeVisible();
    await number.fill('12');
    await number.press('Enter');
    await expect(sheet(page, 12).getByText('Version 0', { exact: true })).toBeVisible();
    for (const [pages, expected] of [
      [30, 12],
      [4, 4],
    ] as const) {
      versions.add(pages);
      await comeBack(page);
      const title = `Version ${versions.newest() - id}`;
      await expect(sheet(page, expected).getByText(title, { exact: true })).toBeInViewport();
      await expect(number).toHaveValue(String(expected));
    }
  });

  interface Served {
    file: Buffer;
    /** Names the content. */
    mark: string;
    /** Names the content and the title. */
    tag: string;
  }

  /**
   * Sends a file in parts of this size, as the server does. The first part arrives. The parts between the
   * bytes of `held` wait for `change`, and then they belong to what the server has after it.
   */
  const inParts = async (page: Page, before: Served, size: number, held: [number, number]) => {
    let now = before;
    let release = () => {};
    const changed = new Promise<void>((resolve) => {
      release = resolve;
    });
    const asked: string[] = [];
    await page.route('**/preview/*', async (route) => {
      const { range = '' } = route.request().headers();
      const [, first, last] = /^bytes=(\d+)-(\d*)$/.exec(range) ?? [];
      const start = Number(first);
      asked.push(range);
      if (start >= held[0] && start < held[1]) await changed;
      const { file, mark, tag } = now;
      const headers = {
        'Content-Type': 'application/pdf',
        'Accept-Ranges': 'bytes',
        'Depaper-File-Mark': mark,
        ETag: tag,
      };
      if (start >= file.length) {
        await route.fulfill({
          status: 416,
          headers: { 'Content-Range': `bytes */${file.length}` },
          json: {},
        });
        return;
      }
      const end = Math.min(last ? Number(last) + 1 : start + size, file.length);
      const place = `bytes ${start}-${end - 1}/${file.length}`;
      const body = file.subarray(start, end);
      await route.fulfill({ status: 206, body, headers: { ...headers, 'Content-Range': place } });
    });
    const change = (next: Partial<Served>) => {
      now = { ...now, ...next };
      release();
    };
    return {
      change,
      asked,
      /** How often the page has begun with the file. PDF.js can ask for its first bytes too, with an end. */
      times: () => asked.filter((range) => range === 'bytes=0-').length,
    };
  };
  const pdf = (title: string, pages: number) => Buffer.from(createPdf(title, 'Depaper', pages));

  test.describe('or another file for the same one', () => {
    test.use({ expectedMessages: [/status of 416/] });

    for (const [name, count, expected] of [
      ['a file with as many pages', 300, 150],
      ['a much shorter file', 5, 5],
    ] as const) {
      test(`never gives the pages of two files: ${name}`, async ({ page }) => {
        const before = { file: pdf('Before', 300), mark: 'before', tag: '"1"' };
        // The beginning and the end arrive. The part between them waits.
        const { change } = await inParts(page, before, 100_000, [100_000, 300_000]);
        await page.goto(`documents/${sample('slowPdf')}/preview`);
        await expect(sheet(page, 1).getByText('Before', { exact: true })).toBeVisible();
        const number = page.getByRole('textbox', { name: 'Page' });
        await number.fill('150');
        await number.press('Enter');
        change({ file: pdf('After', count), mark: 'after', tag: '"2"' });
        await expect(sheet(page, expected).getByText('After', { exact: true })).toBeVisible();
        await expect(number).toHaveValue(String(expected));
        await expect(number).toBeFocused();
        await number.fill('1');
        await number.press('Enter');
        await expect(sheet(page, 1).getByText('After', { exact: true })).toBeVisible();
      });
    }
  });

  test('is not there when somebody saves another title while the file loads', async ({ page }) => {
    const before = { file: pdf('Contract', 300), mark: 'same', tag: '"1"' };
    const { times, change } = await inParts(page, before, 100_000, [100_000, 300_000]);
    await page.goto(`documents/${sample('slowPdf')}/preview`);
    await expect(sheet(page, 1).getByText('Contract', { exact: true })).toBeVisible();
    await sheet(page, 1).evaluate((element) => element.setAttribute('data-first', ''));
    const number = page.getByRole('textbox', { name: 'Page' });
    await number.fill('150');
    await number.press('Enter');
    change({ tag: '"2"' });
    await expect(sheet(page, 150).getByText('Contract', { exact: true })).toBeVisible();
    // The pages are still the first ones, and nothing was loaded again.
    await expect(page.locator('.page[data-first]')).toHaveCount(1);
    expect(times()).toBe(1);
  });

  for (const [name, next] of [
    ['prints on after a new title', { tag: '"2"' }],
    ['never prints the pages of two files', { file: pdf('After', 20), mark: 'after', tag: '"2"' }],
  ] as const) {
    test(name, async ({ page }) => {
      await catchPrint(page);
      const before = { file: pdf('Before', 20), mark: 'before', tag: '"1"' };
      const { asked, times, change } = await inParts(page, before, 10_000, [10_000, before.file.length]);
      // On a narrow page the preview is not open, so all requests are from the printer.
      await page.setViewportSize({ width: 700, height: 800 });
      await page.goto(`documents/${sample('slowPdf')}/details`);
      await page.getByRole('button', { name: 'Print' }).click();
      await expect.poll(() => asked.length).toBeGreaterThan(1);
      change(next);
      if ('file' in next) {
        const message = page
          .getByRole('alertdialog')
          .filter({ hasText: /was not printed, because its file has/ });
        await expect(message).toBeVisible();
        expect(await printed(page)).toBe(0);
        await page.getByRole('button', { name: 'Print' }).click();
      }
      await expect.poll(() => printed(page)).toBe(20);
      expect(times()).toBe('file' in next ? 2 : 1);
    });
  }
});

test.describe('a slow or broken way to the file', () => {
  test('300 pages: the first one appears before the file is complete', async ({ page }) => {
    const parts: string[] = [];
    let isComplete = false;
    page.on('request', (request) => {
      const range = request.headers().range;
      if (range && request.url().includes('/preview/')) parts.push(range);
    });
    page.on('requestfinished', (request) => {
      if (request.url().includes('/preview/') && !request.headers().range) isComplete = true;
    });
    await page.goto(`documents/${sample('slowPdf')}/preview`);
    await expect(sheet(page, 1).getByText('Slow', { exact: true })).toBeVisible();
    expect(isComplete).toBe(false);
    expect(parts.length).toBeGreaterThan(0);
  });

  test.describe('with messages in the console', () => {
    test.use({ expectedMessages: [/./] });

    test('a connection that breaks again and again brings the whole file', async ({ page }) => {
      await page.goto(`documents/${sample('brokenPdf')}/preview`);
      const number = page.getByRole('textbox', { name: 'Page' });
      await expect(sheet(page, 1).getByText('Broken', { exact: true })).toBeVisible();
      for (const wanted of [150, 300]) {
        await number.fill(String(wanted));
        await number.press('Enter');
        await expect(sheet(page, wanted).getByText('Broken', { exact: true })).toBeVisible();
      }
      await expect(preview(page).getByRole('alert')).toHaveCount(0);
    });

    test('says when the file is damaged', async ({ page }) => {
      await page.goto(`documents/${sample('damagedPdf')}/preview`);
      const alert = preview(page).getByRole('alert');
      await expect(alert).toContainText('This file cannot be shown.');
      await expect(alert.getByRole('link', { name: 'Download the file' })).toBeVisible();
      await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
      expect(await violations(page)).toEqual([]);
    });

    test('says when the file is missing, for each kind', async ({ page }) => {
      await page.route('**/preview/*', (route) =>
        route.fulfill({ status: 404, json: { detail: 'Not found.' } }),
      );
      for (const name of ['hostilePdf', 'picture', 'text', 'tiff'] as const) {
        await page.goto(`documents/${sample(name)}/preview`);
        await expect(preview(page).getByRole('alert')).toContainText(
          'The file of this document is missing on the server.',
        );
      }
      await page.unroute('**/preview/*');
      await preview(page).getByRole('button', { name: 'Try again' }).click();
      await expect(page.locator('.page')).toHaveCount(3);
    });

    test('goes on by itself when the server is back', async ({ page }) => {
      await page.route('**/healthz', (route) => route.abort());
      await page.route('**/preview/*', (route) => route.abort());
      for (const name of ['picture', 'hostilePdf'] as const) {
        await page.goto(`documents/${sample(name)}/preview`);
        await expect(preview(page).getByRole('alert')).toContainText('The server does not answer.');
      }
      await page.unroute('**/preview/*');
      await page.unroute('**/healthz');
      await expect(sheet(page, 1).getByText('Hostile')).toBeVisible();
      await expect(preview(page).getByRole('alert')).toHaveCount(0);
    });

    test('goes on by itself also if the end of the answer comes long after its status', async ({ page }) => {
      // The pause of the clock begins with the status, and it is over before the page knows of the failure.
      await page.addInitScript(() => {
        const { fetch } = window;
        let isBroken = true;
        window.fetch = async (input, init) => {
          const { url } = new Request(input, init);
          if (!isBroken || !url.includes('/preview/')) return fetch(input, init);
          isBroken = false;
          const late = (controller: ReadableStreamDefaultController) =>
            setTimeout(() => controller.close(), 2500);
          return new Response(new ReadableStream({ start: late }), { status: 502 });
        };
      });
      await page.route('**/preview/*', (route) => route.abort(), { times: 1 });
      await page.goto(`documents/${sample('picture')}/preview`);
      await expect(preview(page).getByRole('alert')).toContainText('The server does not answer.');
      await expect(preview(page).getByRole('img', { name: /./ })).toBeVisible();
      await expect(preview(page).getByRole('alert')).toHaveCount(0);
    });

    test('does not ask without a pause for a file that never comes', async ({ page }) => {
      let requests = 0;
      await page.route('**/preview/*', (route) => {
        requests += 1;
        return route.fulfill({ status: 502 });
      });
      await page.goto(`documents/${sample('hostilePdf')}/preview`);
      await expect(preview(page).getByRole('alert')).toContainText('The server does not answer.');
      await page.waitForTimeout(5000);
      expect(requests).toBeLessThan(5);
    });

    test('keeps the pages when the server goes away in the middle', async ({ page }) => {
      await page.route('**/healthz', (route) => route.abort());
      // The connection breaks after the first pages, and nothing from the middle arrives.
      await page.route('**/preview/*', (route) => {
        const [, first] = /^bytes=(\d+)-/.exec(route.request().headers().range ?? '') ?? [];
        const isLost = Number(first) > 90_000 && Number(first) < 390_000;
        return isLost ? route.abort() : route.continue();
      });
      await page.goto(`documents/${sample('brokenPdf')}/preview`);
      // Firefox needs long for the many small requests when other tests run beside this one.
      const patience = { timeout: 40_000 };
      await expect(sheet(page, 1).getByText('Broken', { exact: true })).toBeVisible(patience);
      await expect(preview(page).getByRole('alert')).toContainText('The server does not answer.');
      const number = page.getByRole('textbox', { name: 'Page' });
      await number.fill('150');
      await number.press('Enter');
      await page.unroute('**/preview/*');
      await page.unroute('**/healthz');
      await expect(sheet(page, 150).getByText('Broken', { exact: true })).toBeVisible();
      await expect(preview(page).getByRole('alert')).toHaveCount(0);
      await expect(number).toHaveValue('150');
    });
  });
});

test.describe('the small window of a list', () => {
  const control = (page: Page, name: string) =>
    page.getByRole('link', { name: new RegExp(`Open the file of .${name}.* in a new tab`) });
  const smallWindow = (page: Page) => page.getByRole('region', { name: /^Preview of/ });
  const files = (page: Page) => {
    const asked: string[] = [];
    page.on('request', (request) => {
      if (/\/(preview|thumb)\/$/.test(new URL(request.url()).pathname)) asked.push(request.url());
    });
    return asked;
  };

  test('opens after a moment of rest, with the words marked', async ({ page }) => {
    const asked = files(page);
    await page.goto('parts');
    const list = page.getByRole('grid', { name: 'Files' });
    await expect(list).toBeVisible();
    // Passing over the controls loads nothing. hover() can rest for more than half a second on a slow machine.
    const places = await Promise.all((await list.getByRole('link').all()).map((link) => link.boundingBox()));
    expect(places.length).toBeGreaterThan(9);
    for (const place of places) await page.mouse.move((place?.x ?? 0) + 8, (place?.y ?? 0) + 8);
    await page.mouse.move(0, 0);
    await page.waitForTimeout(700);
    expect(asked).toEqual([]);

    await control(page, 'application/pdf 10').hover();
    await expect(smallWindow(page).getByText('Hostile', { exact: true })).toBeVisible();
    await expect(smallWindow(page).locator('.highlight').first()).toHaveText(/invented/i);
    expect(await violations(page)).toEqual([]);

    // The pointer can go into the window. It closes shortly after the pointer has left.
    await smallWindow(page).hover();
    await page.waitForTimeout(600);
    await expect(smallWindow(page)).toBeVisible();
    await page.mouse.move(0, 0);
    await expect(smallWindow(page)).toHaveCount(0);

    await control(page, 'text/plain 1').hover();
    await expect(smallWindow(page).locator('mark').first()).toHaveText('Monday');
    await page.keyboard.press('Escape');
    await expect(smallWindow(page)).toHaveCount(0);
  });

  test('opens for the keyboard and closes with Escape', async ({ page }) => {
    await page.goto('parts');
    await page.getByRole('grid', { name: 'Files' }).getByRole('row').nth(3).focus();
    await page.keyboard.press('ArrowRight');
    await expect(control(page, 'image/png 4')).toBeFocused();
    await expect(smallWindow(page).getByRole('img')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(smallWindow(page)).toHaveCount(0);
    await expect(control(page, 'image/png 4')).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await expect(smallWindow(page)).toHaveCount(0);
  });

  test('stays closed for a finger, which wants the menu of the browser', async ({ page }) => {
    const asked = files(page);
    await page.goto('parts');
    const picture = control(page, 'image/png 4');
    await picture.dispatchEvent('pointerover', { pointerType: 'touch' });
    await page.waitForTimeout(1000);
    await expect(smallWindow(page)).toHaveCount(0);
    expect(asked).toEqual([]);
    // The same event of a mouse opens it.
    await picture.dispatchEvent('pointerover', { pointerType: 'mouse' });
    await expect(smallWindow(page).getByRole('img')).toBeVisible();
  });

  test('says when a file is protected or has no preview', async ({ page }) => {
    await page.goto('parts');
    await control(page, 'text/html 8').hover();
    await expect(smallWindow(page).getByText('There is no preview')).toBeVisible();
    await page.mouse.move(0, 0);
    await expect(smallWindow(page)).toHaveCount(0);
    await serve(page, createPdf('Payslip', 'Depaper', 1, { phrase: randomBytes(6).toString('hex') }));
    await control(page, 'application/pdf 10').hover();
    await expect(smallWindow(page).getByText('This file is protected with a password.')).toBeVisible();
    await expect(smallWindow(page).getByRole('textbox')).toHaveCount(0);
    expect(await violations(page)).toEqual([]);
  });

  test('a click opens the file in a new tab and not the row', async ({ page, context }) => {
    // Some browsers save a PDF in a tab without a window. A text is shown by all of them.
    await page.goto('parts');
    const opened = context.waitForEvent('page');
    await control(page, 'text/plain 1').click();
    const tab = await opened;
    await expect(tab.getByText('Paid on Monday').first()).toBeVisible();
    expect(new URL(tab.url()).pathname).toBe(`/paperless/api/documents/${sample('text')}/preview/`);
    expect(decodeURIComponent(new URL(tab.url()).hash)).toBe('#search="monday invented"');
    await expect(page.getByText(/^Opened/)).toHaveCount(0);
    await expect(smallWindow(page)).toHaveCount(0);
  });
});

test.describe('a phone in the dark', () => {
  test.use({ viewport: { width: 390, height: 844 }, colorScheme: 'dark' });

  test('shows a page in its width, with a control for the page', async ({ page, request }) => {
    await openLong(page, request);
    // The page follows its place, which changes while the parts of the interface arrive.
    const width = async () => (await sheet(page, 1).boundingBox())?.width ?? 0;
    await expect.poll(width).toBeLessThanOrEqual(390);
    expect(await width()).toBeGreaterThan(300);
    const number = page.getByRole('textbox', { name: 'Page' });
    await number.fill('3');
    await number.press('Enter');
    await expect(sheet(page, 3)).toBeInViewport({ ratio: 0.5 });
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
    expect(await violations(page)).toEqual([]);

    await page.setViewportSize({ width: 320, height: 700 });
    await expect.poll(width).toBeLessThanOrEqual(320);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
  });
});

test.describe('a preview that cannot start', () => {
  test.use({ expectedMessages: [/./] });

  test('leaves the fields and their entries alone', async ({ page }) => {
    const id = ownDocument(2);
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
    await expect(page.getByRole('alert')).toContainText('This part of the page did not load.');
    await expect(page.getByRole('textbox', { name: 'Title' })).toHaveValue('Typed before the failure');
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Typed before the failure');
  });
});
