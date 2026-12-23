import type { Page } from '@playwright/test';
import { expect, ownDocument, test } from './test.ts';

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
