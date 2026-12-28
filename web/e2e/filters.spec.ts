import type { Page } from '@playwright/test';
import {
  allDocuments,
  asUser,
  documentCount,
  documentsOfServer,
  expect,
  shownDocuments,
  test,
} from './test.ts';

const bar = (page: Page) => page.getByRole('region', { name: 'Filters' });
const open = (page: Page, name: string) =>
  bar(page)
    .getByRole('button', { name: new RegExp(`^${name}`) })
    .click();
const entry = (page: Page, name: string | RegExp) => page.getByRole('option', { name });
const listIsReady = (page: Page) => expect(documentCount(page)).not.toHaveText('Loading');

test.describe('the filter by text', () => {
  test('follows the third letter, and not the second', async ({ page }) => {
    await page.goto('documents');
    await expect(documentCount(page)).toHaveText(allDocuments);
    const field = page.getByRole('searchbox', { name: 'Title and content' });
    await field.pressSequentially('pi');
    await expect(page.getByText('From three letters on.')).toBeVisible();
    await page.waitForTimeout(800);
    await expect(page).toHaveURL(/\/documents$/);
    await field.pressSequentially('ano');
    await expect(page).toHaveURL(/\/documents\?text=piano$/);
    await expect(documentCount(page)).toContainText('with these filters');
    await expect(page.locator('[data-document]').first()).toContainText('Piano tuning');
  });

  test('gives one step back for one search', async ({ page }) => {
    await page.goto('documents?sort=title');
    await listIsReady(page);
    const field = page.getByRole('searchbox', { name: 'Title and content' });
    await field.pressSequentially('pian');
    await expect(page).toHaveURL(/&text=pian$/);
    await field.pressSequentially('o');
    await expect(page).toHaveURL(/&text=piano$/);
    await page.goBack();
    await expect(page).toHaveURL(/\/documents\?sort=title$/);
    await expect(field).toHaveValue('');
  });

  test('keeps every letter, also when the list follows while the user types', async ({ page }) => {
    await page.goto('documents');
    await listIsReady(page);
    const field = page.getByRole('searchbox', { name: 'Title and content' });
    // The pauses are around the time after which the list follows.
    for (const [index, letter] of [...'piano tuning'].entries()) {
      await page.keyboard.type(letter);
      await page.waitForTimeout(460 + (index % 6) * 20);
    }
    await expect(field).toHaveValue('piano tuning');
    await expect(page).toHaveURL(/\?text=piano(\+|%20)tuning$/);
  });

  test('searches two letters with Enter, and Escape removes them', async ({ page }) => {
    await page.goto('documents');
    const field = page.getByRole('searchbox', { name: 'Title and content' });
    await field.fill('no');
    await field.press('Enter');
    await expect(page).toHaveURL(/\?text=no$/);
    // The list follows the typing after half a second, and that must not take the search away.
    await page.waitForTimeout(800);
    await expect(page).toHaveURL(/\?text=no$/);
    // The hint about three letters would be wrong now.
    await expect(page.getByText('From three letters on.')).toHaveCount(0);
    await field.press('Escape');
    await expect(page).toHaveURL(/\/documents$/);
    await expect(field).toHaveValue('');
  });

  test('takes another field of the document and keeps the words', async ({ page }) => {
    await page.goto('documents?title_content=piano');
    await page.getByRole('button', { name: /^Search in:/ }).click();
    await page.getByRole('menuitemradio', { name: 'Title', exact: true }).click();
    await expect(page).toHaveURL(/\?title_search=piano$/);
    await expect(page.getByRole('searchbox', { name: 'Title' })).toHaveValue('piano');
  });

  test('sends a query only with Enter', async ({ page }) => {
    await page.goto('documents?text=piano');
    await page.getByRole('button', { name: /^Search in:/ }).click();
    await page.getByRole('menuitemradio', { name: 'Full text' }).click();
    const field = page.getByRole('combobox', { name: 'Full text' });
    await expect(field).toHaveValue('piano');
    // Until then, no filter is there, and nothing says that there is one.
    await expect(page).toHaveURL(/\/documents$/);
    await field.fill('piano tuning');
    await page.waitForTimeout(800);
    await expect(page).toHaveURL(/\/documents$/);
    await field.press('Enter');
    await expect(page).toHaveURL(/\?query=piano(\+|%20)tuning$/);
    await expect(page.locator('[data-document]').first()).toContainText('Piano tuning');
  });

  test('offers whole words for the end of a query', async ({ page }) => {
    await page.goto('documents');
    await page.getByRole('button', { name: /^Search in:/ }).click();
    await page.getByRole('menuitemradio', { name: 'Full text' }).click();
    const field = page.getByRole('combobox', { name: 'Full text' });
    const words = page.getByRole('option');
    await field.pressSequentially('piano t');
    await page.waitForTimeout(500);
    await expect(words).toHaveCount(0);

    await field.press('u');
    await expect(words.filter({ hasText: /^tuning$/ })).toBeVisible();
    // A screen reader hears how many there are.
    await expect(page.locator('[data-live-announcer]')).toContainText(/\d+ options? available/);
    await field.press('n');
    await expect(words).toHaveText(['tuning']);
    await field.press('ArrowDown');
    await field.press('Enter');
    await expect(field).toHaveValue('piano tuning');
    await expect(words).toHaveCount(0);
    await expect(page).toHaveURL(/\/documents$/);
    await field.press('Enter');
    await expect(page).toHaveURL(/\?query=piano(\+|%20)tuning$/);

    // Escape closes the list first, and then it empties the field.
    await field.press('End');
    await field.pressSequentially(' pia');
    await expect(words.filter({ hasText: /^piano$/ })).toBeVisible();
    await field.press('Escape');
    await expect(words).toHaveCount(0);
    await expect(field).toHaveValue('piano tuning pia');
    await field.press('Escape');
    await expect(field).toHaveValue('');
  });

  test('searches with Enter, also while words are offered', async ({ page }) => {
    await page.goto('documents?query=piano');
    const field = page.getByRole('combobox', { name: 'Full text' });
    await field.press('End');
    await field.pressSequentially(' tun');
    await expect(page.getByRole('option')).toHaveText(['tuning']);
    await field.press('Enter');
    await expect(page).toHaveURL(/\?query=piano(\+|%20)tun$/);
    await expect(page.getByRole('option')).toHaveCount(0);

    // With a finger or a mouse.
    await field.press('End');
    await field.press('i');
    await page.getByRole('option', { name: 'tuning' }).click();
    await expect(field).toHaveValue('piano tuning');
    await expect(field).toBeFocused();
  });

  test('takes a query before the script for the words is there, and loses no letter', async ({ page }) => {
    let send = () => {};
    const isSent = new Promise<void>((done) => {
      send = done;
    });
    await page.route('**/assets/query-field-*.js', async (route) => {
      await isSent;
      await route.continue();
    });
    await page.goto('documents');
    await page.getByRole('button', { name: /^Search in:/ }).click();
    await page.getByRole('menuitemradio', { name: 'Full text' }).click();
    const plain = page.getByRole('searchbox', { name: 'Full text' });
    await expect(plain).toBeFocused();
    await plain.pressSequentially('piano');
    const script = page.waitForResponse('**/assets/query-field-*.js');
    send();
    await (await script).finished();
    await page.waitForTimeout(300);
    // The other field does not come while somebody types.
    await expect(plain).toBeFocused();
    await plain.pressSequentially(' tun');
    await plain.press('Enter');
    await expect(page).toHaveURL(/\?query=piano(\+|%20)tun$/);
    await plain.blur();
    await expect(page.getByRole('combobox', { name: 'Full text' })).toHaveValue('piano tun');
  });

  test('keeps the focus when the field with the words comes', async ({ page }) => {
    let send = () => {};
    const isSent = new Promise<void>((done) => {
      send = done;
    });
    await page.route('**/assets/query-field-*.js', async (route) => {
      await isSent;
      await route.continue();
    });
    await page.goto('documents');
    await page.getByRole('button', { name: /^Search in:/ }).click();
    await page.getByRole('menuitemradio', { name: 'Full text' }).click();
    await expect(page.getByRole('searchbox', { name: 'Full text' })).toBeFocused();
    send();
    await expect(page.getByRole('combobox', { name: 'Full text' })).toBeFocused();
  });

  for (const action of ['selection', 'composition']) {
    test(`keeps the ${action} in a query when the words arrive`, async ({ page }) => {
      let send = () => {};
      const isSent = new Promise<void>((done) => {
        send = done;
      });
      await page.route('**/assets/query-field-*.js', async (route) => {
        await isSent;
        await route.continue();
      });
      await page.goto('documents?query=piano', { waitUntil: 'domcontentloaded' });
      const plain = page.getByRole('searchbox', { name: 'Full text' });
      const query = page.getByRole('combobox', { name: 'Full text' });
      await plain.focus();
      await plain.evaluate((input: HTMLInputElement) => input.setSelectionRange(1, 4, 'backward'));
      if (action === 'composition') await plain.dispatchEvent('compositionstart');
      const script = page.waitForResponse('**/assets/query-field-*.js');
      send();
      await (await script).finished();
      if (action === 'composition') {
        await page.waitForTimeout(300);
        await expect(plain).toBeFocused();
        await plain.dispatchEvent('compositionend');
        await plain.blur();
        await expect(query).toHaveValue('piano');
      } else {
        await expect(query).toBeFocused();
        await expect(query).toHaveJSProperty('selectionDirection', 'backward');
        await page.keyboard.insertText('X');
        await expect(query).toHaveValue('pXo');
      }
    });
  }

  test('keeps the chosen word in sight, and the list open while somebody types on', async ({ page }) => {
    const words = Array.from({ length: 10 }, (_, index) => `wonderful${index}`);
    await page.route('**/api/search/autocomplete/**', (route) => route.fulfill({ json: words }));
    await page.goto('documents?query=piano');
    const field = page.getByRole('combobox', { name: 'Full text' });
    const list = page.getByRole('listbox');
    // Only somebody who types needs words.
    await field.click();
    await page.waitForTimeout(500);
    await expect(list).toHaveCount(0);

    await field.press('End');
    await field.pressSequentially(' wo');
    await expect(list).toBeVisible();
    const hasClosed = await list.evaluateHandle((element) => {
      const closed = { isTrue: false };
      new MutationObserver(() => {
        closed.isTrue ||= !element.isConnected;
      }).observe(document.body, { childList: true, subtree: true });
      return closed;
    });
    for (const letter of 'nderf') {
      await field.press(letter);
      await page.waitForTimeout(300);
    }
    expect(await hasClosed.evaluate(({ isTrue }) => isTrue)).toBe(false);

    for (const word of words) {
      await field.press('ArrowDown');
      const chosen = page.getByRole('option', { name: word });
      await expect(chosen).toHaveAttribute('data-focused', 'true');
      await expect(chosen).toBeInViewport({ ratio: 1 });
    }
  });

  test('finds serial numbers', async ({ page, request }) => {
    const { ids } = await documentsOfServer(request, 'archive_serial_number__gt=10500');
    await page.goto('documents');
    await page.getByRole('button', { name: /^Search in:/ }).click();
    await page.getByRole('menuitemradio', { name: 'Serial number' }).click();
    await page.getByRole('button', { name: /^Serial number:/ }).click();
    await page.getByRole('menuitemradio', { name: 'is greater than' }).click();
    await page.getByRole('textbox', { name: 'Serial number' }).fill('10500');
    await expect(page).toHaveURL(/\?archive_serial_number__gt=10500$/);
    await expect.poll(() => shownDocuments(page)).toEqual(ids);
    await page.getByRole('button', { name: /^Serial number:/ }).click();
    await page.getByRole('menuitemradio', { name: 'is missing', exact: true }).click();
    await expect(page).toHaveURL(/\?archive_serial_number__isnull=(1|true)$/);
  });
});

