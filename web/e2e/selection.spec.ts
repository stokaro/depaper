import type { Page } from '@playwright/test';
import {
  asUser,
  documentCount,
  documentsOfServer,
  expect,
  muchLater,
  ownArchive,
  showAs,
  shownDocuments,
  test,
} from './test.ts';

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
  /** The actions take the place of the filters, so a test chooses the filter first and goes back. */
  const prepareTax = async (page: Page) => {
    await page.getByRole('button', { name: /^Tags/ }).click();
    await page.getByRole('option', { name: 'Tax 2026' }).click();
    await expect(page).toHaveURL(/tags__id__all=3/);
    await page.keyboard.press('Escape');
    await page.goBack();
    await expect(page).not.toHaveURL(/tags__id__all=3/);
  };
  const filterByTax = async (page: Page) => {
    await page.goForward();
    await expect(page).toHaveURL(/tags__id__all=3/);
  };

  test('takes out what does not match', async ({ page, request }) => {
    const { ids: tax } = await documentsOfServer(request, 'tags__id__all=3');
    const { ids: rest } = await documentsOfServer(request, 'tags__id__none=3');
    const five = [...tax.slice(0, 2), ...rest.slice(0, 3)];
    await open(page, `documents?id__in=${five}`, 5);
    await prepareTax(page);
    await expect(page.locator('[data-document]')).toHaveCount(5);
    await select(page, /^This page/);
    await says(page, '5 of 5 selected');
    await filterByTax(page);
    await says(page, '2 of 2 selected');
    // The others do not come back with the filter.
    await page.goBack();
    await says(page, '2 of 5 selected');
  });

  test('of everything selects everything that matches', async ({ page, request }) => {
    await open(page, 'documents');
    await prepareTax(page);
    await expect(page.locator('[data-document]')).toHaveCount(50);
    await select(page, /^The whole list/);
    await filterByTax(page);
    const { count } = await documentsOfServer(request, 'tags__id__all=3');
    const written = count.toLocaleString('en-US');
    await says(page, `${written} of ${written} selected`);
  });

  test('of everything keeps only the documents of both filters', async ({ page, request }) => {
    const { count } = await documentsOfServer(request, 'tags__id__all=3');
    await open(page, 'documents?tags__id__all=3');
    await page.getByRole('button', { name: /^Tags/ }).click();
    await page.getByRole('option', { name: 'Tax 2026' }).click();
    await expect(page).toHaveURL(/tags__id__none=3/);
    await page.keyboard.press('Escape');
    await page.goBack();
    await says(page, `${count.toLocaleString('en-US')} documents with these filters`);
    await select(page, /^The whole list/);
    await page.goForward();
    await expect(page).toHaveURL(/tags__id__none=3/);
    await expect(documentCount(page)).toHaveText(/documents with these filters$/);
  });

  test('is not ready for an action before the server has compared it', async ({ page }) => {
    const answers: { isList: boolean; send: () => void }[] = [];
    let isHeld = true;
    const ids = await open(page, 'documents');
    await prepareTax(page);
    await expect.poll(() => shownDocuments(page)).toEqual(ids);
    await row(page, ids[0]).click(free);
    await expect(documentCount(page)).toHaveAttribute('aria-busy', 'false');
    await page.route(/api\/documents\/\?/, async (route) => {
      const isList = !/fields=id(&|$)/.test(route.request().url());
      if (isHeld) await new Promise<void>((send) => answers.push({ isList, send }));
      await route.continue();
    });
    await filterByTax(page);
    // First the documents that match, and then the ones of the selection.
    for (const isList of [true, false]) {
      await expect.poll(() => answers.some((answer) => answer.isList === isList)).toBe(true);
      await expect(documentCount(page)).toHaveAttribute('aria-busy', 'true');
      for (const answer of answers.filter((one) => one.isList === isList)) answer.send();
    }
    // The browser knows this list already, and asks again after a new answer.
    isHeld = false;
    for (const answer of answers) answer.send();
    await expect(documentCount(page)).toHaveAttribute('aria-busy', 'false');
  });

  test.describe('without an answer', () => {
    test.use({ expectedMessages: [/50[02]/] });
    const message = (page: Page) => page.getByText('cannot say which of the selected documents match');
    const questions = /api\/documents\/\?.*fields=id(&|$)/;

    /**
     * Selects a document, and filters by its tag. Nobody else changes this archive, and the browser has no older
     * answer for the filter. So the list has only one answer.
     */
    async function filterByOwnTag(page: Page): Promise<void> {
      await ownArchive(page);
      expect((await page.request.patch('api/documents/101/', { data: { tags: [3] } })).ok()).toBe(true);
      await open(page, 'documents?title_search=delivery', 20);
      await row(page, 101).click(free);
      await row(page, 101).getByRole('button', { name: 'Tax 2026' }).click();
      await expect(page).toHaveURL(/tags__id__all=3/);
      await expect(message(page)).toBeVisible();
    }

    test('asks again by itself, also if nothing else fails', async ({ page }) => {
      let failures = 2;
      await page.route(questions, async (route) => {
        failures -= 1;
        await (failures < 0 ? route.continue() : route.fulfill({ status: 502, body: 'Bad gateway' }));
      });
      await filterByOwnTag(page);
      // While a question is on its way, there is no message for a moment.
      await expect.poll(() => failures).toBe(-1);
      await expect(documentCount(page)).toHaveAttribute('aria-busy', 'false');
      await says(page, '1 of 1 selected');
      await expect(message(page)).toHaveCount(0);
    });

    test('is a failure too when the server says nothing at all', async ({ page }) => {
      test.slow();
      let asked = 0;
      await page.route(questions, async (route) => {
        asked += 1;
        // The first question never gets an answer.
        if (asked > 1) await route.continue();
      });
      await ownArchive(page);
      expect((await page.request.patch('api/documents/101/', { data: { tags: [3] } })).ok()).toBe(true);
      await open(page, 'documents?title_search=delivery', 20);
      await row(page, 101).click(free);
      await row(page, 101).getByRole('button', { name: 'Tax 2026' }).click();
      await expect(documentCount(page)).toHaveAttribute('aria-busy', 'true');
      await expect(documentCount(page)).toHaveAttribute('aria-busy', 'false', { timeout: 40_000 });
      await says(page, '1 of 1 selected');
      expect(asked).toBe(2);
    });

    test('says so, and the user can try again', async ({ page }) => {
      const asked: string[] = [];
      let isBroken = true;
      await page.route(questions, async (route) => {
        asked.push(route.request().url());
        await (isBroken ? route.fulfill({ status: 500, headers: muchLater, json: {} }) : route.continue());
      });
      await filterByOwnTag(page);
      isBroken = false;
      await page.getByRole('main').getByRole('button', { name: 'Try again' }).click();
      await expect(message(page)).toHaveCount(0);
      expect(asked).toHaveLength(2);
      expect(asked[1]).toContain('id__in=101');
    });
  });
});

