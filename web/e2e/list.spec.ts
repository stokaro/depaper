import type { Page } from '@playwright/test';
import {
  allDocuments,
  asUser,
  comeBack,
  documentCount,
  documentsOfServer,
  expect,
  muchLater,
  ownArchive,
  ownDocument,
  ownTag,
  showAs,
  shownDocuments,
  test,
} from './test.ts';

const grid = (page: Page) => page.getByRole('grid', { name: 'Documents' });
const form = (page: Page, name: string) =>
  page.getByRole('radiogroup', { name: 'Form of the list' }).getByRole('radio', { name });
const card = (page: Page, id: number) => page.locator(`[data-document="${id}"]`);
const staysInWidth = (page: Page) =>
  expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);

test.describe('the address', () => {
  test.use({ expectedMessages: [/404/] });

  test('has the order and the page, and the list follows it', async ({ page, request }) => {
    const query = 'correspondent__id__in=3&document_type__id__in=2';
    const { count } = await documentsOfServer(request, query);
    const last = Math.ceil(count / 50);
    expect(last).toBeGreaterThan(1);
    const { ids } = await documentsOfServer(request, `${query}&ordering=title&page=${last}`);
    await page.goto(`documents?${query}&sort=title&page=${last}`);
    await expect.poll(() => shownDocuments(page)).toEqual(ids);
    const pages = page.getByRole('group', { name: 'Pages of the list' }).first();
    await expect(pages.getByRole('textbox', { name: 'Page' })).toHaveValue(String(last));
    await expect(pages.getByRole('button', { name: 'Next page' })).toBeDisabled();

    await pages.getByRole('button', { name: 'Previous page' }).click();
    await expect(pages.getByRole('textbox', { name: 'Page' })).toHaveValue(String(last - 1));
    await page.goBack();
    await expect.poll(() => shownDocuments(page)).toEqual(ids);
  });

  test('with a page behind the end leads to the first one', async ({ page }) => {
    await page.goto('documents?tags__id__all=3&page=9999');
    await expect(page).toHaveURL(/\/documents\?tags__id__all=3$/);
    await expect(documentCount(page)).toContainText('documents with these filters');
  });

  test('takes a page that the user types, and stays in the range', async ({ page }) => {
    await page.goto('documents');
    const number = page
      .getByRole('group', { name: 'Pages of the list' })
      .first()
      .getByRole('textbox', { name: 'Page' });
    await number.fill('7');
    await number.press('Enter');
    await expect(page).toHaveURL(/\?page=7$/);
    await number.fill('99999');
    await number.press('Enter');
    await expect(page).toHaveURL(/\?page=(239|240|241)$/);
  });

  test('says which parameters do nothing', async ({ page }) => {
    await page.goto('documents?no_such_filter=1&tags__id__all=x');
    await expect(documentCount(page)).toHaveText(allDocuments);
    await expect(
      page.getByText(/does not know these filters of the address: \W*no_such_filter\W/),
    ).toBeVisible();
    await expect(page.getByText(/cannot read the value of .*: \W*tags__id__all = x\W/)).toBeVisible();
  });
});

test.describe('the table', () => {
  test.beforeEach(({ page }) => showAs(page, 'table'));

  test('sorts up, down and as the server does with three clicks', async ({ page }) => {
    await page.goto('documents?tags__id__all=3,4&page=2');
    const title = page.getByRole('columnheader', { name: 'Title' });
    const created = page.getByRole('columnheader', { name: 'Date' });
    await expect(created).toHaveAttribute('aria-sort', 'descending');
    await title.click();
    await expect(title).toHaveAttribute('aria-sort', 'ascending');
    await expect(page).toHaveURL(/\/paperless\/documents\?tags__id__all=3(,|%2C)4&sort=title$/);
    await title.click();
    await expect(title).toHaveAttribute('aria-sort', 'descending');
    await expect(page).toHaveURL(/&sort=title&reverse=1$/);
    await expect(page.getByRole('row').nth(1)).toContainText(/Winter tires|Water/);
    await title.click();
    await expect(page).toHaveURL(/\/documents\?tags__id__all=3(,|%2C)4$/);
    await expect(created).toHaveAttribute('aria-sort', 'descending');
    // The next press of Enter sorts again.
    await expect(title).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(title).toHaveAttribute('aria-sort', 'ascending');
    await expect(created).toHaveAttribute('aria-sort', 'none');
  });

  test('scrolls sideways inside of its own area on a phone', async ({ page, request }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    const { ids } = await documentsOfServer(request, 'ordering=title&page=2');
    await page.goto('documents?sort=title&page=2');
    await expect.poll(() => shownDocuments(page)).toEqual(ids);
    await staysInWidth(page);
    const last = page.getByRole('columnheader').last();
    await expect(last).not.toBeInViewport();
    await last.evaluate((column) => column.scrollIntoView());
    await expect(last).toBeInViewport();
    await staysInWidth(page);
  });
});

