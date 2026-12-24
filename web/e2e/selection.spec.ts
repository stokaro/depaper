import type { Page } from '@playwright/test';
import { asUser, documentCount, documentsOfServer, expect, showAs, shownDocuments, test } from './test.ts';

const sixty = `documents?id__in=${Array.from({ length: 60 }, (_, index) => index + 100).join()}`;
const row = (page: Page, id: number | undefined) => page.locator(`[data-document="${id}"]`);
const selected = (page: Page) =>
  page
    .locator('[data-document][aria-selected="true"]')
    .evaluateAll((rows) => rows.map((one) => Number((one as HTMLElement).dataset.document)));
/** The text above the list without the invisible marks around the numbers. */
const says = async (page: Page, wanted: string) =>
  expect
    .poll(async () => (await documentCount(page).textContent())?.replace(/[\u2066-\u2069]/g, ''))
    .toBe(wanted);
const select = async (page: Page, entry: RegExp) => {
  await page.getByRole('button', { name: 'Select', exact: true }).click();
  await page.getByRole('menuitem', { name: entry }).click();
};
const pages = (page: Page) => page.getByRole('group', { name: 'Pages of the list', exact: true });
/** A place in a row or a card where no control is. */
const free = { position: { x: 3, y: 12 } };

const open = async (page: Page, address: string, count = 50) => {
  await page.goto(address);
  await expect(page.locator('[data-document]')).toHaveCount(count);
  return shownDocuments(page);
};

for (const form of ['table', 'smallCards', 'largeCards'] as const) {
  test(`a click selects, and one with Shift a range (${form})`, async ({ page }) => {
    await showAs(page, form);
    const ids = await open(page, sixty);
    await row(page, ids[2]).click(free);
    expect(await selected(page)).toEqual([ids[2]]);
    await says(page, '1 of 60 selected');
    await row(page, ids[6]).click({ ...free, modifiers: ['Shift'] });
    await expect.poll(() => selected(page)).toEqual(ids.slice(2, 7));
    await row(page, ids[4]).click({ ...free, modifiers: ['Shift'] });
    await expect.poll(() => selected(page)).toEqual(ids.slice(2, 5));
    await says(page, '3 of 60 selected');
    // Another one joins, and a second click takes it out.
    await row(page, ids[8]).click(free);
    await row(page, ids[3]).click(free);
    await expect.poll(() => selected(page)).toEqual([ids[2], ids[4], ids[8]]);
  });

  test(`a double click opens, and changes no selection (${form})`, async ({ page }) => {
    await showAs(page, form);
    const ids = await open(page, sixty);
    await row(page, ids[1]).click(free);
    await row(page, ids[2]).dblclick(free);
    await expect(page).toHaveURL(new RegExp(`/documents/${ids[2]}/details$`));
    await page.goBack();
    await expect.poll(() => selected(page)).toEqual([ids[1]]);
    await expect(row(page, ids[2])).toBeFocused();
  });
}

test('the boxes of the table select a document and the page', async ({ page }) => {
  await showAs(page, 'table');
  const ids = await open(page, sixty);
  await row(page, ids[0]).locator('label').click();
  await says(page, '1 of 60 selected');
  const all = page.getByRole('checkbox', { name: 'Select all documents of the page' });
  await expect(all).toHaveJSProperty('indeterminate', true);
  await all.locator('xpath=ancestor::label').click();
  await says(page, '50 of 60 selected');
  await expect(all).toBeChecked();
  await all.locator('xpath=ancestor::label').click();
  await says(page, '60 documents with these filters');
  // Each box has the name of its row.
  const names = await page
    .getByRole('row')
    .getByRole('checkbox')
    .evaluateAll((boxes) =>
      boxes.map((box) =>
        [
          box,
          ...(box.getAttribute('aria-labelledby') ?? '').split(' ').map((id) => document.getElementById(id)),
        ]
          .map((one) => one?.getAttribute('aria-label') ?? one?.textContent)
          .join(' '),
      ),
    );
  // Some of these documents have the same title.
  const titles = await page.getByRole('rowheader').allTextContents();
  expect(new Set(names).size).toBe(new Set(titles).size + 1);
});

test('the page, the whole list, and the list without one document', async ({ page }) => {
  const ids = await open(page, sixty);
  await select(page, /^This page/);
  await says(page, '50 of 60 selected');
  await select(page, /^The whole list/);
  await says(page, '60 of 60 selected');
  await row(page, ids[5]).click(free);
  await says(page, '59 of 60 selected');
  // The other page was never loaded, and everything there is selected.
  await pages(page).getByRole('button', { name: 'Next page' }).click();
  await expect(page.locator('[data-document]')).toHaveCount(10);
  expect(await selected(page)).toHaveLength(10);
  await select(page, /^Nothing/);
  await says(page, '60 documents with these filters');
});

