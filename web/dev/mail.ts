import type { components } from '../src/api/schema.ts';
import type { Archive } from './archive.ts';

type Schemas = components['schemas'];
type MailAccount = Schemas['MailAccount'];
type MailRule = Schemas['MailRule'];
type MailRecord = Schemas['ProcessedMail'];

const json = (body: unknown, status = 200): Response => Response.json(body, { status });
const refused = (field: string, reason: string) => json({ [field]: [reason] }, 400);
const plain = (text: string, status: number) =>
  new Response(text, { status, headers: { 'Content-Type': 'text/plain; charset=utf-8' } });
const hidden = '**********';

const account = (id: number, name: string, server: string, more: Partial<MailAccount> = {}): MailAccount => ({
  id,
  name,
  imap_server: server,
  imap_port: 993,
  imap_security: 2,
  username: `${name.split(' ')[0]?.toLowerCase()}@example.org`,
  password: hidden,
  is_token: false,
  character_set: 'UTF-8',
  account_type: 1,
  expiration: null,
  owner: 1,
  ...more,
});

const rule = (id: number, name: string, more: Partial<MailRule> = {}): MailRule => ({
  id,
  name,
  account: 1,
  enabled: true,
  order: id - 1,
  stop_processing: false,
  folder: 'INBOX',
  maximum_age: 30,
  filter_from: null,
  filter_to: null,
  filter_subject: null,
  filter_body: null,
  consumption_scope: 1,
  attachment_type: 1,
  pdf_layout: 0,
  filter_attachment_filename_include: null,
  filter_attachment_filename_exclude: null,
  action: 3,
  action_parameter: null,
  assign_title_from: 1,
  assign_tags: [],
  assign_document_type: null,
  assign_correspondent_from: 1,
  assign_correspondent: null,
  assign_owner_from_rule: true,
  owner: 1,
  ...more,
});

const subjects = ['Your invoice for May', 'Statement of the account', 'Parking permit', 'Delivery note 4711'];
const longReason =
  'Depaper cannot read the file "scan of the contract with all annexes and signatures.pages", because it knows ' +
  'no program for this type. The other files of the mail are in the archive. The mail stays on the server.';

/** The first mail of the first rule has no date, and some have a note or an error. */
const record = (id: number): MailRecord => {
  const status = id % 7 === 0 ? 'FAILED' : id % 5 === 0 ? 'PROCESSED_WO_CONSUMPTION' : 'SUCCESS';
  const day = `${id > 28 ? '05' : '04'}-${String(1 + (id % 28)).padStart(2, '0')}`;
  return {
    id,
    owner: 1,
    rule: 1,
    folder: 'INBOX',
    uid: String(1000 + id),
    subject: id === 3 ? '' : (subjects[id % subjects.length] ?? ''),
    received:
      id === 60 ? '1900-01-01T00:00:00+00:53:28' : `2026-${day}T08:${String(id % 60).padStart(2, '0')}:00Z`,
    processed: `2026-${day}T09:${String(id % 60).padStart(2, '0')}:00Z`,
    status,
    error: status === 'SUCCESS' ? null : id % 14 === 0 ? longReason : 'This file is empty.',
  };
};

export interface MailData {
  accounts: MailAccount[];
  rules: MailRule[];
  records: MailRecord[];
}

/** Two accounts with rules, and one of somebody else that is only shared for viewing. */
export const createMail = (): MailData => ({
  accounts: [
    account(1, 'Home invoices', 'imap.example.org'),
    account(2, 'Scanner in the office', 'mail.example.net', {
      imap_security: 3,
      imap_port: 143,
      owner: null,
    }),
    account(3, 'Accounting', 'outlook.example.com', { account_type: 3, is_token: true, owner: 2 }),
  ],
  rules: [
    rule(1, 'Invoices of the bank', { filter_from: 'bank.example.org', assign_tags: [2] }),
    rule(2, 'Everything else', { action: 2, action_parameter: 'Archive/2026', enabled: false }),
    rule(3, 'Scans', { account: 3, owner: 2, consumption_scope: 3 }),
  ],
  records: Array.from({ length: 60 }, (_, index) => record(index + 1)),
});

interface Reader {
  id: number;
  /** Nothing for a superuser. */
  rights: string[] | undefined;
}

type ListAnswer = (results: unknown[], url: URL) => Response;