for (const form of ['table', 'smallCards'] as const) {
  test(`the user can scroll to the last document in a small window (${form})`, async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await showAs(page, form);
    await page.goto('documents');
    const rows = page.locator('[data-document]');
    await expect(rows).toHaveCount(50);
    await expect(rows.last()).not.toBeInViewport();
    // A script can scroll everything, and a user only what the page lets scroll.
    await page.mouse.move(200, 700);
    await expect(async () => {
      await page.mouse.wheel(0, 5000);
      await expect(rows.last()).toBeInViewport({ timeout: 200 });
    }).toPass();
  });
}

test('a tag has an edge in every color, and its name stays readable in the table', async ({
  page,
  request,
}) => {
  const id = ownDocument(90);
  const create = async (name: string, color: string): Promise<number> =>
    (await (await request.post('api/tags/', { data: { name: `${name} ${Math.random()}`, color } })).json())
      .id;
  const tags = [
    await create(`Test: a ${'very '.repeat(12)}long name`, '#ffffff'),
    await create('Test: b', '#ffffff'),
    await create('Test: c', '#1b2328'),
  ];
  await request.patch(`api/documents/${id}/`, { data: { tags } });
  await showAs(page, 'table');
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(`documents?tags__id__all=${tags[0]}`);
  const labels = card(page, id).getByRole('button', { name: /^Test: [ab] / });
  await expect(labels).toHaveCount(2);
  const widths = await labels.evaluateAll((all) => all.map((one) => one.getBoundingClientRect().width));
  for (const width of widths) expect(width).toBeGreaterThan(56);
  await expect(card(page, id).getByText(/^\W*1\W* more$/)).toBeInViewport({ ratio: 1 });
  const edge = await labels
    .first()
    .evaluate((one) => getComputedStyle(one.firstElementChild ?? one).boxShadow);
  expect(edge).toMatch(/inset/);
});

/** The links and buttons that are wider than their place, so that a part of them is hidden. */
const cutControls = (page: Page) =>
  page.locator('[data-document]:nth-child(-n + 5) :is(a, button)').evaluateAll((controls) =>
    controls
      .filter((control) => {
        const place = control.closest('td, [data-document]')?.getBoundingClientRect();
        const { left, right } = control.getBoundingClientRect();
        return !place || left < place.left - 1 || right > place.right + 1;
      })
      .map((control) => control.outerHTML.slice(0, 200)),
  );