test.describe('the menu of the tags', () => {
  test('takes all or one of the tags', async ({ page, request }) => {
    await page.goto('documents');
    await open(page, 'Tags');
    await entry(page, 'Tax 2026').click();
    // The list has only the entries in sight, and the tags of other tests can move this one out of it.
    await page.getByRole('searchbox', { name: /^Search in: \W*Tags/ }).fill('House');
    await entry(page, 'House').click();
    await expect(page).toHaveURL(/\?tags__id__all=3(,|%2C)4$/);
    const all = await documentsOfServer(request, 'tags__id__all=3,4');
    await expect(documentCount(page)).toContainText(String(all.count));
    await page.getByRole('radio', { name: 'One of these tags' }).click();
    await expect(page).toHaveURL(/\?tags__id__in=3(,|%2C)4$/);
    const any = await documentsOfServer(request, 'tags__id__in=3,4');
    expect(any.count).toBeGreaterThan(all.count);
    await page.keyboard.press('Escape');
    await expect.poll(() => shownDocuments(page)).toEqual(any.ids);
  });

  test('goes from chosen to excluded and to nothing', async ({ page }) => {
    await page.goto('documents');
    await open(page, 'Tags');
    const house = entry(page, 'House');
    await house.click();
    await expect(page).toHaveURL(/\?tags__id__all=4$/);
    await expect(house).toHaveAttribute('aria-selected', 'true');
    await house.click();
    await expect(page).toHaveURL(/\?tags__id__none=4$/);
    await expect(entry(page, /House.*excluded/)).toBeVisible();
    await house.click();
    await expect(page).toHaveURL(/\/documents$/);
    await expect(house).toHaveAttribute('aria-selected', 'false');
  });

  test('drops the child when its parent is excluded', async ({ page }) => {
    await page.route('**/api/tags/*', async (route) => {
      const answer = await (await route.fetch()).json();
      for (const tag of answer.results) if (tag.id === 5) tag.parent = 4;
      await route.fulfill({ json: answer });
    });
    await page.goto('documents?tags__id__all=4,5');
    await open(page, 'Tags');
    await entry(page, 'House').click();
    await expect(page).toHaveURL(/\?tags__id__none=4$/);
  });

  test('is used with the keyboard only', async ({ page }) => {
    await page.goto('documents');
    await listIsReady(page);
    const button = bar(page).getByRole('button', { name: /^Tags/ });
    await button.focus();
    await page.keyboard.press('Enter');
    await expect(page.getByRole('searchbox', { name: /^Search in/ })).toBeFocused();
    await page.keyboard.type('warr');
    await expect(page.getByRole('option')).toHaveCount(1);
    await page.keyboard.press('Enter');
    await expect(page).toHaveURL(/\?tags__id__all=8$/);
    await expect(page.getByRole('dialog')).toHaveCount(0);
    await expect(button).toBeFocused();
    await expect(button).toHaveAccessibleName(/Tags Warranty/);

    await page.keyboard.press('Enter');
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('Enter');
    await expect(page).toHaveURL(/\?is_tagged=0$/);
    await page.keyboard.press('Escape');
    await expect(button).toBeFocused();
  });

  test('stays usable with 5,000 tags', async ({ page }) => {
    await page.route('**/api/tags/*', async (route) => {
      const answer = await (await route.fetch()).json();
      const [example] = answer.results;
      const results = Array.from({ length: 5000 }, (_, index) => ({
        ...example,
        id: index + 1,
        name: `Tag number ${index + 1}`,
        parent: null,
        children: [],
      }));
      await route.fulfill({ json: { ...answer, count: 5000, next: null, results } });
    });
    await page.goto('documents');
    await open(page, 'Tags');
    await expect(page.getByRole('option').nth(3)).toBeVisible();
    expect(await page.getByRole('option').count()).toBeLessThan(60);
    await page.getByRole('searchbox', { name: /^Search in/ }).fill('number 4711');
    await page.keyboard.press('Enter');
    await expect(page).toHaveURL(/\?tags__id__all=4711$/);
  });
});