test('a range on the next page does not begin at a document that is not selected any more', async ({
  page,
}) => {
  const ids = await open(page, sixty);
  await row(page, ids[1]).click(free);
  await row(page, ids[1]).click(free);
  await says(page, '60 documents with these filters');
  await pages(page).getByRole('button', { name: 'Next page' }).click();
  await expect(page.locator('[data-document]')).toHaveCount(10);
  const [first, second, third] = await shownDocuments(page);
  await row(page, first).click({ ...free, modifiers: ['Shift'] });
  await expect.poll(() => selected(page)).toEqual([first]);
  await row(page, third).click({ ...free, modifiers: ['Shift'] });
  await expect.poll(() => selected(page)).toEqual([first, second, third]);
});

test('the rows keep their marks and take clicks while the next ones are on their way', async ({ page }) => {
  await showAs(page, 'table');
  const ids = await open(page, sixty);
  await row(page, ids[1]).click(free);
  const sends: (() => void)[] = [];
  await page.route(/api\/documents\/\?.*page=2/, async (route) => {
    await new Promise<void>((send) => sends.push(send));
    await route.continue();
  });
  await pages(page).getByRole('button', { name: 'Next page' }).click();
  await expect.poll(() => sends.length).toBeGreaterThan(0);
  expect(await selected(page)).toEqual([ids[1]]);
  await row(page, ids[3]).click(free);
  await expect.poll(() => selected(page)).toEqual([ids[1], ids[3]]);
  await expect(documentCount(page)).toHaveAttribute('aria-busy', 'true');
  for (const send of sends) send();
  await says(page, '2 of 60 selected');
  await expect(documentCount(page)).toHaveAttribute('aria-busy', 'false');
  await pages(page).getByRole('button', { name: 'Previous page' }).click();
  await expect.poll(() => selected(page)).toEqual([ids[1], ids[3]]);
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