test.describe('the form of the list', () => {
  test('stays after a reload, with the fields that the user has chosen', async ({ page }) => {
    await page.goto('documents');
    await expect(form(page, 'Small cards')).toBeChecked();
    await form(page, 'Table').click();
    await expect(page.getByRole('columnheader', { name: 'Owner' })).toBeVisible();
    await page.getByRole('button', { name: 'Display' }).click();
    await page.getByRole('menuitemcheckbox', { name: 'Owner' }).click();
    await page.keyboard.press('Escape');
    await expect(page.getByRole('columnheader', { name: 'Owner' })).toHaveCount(0);
    await page.reload();
    await expect(page.getByRole('columnheader', { name: 'Title' })).toBeVisible();
    await expect(page.getByRole('columnheader', { name: 'Owner' })).toHaveCount(0);
    await expect(form(page, 'Table')).toBeChecked();
  });

  test('belongs to this tab, and another tab takes nothing of it away', async ({ page, context }) => {
    await page.goto('documents');
    await expect(form(page, 'Small cards')).toBeChecked();
    const other = await context.newPage();
    await other.goto('documents');
    await expect(form(other, 'Small cards')).toBeChecked();
    await form(page, 'Table').click();
    for (const [tab, field] of [
      [other, 'Owner'],
      [page, 'Pages'],
    ] as const) {
      await tab.getByRole('button', { name: 'Display' }).click();
      await tab.getByRole('menuitemcheckbox', { name: field }).click();
      await tab.keyboard.press('Escape');
    }
    await expect(form(other, 'Small cards')).toBeChecked();
    for (const tab of [page, other]) {
      await tab.reload();
      await expect(form(tab, 'Table')).toBeChecked();
      await expect(tab.getByRole('columnheader', { name: 'Title' })).toBeVisible();
      for (const name of ['Owner', 'Pages'])
        await expect(tab.getByRole('columnheader', { name })).toHaveCount(0);
    }
  });

  for (const width of [390, 768, 1440]) {
    test(`can be chosen at ${width} pixels`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
      await page.goto('documents');
      for (const name of ['Table', 'Large cards', 'Small cards']) {
        await form(page, name).click();
        await expect(form(page, name)).toBeChecked();
        await expect(page.getByRole('columnheader')).toHaveCount(name === 'Table' ? 13 : 0);
        await expect(page.getByRole('img')).toHaveCount(0);
        await page.reload();
        await expect(form(page, name)).toBeChecked();
        await expect(page.locator('[data-document]').first()).toBeVisible();
        await staysInWidth(page);
        expect(await cutControls(page), name).toEqual([]);
      }
    });
  }

  for (const width of [390, 768, 1024, 1280, 1440]) {
    test(`stays under the pointer while the list loads at ${width} pixels`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
      for (const address of ['documents', 'documents?title_content=piano']) {
        let answer = () => {};
        const mayAnswer = new Promise<void>((resolve) => {
          answer = resolve;
        });
        await page.route(/api\/documents\/\?/, async (route) => {
          await mayAnswer;
          await route.continue();
        });
        await page.goto(address);
        await expect(documentCount(page)).toHaveText('Loading');
        const before = await form(page, 'Table').boundingBox();
        answer();
        await expect(page.locator('[data-document]').first()).toBeVisible();
        await expect(documentCount(page)).toContainText('documents');
        expect(await form(page, 'Table').boundingBox()).toEqual(before);
        await page.unroute(/api\/documents\/\?/);
      }
    });
  }

  test('shows as many documents as the preference says, also as a text', async ({ page }) => {
    await asUser(page, { settings: { documentListSize: '25' } });
    await page.goto('documents');
    await expect.poll(() => shownDocuments(page)).toHaveLength(25);
  });

  test('has a menu for the number of documents', async ({ page }) => {
    const account = await asUser(page, {});
    await page.goto('documents');
    await expect.poll(() => shownDocuments(page)).toHaveLength(50);
    await page.getByRole('button', { name: 'Display' }).click();
    await page.getByRole('menuitemradio', { name: '100' }).click();
    await expect.poll(() => shownDocuments(page)).toHaveLength(100);
    await expect.poll(() => account.settings.documentListSize).toBe(100);
  });
});

test('removing all filters after a similar search restores the text field', async ({ page }) => {
  const requests: string[] = [];
  page.on('request', (asked) => requests.push(asked.url()));
  await page.goto('documents?more_like_id=101');
  await expect(page.getByText(/^Similar to /)).toBeVisible();
  await page.getByRole('button', { name: 'Remove all filters' }).first().click();
  await expect(page.getByRole('searchbox', { name: 'Title and content' })).toBeVisible();
  expect(requests.some((url) => url.includes('/api/documents/0/'))).toBe(false);
});

test('a similar search by version shows the title of the main document', async ({ page }) => {
  const { title } = await (await page.request.get('api/documents/101/')).json();
  expect(title).toBeTruthy();
  await page.route('**/api/documents/900001/?*', (route) => route.fulfill({ status: 404, json: {} }));
  await page.route('**/api/documents/900001/root/', (route) => route.fulfill({ json: { root_id: 101 } }));
  await page.goto('documents?more_like_id=900001');
  await expect(page.getByText(/^Similar to /)).toContainText(title);
  await expect(page).toHaveURL(/more_like_id=900001$/);
});

test('a similar document has no measured score on a large card', async ({ page }) => {
  await showAs(page, 'largeCards');
  await page.goto('documents?more_like_id=101');
  await expect(page.locator('[data-document]').first()).toBeVisible();
  await expect(page.getByText('Low relevance')).toHaveCount(0);
});

