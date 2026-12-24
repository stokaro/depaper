import type { Page } from '@playwright/test';
import { asUser, expect, ownDocument, ownTag, showAs, test } from './test.ts';

const date = (page: Page) => page.locator('input[placeholder*="MM"]');

test.describe('dates', () => {
  test('are typed and shown in the German form', async ({ page, request }) => {
    const id = ownDocument(29);
    await request.patch(`api/documents/${id}/`, { data: { created: '2020-01-06' } });
    await asUser(page, { settings: { language: 'de-de' } });
    await page.goto(`documents/${id}/details`);
    await expect(date(page)).toHaveValue('06.01.2020');
    await expect(date(page)).toHaveAttribute('placeholder', 'TT.MM.JJJJ');
    const thisYear = new Date().getFullYear();
    for (const [typed, shown] of [
      ['9.3.24', '09.03.2024'],
      ['0903', `09.03.${thisYear}`],
      ['090324', '09.03.2024'],
      ['09032024', '09.03.2024'],
      ['2024-03-09', '09.03.2024'],
    ] as const) {
      await date(page).fill(typed);
      await page.getByRole('textbox', { name: 'Titel' }).click();
      await expect(date(page)).toHaveValue(shown);
    }
    await date(page).fill('31.02.2024');
    await expect(date(page)).toHaveAttribute('aria-invalid', 'true');
  });

  test('are year, month, day everywhere with iso-8601', async ({ page, request }) => {
    const id = ownDocument(34);
    await request.patch(`api/documents/${id}/`, { data: { created: '2024-03-09' } });
    await asUser(page, { settings: { date_display: { date_locale: 'iso-8601', date_format: 'longDate' } } });
    await showAs(page, 'table');
    await page.goto(`documents?tags__id__all=${await ownTag(request, [id])}`);
    await expect(page.locator(`[data-document="${id}"]`)).toContainText('2024-03-09');
    await page.goto(`documents/${id}/details`);
    await expect(date(page)).toHaveValue('2024-03-09');
  });

  for (const timezoneId of ['Pacific/Auckland', 'America/Los_Angeles']) {
    test.describe(`in ${timezoneId}`, () => {
      test.use({ timezoneId });
      test('are the same day', async ({ page, request }) => {
        const id = ownDocument(39);
        await request.patch(`api/documents/${id}/`, { data: { created: '2024-03-09' } });
        await page.goto(`documents?tags__id__all=${await ownTag(request, [id])}`);
        await expect(page.locator(`[data-document="${id}"]`)).toContainText('Mar 9, 2024');
        await page.goto(`documents/${id}/details`);
        await expect(date(page)).toHaveValue('03/09/2024');
      });
    });
  }
});

test.describe('the language', () => {
  const openDialog = async (page: Page) => {
    await page.getByRole('button', { name: /your account|Ihr Konto/ }).click();
    await page.getByRole('menuitem', { name: /Language and dates|Sprache und Datum/ }).click();
  };
  const choose = async (page: Page, field: string, option: string | RegExp) => {
    await page.getByRole('button', { name: new RegExp(`${field}$`) }).click();
    await page.getByRole('option', { name: option }).click();
  };

  test('changes at once, and nothing that is typed gets lost', async ({ page }) => {
    const stored = await asUser(page, { settings: { x_other: 1 } });
    await page.goto('documents/12/details');
    await page.getByRole('textbox', { name: 'Title' }).fill('Typed before');
    await openDialog(page);
    await choose(page, 'Language', /^Deutsch/);
    await expect(page.getByRole('dialog', { name: 'Sprache und Datum' })).toBeVisible();
    await expect(page.locator('html')).toHaveAttribute('lang', 'de-DE');
    await page.getByRole('dialog').getByRole('button', { name: 'Schließen' }).click();
    await expect(page.getByRole('textbox', { name: 'Titel' })).toHaveValue('Typed before');
    await expect(date(page)).toHaveValue(/^\d\d\.\d\d\.\d{4}$/);
    expect(stored.settings).toEqual({ x_other: 1, language: 'de-de' });
    await openDialog(page);
    await choose(page, 'Sprache', /^Sprache des Browsers/);
    await expect(page.getByRole('dialog', { name: 'Language and dates' })).toBeVisible();
    await expect.poll(() => stored.settings).toEqual({ x_other: 1, language: '' });
  });

  test('without a translation has English texts and its own dates, and stays stored', async ({ page }) => {
    const stored = await asUser(page, { settings: { language: 'vi-vn' } });
    await showAs(page, 'table');
    await page.goto('documents');
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Documents');
    await expect(page.locator('html')).toHaveAttribute('lang', 'en-US');
    await expect(page.locator('[data-document]').first()).toContainText(/\d+ thg \d+, \d{4}/);
    await openDialog(page);
    await expect(page.getByText('not translated into this language yet')).toBeVisible();
    await page.getByRole('button', { name: /Language$/ }).click();
    await expect(page.getByRole('group', { name: 'Not translated yet' })).toContainText('Tiếng Việt');
    await page.keyboard.press('Escape');
    await choose(page, 'Length of dates', /^Long/);
    await expect(page.locator('[data-document]').first()).toContainText(/\d+ tháng \d+, \d{4}/);
    await expect
      .poll(() => stored.settings)
      .toEqual({ language: 'vi-vn', date_display: { date_format: 'longDate' } });
  });

  test('that nobody knows leaves the choice to the browser', async ({ page }) => {
    await asUser(page, { settings: { language: 'xx-yy', date_display: { date_locale: 'zz' } } });
    await page.goto('documents/12/details');
    await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
    await expect(date(page)).toHaveValue(/^\d\d\/\d\d\/\d{4}$/);
  });
});
