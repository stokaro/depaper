import { globSync, readFileSync } from 'node:fs';
import { cutTexts, hiddenFocus, problems, startAtTop, tooWide, unmarkedTexts } from './rules.ts';
import { asUser, expect, showAs, test } from './test.ts';
import { addresses, dialogs, differentAddresses, openList, openPage, unknownPaths, views } from './views.ts';
import { violations } from './violations.ts';

/** The rules of docs/accessibility.md. The pages and dialogs come from views.ts. */

test.use({ expectedMessages: [/400|401|404/] });

const sizes = [
  { colorScheme: 'light', width: 1440 },
  { colorScheme: 'light', width: 390 },
  { colorScheme: 'dark', width: 1440 },
  { colorScheme: 'dark', width: 390 },
] as const;

for (const { colorScheme, width } of sizes) {
  test.describe(`${colorScheme}, ${width} pixels`, () => {
    // A phone has a finger and no pointer, so its controls are larger.
    test.use({ colorScheme, viewport: { width, height: 900 }, hasTouch: width < 500, isMobile: width < 500 });

    for (const address of differentAddresses) {
      test(`the page ${address} has no problem`, async ({ page }) => {
        await openPage(page, address);
        expect(await problems(page)).toEqual([]);
      });
    }

    for (const { name, prepare, accepted } of views) {
      test(`${name} has no problem`, async ({ page }) => {
        await prepare(page);
        expect(await problems(page, accepted)).toEqual([]);
      });
    }

    for (const [name, { opener, open }] of Object.entries(dialogs)) {
      test(`the dialog "${name}" has no problem`, async ({ page }) => {
        await open(page, await opener(page));
        await expect(page.getByRole('dialog').or(page.getByRole('alertdialog'))).toBeVisible();
        expect(await problems(page)).toEqual([]);
      });
    }
  });
}

for (const color of ['#ffff00', '#000033']) {
  for (const colorScheme of ['light', 'dark'] as const) {
    test.describe(`with the color ${color}, ${colorScheme}`, () => {
      test.use({ colorScheme });
      for (const form of ['table', 'smallCards'] as const) {
        test(`the list as ${form} can be read`, async ({ page }) => {
          await showAs(page, form);
          await openList(page, { theme: { color }, documentListSize: 10 });
          await page
            .locator('[data-document]')
            .nth(1)
            .click({ position: { x: 3, y: 12 } });
          await expect(page.locator('[data-document][data-selected]')).toHaveCount(1);
          const accepted = views.find(({ name }) => name === 'the document list as a table')?.accepted;
          expect(await violations(page, accepted)).toEqual([]);
        });
      }
      for (const address of ['documents/12/details', 'parts']) {
        test(`the page ${address} can be read`, async ({ page }) => {
          await asUser(page, { settings: { theme: { color } } });
          await openPage(page, address);
          expect(await violations(page)).toEqual([]);
        });
      }
    });
  }
}

test.describe('all pages and dialogs are in these checks', () => {
  test('each address of the router', () => {
    expect(unknownPaths(), 'Add them to `others` in e2e/views.ts').toEqual([]);
  });

  test('each dialog', () => {
    const folder = new URL('../src/', import.meta.url);
    const titles = globSync('**/*.tsx', { cwd: folder }).flatMap((file) => {
      const code = readFileSync(new URL(file, folder), 'utf8');
      const literal = [...code.matchAll(/<Dialog\s[^>]*?title=\{text\('([\w-]+)'/g)].map(([, id]) => id);
      const [variable] = [...code.matchAll(/<Dialog\s[^>]*?title=\{text\((\w+)\)/g)];
      // One dialog for many kinds has the names in a table: `title: 'new-tag'`.
      const listed = variable ? [...code.matchAll(/title: '([\w-]+)'/g)].map(([, id]) => id) : [];
      return [...literal, ...listed];
    });
    expect(titles.length).toBeGreaterThan(5);
    expect([...new Set(titles)].sort(), 'Add them to `dialogs` in e2e/views.ts').toEqual(
      Object.keys(dialogs).sort(),
    );
  });
});

test('the check finds a field without a name and weak contrast', async ({ page }) => {
  await page.goto('documents/12/details');
  await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
  await page.evaluate(() => {
    const field = document.createElement('input');
    const text = document.createElement('p');
    text.textContent = 'Hard to read';
    text.style.color = '#cccccc';
    document.querySelector('form')?.append(field, text);
  });
  const found = (await violations(page)).join('\n');
  expect(found).toContain('input_label_exists');
  expect(found).toContain('text_contrast_sufficient');
});

test('Tab closes the open choices and never stays behind them', async ({ page }) => {
  await page.goto('documents/12/details');
  await page.getByRole('combobox', { name: 'Document type' }).press('ArrowDown');
  await expect(page.getByRole('listbox')).toBeVisible();
  await page.keyboard.press('Tab');
  await expect(page.getByRole('listbox')).toBeHidden();
  await expect(page.locator('[aria-hidden=true] :focus')).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'New document type' })).toBeFocused();
});

