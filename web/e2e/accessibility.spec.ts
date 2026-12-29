import { globSync, readFileSync } from 'node:fs';
import type { Locator, Page } from '@playwright/test';
import { dialogsIn } from '../scripts/dialogs.ts';
import { cutTexts, hiddenFocus, problems, showIn, startAtTop, tooWide, unmarkedTexts } from './rules.ts';
import { asUser, expect, ownArchive, showAs, test } from './test.ts';
import {
  addresses,
  dialogs,
  differentAddresses,
  openList,
  openPage,
  popovers,
  unknownPaths,
  type View,
  views,
} from './views.ts';
import { violations } from './violations.ts';

/** The rules of docs/accessibility.md. The pages and dialogs come from views.ts. */

test.use({ expectedMessages: [/400|401|404|409|503|504/] });

/** The discard question opens over an inert editor. Playwright still finds both by role. */
const dialogOf = (page: Page, name: string) =>
  name === 'pdf-discard'
    ? page.getByRole('alertdialog')
    : page.getByRole('dialog').or(page.getByRole('alertdialog'));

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

    for (const [name, { opener, open, accepted }] of Object.entries(dialogs)) {
      test(`the dialog "${name}" has no problem`, async ({ page }) => {
        await open(page, await opener(page));
        await expect(dialogOf(page, name)).toBeVisible();
        expect(await problems(page, accepted)).toEqual([]);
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
          expect(await violations(page)).toEqual([]);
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
    const files = globSync('**/*.tsx', { cwd: folder })
      // The dialogs of the first one are examples for contributors, and no release has this page. The others get
      // their titles from the files that use them.
      .filter((file) => !/(?:gallery-page|removal-question|dialog-frame)\.tsx$/.test(file))
      .map((file) => ({ file, ...dialogsIn(readFileSync(new URL(file, folder), 'utf8')) }));
    expect(
      files.flatMap(({ file, unclear }) => unclear.map((place) => `${file}:${place}`)),
      "Write the title as text('...')",
    ).toEqual([]);
    const titles = new Set(files.flatMap((file) => file.titles));
    expect([...titles].sort(), 'Add them to `dialogs` in e2e/views.ts').toEqual(Object.keys(dialogs).sort());
    // Dialogs in a popover have no title. The view that shows one stands in a table.
    const own = files.filter(({ hasOwn }) => hasOwn).map(({ file }) => file);
    expect(own.sort(), 'Add them to `popovers` in e2e/views.ts').toEqual(Object.keys(popovers).sort());
    expect(views.map(({ name }) => name)).toEqual(expect.arrayContaining(Object.values(popovers)));
  });
});

const cutAndWide = async (page: Page) => [...(await cutTexts(page)), ...(await tooWide(page))];

/**
 * What a user really sees inside of the border: the color of the ground, and the strongest contrast to it. The
 * styles do not say it, because the browser changes the colors in the high contrast mode.
 */
async function colorsOf(page: Page, part: Locator): Promise<{ ground: string; contrast: number }> {
  const picture = [...(await part.screenshot({ animations: 'disabled' }))];
  return page.evaluate(async (data) => {
    const image = await createImageBitmap(new Blob([new Uint8Array(data)]));
    const canvas = new OffscreenCanvas(image.width - 6, image.height - 6);
    const drawing = canvas.getContext('2d');
    drawing?.drawImage(image, -3, -3);
    const { data: points = [] } = drawing?.getImageData(0, 0, canvas.width, canvas.height) ?? {};
    const counts = new Map<string, number>();
    for (let at = 0; at < points.length; at += 4) {
      const color = [points[at], points[at + 1], points[at + 2]].join();
      counts.set(color, (counts.get(color) ?? 0) + 1);
    }
    const light = (color: string) => {
      const [red = 0, green = 0, blue = 0] = color.split(',').map((part) => {
        const value = Number(part) / 255;
        return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
      });
      return 0.2126 * red + 0.7152 * green + 0.0722 * blue + 0.05;
    };
    const [[ground] = ['']] = [...counts].sort(([, one], [, more]) => more - one);
    const contrasts = [...counts.keys()].map((color) => {
      const [one, two] = [light(color), light(ground)];
      return Math.max(one, two) / Math.min(one, two);
    });
    return { ground, contrast: Math.max(...contrasts) };
  }, picture);
}

