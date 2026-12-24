import { sample } from '../dev/files.ts';
import { asUser, expect, test } from './test.ts';

// The small Chromium of the other tests has no viewer for PDF files, and Playwright switches off the one of
// Firefox. The WebKit of Playwright says that it has one but shows an empty frame, so the look of Safari
// needs a person.
test.use({
  launchOptions: [
    async ({ browserName }, use) => {
      if (browserName === 'chromium') await use({ channel: 'chromium' });
      else await use({ firefoxUserPrefs: { 'pdfjs.disabled': false } });
    },
    { scope: 'worker' },
  ],
});

test('the preference shows a PDF in the viewer of the browser', async ({ page, browserName }) => {
  await asUser(page, { settings: { document_details: { native_pdf_viewer: true } } });
  const refused: string[] = [];
  page.on('console', (message) => {
    if (/policy|refused/i.test(message.text())) refused.push(message.text());
  });
  await page.goto(`documents/${sample('hostilePdf')}/preview`);
  const frame = page.getByRole('region', { name: 'Preview', exact: true }).locator('iframe');
  await expect(frame).toHaveAttribute('src', /\/preview\/\?version=\d+$/);
  if (browserName === 'chromium') {
    await expect
      .poll(() => page.frames().some((one) => one.url().startsWith('chrome-extension:')))
      .toBe(true);
  }
  if (browserName === 'firefox') {
    await expect(frame.contentFrame().getByText('Hostile', { exact: true })).toBeVisible();
  }
  await page.waitForTimeout(1000);
  expect(refused).toEqual([]);

  // Everything else has no viewer in the browser.
  await page.goto(`documents/${sample('text')}/preview`);
  await expect(page.getByText('Paid on Monday').first()).toBeVisible();
  await expect(frame).toHaveCount(0);
});
