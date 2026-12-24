import type { Page } from '@playwright/test';
import {
  allDocuments,
  documentCount,
  documentsOfServer,
  expect,
  ownDocument,
  shownDocuments,
  test,
} from './test.ts';

const staysInWidth = (page: Page) =>
  expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);

test('the list has cards, sorts and opens a document with a tap', async ({ page, request }) => {
  await page.goto('documents');
  await expect(documentCount(page)).toHaveText(allDocuments);
  // The keyboard of the phone must not cover the list at once.
  await expect(page.getByRole('searchbox', { name: 'Title and content' })).not.toBeFocused();
  await staysInWidth(page);
  await page.getByRole('button', { name: /^Order:/ }).tap();
  await page.getByRole('menuitemradio', { name: 'Title' }).tap();
  await expect(page).toHaveURL(/sort=title&reverse=1$/);
  const { ids } = await documentsOfServer(request, 'ordering=-title');
  await expect.poll(() => shownDocuments(page)).toEqual(ids);
  // A tap on the picture selects the document, and a tap on the title opens it.
  const first = page.locator('[data-document]').first();
  await first.tap({ position: { x: 40, y: 60 } });
  await expect(first).toHaveAttribute('aria-selected', 'true');
  await first
    .getByRole('link', { name: /^Open / })
    .first()
    .tap();
  await expect(page).toHaveURL(/\/documents\/\d+\/details$/);
  await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
});

test('a filter is chosen with a tap', async ({ page }) => {
  await page.goto('documents');
  const filters = page.getByRole('region', { name: 'Filters' });
  await filters.getByRole('button', { name: 'More filters' }).tap();
  await filters.getByRole('button', { name: /^Tags/ }).tap();
  const menu = page.getByRole('dialog', { name: /Tags/ });
  await expect(menu).toBeInViewport({ ratio: 1 });
  // The keyboard of the phone must not cover the entries.
  await expect(menu.getByRole('searchbox')).not.toBeFocused();
  await menu.getByRole('searchbox').fill('warr');
  await menu.getByRole('option', { name: 'Warranty' }).tap();
  await expect(page).toHaveURL(/\?tags__id__all=8$/);
  await staysInWidth(page);
});

test('the save buttons stay in reach while the fields scroll', async ({ page }) => {
  await page.goto(`documents/${ownDocument(3)}/details`);
  const save = page.getByRole('button', { name: 'Save', exact: true });
  await expect(save).toBeInViewport({ ratio: 1 });
  await page.getByRole('combobox', { name: 'Tags' }).scrollIntoViewIfNeeded();
  await expect(save).toBeInViewport({ ratio: 1 });
});

test('the form keeps an entry while the preview is open', async ({ page }) => {
  await page.goto(`documents/${ownDocument(1)}/details`);
  await page.getByRole('textbox', { name: 'Title' }).fill('Typed on a phone');
  const sections = page.getByRole('navigation', { name: 'Sections of the document' });
  await sections.getByRole('link', { name: 'Preview' }).tap();
  await expect(page.getByRole('textbox', { name: 'Title' })).toBeHidden();
  const sheet = page.getByRole('region', { name: /^Page \W*1\W*$/ });
  await expect(sheet.getByText('This page belongs to a synthetic document').first()).toBeVisible();
  const width = (await sheet.boundingBox())?.width ?? 0;
  expect(width).toBeGreaterThan(300);
  expect(width).toBeLessThanOrEqual(390);
  await staysInWidth(page);

  await sections.getByRole('link', { name: 'Details' }).tap();
  await expect(page.getByRole('textbox', { name: 'Title' })).toHaveValue('Typed on a phone');
  await page.getByRole('button', { name: 'Save', exact: true }).tap();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Typed on a phone');
  await staysInWidth(page);
});

test('controls are large enough for a finger', async ({ page }) => {
  await page.goto(`documents/${ownDocument(2)}/details`);
  const title = page.getByRole('textbox', { name: 'Title' });
  await title.fill('Changed');
  for (const control of [title, page.getByRole('button', { name: 'Save', exact: true })]) {
    expect((await control.boundingBox())?.height).toBeGreaterThanOrEqual(43);
  }
});