for (const address of addresses) {
  test(`the page ${address} has a name, and its first link leads to the content`, async ({ page }) => {
    await openPage(page, address);
    const heading = page.getByRole('heading', { level: 1 });
    await expect(heading).toHaveCount(1);
    const name = (await heading.textContent())?.trim() ?? '';
    expect((await page.title()).startsWith(name)).toBe(true);
    // This page is a small window without the frame.
    if (address === 'signed-in') return;
    await startAtTop(page);
    await page.keyboard.press('Tab');
    await expect(page.getByRole('link', { name: 'Skip to the content' })).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(page.getByRole('main')).toBeFocused();
    expect(new URL(page.url()).pathname).toBe(`/paperless/${address}`);
  });
}

for (const address of differentAddresses) {
  test(`the page ${address} shows where the focus is`, async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await openPage(page, address);
    expect(await hiddenFocus(page)).toEqual([]);
  });

  test(`the page ${address} fits into a small window and with large text`, async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 700 });
    await openPage(page, address);
    await expect.poll(() => tooWide(page), '320 pixels').toEqual([]);
    // 640 pixels is a window of 1280 pixels with a zoom of 200 percent.
    await page.setViewportSize({ width: 640, height: 700 });
    await expect.poll(() => tooWide(page), 'zoom').toEqual([]);
    await page.setViewportSize({ width: 1280, height: 900 });
    const browser = await page.context().newCDPSession(page);
    await browser.send('Page.setFontSizes', { fontSizes: { standard: 32, fixed: 26 } });
    await expect.poll(() => tooWide(page), 'large text').toEqual([]);
  });
}

test.describe('in the language with long and marked texts', () => {
  test.use({ locale: 'en-XA' });
  for (const address of differentAddresses.filter((one) => one !== 'parts')) {
    test(`the page ${address} has all texts from the catalog, and none is cut off`, async ({ page }) => {
      await openPage(page, address);
      expect(await unmarkedTexts(page)).toEqual([]);
      for (const width of [1440, 1024, 390]) {
        await page.setViewportSize({ width, height: 900 });
        await expect.poll(() => cutTexts(page), `${width} pixels`).toEqual([]);
      }
    });
  }
});

test.describe('from right to left', () => {
  test.use({ locale: 'ar-XB' });
  for (const address of differentAddresses) {
    test(`the page ${address} fits into its window`, async ({ page }) => {
      await openPage(page, address);
      await expect(page.locator('html')).toHaveAttribute('dir', 'rtl');
      for (const width of [1440, 390]) {
        await page.setViewportSize({ width, height: 900 });
        await expect.poll(() => tooWide(page), `${width} pixels`).toEqual([]);
      }
    });
  }
});

test('nothing moves for a user who does not want movements', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('parts');
  await page.getByRole('button', { name: 'Show an alarm' }).click();
  await page.getByRole('button', { name: 'Open a form' }).click();
  await expect(page.getByRole('dialog', { name: 'New tag' })).toBeVisible();
  const moving = () => document.getAnimations().map(({ effect }) => effect?.getComputedTiming().duration);
  expect((await page.evaluate(moving)).filter((duration) => duration !== 0)).toEqual([]);
});

for (const [name, { opener, open, back }] of Object.entries(dialogs)) {
  test(`the dialog "${name}" keeps the focus and gives it back`, async ({ page }) => {
    const button = await opener(page);
    await open(page, button);
    const dialog = page.getByRole('dialog').or(page.getByRole('alertdialog'));
    await expect(dialog).toBeVisible();
    for (let step = 0; step < 6; step += 1) {
      await page.keyboard.press('Tab');
      await expect(dialog.locator(':focus')).toHaveCount(1);
    }
    // Only a new sign-in ends this one. session.spec.ts and server.spec.ts look at that.
    if (name === 'signed-out') return;
    await page.keyboard.press('Escape');
    await expect(dialog).toHaveCount(0);
    await expect(back?.(page) ?? button).toBeFocused();
  });
}