test('finds similar documents from a card and the document page', async ({ page }) => {
  await showAs(page, 'smallCards');
  await page.goto('documents?title_content=piano');
  const first = page.locator('[data-document]').first();
  await expect(first).toContainText('Piano tuning');
  const id = Number(await first.getAttribute('data-document'));
  const link = first.getByRole('link', { name: /Find documents similar to .*Piano tuning/ });
  await link.press('Enter');
  const url = new RegExp(`/documents\\?more_like_id=${id}$`);
  await expect(page).toHaveURL(url);
  const source = page.getByText(/^Similar to .*Piano tuning/);
  await expect(source).toBeVisible();
  await expect(card(page, id)).toHaveCount(0);
  await page.reload();
  await expect(source).toBeVisible();
  await page.getByRole('button', { name: /Remove the filter.*Similar to .*Piano tuning/ }).click();
  await expect(page).toHaveURL(/\/documents$/);
  await expect(documentCount(page)).toHaveText(allDocuments);
  await page.goto(`documents/${id}/details`);
  await page.getByRole('button', { name: 'Actions', exact: true }).click();
  await page.getByRole('menuitem', { name: 'Find similar documents' }).click();
  await expect(page).toHaveURL(url);
  await expect(source).toBeVisible();
});

test.describe('a card', () => {
  test('filters by a tag with one click, and gives all back with the next', async ({ page, request }) => {
    const [one = 0, other = 0] = [ownDocument(103), ownDocument(104)];
    const tag = await ownTag(request, [one, other]);
    await page.goto(`documents?tags__id__all=${tag}`);
    const tags = card(page, one).getByRole('button', { name: /^Zz / });
    await expect(tags).toHaveAttribute('aria-pressed', 'true');
    await tags.click();
    await expect(documentCount(page)).toHaveText(allDocuments);
    await expect(page).toHaveURL(/\/documents$/);
    const warranty = page.locator('[data-document]').getByRole('button', { name: 'Warranty' }).first();
    await warranty.click();
    await expect(page).toHaveURL(/\?tags__id__all=8$/);
    await expect(documentCount(page)).toContainText('with these filters');
  });

  test('counts the tags that the user may not see', async ({ page, request }) => {
    const id = ownDocument(105);
    const tag = await ownTag(request, [id]);
    await request.patch(`api/documents/${id}/`, { data: { tags: [tag, 998, 999] } });
    await page.goto(`documents?tags__id__all=${tag}`);
    await expect(card(page, id)).toContainText(/\W*2\W* private tags/);
    await expect(card(page, id)).not.toContainText(/\b99[89]\b/);
  });

  test('shows the picture of the newest version', async ({ page }) => {
    let version = 0;
    await page.route('**/api/documents/?*', async (route) => {
      const answer = await (await route.fetch()).json();
      const [{ id, versions }] = answer.results;
      if (version) versions.unshift({ ...versions[0], id: version });
      await route.fulfill({ json: answer });
      version ||= id;
    });
    await page.goto('documents');
    const picture = page.locator('[data-document]').first().locator('img');
    await expect(picture).toHaveAttribute('src', /\/thumb\/\?version=\d+$/);
    version += 9_000;
    await comeBack(page);
    await expect(picture).toHaveAttribute('src', new RegExp(`/thumb/\\?version=${version}$`));
  });

  test('has a sign when there is no picture of the document', async ({ page }) => {
    await page.route('**/thumb/*', (route) => route.fulfill({ status: 404, json: {} }));
    await page.goto('documents');
    const first = page.locator('[data-document]').first();
    await expect(first.getByRole('link', { name: /^Open (?!the file)/ })).toBeVisible();
    await expect(first.locator('img')).toHaveCount(0);
  });

  test('marks the words of a search, and markup in a document stays text', async ({ page }) => {
    await showAs(page, 'largeCards');
    await page.route('**/api/documents/?*', async (route) => {
      const answer = await (await route.fetch()).json();
      answer.results[0].__search_hit__ = {
        score: 1,
        rank: 0,
        highlights: 'The <b>meter</b> says &lt;i&gt;12&lt;/i&gt; &amp; more',
        note_highlights: '',
      };
      await route.fulfill({ json: answer });
    });
    await page.goto('documents');
    const first = page.locator('[data-document]').first();
    await expect(first.locator('mark')).toHaveText('meter');
    await expect(first).toContainText('says <i>12</i> & more');
    await expect(first.locator('i:not([aria-hidden] *)')).toHaveCount(0);
  });
  test('shows a passage of a note only to a user who has not switched notes off', async ({ page }) => {
    await showAs(page, 'largeCards');
    const stored = await asUser(page, { settings: {} });
    await page.route('**/api/documents/?*', async (route) => {
      const answer = await (await route.fetch()).json();
      const note_highlights = 'Ask the <b>landlord</b>';
      answer.results[0].__search_hit__ = { score: 1, rank: 0, highlights: '', note_highlights };
      await route.fulfill({ json: answer });
    });
    await page.goto('documents');
    const first = page.locator('[data-document]').first();
    await expect(first).toContainText('Ask the landlord');
    stored.settings = { notes_enabled: false };
    await page.reload();
    await expect(first.getByRole('link').first()).toBeVisible();
    await expect(first).not.toContainText('landlord');
  });
  test('marks a part of a word at the start of the text', async ({ page }) => {
    await showAs(page, 'largeCards');
    for (const [word, mark] of [
      ['papers', /^papers$/i],
      ['paper', /^paper$/i],
    ] as const) {
      await page.goto(`documents?text=${word}`);
      await expect(page.locator('[data-document]').first().locator('mark').first()).toHaveText(mark);
    }
  });
  test.use({ expectedMessages: [/404/] });
});

