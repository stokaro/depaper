import type { Page } from '@playwright/test';
import { asUser, expect, test } from './test.ts';

const start = (page: Page) => page.getByRole('button', { name: 'Take a tour' });
const tour = (page: Page) => page.getByRole('dialog', { name: 'Archive tour' });

async function step(page: Page, number: number, title: string, address: string, count = 10) {
  const box = tour(page);
  await expect(box.getByRole('heading', { name: title, exact: true })).toBeVisible();
  await expect(box).toContainText(new RegExp(`Step .?${number}.? of .?${count}`));
  await expect(box.locator('[data-tour-text]')).toBeFocused();
  await expect(page).toHaveURL(new RegExp(`/${address}(/|\\?|$)`));
  await expect
    .poll(async () => {
      const target = await page.locator('[data-tour-marker]').boundingBox();
      const card = await box.boundingBox();
      const view = page.viewportSize();
      return !!(
        view &&
        card &&
        target?.width &&
        target.height &&
        target.y >= 0 &&
        target.y + target.height <= view.height + 1 &&
        card.x >= 0 &&
        card.x + card.width <= view.width + 1 &&
        card.y >= 0 &&
        card.y + card.height <= view.height + 1 &&
        (card.y + card.height <= target.y || target.y + target.height <= card.y)
      );
    })
    .toBe(true);
}

test('the first visit offers the tour and completion keeps it in settings', async ({ page }) => {
  const stored = await asUser(page, {});
  await page.goto('dashboard');
  await expect(start(page)).toBeVisible();
  await expect(tour(page)).toHaveCount(0);
  await start(page).click();
  await step(page, 1, 'Dashboard', 'dashboard');
  await page.keyboard.press('ArrowRight');
  await step(page, 2, 'Upload', 'dashboard');
  await page.keyboard.press('Enter');
  await step(page, 3, 'Documents', 'documents');
  await page.keyboard.press('ArrowLeft');
  await step(page, 2, 'Upload', 'dashboard');
  await tour(page).getByRole('button', { name: 'Next' }).click();
  await step(page, 3, 'Documents', 'documents');
  for (const [number, title, path] of [
    [4, 'Filters', 'documents'],
    [5, 'Saved views', 'savedviews'],
    [6, 'Attributes', 'attributes/tags'],
    [7, 'Mail', 'mail'],
    [8, 'Workflows', 'workflows'],
    [9, 'Tasks', 'tasks'],
    [10, 'Settings', 'settings'],
  ] as const) {
    await page.keyboard.press('Enter');
    await step(page, number, title, path);
  }
  await tour(page).getByRole('button', { name: 'Finish' }).click();
  await expect(tour(page)).toHaveCount(0);
  await expect.poll(() => stored.settings.tour_complete).toBe(true);
  await expect(start(page)).toBeVisible();
  await page.goto('dashboard');
  await expect(page.getByRole('heading', { name: 'Dashboard' })).toBeVisible();
  await expect(start(page)).toHaveCount(0);
});

test('the phone shows the target and the explanation, and Escape returns focus', async ({ page }) => {
  const stored = await asUser(page, { settings: { tour_complete: true } });
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('settings');
  await start(page).click();
  await step(page, 1, 'Dashboard', 'dashboard');
  await page.keyboard.press('ArrowRight');
  await step(page, 2, 'Upload', 'dashboard');
  await page.keyboard.press('ArrowRight');
  await step(page, 3, 'Documents', 'documents');
  await page.keyboard.press('Escape');
  await expect(tour(page)).toHaveCount(0);
  await expect(page.getByRole('main')).toBeFocused();
  expect(stored.settings.tour_complete).toBe(true);
});

