import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import type { Page } from '@playwright/test';
import { allDocuments, expect, test } from './test.ts';

/** The rules of the IBM Equal Access checker for WCAG 2.2, level A and AA. */
const checker = readFileSync(
  createRequire(import.meta.url).resolve('accessibility-checker-engine/ace.js'),
  'utf8',
);

interface Finding {
  ruleId: string;
  message: string;
  snippet: string;
  value: [string, string];
}

/**
 * Returns the certain violations. The checker also lists things that a person
 * has to look at.
 */
async function violations(page: Page, accepted: string[] = []): Promise<string[]> {
  await page.evaluate(checker);
  return page.evaluate(async (acceptedRules) => {
    // Nobody can see or hear a template, but the checker stumbles over its content.
    for (const template of document.querySelectorAll('template')) template.remove();
    const { ace } = globalThis as unknown as {
      ace: { Checker: new () => { check(page: Document, rules: string[]): Promise<{ results: Finding[] }> } };
    };
    const { results } = await new ace.Checker().check(document, ['WCAG_2_2']);
    return results
      .filter(({ value: [kind, certainty] }) => kind === 'VIOLATION' && certainty === 'FAIL')
      .filter(({ ruleId }) => !acceptedRules.includes(ruleId))
      .map(({ ruleId, message, snippet }) => `${ruleId}: ${message} ${snippet}`);
  }, accepted);
}

/**
 * While a list or a calendar is open, React Aria hides the rest of the page
 * from screen readers. The checker reports the fields behind it, because it
 * cannot know that Tab closes the list first. The last test shows that it does.
 */
const behindOpenChoices = ['aria_hidden_nontabbable'];

const views: { name: string; prepare: (page: Page) => Promise<void>; accepted?: string[] }[] = [
  {
    name: 'the document list',
    prepare: async (page) => {
      await page.goto('documents');
      await expect(page.getByRole('status')).toHaveText(allDocuments);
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

for (const colorScheme of ['light', 'dark'] as const) {
  for (const width of [1440, 390]) {
    test.describe(`${colorScheme}, ${width} pixels`, () => {
      test.use({ colorScheme, viewport: { width, height: 900 } });
      for (const { name, prepare, accepted } of views) {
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
  await expect(page.getByRole('combobox', { name: 'Tags' })).toBeFocused();
});
