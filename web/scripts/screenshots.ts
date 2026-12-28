/** Writes the pictures of the interface with synthetic documents: node scripts/screenshots.ts */

import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdir } from 'node:fs/promises';
import { join } from 'node:path';
import { chromium, type Page } from '@playwright/test';

const root = join(import.meta.dirname, '..');
const folder = join(root, '../screenshots/web-interface');

const pages = [
  { name: 'dashboard', address: 'dashboard', ready: 'main h1' },
  { name: 'navigation', address: 'attributes/tags', ready: 'main h1' },
  { name: 'parts', address: 'parts', ready: 'table' },
  { name: 'uploads', address: 'dashboard', ready: 'main h1' },
  { name: 'list', address: 'documents', ready: '[data-document] img' },
  { name: 'filters', address: 'documents?tags__id__all=3&text=2025', ready: '[data-document]' },
  { name: 'table', address: 'documents', ready: '[data-document]' },
  { name: 'document', address: 'documents/12/details', ready: 'form' },
  { name: 'preview', address: 'documents/12/preview', ready: '.textLayer span' },
  { name: 'notes', address: 'documents/17/notes', ready: '[data-note]' },
  { name: 'share-links', address: 'share-links', ready: '[role=rowheader]' },
  { name: 'storage-paths', address: 'attributes/storagepaths', ready: '[role=row] button' },
  { name: 'template', address: 'attributes/storagepaths', ready: '[role=row] button' },
  { name: 'settings', address: 'settings', ready: 'main form' },
  { name: 'settings-permissions', address: 'settings/permissions', ready: 'main form' },
];
const windows = [
  { name: 'desktop', width: 1440, height: 900, isMobile: false },
  { name: 'phone', width: 390, height: 844, isMobile: true },
];

/** One file of each result. The server of the test refuses `.bin`, and cannot read a damaged file. */
async function upload(page: Page): Promise<void> {
  const names = ['Invoice 2026-114.pdf', 'setup.bin', 'damaged scan.pdf', 'عقد الإيجار.pdf'];
  await page.locator('header input[type=file]').setInputFiles(
    names.map((name) => ({
      name,
      mimeType: 'application/pdf',
      buffer: Buffer.from(`${name} ${Date.now()}`),
    })),
  );
  await page.locator('section li a').nth(1).waitFor();
  await page.locator('section li [role=progressbar]').first().waitFor({ state: 'detached' });
}

/** Opens the first storage path, and tries its template with a document. */
async function tryTemplate(page: Page): Promise<void> {
  await page.locator('[role=row] button').first().click();
  await page.locator('[role=dialog] [role=combobox]').first().fill('note 7');
  await page.locator('[role=option][data-key]').first().click();
  await page.locator('[role=dialog] [role=status] bdi').waitFor();
}

const notes = [
  { note: 'Called them, they send the missing page.', format: 'plain' },
  {
    note: '**Paid** on Monday, see [the order](https://example.test/orders/17).\n\n- [x] scan both sides\n- [ ] put the paper into the binder',
    format: 'markdown',
  },
];

await mkdir(folder, { recursive: true });
const server = spawn(process.execPath, ['dev/server.ts', '--folder', 'dist-test', '--port', '4322'], {
  cwd: root,
  stdio: ['ignore', 'pipe', 'inherit'],
});
const browser = await chromium.launch();
try {
  await once(server.stdout, 'data');
  const writer = await browser.newContext();
  for (const data of notes)
    await writer.request.post('http://127.0.0.1:4322/api/documents/17/notes/', { data });
  const day = 86_400_000;
  for (const [document, days] of [
    [12, 7],
    [17, -1],
    [101, 0],
  ] as const) {
    const expiration = days ? new Date(Date.now() + days * day).toISOString() : null;
    const data = { document, expiration, file_version: days ? 'archive' : 'original' };
    await writer.request.post('http://127.0.0.1:4322/api/share_links/', { data });
  }
  await writer.close();
  const shots = windows.flatMap((window) => [
    ...(['light', 'dark'] as const).map((scheme) => ({ window, scheme, locale: 'en-US', suffix: scheme })),
    { window, scheme: 'light' as const, locale: 'ar-XB', suffix: 'right-to-left' },
  ]);
  for (const { window, scheme, locale, suffix } of shots) {
    const context = await browser.newContext({
      viewport: { width: window.width, height: window.height },
      isMobile: window.isMobile,
      hasTouch: window.isMobile,
      colorScheme: scheme,
      locale,
    });
    const page = await context.newPage();
    for (const { name, address, ready } of pages) {
      // On a wide window the preview stands next to the fields already.
      if ((name === 'preview' || name === 'navigation') && !window.isMobile) continue;
      await page.goto(`http://127.0.0.1:4322/${address}`);
      await page.locator(ready).first().waitFor();
      if (/document|notes/.test(name) && !window.isMobile)
        await page.locator('.textLayer span').first().waitFor();
      if (name === 'navigation') await page.locator('header button').first().click();
      if (name === 'uploads') await upload(page);
      if (name === 'template') await tryTemplate(page);
      if (name === 'filters') {
        const menus = page.locator('main section button[aria-expanded]:not([aria-haspopup])');
        if (window.isMobile) await menus.first().click();
        await menus.nth(window.isMobile ? 1 : 0).click();
        await page.locator('[role=dialog] [role=option]').first().waitFor();
      }
      if (name === 'table') await page.locator('main [role=radiogroup] [role=radio]').first().click();
      await page.evaluate(() => document.fonts.ready);
      await page.waitForFunction(() => {
        const isVisible = (image: Element) => image.getBoundingClientRect().top < innerHeight;
        return [...document.images].filter(isVisible).every(({ complete }) => complete);
      });
      // Replacing an upload row cancels its transition, which rejects the finished promise.
      await page.evaluate(async () => {
        const moving = document
          .getAnimations()
          .filter(
            ({ effect, playState }) =>
              playState === 'running' && effect?.getComputedTiming().endTime !== Infinity,
          );
        await Promise.allSettled(moving.map(({ finished }) => finished));
      });
      await page.screenshot({ path: join(folder, `${name}-${window.name}-${suffix}.png`) });
    }
    await context.close();
  }
  console.log(`Chromium ${browser.version()}: ${folder}`);
} finally {
  await browser.close();
  server.kill();
}
