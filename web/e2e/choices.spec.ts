import type { Page } from '@playwright/test';
import { expect, test } from './test.ts';

const count = 5000;
const words = ['Übersicht', 'Rechnung', 'Contract', 'Müller', 'Garden'];

/** Gives the archive so many tags and correspondents that drawing all of them would take a second. */
async function manyNames(page: Page): Promise<void> {
  const results = Array.from({ length: count }, (_, index) => ({
    id: index + 1,
    name: `${words[index % words.length]} ${index + 1}`,
    color: '#7a4b12',
    text_color: '#ffffff',
  }));
  await page.route(/api\/(tags|correspondents)\//, (route) =>
    route.fulfill({ json: { count, next: null, previous: null, results } }),
  );
}

test('a field with 5,000 choices draws only the visible ones', async ({ page }) => {
  await manyNames(page);
  await page.goto('documents/12/details');
  const field = page.getByRole('combobox', { name: 'Tags' });
  const options = page.getByRole('option');
  await page.getByRole('button', { name: 'Show choices Tags' }).click();
  await expect(options.first()).toBeVisible();
  expect(await options.count()).toBeLessThan(40);
  // A screen reader still hears how long the list is.
  await expect(options.first()).toHaveAttribute('aria-setsize', String(count));

  // The keyboard brings choices into the page that were not there before.
  for (let step = 0; step < 25; step += 1) await field.press('ArrowDown');
  const focused = page.locator('[role=option][data-focused]');
  expect(Number(await focused.getAttribute('aria-posinset'))).toBeGreaterThan(20);
  await expect(focused).toBeInViewport({ ratio: 1 });

  // The search does not need the accent.
  await field.fill('muller 4999');
  await expect(options).toHaveCount(1);
  await field.press('ArrowDown');
  await field.press('Enter');
  // The open list hides the rest of the page from screen readers.
  await field.press('Escape');
  await expect(page.getByRole('row', { name: 'Müller 4999' })).toBeVisible();
});

test('a long name is complete in the choices', async ({ page }) => {
  await manyNames(page);
  const name = 'Association of the owners of the houses at the northern end of the old harbor road';
  await page.route('**/api/document_types/*', (route) =>
    route.fulfill({ json: { count: 1, next: null, previous: null, results: [{ id: 1, name }] } }),
  );
  await page.goto('documents/12/details');
  await page.getByRole('button', { name: 'Show choices Document type' }).click();
  const option = page.getByRole('option', { name });
  await expect(option).toBeVisible();
  const isCut = await option.evaluate(
    (element) => element.scrollWidth > element.clientWidth || element.scrollHeight > element.clientHeight,
  );
  expect(isCut).toBe(false);
});
