import { allDocuments, documentCount, expect, test } from './test.ts';

test.describe('in German', () => {
  test.use({ locale: 'de-AT' });

  test('has German texts, dates and numbers, and says so', async ({ page }) => {
    // Other tests have very old documents, and one of them would be the first one.
    await page.goto('documents?sort=created&reverse=1');
    await expect(page.locator('html')).toHaveAttribute('lang', 'de-DE');
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Dokumente');
    await expect(documentCount(page)).toHaveText(/^\u2068(?:12\.\d{3}|11\.9\d\d)\u2069 Dokumente$/);
    await expect(page.locator('[data-document]').first()).toContainText(/\d{1,2}\. ?(\S+ |\d{2}\.)20\d\d/);
    await page.goto('documents/12/details');
    const dates = page.getByRole('toolbar', { name: /^Vorschläge für \W?Datum/ });
    await expect(dates.getByRole('button').first()).toHaveText(/^\d{1,2}\. ?(\S+ |\d{2}\.)20\d\d$/);
  });
});

test.describe('in English', () => {
  test('loads no other language', async ({ page }) => {
    const requests: string[] = [];
    page.on('request', (request) => requests.push(request.url()));
    await page.goto('documents');
    await expect(documentCount(page)).toHaveText(allDocuments);
    expect(requests.filter((address) => address.includes('/de/'))).toEqual([]);
  });
});

test.describe('in a language from right to left', () => {
  test.use({ locale: 'ar-XB' });

  for (const width of [1440, 390]) {
    test(`mirrors the page at ${width} pixels and does not overflow`, async ({ page }) => {
      await page.setViewportSize({ width, height: 844 });
      await page.goto('documents/12/details');
      await expect(page.locator('html')).toHaveAttribute('dir', 'rtl');
      const title = page.locator('form input').first();
      await expect(title).toBeVisible();
      await expect(page.locator('main')).toHaveCSS('direction', 'rtl');
      // On phones other tools precede the navigation buttons. Compare buttons in the same row.
      const moves = page.locator('main header + div > button');
      const back = await moves.first().boundingBox();
      const next = await moves.last().boundingBox();
      expect(back?.x).toBeGreaterThan(next?.x ?? 0);
      if (width === 1440) {
        const heading = await page.getByRole('heading', { level: 1 }).boundingBox();
        expect(back?.x).toBeGreaterThan(heading?.x ?? 0);
        const navigation = await page.getByRole('navigation').first().boundingBox();
        const content = await page.getByRole('main').boundingBox();
        expect(navigation?.x).toBeGreaterThanOrEqual((content?.x ?? 0) + (content?.width ?? 0));
      }
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
    });
  }
});

test.describe('in the language with marked texts', () => {
  test.use({ locale: 'en-XA' });

  test('shows no text that is missing in the catalog', async ({ page }) => {
    await page.goto('documents/12/details');
    // Both the open document link and its label show the title from the archive.
    const { title } = await (await page.request.get('api/documents/12/')).json();
    const opened = page.getByRole('navigation').getByRole('link', { name: title, exact: true });
    await expect(opened).toHaveText(title);
    await expect(page.locator('main form').getByRole('button').last()).toBeVisible();
    // The suggestions are names from the archive. Their area has a label from the catalog, and so has their menu.
    const names = '[data-between-fields] button:has([dir=auto])';
    const areas = page.locator('[data-between-fields] [role=toolbar]');
    await expect(areas.first()).toBeVisible();
    for (const area of await areas.all())
      await expect(area).toHaveAttribute('aria-label', /[\u00c0-\u1fff].*[\u00c0-\u1fff]/);
    const labels = await page
      .locator(`form label, form button:not(${names}), nav a, [class*=label]`)
      .allTextContents();
    const plain = labels.filter((label) => /[a-z]{2}/.test(label) && !/[^\x20-\x7e]/.test(label));
    const fromArchive = ['Inbox', 'House', 'Waiting for reply', title];
    expect(plain.filter((label) => !fromArchive.includes(label))).toEqual([]);
  });
});