const kinds = {
  mail_accounts: 'mailaccount',
  mail_rules: 'mailrule',
  processed_mail: 'processedmail',
} as const;
export type MailResource = keyof typeof kinds;
export const isMailResource = (name: string): name is MailResource => name in kinds;
const actionOf: Record<string, string> = { GET: 'view', POST: 'add', PATCH: 'change', DELETE: 'delete' };

/** The rules of the server that the page meets. The tests of the server look at all of them. */
export async function answerMail(
  { mail }: Archive,
  resource: MailResource,
  id: string | undefined,
  action: string | undefined,
  request: Request,
  { id: reader, rights }: Reader,
  list: ListAnswer,
): Promise<Response> {
  const has = (verb: string) => !rights || rights.includes(`${verb}_${kinds[resource]}`);
  const { method } = request;
  if (resource === 'mail_accounts' && id === 'test') return testLogin(mail, await request.json());
  if (!has(id === 'bulk_delete' ? 'delete' : (actionOf[method] ?? 'view')))
    return json({ detail: 'No.' }, 403);
  const isOwn = (owner: number | null) => !rights || owner === null || owner === reader;
  const url = new URL(request.url);
  if (resource === 'processed_mail') {
    if (id === 'bulk_delete') {
      const { mail_ids: gone } = (await request.json()) as { mail_ids: number[] };
      mail.records = mail.records.filter((one) => !gone.includes(one.id));
      return json({ result: 'OK', deleted_mail_ids: gone });
    }
    const of = mail.records.filter((one) => one.rule === Number(url.searchParams.get('rule')));
    return list(
      of.sort((a, b) => b.processed.localeCompare(a.processed)),
      url,
    );
  }

  const shown = <Item extends MailAccount | MailRule>(item: Item) => {
    const isFree = isOwn(item.owner);
    return {
      ...item,
      user_access: {
        view: true,
        change: isFree && has('change'),
        delete: isFree && has('delete'),
        share: isFree && has('change'),
      },
      permissions: { view: { users: [], groups: [] }, change: { users: [], groups: [] } },
    };
  };
  const items: (MailAccount | MailRule)[] = resource === 'mail_accounts' ? mail.accounts : mail.rules;
  const found = items.find((one) => String(one.id) === id);
  if (id && !found) return json({ detail: 'Not found.' }, 404);
  if (method === 'GET') return found ? json(shown(found)) : list(items.map(shown), url);
  if (found && action !== 'process' && !isOwn(found.owner)) return json({ detail: 'No.' }, 403);
  if (method === 'DELETE' && found) {
    if (resource === 'mail_accounts') {
      mail.accounts = mail.accounts.filter((one) => one !== found);
      mail.rules = mail.rules.filter((one) => one.account !== found.id);
    } else mail.rules = mail.rules.filter((one) => one !== found);
    return new Response(null, { status: 204 });
  }
  const sent = (await request.json().catch(() => ({}))) as Record<string, unknown>;
  if (action === 'process' && found)
    return isOwn(found.owner) ? json({ result: 'OK' }) : json({ detail: 'No.' }, 403);

  const isTaken = items.some((one) => one.name === sent.name && one !== found);
  if (isTaken) return refused('name', 'Another entry has this name.');
  if ((sent.action === 2 || sent.action === 5) && !sent.action_parameter)
    return refused('action_parameter', 'This action needs a folder or a keyword.');
  if (sent.password !== undefined) sent.password = hidden;
  if (found) {
    Object.assign(found, sent);
    return json(shown(found));
  }
  const next = Math.max(0, ...items.map((one) => one.id)) + 1;
  const created =
    resource === 'mail_accounts' ? { ...account(next, '', ''), ...sent } : { ...rule(next, ''), ...sent };
  Object.assign(created, { owner: reader });
  items.push(created as MailAccount & MailRule);
  return json(shown(created as MailAccount), 201);
}

/** Every password works but `wrong`, and so does every server but `nowhere.example.org`. */
function testLogin({ accounts }: MailData, sent: Record<string, unknown>): Response {
  const stored = accounts.find(({ id }) => id === sent.id);
  const isHidden = /^\*+$/.test(String(sent.password));
  if (isHidden && (!stored || stored.imap_server !== sent.imap_server))
    return refused('password', 'Enter the password again.');
  if (sent.password === 'wrong')
    return plain('The mail server did not accept the user name or the password.', 400);
  if (sent.imap_server === 'nowhere.example.org')
    return plain(
      'Depaper cannot sign in to this mail server. Check the server, the port and the security.',
      400,
    );
  return json({ success: true });
}