/** In this mode the browser takes the colors of the system, and all backgrounds are the same. */
for (const colorScheme of ['light', 'dark'] as const) {
  test(`a choice is visible with the high contrast of the system, ${colorScheme}`, async ({ page }) => {
    await page.emulateMedia({ forcedColors: 'active', colorScheme });
    await showAs(page, 'table');
    await openList(page);
    const rows = page.locator('[data-document]');
    await rows.nth(1).click({ position: { x: 3, y: 12 } });
    const box = (index: number) => rows.nth(index).locator('label span:has(> svg)');
    expect((await colorsOf(page, box(1))).contrast).toBeGreaterThan(4.5);
    expect((await colorsOf(page, box(2))).contrast).toBeLessThan(1.1);
    const form = (name: string) => colorsOf(page, page.getByRole('radio', { name }));
    const [chosen, other] = [await form('Table'), await form('Small cards')];
    expect(chosen.ground).not.toBe(other.ground);
    expect(chosen.contrast).toBeGreaterThan(4.5);
  });
}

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

test('the checks find a text that is not in the catalog, and one that is cut', async ({ page }) => {
  await page.goto('dashboard');
  await showIn(page, 'en-XA');
  expect([...(await unmarkedTexts(page)), ...(await cutTexts(page))]).toEqual([]);
  await page.evaluate(() => {
    const part = document.createElement('section');
    part.innerHTML = `<p>Exact</p><button aria-label="Close it"></button><p lang="de">Etwas</p><bdi>Anna</bdi>
      <div><b>[Ţĥé ŵĩðţĥ ĩš ţöö šmåļļ]</b></div>
      <div><p>[Ţĥé<br>ĥéĩĝĥţ]</p></div>
      <div><p>[Å<br>ļĩšţ<br>ţĥåţ<br>šçŕöļļš]</p></div>`;
    const [narrow, low, list] = part.querySelectorAll('div');
    Object.assign(narrow?.style ?? {}, { width: '5rem', overflow: 'hidden', whiteSpace: 'nowrap' });
    Object.assign(low?.style ?? {}, { height: '1rem', overflow: 'hidden' });
    Object.assign(list?.style ?? {}, { height: '3rem', overflow: 'auto' });
    document.querySelector('main')?.append(part);
  });
  expect((await unmarkedTexts(page)).map((one) => one.split(': ')[0])).toEqual([
    'Exact',
    'aria-label="Close it"',
  ]);
  const cut = (await cutTexts(page)).map((one) => one.split(': ')[0]);
  expect(cut).toEqual(['[Ţĥé ŵĩðţĥ ĩš ţöö šmåļļ]', 'ĥéĩĝĥţ]']);
});

test('Tab and Shift+Tab keep the focus clear of the bar in a narrow list', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('documents');
  const cards = page.locator('[data-document]');
  await cards.nth(15).focus();
  for (let step = 0; step < 6; ++step) {
    // The arrows move between cards. Tab visits the controls of the current card.
    for (const key of ['ArrowUp', 'Tab', 'Shift+Tab']) {
      await page.keyboard.press(key);
      const focus = page.locator('[data-document]:focus, [data-document] :focus');
      await expect(focus).toHaveCount(1);
      await expect
        .poll(
          () =>
            focus.evaluate((item) => {
              const { left, top, width } = item.getBoundingClientRect();
              const at = document.elementFromPoint(left + width / 2, top + 2);
              return item.contains(at) || at?.contains(item) || false;
            }),
          { message: `${key} ${step}` },
        )
        .toBe(true);
    }
  }
});