test('a tour omits unavailable pages and an early end is remembered', async ({ page }) => {
  const stored = await asUser(page, {
    permissions: [
      'view_uisettings',
      'change_uisettings',
      'add_uisettings',
      'view_document',
      'view_correspondent',
    ],
  });
  await page.goto('settings');
  await start(page).click();
  await step(page, 1, 'Dashboard', 'dashboard', 5);
  await page.keyboard.press('Enter');
  await step(page, 2, 'Documents', 'documents', 5);
  await page.keyboard.press('Enter');
  await step(page, 3, 'Filters', 'documents', 5);
  await page.keyboard.press('Enter');
  await step(page, 4, 'Attributes', 'attributes/correspondents', 5);
  await page.keyboard.press('Enter');
  await step(page, 5, 'Settings', 'settings', 5);
  await tour(page).getByRole('button', { name: 'Back' }).click();
  await step(page, 4, 'Attributes', 'attributes/correspondents', 5);
  await tour(page).getByRole('button', { name: 'End tour' }).click();
  await expect.poll(() => stored.settings.tour_complete).toBe(true);
  await expect(page.getByRole('main')).toBeFocused();
  await expect(tour(page)).toHaveCount(0);
});

test('ending the tour does not try to write without permission', async ({ page }) => {
  const stored = await asUser(page, { permissions: ['view_uisettings', 'change_uisettings'] });
  await page.goto('settings');
  await start(page).click();
  await step(page, 1, 'Dashboard', 'dashboard', 2);
  await page.keyboard.press('Escape');
  await expect(page.getByRole('main')).toBeFocused();
  expect(stored.writes).toBe(0);
});

test('a step on the same page receives a new focus event', async ({ page }) => {
  await asUser(page, {});
  await page.goto('settings');
  await start(page).click();
  await step(page, 1, 'Dashboard', 'dashboard');
  await page.evaluate(() => {
    document.addEventListener('focusin', (event) => {
      if (event.target instanceof HTMLElement && event.target.hasAttribute('data-tour-text'))
        event.target.dataset.heard = 'yes';
    });
  });
  await page.keyboard.press('ArrowRight');
  await step(page, 2, 'Upload', 'dashboard');
  await expect(page.locator('[data-tour-text]')).toHaveAttribute('data-heard', 'yes', { timeout: 1500 });
});

test('dropping a file during the tour neither uploads nor opens it', async ({ page }) => {
  await asUser(page, {});
  await page.goto('settings');
  await start(page).click();
  await step(page, 1, 'Dashboard', 'dashboard');
  const result = await tour(page).evaluate((target) => {
    const data = new DataTransfer();
    data.items.add(new File(['pretend'], 'sample.pdf', { type: 'application/pdf' }));
    const send = (name: string) =>
      !target.dispatchEvent(new DragEvent(name, { bubbles: true, cancelable: true, dataTransfer: data }));
    return [send('dragover'), data.dropEffect, send('drop')];
  });
  expect(result).toEqual([true, 'none', true]);
  await page.keyboard.press('Escape');
  await expect(page.getByRole('main')).toBeFocused();
  await expect(page.getByText('sample.pdf')).toHaveCount(0);
});

test('the tour preserves filters, sorting and a selection while pointing out the filters', async ({
  page,
}) => {
  await asUser(page, {});
  await page.goto('documents?id__in=100,101&ordering=title');
  const chosen = page.locator('[data-document="100"]');
  await chosen.click({ position: { x: 3, y: 12 } });
  await expect(chosen).toHaveAttribute('aria-selected', 'true');
  await page.getByRole('navigation').getByRole('link', { name: 'Settings', exact: true }).click();
  await start(page).click();
  for (const [index, name] of ['Dashboard', 'Upload', 'Documents', 'Filters'].entries()) {
    if (index) await page.keyboard.press('ArrowRight');
    await step(page, index + 1, name, index < 2 ? 'dashboard' : 'documents');
  }
  await expect.soft(page.locator('[data-tour=filters]')).toBeVisible({ timeout: 2000 });
  const query = new URL(page.url()).searchParams;
  expect.soft(query.get('id__in')).toBe('100,101');
  expect.soft(query.get('ordering')).toBe('title');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('main')).toBeFocused();
  await expect(chosen).toHaveAttribute('aria-selected', 'true');
  await expect(page.locator('[data-tour=filters]')).toBeHidden();
});