test.describe('the other menus', () => {
  test('turn "without a correspondent" around', async ({ page, request }) => {
    await page.goto('documents');
    await open(page, 'Correspondent');
    await entry(page, 'No correspondent').click();
    await expect(page).toHaveURL(/\?correspondent__isnull=1$/);
    await page.getByRole('radio', { name: 'None of these' }).click();
    await expect(page).toHaveURL(/\?correspondent__isnull=0$/);
    const { ids, results } = await documentsOfServer(request, 'correspondent__isnull=false');
    await expect.poll(() => shownDocuments(page)).toEqual(ids);
    expect(results.every(({ correspondent }) => correspondent !== null)).toBe(true);
  });

  test('find a name without its accents', async ({ page }) => {
    await page.route('**/api/correspondents/*', async (route) => {
      const answer = await (await route.fetch()).json();
      answer.results[0].name = 'Müller GmbH';
      await route.fulfill({ json: answer });
    });
    await page.goto('documents');
    await open(page, 'Correspondent');
    await page.getByRole('searchbox', { name: /^Search in/ }).fill('muller');
    await expect(page.getByRole('option')).toHaveCount(1);
    await expect(entry(page, 'Müller GmbH')).toBeVisible();
  });

  test('say how many documents of the list each entry has', async ({ page, request }) => {
    const { count } = await documentsOfServer(request, 'tags__id__all=3&document_type__id__in=1');
    const { results } = await documentsOfServer(request, 'tags__id__all=3');
    expect(results.length).toBeGreaterThan(0);
    const types = await (await request.get('api/document_types/')).json();
    await page.goto('documents?tags__id__all=3');
    await listIsReady(page);
    await open(page, 'Document type');
    const { name } = types.results.find(({ id }: { id: number }) => id === 1);
    await expect(entry(page, new RegExp(`^${name}`))).toContainText(String(count));
  });
});

