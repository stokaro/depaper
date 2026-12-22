import type { Page } from '@playwright/test';
import { allDocuments, expect, ownDocument, test } from './test.ts';

const staysInWidth = (page: Page) =>
  expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);

test('the list has 10,000 documents, sorts and opens one with a tap', async ({ page }) => {
  await page.goto('documents');
  await expect(page.getByRole('status')).toHaveText(allDocuments);
  const list = page.getByRole('grid', { name: 'Documents' });
  expect(await list.getByRole('row').count()).toBeLessThan(60);
  await staysInWidth(page);
  const ends = await list
    .locator('[class*=date]')
    .evaluateAll((dates) => dates.slice(0, 8).map((date) => Math.round(date.getBoundingClientRect().right)));
  expect(new Set(ends).size).toBe(1);

  await page.getByRole('button', { name: /Sort by/ }).tap();
  await page.getByRole('option', { name: 'Title' }).tap();
  await expect(page).toHaveURL(/sort=title&reverse=1$/);
  await expect(list.getByRole('row').first()).toContainText('Winter tires 2026');
  await list.getByRole('row').nth(2).tap();
  await expect(page).toHaveURL(/\/documents\/\d+\/details$/);
  await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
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
  await page.getByRole('button', { name: 'Save' }).tap();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Typed on a phone');
  await staysInWidth(page);
});

test('controls are large enough for a finger', async ({ page }) => {
  await page.goto(`documents/${ownDocument(2)}/details`);
  const title = page.getByRole('textbox', { name: 'Title' });
  await title.fill('Changed');
  for (const control of [title, page.getByRole('button', { name: 'Save' })]) {
    expect((await control.boundingBox())?.height).toBeGreaterThanOrEqual(43);
  }
});
