import type { Page } from '@playwright/test';
import { allDocuments, asUser, documentCount, expect, ownUser, showAs, test } from './test.ts';
import { violations } from './violations.ts';

/**
 * While a list or a calendar is open, React Aria hides the rest of the page
 * from screen readers. The checker reports the fields behind it, because it
 * cannot know that Tab closes the list first. The last test shows that it does.
 */
const behindOpenChoices = ['^aria_hidden_nontabbable:'];

/**
 * React Aria makes the title the header of its row, so that a screen reader says it in
 * every column. HTML wants a `th` for that, and React Aria has a `td`. Browsers and
 * screen readers go by the role.
 */
const rowHeaders = ['^table_aria_descendants: .*<td [^>]*role="rowheader"'];

interface View {
  name: string;
  prepare: (page: Page) => Promise<void>;
  accepted?: string[];
}

const frameViews: View[] = [
  {
    name: 'a planned page',
    prepare: async (page) => {
      await page.goto('workflows');
      await expect(page.getByRole('heading', { name: 'Workflows' })).toBeVisible();
    },
  },
  {
    name: 'an address without a page',
    prepare: async (page) => {
      await page.goto('404');
      await expect(page.getByRole('heading', { name: 'Nothing is here' })).toBeVisible();
    },
  },
  {
    name: 'the common parts',
    prepare: async (page) => {
      await page.goto('parts');
      await page.getByRole('button', { name: 'Show an alarm' }).click();
      await expect(page.getByRole('alertdialog')).toBeVisible();
    },
  },
  {
    name: 'a dialog',
    prepare: async (page) => {
      await page.goto('parts');
      await page.getByRole('button', { name: 'Open a form' }).click();
      await expect(page.getByRole('dialog', { name: 'New tag' })).toBeVisible();
    },
  },
  {
    name: 'the user menu',
    accepted: behindOpenChoices,
    prepare: async (page) => {
      await page.goto('dashboard');
      await page.getByRole('button', { name: /your account/ }).click();
      await expect(page.getByRole('menuitem', { name: 'Sign out' })).toBeVisible();
    },
  },
  {
    name: 'the list of notifications',
    prepare: async (page) => {
      await asUser(page, { permissions: ['view_uisettings'] });
      await page.goto('documents');
      await page.getByRole('button', { name: /^Notifications/ }).click();
      await expect(page.getByRole('dialog', { name: 'Notifications' })).toBeVisible();
    },
  },
  {
    name: 'the list of uploads',
    prepare: async (page) => {
      await ownUser(page.context());
      await page.goto('dashboard');
      const chooser = page.waitForEvent('filechooser');
      await page.getByRole('button', { name: 'Upload files' }).click();
      const files = ['letter.pdf', 'program.bin', 'damaged scan.pdf'].map((name) => ({
        name,
        mimeType: 'application/pdf',
        buffer: Buffer.from(`${name} ${Math.random()}`),
      }));
      await (await chooser).setFiles(files);
      await expect(page.getByRole('region', { name: 'Import status' }).getByRole('status')).toHaveText(
        /\W*2\W* failed, \W*1\W* done$/,
      );
    },
  },
  {
    name: 'the dialog of an ended session',
    prepare: async (page) => {
      await page.goto('documents/12/details');
      await page.getByRole('textbox', { name: 'Title' }).fill('Changed');
      await page.route('**/api/**', (route) => route.fulfill({ status: 401, json: {} }));
      await page.getByRole('button', { name: 'Save', exact: true }).click();
      await expect(page.getByRole('alertdialog', { name: 'You are signed out' })).toBeVisible();
    },
  },
  {
    name: 'the navigation with icons only, and the one of a phone',
    prepare: async (page) => {
      await asUser(page, { settings: { slim_sidebar: true } });
      await page.goto('dashboard');
      await expect(page.getByRole('heading', { name: 'Dashboard' })).toBeVisible();
      const menu = page.getByRole('button', { name: 'Open the navigation' });
      if (await menu.isVisible()) await menu.click();
      await expect(page.getByRole('navigation').getByRole('link', { name: 'Documents' })).toBeVisible();
    },
  },
];

