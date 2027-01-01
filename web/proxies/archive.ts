import { type APIRequestContext, expect, type Locator, type Page } from '@playwright/test';
import { type Account, headersOf, newUser, headers as ofAdmin, signIn } from './users.ts';

const kinds = ['document', 'tag', 'correspondent', 'documenttype', 'storagepath'];
const rights = [
  ...['view', 'add', 'change'].map((action) => `${action}_uisettings`),
  ...kinds.flatMap((kind) => ['view', 'add', 'change', 'delete'].map((action) => `${action}_${kind}`)),
  'view_paperlesstask',
];

/** A user with own documents. Each test has another one, because all share the server. */
export class Archive {
  private readonly request: APIRequestContext;
  private readonly base: string;
  readonly headers: ReturnType<typeof headersOf>;
  readonly user: Account;

  private constructor(request: APIRequestContext, base: string, user: Account) {
    this.user = user;
    this.request = request;
    this.base = `${base}/api/`;
    this.headers = headersOf(user);
  }

  /** Signs a new user in, and shows the empty list. */
  static async open(
    page: Page,
    request: APIRequestContext,
    base: string,
    more: string[] = [],
    without: string[] = [],
  ): Promise<Archive> {
    const own = rights.filter((right) => !without.includes(right));
    const user = await newUser(request, base, [...own, ...more]);
    await page.goto(`${base}/documents`);
    await signIn(page, user);
    await expect(page.getByText('No documents yet.')).toBeVisible();
    return new Archive(request, base, user);
  }

  /** Creates an object of this kind, for example of `tags`, and returns its number. */
  async create(kind: string, data: object): Promise<number> {
    const answer = await this.request.post(`${this.base}${kind}/`, { headers: this.headers, data });
    expect(answer.status()).toBe(201);
    return (await answer.json()).id;
  }

  createTag(name: string): Promise<number> {
    return this.create('tags', { name });
  }

  /** Sends a file, and waits until it is a document. */
  import(name: string, content: string | Uint8Array, more: Record<string, string> = {}) {
    return this.send('documents/post_document/', name, content, more);
  }

  /** Sends a newer file for a document. */
  addVersion(id: number, name: string, content: string | Uint8Array) {
    return this.send(`documents/${id}/update_version/`, name, content);
  }

  /** Returns the number of the document or the version. */
  private async send(
    address: string,
    name: string,
    content: string | Uint8Array,
    more: Record<string, string> = {},
  ): Promise<number> {
    const types: Record<string, string> = { pdf: 'application/pdf', eml: 'message/rfc822' };
    const mimeType = types[name.split('.').at(-1) ?? ''] ?? 'text/plain';
    const answer = await this.request.post(`${this.base}${address}`, {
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

  /** The objects of this kind that the user can see, with this filter. */
  async list(kind: string, query: string) {
    const answer = await this.request.get(`${this.base}${kind}/?${query}`, { headers: this.headers });
    expect(answer.status()).toBe(200);
    return (await answer.json()).results;
  }

  async read(id: number) {
    const address = `${this.base}documents/${id}/?full_perms=true`;
    return (await this.request.get(address, { headers: this.headers })).json();
  }

  /** Moves a document to the trash, or one of its versions. */
  async remove(id: number, version?: number): Promise<void> {
    const address = `${this.base}documents/${id}/${version === undefined ? '' : `versions/${version}/`}`;
    const answer = await this.request.delete(address, { headers: this.headers });
    expect(answer.ok()).toBe(true);
  }

  /** Changes a document, or another object of this kind. */
  async change(id: number, data: object, kind = 'documents'): Promise<void> {
    const answer = await this.request.patch(`${this.base}${kind}/${id}/`, { headers: this.headers, data });
    expect(answer.status()).toBe(200);
  }

  /** Stores all preferences of the user. */
  async savePreferences(settings: object): Promise<void> {
    const data = { settings };
    const answer = await this.request.post(`${this.base}ui_settings/`, { headers: this.headers, data });
    expect(answer.status()).toBe(200);
  }
}

export const cards = (page: Page) => page.locator('[data-document]');
export const count = (page: Page) => page.locator('h1 + [role=status]');
export const title = (page: Page) => page.getByRole('textbox', { name: 'Title' });
export const button = (place: Page | Locator, name: string | RegExp) =>
  place.getByRole('button', { name, exact: true });