test('the selection stays on other pages, in other forms and behind a document', async ({ page }) => {
  const ids = await open(page, sixty);
  await row(page, ids[1]).click(free);
  await row(page, ids[3]).click(free);
  await pages(page).getByRole('button', { name: 'Next page' }).click();
  await expect(page.locator('[data-document]')).toHaveCount(10);
  expect(await selected(page)).toEqual([]);
  await says(page, '2 of 60 selected');
  await row(page, (await shownDocuments(page))[0]).click(free);
  await says(page, '3 of 60 selected');
  await page.getByRole('radio', { name: 'Table' }).click();
  expect(await selected(page)).toHaveLength(1);
  await pages(page).getByRole('button', { name: 'Previous page' }).click();
  await expect.poll(() => selected(page)).toEqual([ids[1], ids[3]]);
  await row(page, ids[7])
    .getByRole('link', { name: /^(?!.*in a new tab)/ })
    .first()
    .click();
  await page.getByRole('button', { name: 'Back to the list' }).click();
  await expect.poll(() => selected(page)).toEqual([ids[1], ids[3]]);
  await says(page, '3 of 60 selected');
});

test.describe('another filter', () => {
  const filterByTax = async (page: Page) => {
    await page.getByRole('button', { name: /^Tags/ }).click();
    await page.getByRole('option', { name: 'Tax 2026' }).click();
    await page.keyboard.press('Escape');
    await expect(page).toHaveURL(/tags__id__all=3/);
  };

  test('takes out what does not match', async ({ page, request }) => {
    const { ids: tax } = await documentsOfServer(request, 'tags__id__all=3');
    const { ids: rest } = await documentsOfServer(request, 'tags__id__none=3');
    const five = [...tax.slice(0, 2), ...rest.slice(0, 3)];
    await open(page, `documents?id__in=${five}`, 5);
    await select(page, /^This page/);
    await says(page, '5 of 5 selected');
    await filterByTax(page);
    await says(page, '2 of 2 selected');
    // The others do not come back with the filter.
    await page.getByRole('button', { name: 'Remove all filters' }).click();
    await expect(documentCount(page)).toHaveText(/^\W*2\W* of \W*(10,\d{3}|9,9\d\d)\W* selected$/);
  });

  test('of everything selects everything that matches', async ({ page, request }) => {
    await open(page, 'documents');
    await select(page, /^The whole list/);
    await filterByTax(page);
    const { count } = await documentsOfServer(request, 'tags__id__all=3');
    const written = count.toLocaleString('en-US');
    await says(page, `${written} of ${written} selected`);
    // From one filter to another, only the documents of both stay.
    await page.getByRole('option', { name: 'House' }).waitFor({ state: 'detached' });
    await page.goto(page.url());
    await says(page, `${written} documents with these filters`);
    await select(page, /^The whole list/);
    await page.getByRole('button', { name: /^Tags/ }).click();
    await page.getByRole('option', { name: 'Tax 2026' }).click();
    await expect(page).toHaveURL(/tags__id__none=3/);
    await expect(documentCount(page)).toHaveText(/documents with these filters$/);
  });

  test.describe('without an answer', () => {
    test.use({ expectedMessages: [/500/] });

    test('says so, and tries again', async ({ page }) => {
      let isBroken = true;
      const questions: string[] = [];
      await page.route(/api\/documents\/\?.*fields=id(&|$)/, async (route) => {
        questions.push(route.request().url());
        await (isBroken ? route.fulfill({ status: 500, json: {} }) : route.continue());
      });
      const ids = await open(page, 'documents');
      await row(page, ids[0]).click(free);
      await filterByTax(page);
      await expect(page.getByText('cannot say which of the selected documents match')).toBeVisible();
      isBroken = false;
      await page.getByRole('main').getByRole('button', { name: 'Try again' }).click();
      await expect(page.getByText('cannot say which of the selected documents match')).toHaveCount(0);
      expect(questions.at(-1)).toContain(`id__in=${ids[0]}`);
    });
  });
});

test('the keyboard selects a range too', async ({ page }) => {
  await showAs(page, 'table');
  const ids = await open(page, sixty);
  await row(page, ids[1]).focus();
  await page.keyboard.press('Space');
  await page.keyboard.press('Shift+ArrowDown');
  await page.keyboard.press('Shift+ArrowDown');
  await expect.poll(() => selected(page)).toEqual(ids.slice(1, 4));
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(new RegExp(`/documents/${ids[3]}/details$`));
});

test('the first click moves nothing, so that the second one hits the same card', async ({ page }) => {
  await asUser(page, { settings: { language: 'de-de' } });
  const ids = await open(page, sixty);
  for (const width of [1440, 1024, 700, 390, 320]) {
    await page.setViewportSize({ width, height: 900 });
    const before = await row(page, ids[0]).boundingBox();
    await row(page, ids[0]).click(free);
    await says(page, '1 von 60 ausgewählt');
    expect(await row(page, ids[0]).boundingBox()).toEqual(before);
    await row(page, ids[0]).click(free);
  }
});