const documentViews: View[] = [
  {
    name: 'the first page',
    prepare: async (page) => {
      await page.goto('dashboard');
      await expect(page.getByRole('heading', { name: 'Dashboard' })).toBeVisible();
    },
  },
  {
    name: 'the document list',
    prepare: async (page) => {
      await page.goto('documents');
      await expect(documentCount(page)).toHaveText(allDocuments);
    },
  },
  {
    name: 'the document list as a table',
    accepted: rowHeaders,
    prepare: async (page) => {
      await showAs(page, 'table');
      await page.goto('documents');
      await expect(page.getByRole('columnheader', { name: 'Title' })).toBeVisible();
    },
  },
  {
    name: 'the document list with large cards',
    prepare: async (page) => {
      await showAs(page, 'largeCards');
      await page.goto('documents?tags__id__all=3');
      await expect(page.locator('[data-document]').first()).toBeVisible();
    },
  },
  {
    name: 'the open filter by tags',
    accepted: behindOpenChoices,
    prepare: async (page) => {
      await page.goto('documents');
      const tags = page.getByRole('button', { name: /^Tags/ });
      const more = page.getByRole('button', { name: 'More filters' });
      await expect(tags.or(more)).toBeVisible();
      // A phone shows the menu only on request.
      if (await more.isVisible()) await more.click();
      await tags.click();
      await expect(page.getByRole('option').first()).toBeVisible();
    },
  },
  {
    name: 'a document',
    prepare: async (page) => {
      await page.goto('documents/12/details');
      await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
    },
  },
  {
    name: 'the preview',
    prepare: async (page) => {
      await page.goto('documents/12/preview');
      await expect(page.getByText('This page belongs to a synthetic document').first()).toBeVisible();
    },
  },
  {
    name: 'a document with open choices',
    accepted: behindOpenChoices,
    prepare: async (page) => {
      await page.goto('documents/12/details');
      await page.getByRole('button', { name: 'Show choices Tags' }).click();
      await expect(page.getByRole('option', { name: 'Warranty' })).toBeVisible();
    },
  },
  {
    name: 'a document with an open calendar',
    accepted: behindOpenChoices,
    prepare: async (page) => {
      await page.goto('documents/12/details');
      await page.getByRole('button', { name: /Show calendar/ }).click();
      await expect(page.getByRole('grid', { name: 'December 2020' })).toBeVisible();
    },
  },
];

test.use({ expectedMessages: [/400|401/] });

for (const colorScheme of ['light', 'dark'] as const) {
  for (const width of [1440, 390]) {
    test.describe(`${colorScheme}, ${width} pixels`, () => {
      test.use({ colorScheme, viewport: { width, height: 900 } });
      for (const { name, prepare, accepted } of [...documentViews, ...frameViews]) {
        test(`${name} has no violation`, async ({ page }) => {
          await prepare(page);
          expect(await violations(page, accepted)).toEqual([]);
        });
      }
    });
  }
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

test('Tab closes the open choices and never stays behind them', async ({ page }) => {
  await page.goto('documents/12/details');
  await page.getByRole('combobox', { name: 'Document type' }).press('ArrowDown');
  await expect(page.getByRole('listbox')).toBeVisible();
  await page.keyboard.press('Tab');
  await expect(page.getByRole('listbox')).toBeHidden();
  await expect(page.locator('[aria-hidden=true] :focus')).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'New document type' })).toBeFocused();
});

// 640 pixels is a window of 1280 pixels with a zoom of 200 percent.
for (const width of [320, 640]) {
  test(`every page fits into ${width} pixels`, async ({ page }) => {
    await page.setViewportSize({ width, height: 700 });
    for (const address of ['dashboard', 'documents', 'documents/12/details', 'workflows', '404', 'parts']) {
      await page.goto(address);
      await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
      const tooWide = await page.evaluate(() =>
        [document.documentElement, ...document.querySelectorAll('header, main, main *')]
          .filter((element) => element.getBoundingClientRect().right > innerWidth + 1)
          // The table scrolls inside of its own area.
          .filter((element) => !element.closest('table'))
          .map((element) => element.outerHTML.slice(0, 120)),
      );
      expect(tooWide, address).toEqual([]);
    }
    await page.goto('documents/12/details');
    await page.getByRole('button', { name: /your account/ }).click();
    await expect(page.getByRole('menuitem', { name: 'Sign out' })).toBeInViewport();
  });
}

test('nothing moves for a user who does not want movements', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('parts');
  await page.getByRole('button', { name: 'Show an alarm' }).click();
  await page.getByRole('button', { name: 'Open a form' }).click();
  await expect(page.getByRole('dialog', { name: 'New tag' })).toBeVisible();
  const moving = () => document.getAnimations().map(({ effect }) => effect?.getComputedTiming().duration);
  expect((await page.evaluate(moving)).filter((duration) => duration !== 0)).toEqual([]);
});

test('a dialog keeps the focus and gives it back', async ({ page }) => {
  await page.goto('parts');
  const button = page.getByRole('button', { name: 'Open a form' });
  await button.click();
  const dialog = page.getByRole('dialog', { name: 'New tag' });
  for (let step = 0; step < 5; step += 1) {
    await page.keyboard.press('Tab');
    await expect(dialog.locator(':focus')).toHaveCount(1);
  }
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  await expect(button).toBeFocused();
});
