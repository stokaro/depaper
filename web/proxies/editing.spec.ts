import { randomBytes } from 'node:crypto';
import { type APIRequestContext, expect, type Locator, type Page, test } from '@playwright/test';
import { createPdf } from '../dev/pdf.ts';
import { modKey } from '../e2e/test.ts';
import { violations } from '../e2e/violations.ts';
import { type Account, headersOf, newUser, headers as ofAdmin, signIn } from './users.ts';

/**
 * The daily work with documents, with the real server: import, find, look, correct, next one. The tests of
 * `e2e` have the details.
 */
const places = [
  { name: 'without a proxy', base: 'http://localhost:9480' },
  { name: 'caddy, a path', base: 'https://localhost:9464/paperless' },
];

const kinds = ['document', 'tag', 'correspondent', 'documenttype', 'storagepath'];
const rights = [
  ...['view', 'add', 'change'].map((action) => `${action}_uisettings`),
  ...kinds.flatMap((kind) => ['view', 'add', 'change', 'delete'].map((action) => `${action}_${kind}`)),
  'view_paperlesstask',
];

/** A user with own documents. Each test has another one, because all share the server. */
class Archive {
  private readonly request: APIRequestContext;
  private readonly base: string;
  private readonly headers: ReturnType<typeof headersOf>;

  private constructor(request: APIRequestContext, base: string, user: Account) {
    this.request = request;
    this.base = `${base}/api/`;
    this.headers = headersOf(user);
  }

  /** Signs a new user in, and shows the empty list. */
  static async open(page: Page, request: APIRequestContext, base: string): Promise<Archive> {
    const user = await newUser(request, base, rights);
    await page.goto(`${base}/documents`);
    await signIn(page, user);
    await expect(page.getByText('No documents yet.')).toBeVisible();
    return new Archive(request, base, user);
  }

  async createTag(name: string): Promise<number> {
    const answer = await this.request.post(`${this.base}tags/`, { headers: this.headers, data: { name } });
    expect(answer.status()).toBe(201);
    return (await answer.json()).id;
  }

  /** Sends a file, and waits until it is a document. */
  async import(name: string, content: string | Uint8Array, more: Record<string, string> = {}) {
    const mimeType = name.endsWith('.pdf') ? 'application/pdf' : 'text/plain';
    const answer = await this.request.post(`${this.base}documents/post_document/`, {
      headers: this.headers,
      multipart: { document: { name, mimeType, buffer: Buffer.from(content) }, ...more },
    });
    expect(answer.status()).toBe(200);
    const task = `${this.base}tasks/?task_id=${await answer.json()}`;
    let id = 0;
    await expect(async () => {
      const [found] = (await (await this.request.get(task, { headers: ofAdmin })).json()).results;
      expect(found).toMatchObject({ status: 'success' });
      [id] = found.related_document_ids;
    }).toPass({ timeout: 60_000 });
    return id;
  }

  async read(id: number) {
    return (await this.request.get(`${this.base}documents/${id}/`, { headers: this.headers })).json();
  }

  async change(id: number, data: object): Promise<void> {
    const answer = await this.request.patch(`${this.base}documents/${id}/`, { headers: this.headers, data });
    expect(answer.status()).toBe(200);
  }
}

const cards = (page: Page) => page.locator('[data-document]');
const count = (page: Page) => page.locator('h1 + [role=status]');
const title = (page: Page) => page.getByRole('textbox', { name: 'Title' });
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });

/** Goes on with Tab until this control has the focus. At the end of the page, it goes back with Shift. */
async function tabTo(page: Page, control: Locator): Promise<void> {
  await expect(control).toBeVisible();
  let key = 'Tab';
  for (let step = 0; step < 300; step += 1) {
    if (await control.evaluate((element) => element === document.activeElement)) return;
    const before = await page.evaluateHandle(() => document.activeElement);
    await page.keyboard.press(key);
    // Firefox leaves the page after the last control, and does not come back to the first one.
    const isAtEnd = await before.evaluate(
      (last) => document.activeElement === last || document.activeElement === document.body,
    );
    if (isAtEnd && step > 0) key = 'Shift+Tab';
  }
  throw new Error(`Tab does not lead to ${control}`);
}

/** Collects what the browser refuses, and answers that nobody expects. */
function watch(page: Page): string[] {
  const problems: string[] = [];
  page.on('pageerror', (error) => problems.push(error.message));
  page.on('console', (message) => {
    if (message.type() === 'error' && !/Worker was terminated/.test(message.text()))
      problems.push(message.text());
  });
  return problems;
}