/** Each parameter that a filter of the bar reads, and what the bar says about it. */
const addresses: [string, RegExp][] = [
  ['text=piano', /^piano$/],
  ['title_search=piano', /^piano$/],
  ['query=piano', /^piano$/],
  ['title__icontains=piano', /^piano$/],
  ['title_content=piano', /^piano$/],
  ['mime_type=pdf', /^pdf$/],
  ['archive_serial_number=1781', /^1781$/],
  ['archive_serial_number__gt=9000', /^9000$/],
  ['archive_serial_number__lt=2000', /^2000$/],
  ['archive_serial_number__isnull=1', /is missing/],
  ['archive_serial_number__isnull=0', /is present/],
  ['has_duplicates=1', /Has duplicates/],
  ['tags__id__all=3,4', /Tags\s*2/],
  ['tags__id__in=3,4', /Tags\s*2/],
  ['tags__id__none=3', /Tags\s*Tax 2026/],
  ['is_tagged=0', /No tags/],
  ['is_tagged=1', /With tags/],
  ['is_in_inbox=1', /In the inbox/],
  ['correspondent__id=3', /Cobalt Telecom/],
  ['correspondent__id__in=3', /Cobalt Telecom/],
  ['correspondent__id__none=3', /Not \W*Cobalt Telecom/],
  ['correspondent__isnull=1', /No correspondent/],
  ['document_type__id__in=1,2', /Document type\s*2/],
  ['document_type__isnull=1', /No document type/],
  ['storage_path__id__in=1', /By year/],
  ['storage_path__isnull=1', /No storage path/],
  ['owner__id__in=2', /Owner\s*bert/],
  ['owner__id__none=2', /Owner\s*Not \W*bert/],
  ['owner__isnull=1', /No owner/],
  ['created__date__gte=2026-01-01', /Dates\s*from \W*Jan 1, 2026/],
  ['created__date__lte=2020-12-31', /Dates\s*until \W*Dec 31, 2020/],
  ['query=created:"this year"', /Dates\s*This year/],
  ['added__date__gte=2026-01-01', /Dates\s*Added: \W*from \W*Jan 1, 2026/],
  ['shared_by__id=2', /Owner\s*Shared by \W*bert/],
  ['created__month=1', /Date in \W*January\W* of any year/],
  ['id__in=33,34', /ID\W*33, 34/],
];

