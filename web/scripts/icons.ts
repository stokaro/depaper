/**
 * Draws the pictures for the home screen from `public/icon.svg`, the mark of Depaper. Run it after a change of the
 * mark, with `pnpm icons`, and keep the files. The names are in `crates/http/src/home_screen.rs` and `index.html`.
 */

import { readFile, writeFile } from 'node:fs/promises';
import { chromium } from '@playwright/test';

const folder = new URL('../public/', import.meta.url);
const mark = (await readFile(new URL('icon.svg', folder), 'utf8')).replace(
  '<svg ',
  '<svg style="width: 100%; height: 100%" ',
);

/** The color `--steel` of tokens.css. */
const steel = '#dfe5e9';

/** The part of the width for the mark. A system can cut away what is outside of a circle with 80 percent of it. */
const pictures = [
  { name: '192', size: 192, part: 1, ground: 'transparent' },
  { name: '512', size: 512, part: 1, ground: 'transparent' },
  { name: 'round-512', size: 512, part: 0.72, ground: steel },
  // An Apple device rounds the corners itself, and makes black what is transparent.
  { name: 'apple-180', size: 180, part: 0.9, ground: steel },
];

const browser = await chromium.launch();
for (const { name, size, part, ground } of pictures) {
  const page = await browser.newPage({ viewport: { width: size, height: size } });
  await page.setContent(
    `<body style="margin: 0; display: grid; place-items: center; height: 100vh; background: ${ground}">
      <div style="width: ${part * 100}%; aspect-ratio: 1">${mark}</div>
    </body>`,
  );
  await writeFile(new URL(`icons/${name}.png`, folder), await page.screenshot({ omitBackground: true }));
  await page.close();
}
await browser.close();