test('Tab closes the open choices and never stays behind them', async ({ page }) => {
  await page.goto('documents/12/details');
  await page.getByRole('combobox', { name: 'Document type' }).press('ArrowDown');
  await expect(page.getByRole('listbox')).toBeVisible();
  await page.keyboard.press('Tab');
  await expect(page.getByRole('listbox')).toBeHidden();
  await expect(page.locator('[aria-hidden=true] :focus')).toHaveCount(0);
  await expect(page.getByRole('button', { name: /^Empty the field: \W*Document type/ })).toBeFocused();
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

/**
 * What was written before the language has changed: messages, and the names of the pages of a file. These texts
 * come from the catalog too, but nothing writes them again.
 */
const older =
  /^(?:aria-label="Page |sorted by column |You do not have the right|This is not a regular expression|The server still has to change |This template has a mistake\.|Depaper is restoring |Another user has this name\.|There is no such language\.: <span [^>]*slot="errorMessage"|“bad” is not a mail address\.|\W*[\w ]+\.\w+\W* was not added\.)/;

const opened: Pick<View, 'name' | 'prepare' | 'again'>[] = [
  ...views,
  ...Object.entries(dialogs).map(([title, { opener, open }]) => ({
    name: `the dialog "${title}"`,
    prepare: async (page: Page) => {
      await open(page, await opener(page));
      await expect(dialogOf(page, title)).toBeVisible();
    },
  })),
];
for (const { name, prepare, again } of opened.filter((one) => one.name !== 'the common parts')) {
  test(`${name} has all texts from the catalog, and shows them whole`, async ({ page }) => {
    await prepare(page);
    const show = async (language: string) => {
      await showIn(page, language);
      if (name !== 'the dialog "keyboard"') return;
      // It asks for the names of the keys when it opens.
      await page.keyboard.press('?');
      await expect(page.getByRole('dialog')).toHaveCount(0);
      await page.keyboard.press('?');
      await expect(page.getByRole('dialog')).toBeVisible();
    };
    await show('en-XA');
    // The examples of the page with the common parts are not in the catalog, but a dialog above them is.
    const within = page.url().endsWith('/parts') ? '[role=dialog], [role=alertdialog]' : undefined;
    expect((await unmarkedTexts(page, within)).filter((text) => !older.test(text))).toEqual([]);
    for (const width of [1440, 390]) {
      await page.setViewportSize({ width, height: 900 });
      await again?.(page);
      await expect.poll(() => cutTexts(page), `${width} pixels`).toEqual([]);
    }
    await show('de-DE');
    await page.setViewportSize({ width: 320, height: 700 });
    await again?.(page);
    await expect.poll(() => cutAndWide(page), 'German, 320 pixels').toEqual([]);
  });
}

test.describe('in German at 320 pixels', () => {
  test.use({ locale: 'de-DE', viewport: { width: 320, height: 700 } });
  for (const address of differentAddresses.filter((one) => one !== 'parts')) {
    test(`the page ${address} shows its texts whole`, async ({ page }) => {
      await openPage(page, address);
      await expect.poll(() => cutAndWide(page)).toEqual([]);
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
    const dialog = dialogOf(page, name);
    await expect(dialog).toBeVisible();
    if (name === 'pdf-discard') {
      await expect(page.locator('[inert] [role=dialog]')).toHaveCount(1);
    }
    for (let step = 0; step < 6; step += 1) {
      await page.keyboard.press('Tab');
      await expect(dialog.locator(':focus')).toHaveCount(1);
    }
    // Only a new sign-in ends this one. session.spec.ts and server.spec.ts look at that.
    if (name === 'signed-out') return;
    await page.keyboard.press('Escape');
    await expect(dialog).toHaveCount(0);
    if (name === 'pdf-discard') {
      await expect(page.getByRole('dialog', { name: 'Edit PDF pages' })).toBeVisible();
    }
    await expect(back?.(page) ?? button).toBeFocused();
  });
}

test('five dashboard blocks stay apart in every frame while loading', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.addInitScript(() => {
    const check = () => {
      const blocks = [...document.querySelectorAll('section[data-view]')];
      const root = document.documentElement.dataset;
      if (blocks.length === 5) root.frames = String(Number(root.frames ?? 0) + 1);
      for (const [index, block] of blocks.entries()) {
        const heading = block.querySelector('header');
        const previous = blocks[index - 1];
        if (!previous || !heading) continue;
        const top = heading.getBoundingClientRect().top;
        if (previous.getBoundingClientRect().bottom > top) root.overlap = 'blocks';
        for (const link of previous.querySelectorAll('[data-form="smallCards"] [data-document] a[title]')) {
          if (getComputedStyle(link).visibility !== 'visible') continue;
          const box = link.getBoundingClientRect();
          if (box.bottom > top || box.height < 24) root.overlap = link.textContent ?? 'title';
        }
      }
      requestAnimationFrame(check);
    };
    requestAnimationFrame(check);
  });
  const dashboard = views.find(({ name }) => name.startsWith('the dashboard with a table'));
  if (!dashboard) throw new Error('Missing dashboard');
  // The cards must keep their reserved height once the block below has appeared.
  await page.route(/\/api\/documents\/\?.*page_size=2(&|$)/, async (route) => {
    await page.getByText('This view has no documents at the moment.').waitFor();
    await route.continue();
  });
  await dashboard.prepare(page);
  await expect(page.locator('[data-form="smallCards"][data-held]')).toBeVisible();
  await expect(page.locator('section[data-view] [aria-busy="false"][data-form]')).toHaveCount(5);
  await expect
    .poll(() => page.evaluate(() => Number(document.documentElement.dataset.frames)))
    .toBeGreaterThan(1);
  expect(await page.evaluate(() => document.documentElement.dataset.overlap)).toBeUndefined();
});

for (const form of ['table', 'smallCards', 'largeCards'] as const) {
  test(`the daily pages fit at both sides of the phone breakpoint, ${form}`, async ({ page }) => {
    await showAs(page, form);
    await openList(page);
    const fits = async () => {
      for (const width of [320, 390, 768, 1440]) {
        await page.setViewportSize({ width, height: 900 });
        await expect.poll(() => tooWide(page), String(width)).toEqual([]);
      }
    };
    await fits();
    if (form === 'table') {
      for (const address of ['dashboard', ...addresses.filter((name) => name.startsWith('documents/12/'))]) {
        await openPage(page, address);
        await fits();
      }
    }
  });
}

for (const touch of [true, false]) {
  const width = touch ? 390 : 1440;
  test.describe(touch ? 'on a phone' : 'by keyboard', () => {
    test.use({ hasTouch: touch, isMobile: touch, viewport: { width, height: 844 } });
    test('file a document from the inbox and go to the next', async ({ page }) => {
      await ownArchive(page);
      for (const id of [101, 102]) {
        expect((await page.request.patch(`api/documents/${id}/`, { data: { tags: [1] } })).ok()).toBe(true);
      }
      const press = async (control: Locator) => {
        await expect(control).toBeVisible();
        if (touch) await control.tap({ timeout: 8000 });
        else await control.press('Enter');
      };
      await page.goto('documents?id__in=101,102');
      const cards = page.locator('[data-document]');
      await expect(cards).toHaveCount(2);
      const first = await cards.first().getAttribute('data-document');
      const next = await cards.last().getAttribute('data-document');
      await press(cards.first().getByRole('link').first());
      const sections = page.getByRole('navigation', { name: 'Sections of the document' });
      if (touch) await press(sections.getByRole('link', { name: 'Preview' }));
      await expect(page.locator('.page canvas').first()).toBeVisible();
      if (touch) await press(sections.getByRole('link', { name: 'Details' }));
      await press(page.getByRole('button', { name: 'Remove Inbox' }));
      const tags = page.getByRole('combobox', { name: 'Tags' });
      if (touch) {
        const toggle = tags.locator('..').getByRole('button', { includeHidden: true });
        await expect(toggle).toHaveAccessibleName(/Show choices/);
        await press(toggle);
        await press(page.getByRole('option', { name: 'House' }));
        // A multiple choice stays open for the next tag. Close it with its own button.
        if ((await tags.getAttribute('aria-expanded')) === 'true') await press(toggle);
        await expect(tags).toHaveAttribute('aria-expanded', 'false');
      } else {
        await tags.pressSequentially('Warr');
        await expect(page.getByRole('option', { name: 'Warranty' })).toBeVisible();
        await tags.press('ArrowDown');
        await tags.press('Enter');
        await page.keyboard.press('Escape');
      }
      const remove = touch ? 'Remove House' : 'Remove Warranty';
      await expect(page.getByRole('button', { name: remove })).toBeAttached();
      if (touch) {
        await press(page.getByRole('button', { name: 'Save and open next' }));
      } else {
        await press(page.getByRole('button', { name: 'Save', exact: true }));
        await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
        await press(page.getByRole('button', { name: 'Next document' }));
      }
      await expect(page).toHaveURL(new RegExp(`/documents/${next}/details$`));
      const saved = await page.request.get(`api/documents/${first}/`);
      expect((await saved.json()).tags).toEqual([touch ? 4 : 8]);
    });
  });
}