for (const { name, base } of places) {
  test.describe(name, () => {
    test('documents are found by a tag, corrected one after the other, and the list comes back', async ({
      page,
      request,
    }) => {
      const problems = watch(page);
      const archive = await Archive.open(page, request, base);
      const mark = randomBytes(4).toString('hex');
      const inbox = await archive.createTag(`Inbox ${mark}`);
      const ids: number[] = [];
      for (const [index, day] of ['2026-03-01', '2026-02-01', '2026-01-01'].entries()) {
        const more = {
          title: `Letter ${index + 1}`,
          created: day,
          ...(index < 2 && { tags: String(inbox) }),
        };
        ids.push(await archive.import(`letter-${index}.txt`, `Letter number ${index} of ${mark}\n`, more));
      }
      // Somebody else has brought them, and the open list shows them without a reload.
      await expect(count(page)).toHaveText(/3\W* documents/, { timeout: 30_000 });

      await page.getByRole('button', { name: /^Tags/ }).click();
      await page.getByRole('option', { name: new RegExp(`Inbox ${mark}`) }).click();
      await page.keyboard.press('Escape');
      await expect(cards(page)).toHaveCount(2);
      await expect(page).toHaveURL(`${base}/documents?tags__id__all=${inbox}`);
      await cards(page).first().getByRole('link', { name: 'Letter 1' }).first().click();

      await expect(title(page)).toHaveValue('Letter 1');
      await title(page).fill('Letter 1, read');
      await button(page, 'Save and open next').click();
      await expect(title(page)).toHaveValue('Letter 2');
      await title(page).fill('Letter 2, read');
      await button(page, 'Save and go to list').click();
      await expect(page).toHaveURL(`${base}/documents?tags__id__all=${inbox}`);
      await expect(cards(page).first()).toContainText('Letter 1, read');
      await expect(cards(page).nth(1)).toContainText('Letter 2, read');
      expect((await archive.read(ids[1] ?? 0)).title).toBe('Letter 2, read');
      expect(problems).toEqual([]);
    });

    test('two people change one document, and a refused number stays in its field', async ({
      page,
      request,
    }) => {
      const archive = await Archive.open(page, request, base);
      const number = 1_000_000 + Number.parseInt(randomBytes(3).toString('hex'), 16);
      const id = await archive.import('one.txt', `One ${number}\n`, { title: 'One' });
      await archive.import('two.txt', `Two ${number}\n`, { archive_serial_number: String(number) });
      await page.goto(`${base}/documents/${id}/details`);
      await title(page).fill('Mine');
      await archive.change(id, { title: 'Theirs' });
      await button(page, 'Save').click();
      await expect(page.getByText(/Theirs/).first()).toBeVisible();
      await expect(title(page)).toHaveValue('Mine');
      expect((await archive.read(id)).title).toBe('Theirs');
      await button(page, 'Keep my entry').click();
      await button(page, 'Save').click();
      await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
      expect((await archive.read(id)).title).toBe('Mine');

      // The same with the text, while the user looks at the other fields.
      const section = (name: string) => page.getByRole('link', { name, exact: true });
      await section('Content').click();
      await page.getByRole('textbox', { name: 'Content' }).fill('My text');
      await section('Details').click();
      await archive.change(id, { content: 'Their text' });
      await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange', { bubbles: true })));
      await expect(page.getByText(/Somebody else has changed the same field: \W*Content/)).toBeVisible();
      await button(page, 'Save').click();
      await expect(page).toHaveURL(`${base}/documents/${id}/content`);
      expect((await archive.read(id)).content).toBe('Their text');
      await button(page, 'Use this').click();
      await expect(page.getByRole('textbox', { name: 'Content' })).toHaveValue('Their text');
      await section('Details').click();

      const serial = page.getByRole('textbox', { name: 'Archive serial number' });
      await serial.fill(String(number));
      await button(page, 'Save').click();
      await expect(page.getByRole('alert').first()).toContainText('Archive serial number');
      await expect(serial).toHaveAttribute('aria-invalid', 'true');
      await expect(serial).toHaveValue(String(number));
      await serial.fill(String(number + 1));
      await button(page, 'Save').click();
      await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
      expect(await archive.read(id)).toMatchObject({ title: 'Mine', archive_serial_number: number + 1 });
    });

    test('a file is shown beside the fields and in the list, and nothing in it runs', async ({
      page,
      request,
    }) => {
      const problems = watch(page);
      const archive = await Archive.open(page, request, base);
      // The import refuses a text that begins like a page. This one is plain text for it.
      const text = 'Shopping list\n<img src=x onerror="document.title = \'run\'"> Tangerine\n';
      const plain = await archive.import('page.txt', text, { title: 'Plain' });
      const pdf = await archive.import('page.pdf', createPdf('Quarterly report', 'Fjord Bank', 3), {
        title: 'Report',
      });

      await page.goto(`${base}/documents/${plain}/details`);
      const preview = page.getByRole('region', { name: /^Preview/ });
      await expect(preview).toContainText('<img src=x');
      await expect(page).toHaveTitle(/^Plain/);

      await page.goto(`${base}/documents?text=synthetic`);
      await expect(cards(page)).toHaveCount(1);
      await expect(cards(page).locator('img')).toBeVisible();
      await cards(page).getByRole('link', { name: 'Report' }).first().click();
      await expect(page).toHaveURL(`${base}/documents/${pdf}/details`);
      await expect(page.locator('.textLayer .highlight').first()).toHaveText(/synthetic/i);
      await expect(page.locator('.page')).toHaveCount(3);
      expect(problems).toEqual([]);
    });

    test('words are found in the text, and a refused query stays in its field', async ({ page, request }) => {
      const archive = await Archive.open(page, request, base);
      const text = 'The water meter <i>below</i> the stairs says 4711.\n';
      await archive.import('meter.txt', text, { title: 'Reading' });
      await archive.import('rent.txt', 'The rent for the garage.\n', { title: 'Rent' });
      await page.goto(`${base}/documents`);
      await expect(cards(page)).toHaveCount(2);
      await page.getByRole('searchbox', { name: 'Title and content' }).pressSequentially('wat met');
      await expect(page).toHaveURL(/\/documents\?text=wat(\+|%20)met$/);
      await expect(cards(page)).toHaveCount(1);
      await page.getByRole('radio', { name: 'Large cards' }).click();
      await expect(cards(page).locator('mark').first()).toHaveText(/^wat/i);
      await expect(cards(page)).toContainText('<i>below</i>');

      const search = async (query: string) => {
        const field = page.getByRole('searchbox', { name: 'Full text' });
        await field.fill(query);
        await field.press('Enter');
        return field;
      };
      await page.getByRole('button', { name: /^Search in:/ }).click();
      await page.getByRole('menuitemradio', { name: 'Full text' }).click();
      await search('meters title:reading');
      await expect(cards(page)).toHaveCount(1);
      await expect(cards(page).locator('mark').first()).toHaveText('meter');
      const field = await search('invoice created:[');
      await expect(page.getByRole('alert')).toContainText('The range "[" has no closing bracket.');
      await expect(field).toHaveValue('invoice created:[');
      await expect(cards(page)).toHaveCount(0);
      await search('garage');
      await expect(cards(page)).toHaveCount(1);
      await expect(page.getByRole('alert')).toHaveCount(0);
    });

    test('the way of a document needs no mouse: upload, open, tag, save, filter, delete', async ({
      page,
      request,
    }) => {
      const archive = await Archive.open(page, request, base);
      const tag = await archive.createTag(`Garden ${randomBytes(4).toString('hex')}`);
      await page.reload();
      const { keyboard } = page;

      const chooser = page.waitForEvent('filechooser');
      await tabTo(page, button(page, 'Upload files'));
      await keyboard.press('Enter');
      const buffer = Buffer.from(`Seeds ${tag}\n`);
      await (await chooser).setFiles({ name: 'seeds.txt', mimeType: 'text/plain', buffer });
      const link = page.getByRole('region', { name: 'Import status' }).getByRole('link').first();
      await expect(link).toBeVisible({ timeout: 60_000 });
      await tabTo(page, link);
      await keyboard.press('Enter');

      await expect(title(page)).toHaveValue('seeds');
      const id = Number(/documents\/(\d+)/.exec(page.url())?.[1]);
      await tabTo(page, page.getByRole('combobox', { name: 'Tags' }));
      await keyboard.type('garden');
      await keyboard.press('ArrowDown');
      await keyboard.press('Enter');
      await keyboard.press('Escape');
      await keyboard.press(`${await modKey(page)}+s`);
      await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
      expect((await archive.read(id)).tags).toEqual([tag]);

      await tabTo(page, button(page, 'Back to the list'));
      await keyboard.press('Enter');
      await expect(cards(page)).toHaveCount(1);
      await keyboard.press('t');
      await expect(page.getByRole('dialog', { name: /^Filter/ })).toBeVisible();
      await keyboard.type('garden');
      await keyboard.press('Enter');
      await expect(page).toHaveURL(new RegExp(`tags__id__all=${tag}$`));
      await expect(count(page)).toContainText('with these filters');

      await keyboard.press('o');
      await tabTo(page, button(page, 'Delete this document'));
      await keyboard.press('Enter');
      await tabTo(page, page.getByRole('alertdialog').getByRole('button', { name: /^(?:Delete|Move)/ }));
      await keyboard.press('Enter');
      await expect(page.getByText('No document matches these filters.')).toBeVisible();
    });

    test('the pages have no violation of the accessibility rules, and fit into 320 pixels', async ({
      page,
      request,
    }) => {
      const archive = await Archive.open(page, request, base);
      const tag = await archive.createTag(`Garden ${randomBytes(4).toString('hex')}`);
      const id = await archive.import('letter.txt', `Seeds ${tag}\n`, { title: 'Seeds', tags: String(tag) });
      for (const colorScheme of ['light', 'dark'] as const) {
        await page.emulateMedia({ colorScheme });
        for (const width of [1440, 320]) {
          await page.setViewportSize({ width, height: 800 });
          for (const path of ['documents', `documents/${id}/details`, `documents/${id}/content`]) {
            await page.goto(`${base}/${path}`);
            await expect(
              (path === 'documents' ? cards(page) : page.getByRole('textbox')).first(),
            ).toBeVisible();
            expect(await violations(page), `${path}, ${width}, ${colorScheme}`).toEqual([]);
            expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
          }
        }
      }
    });
  });
}