test.describe('the preview of a file', () => {
  for (const form of ['table', 'smallCards', 'largeCards'] as const) {
    test(`opens beside its document and marks the words of the filter: ${form}`, async ({ page }) => {
      await showAs(page, form);
      await page.goto('documents?title_content=piano');
      const first = page.locator('[data-document]').first();
      await expect(first).toContainText('Piano tuning');
      const control = first.getByRole('link', { name: /^Open the file of .*Piano tuning.* in a new tab$/ });
      await expect(control).toHaveAttribute('href', /\/preview\/\?version=\d+#search=%22piano%22$/);
      const [sign, row] = [await control.boundingBox(), await first.boundingBox()];
      expect(Math.min(sign?.width ?? 0, sign?.height ?? 0)).toBeGreaterThanOrEqual(24);
      if (form === 'table') {
        const middle = (box: typeof sign) => (box?.y ?? 0) + (box?.height ?? 0) / 2;
        expect(Math.abs(middle(sign) - middle(row))).toBeLessThan(2);
      }
      await control.hover();
      const preview = page.getByRole('region', { name: /^Preview of .*Piano tuning/ });
      await expect(preview.locator('.textLayer .highlight').first()).toHaveText(/piano/i);
      // The list stays, and Escape closes only the window.
      await page.keyboard.press('Escape');
      await expect(preview).toHaveCount(0);
      await expect(page).toHaveURL(/title_content=piano$/);
      await expect(first).toBeVisible();
    });
  }

  test('marks the words on the page of the document too', async ({ page }) => {
    await page.goto('documents?title_content=piano');
    await page.locator('[data-document]').first().getByRole('link', { name: 'Piano tuning' }).first().click();
    await expect(page.getByRole('textbox', { name: 'Title' })).toHaveValue(/Piano tuning/);
    await expect(page.locator('.textLayer .highlight').first()).toHaveText(/piano/i);
  });
});

test.describe('the way to a document and back', () => {
  for (const chosen of ['table', 'smallCards'] as const) {
    test(`shows the same place of the list again (${chosen})`, async ({ page }) => {
      await showAs(page, chosen);
      await page.goto('documents?sort=title');
      await expect(page.locator('[data-document]')).toHaveCount(50);
      const id = (await shownDocuments(page))[40] ?? 0;
      const open = async () => {
        await card(page, id).scrollIntoViewIfNeeded();
        await card(page, id)
          .getByRole('link', { name: /^(?!.*in a new tab)/ })
          .first()
          .click();
        await expect(page).toHaveURL(new RegExp(`/documents/${id}/details$`));
      };
      await open();
      await page.goBack();
      await expect(card(page, id)).toBeInViewport();
      await expect(card(page, id)).toBeFocused();
      // It is marked as the place, and it is not selected.
      await expect(card(page, id)).toHaveAttribute('data-opened', 'true');
      await expect(card(page, id)).toHaveAttribute('aria-selected', 'false');

      await open();
      await page.getByRole('button', { name: 'Back to the list' }).click();
      await expect(page).toHaveURL(/\/documents\?sort=title$/);
      await expect(card(page, id)).toBeInViewport();
      await expect(card(page, id)).toBeFocused();
    });
  }

  test('works with the keyboard only', async ({ page }) => {
    await showAs(page, 'table');
    await page.goto('documents?sort=title');
    await expect(page.locator('[data-document]')).toHaveCount(50);
    await card(page, (await shownDocuments(page))[0] ?? 0).focus();
    for (let row = 0; row < 3; row += 1) await page.keyboard.press('ArrowDown');
    const id = (await shownDocuments(page))[3];
    await page.keyboard.press('Enter');
    await expect(page).toHaveURL(new RegExp(`/documents/${id}/details$`));
    await expect(page.getByRole('main')).toBeFocused();
    await page.goBack();
    await expect(card(page, id ?? 0)).toBeFocused();
  });

  test('the navigation leads to the list as it was', async ({ page }) => {
    await page.goto('documents?tags__id__all=3&sort=title');
    await expect(documentCount(page)).toContainText('with these filters');
    await page.getByRole('navigation').getByRole('link', { name: 'Dashboard' }).click();
    await page.getByRole('navigation').getByRole('link', { name: 'Documents' }).click();
    await expect(page).toHaveURL(/\/documents\?tags__id__all=3&sort=title$/);
  });
});

test.describe('the answers of the server', () => {
  test.use({ expectedMessages: [/400|500|503/] });

  test('come late: the last filter wins', async ({ page, request }) => {
    let answered = false;
    await page.route(/api\/documents\/\?.*tags__id__all=3(&|$)/, async (route) => {
      await new Promise((resolve) => setTimeout(resolve, 3000));
      await route.continue().catch(() => {});
      answered = true;
    });
    await page.goto('documents');
    await expect(documentCount(page)).toHaveText(allDocuments);
    const tags = page.getByRole('region', { name: 'Filters' }).getByRole('button', { name: /^Tags/ });
    await tags.click();
    await page.getByRole('option', { name: 'Tax 2026' }).click();
    // The list has only the entries in sight, and the tags of other tests can move this one out of it.
    await page.getByRole('searchbox', { name: /^Search in: \W*Tags/ }).fill('House');
    await page.getByRole('option', { name: 'House' }).click();
    const { ids } = await documentsOfServer(request, 'tags__id__all=4,3');
    await expect.poll(() => answered).toBe(true);
    await expect.poll(() => shownDocuments(page)).toEqual(ids);
  });

  test('say why loading fails, and the next filter works again', async ({ page }) => {
    let status = 500;
    await page.route(/api\/documents\/\?.*tags__id__all/, (route) =>
      route.fulfill({ status, json: { tags__id__all: ['This is no tag.'], detail: 'No.' } }),
    );
    await page.goto('documents?tags__id__all=3');
    await expect(page.getByRole('alert')).toContainText(/The server/);
    status = 400;
    await page.getByRole('button', { name: 'Try again' }).click();
    // With several filters in the address, the user must see which one is meant.
    await expect(page.getByRole('alert')).toContainText('tags__id__all: This is no tag.');
    await expect(page.getByRole('alert')).not.toContainText('detail:');
    await page.getByRole('button', { name: 'Remove all filters' }).click();
    await expect(documentCount(page)).toHaveText(allDocuments);
    await expect(page.getByRole('alert')).toHaveCount(0);
  });

  test('ask for patience when a search takes too long', async ({ page }) => {
    const json = { detail: 'The server has too many slow searches.' };
    await page.route(/api\/documents\/\?.*title_content/, (route) =>
      route.fulfill({ status: 503, headers: muchLater, json }),
    );
    await page.goto('documents?title_content=piano');
    await expect(page.getByRole('alert')).toContainText('The server cannot do this now.');
    // The server has answered, so it is not away.
    await expect(page.getByText('The server does not answer.')).toHaveCount(0);
    await page.unroute(/api\/documents\/\?.*title_content/);
    await page.getByRole('button', { name: 'Try again' }).click();
    await expect(page.getByRole('alert')).toHaveCount(0);
    await expect(page.locator('[data-document]').first()).toContainText('Piano tuning');
  });

  test('can come from a search that is not ready for all documents', async ({ page }) => {
    let warning: string | undefined = 'The search index has 60 of 100 documents.';
    await page.route(/api\/documents\/\?.*title_content/, async (route) => {
      const answer = await route.fetch();
      await route.fulfill({ response: answer, json: { ...(await answer.json()), search_warning: warning } });
    });
    await page.goto('documents?title_content=piano');
    await expect(page.locator('[data-document]').first()).toBeVisible();
    await expect(page.getByText('This search can miss documents at the moment.')).toBeVisible();
    await expect(page.getByText(warning)).toBeVisible();
    warning = undefined;
    await page.getByRole('button', { name: 'Try again' }).click();
    await expect(page.getByText('This search can miss documents at the moment.')).toHaveCount(0);
  });

  test('can miss only the names, and the page says so', async ({ page }) => {
    await showAs(page, 'table');
    await page.route('**/api/correspondents/*', (route) => route.fulfill({ status: 400, json: {} }));
    await page.goto('documents');
    await expect(documentCount(page)).toHaveText(allDocuments);
    await expect(page.getByRole('alert')).toContainText('The server does not accept this.');
    await page.unroute('**/api/correspondents/*');
    await page.getByRole('button', { name: 'Try again' }).click();
    await expect(page.getByRole('alert')).toHaveCount(0);
    await expect(page.locator('[data-document]').getByRole('button', { name: /Bank/ }).first()).toBeVisible();
  });

  test('without a document offers a way out', async ({ page }) => {
    await page.goto('documents?title__icontains=no-such-title');
    await expect(page.getByText('No document matches these filters.')).toBeVisible();
    await page.getByRole('main').getByRole('button', { name: 'Remove all filters' }).last().click();
    await expect(documentCount(page)).toHaveText(allDocuments);
  });

  test('say when the archive is empty', async ({ page }) => {
    await page.route('**/api/documents/?*', (route) =>
      route.fulfill({ json: { count: 0, next: null, previous: null, all: [], results: [] } }),
    );
    await page.goto('documents');
    await expect(page.getByText('No documents yet.')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Remove all filters' })).toHaveCount(0);
  });

  test('bring a change of somebody else without a reload', async ({ page, request }) => {
    const [one, other] = [ownDocument(106), ownDocument(107)];
    const tag = await ownTag(request, [one]);
    await page.goto(`documents?tags__id__all=${tag}`);
    await expect.poll(() => shownDocuments(page)).toEqual([one]);
    await request.patch(`api/documents/${other}/`, { data: { tags: [tag] } });
    await comeBack(page);
    await expect.poll(async () => (await shownDocuments(page)).toSorted()).toEqual([one, other].toSorted());
  });
});

test('titles of every kind fit into the list', async ({ page, request }) => {
  const [long, wide, right] = [ownDocument(108), ownDocument(109), ownDocument(110)];
  const tag = await ownTag(request, [long, wide, right]);
  const titles = {
    [long]: 'A long title with many words '.repeat(8).trim(),
    [wide]: 'W'.repeat(120),
    [right]: 'فاتورة المياه 2026',
  };
  for (const [id, title] of Object.entries(titles))
    await request.patch(`api/documents/${id}/`, { data: { title } });
  for (const width of [320, 1440]) {
    await page.setViewportSize({ width, height: 800 });
    await page.goto(`documents?tags__id__all=${tag}`);
    for (const name of ['Table', 'Large cards', 'Small cards']) {
      await form(page, name).click();
      await expect(form(page, name)).toBeChecked();
      await expect(grid(page).getByText(titles[right] ?? '')).toBeVisible();
      await expect(grid(page).getByText(titles[right] ?? '')).toHaveCSS('direction', 'rtl');
      await staysInWidth(page);
    }
  }
});

test('a list that needs long says so, and the sentence goes away with the answer', async ({ page }) => {
  await ownArchive(page);
  let answer = () => {};
  const isReady = new Promise<void>((resolve) => {
    answer = resolve;
  });
  await page.route(/\/api\/documents\/\?.*page_size=50/, async (route) => {
    await isReady;
    await route.continue();
  });
  await page.goto('documents');
  const words = page.getByText('The server needs longer than usual for this.');
  await expect(documentCount(page)).toHaveText('Loading');
  await expect(words).toHaveCount(0);
  await expect(words).toBeVisible({ timeout: 20_000 });
  answer();
  await expect(page.locator('[data-document]').first()).toBeVisible();
  await expect(words).toHaveCount(0);
});
