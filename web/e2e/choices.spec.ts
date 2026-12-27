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
  const button = page.getByRole('button', { name: 'Show choices Tags' });
  await button.click();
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
  const button = page.getByRole('button', { name: 'Show choices Document type' });
  await button.click();
  const option = page.getByRole('option', { name });
  await expect(option).toBeVisible();
  const isCut = await option.evaluate(
    (element) => element.scrollWidth > element.clientWidth || element.scrollHeight > element.clientHeight,
  );
  expect(isCut).toBe(false);
});

// The press gives the field the focus, and the browser scrolls it into sight. React Aria closes a list when the page
// around it scrolls.
for (const edge of ['lower', 'upper'] as const)
  test(`a field at the ${edge} edge opens its list with the first press`, async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 600 });
    await page.goto('documents/12/details');
    const name = 'Show choices Document type';
    const button = page.getByRole('button', { name });
    await expect(button).toBeVisible();
    for (const hidden of [4, 12, 20]) {
      const place = await button.evaluate(
        async (element, { edge, hidden }) => {
          const box = element.parentElement as HTMLElement;
          const area = document.querySelector('main') as HTMLElement;
          const [field, sight] = [box.getBoundingClientRect(), area.getBoundingClientRect()];
          area.scrollTop +=
            edge === 'lower' ? field.bottom - sight.bottom - hidden : field.top - sight.top + hidden;
          await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
          const { left, width, top, bottom } = box.getBoundingClientRect();
          return { x: left + width - 24, y: edge === 'lower' ? top + 6 : bottom - 6 };
        },
        { edge, hidden },
      );
      await page.mouse.click(place.x, place.y);
      const option = page.getByRole('option').first();
      await expect(option, `${hidden} pixels`).toBeVisible();
      await page.waitForTimeout(300);
      await expect(option, `${hidden} pixels`).toBeVisible();
      // A list still closes when the user scrolls.
      await page.locator('main').evaluate((area) => area.scrollBy(0, area.scrollTop > 40 ? -30 : 30));
      await expect(option).toHaveCount(0);
      await expect(button).toBeVisible();
    }
  });

for (const key of ['Enter', 'Tab']) {
  test(`a name that somebody types before the list has arrived counts after it: ${key}`, async ({ page }) => {
    let arrive = () => {};
    const waiting = new Promise<void>((resolve) => {
      arrive = resolve;
    });
    await page.route('**/api/correspondents/*', async (route) => {
      await waiting;
      await route.fulfill({
        json: {
          count: 2,
          next: null,
          previous: null,
          results: [
            { id: 901, name: 'Harbor office' },
            { id: 902, name: 'Lighthouse' },
          ],
        },
      });
    });
    await page.goto('documents/12/details');
    const field = page.getByRole('combobox', { name: 'Correspondent' });
    // Enter also takes a part of a name. Whoever only goes on needs the whole one.
    await field.fill(key === 'Enter' ? 'harbor' : 'harbor office');
    await field.press(key);
    await expect(field).toHaveValue(/harbor/);
    arrive();
    await expect(field).toHaveValue('Harbor office');
    await expect(page.getByRole('button', { name: 'Save', exact: true })).toBeEnabled();
  });
}

for (const name of ['Correspondent', 'Tags']) {
  test(`the list closes after a name that counts later: ${name}`, async ({ page }) => {
    let arrive = () => {};
    const waiting = new Promise<void>((resolve) => {
      arrive = resolve;
    });
    await page.route(/\/api\/(tags|correspondents)\/\?/, async (route) => {
      await waiting;
      await route.fallback();
    });
    await page.goto('documents/12/details');
    const field = page.getByRole('combobox', { name });
    await field.fill(name === 'Tags' ? 'Applian' : 'Fjord');
    // The empty list is open already when the user presses Enter.
    await page.waitForTimeout(300);
    await field.press('Enter');
    arrive();
    if (name === 'Tags') await expect(page.getByText('Appliances').first()).toBeVisible();
    else await expect(field).toHaveValue('Fjord Bank');
    // Everything behind an open list is hidden from a screen reader.
    await expect(field).toHaveAttribute('aria-expanded', 'false');
    await expect(page.getByRole('button', { name: 'Save', exact: true })).toBeEnabled();
  });
}

test('a part of a name that fits nothing says so when the list arrives', async ({ page }) => {
  let arrive = () => {};
  const waiting = new Promise<void>((resolve) => {
    arrive = resolve;
  });
  await page.route('**/api/correspondents/*', async (route) => {
    await waiting;
    await route.fallback();
  });
  await page.goto('documents/12/details');
  const field = page.getByRole('combobox', { name: 'Correspondent' });
  await field.fill('nobody at all');
  await field.press('Enter');
  await expect(page.getByText('This name is not in the list.')).toHaveCount(0);
  arrive();
  await expect(field).toHaveAccessibleDescription('This name is not in the list.');
  await expect(field).toHaveValue('nobody at all');
});