test('every parameter of an address is visible in the bar, and the list is the one of the API', async ({
  page,
  request,
}) => {
  test.slow();
  for (const [query, words] of addresses) {
    // 1 is a number in these, and a yes in all others.
    const isNumber = /__(id|month)/.test(query);
    const question = isNumber ? query : query.replace(/=1$/, '=true').replace(/=0$/, '=false');
    await page.goto(`documents?${query}`);
    // Other tests change documents at the same time. The page follows after 20 seconds at most.
    await expect(async () => {
      expect(await shownDocuments(page), query).toEqual((await documentsOfServer(request, question)).ids);
    }).toPass({ timeout: 30_000 });
    const says = () =>
      bar(page).evaluate((element) =>
        [element.textContent, ...[...element.querySelectorAll('input')].map(({ value }) => value)].map(
          (text) =>
            text
              .replaceAll(/[\u2068\u2069]/g, '')
              .replaceAll(/\s+/g, ' ')
              .trim(),
        ),
      );
    await expect
      .poll(async () => (await says()).some((text) => words.test(text)), `${query} ${await says()}`)
      .toBe(true);
    await expect(page.getByRole('button', { name: 'Remove all filters' }).first(), query).toBeVisible();
  }
});

test.describe('a filter that the server refuses', () => {
  test.use({ expectedMessages: [/400/] });

  test('shows the reason and keeps the text', async ({ page }) => {
    await page.route(/api\/documents\/\?.*query=/, (route) =>
      route.fulfill({ status: 400, json: { query: ['The query ends too early.'] } }),
    );
    await page.goto('documents?query=invoice%20created:%5B');
    await expect(page.getByRole('alert')).toContainText('The query ends too early.');
    await expect(page.getByRole('combobox', { name: 'Full text' })).toHaveValue('invoice created:[');
    await expect(documentCount(page)).toHaveText('');
  });
});

test('a user sees no menu for what the rights hide, but every filter that works', async ({ page }) => {
  await asUser(page, { permissions: ['view_uisettings', 'view_document', 'view_tag'] });
  await page.goto('documents?correspondent__id__in=3');
  await listIsReady(page);
  await expect(bar(page).getByRole('button', { name: /^Tags/ })).toBeVisible();
  await expect(bar(page).getByRole('button', { name: /^Document type/ })).toHaveCount(0);
  await expect(bar(page)).toContainText(/Correspondent\W*ID 3/);
});

test('a phone counts the active filters and shows their menus on request', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('documents?correspondent__id__in=2');
  const menu = (name: RegExp) => bar(page).getByRole('button', { name });
  await expect(menu(/^Correspondent/)).toHaveCount(0);
  await expect(menu(/^Tags/)).toHaveCount(0);
  const more = menu(/^Filters/);
  await expect(more).toHaveText(/Filters \(\W?1\W?\)/);
  await expect(more).toHaveAttribute('aria-expanded', 'false');
  await more.click();
  await expect(more).toHaveAttribute('aria-expanded', 'true');
  await menu(/^Tags/).click();
  await page.getByRole('option', { name: /^School/ }).click();
  await page.keyboard.press('Escape');
  await more.click();
  await expect(menu(/^Document type/)).toHaveCount(0);
  await expect(menu(/^Tags/)).toHaveCount(0);
  await expect(more).toHaveText(/Filters \(\W?2\W?\)/);
  await more.click();
  await expect(menu(/^Tags/).first()).toBeVisible();

  // The menu stays open while its filter goes through "excluded" to "gone", and it stays in the bar.
  await menu(/^Tags/).first().click();
  await page.getByRole('option', { name: /^School/ }).click();
  await expect(page).toHaveURL(/tags__id__none=/);
  await page.getByRole('option', { name: /^School/ }).click();
  await expect(page).not.toHaveURL(/tags__id/);
  await expect(page.getByRole('option', { name: /^School/ })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(menu(/^Tags/)).toBeFocused();
});

test('the controls fit beside the document count on a small desktop', async ({ page }) => {
  for (const width of [768, 900, 1024, 1200]) {
    await page.setViewportSize({ width, height: 800 });
    for (const search of ['', '?tags__id__all=8&correspondent__id__in=1&document_type__id__in=2']) {
      await page.goto(`documents${search}`);
      await expect(page.locator('[data-document]').first()).toBeVisible();
      const header = page.getByRole('main').locator('header').first();
      expect((await header.boundingBox())?.height, String(width)).toBeLessThanOrEqual(search ? 150 : 110);
      await expect(page.getByRole('button', { name: /^Order:/ })).toBeVisible();
      if (search) {
        for (const name of [/^Tags/, /^Correspondent/, /^Document type/]) {
          await expect(bar(page).getByRole('button', { name }).first()).toBeVisible();
        }
      } else {
        const more = bar(page).getByRole('button', { name: 'More filters' });
        await more.click();
        await expect(bar(page).getByRole('button', { name: /^Owner/ })).toBeVisible();
      }
    }
  }
});
