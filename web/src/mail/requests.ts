import { type QueryClient, queryOptions } from '@tanstack/react-query';
import { allPages } from '../api/all-pages.ts';
import { api, body, RequestError } from '../api/client.ts';
import { withAccess } from '../api/queries.ts';
import type { components } from '../api/schema.ts';
import { answerLimit } from '../api/server-state.ts';

type Schemas = components['schemas'];
export type MailAccount = Schemas['MailAccount'];
export type MailRule = Schemas['MailRule'];
export type MailRecord = Schemas['ProcessedMail'];
export type AccountChange = Schemas['PatchedMailAccountRequest'];
export type RuleChange = Schemas['PatchedMailRuleRequest'];

/** Everything about mails begins with this key. */
const mail = 'mail';

export const mailAccountsQuery = queryOptions({
  queryKey: [mail, 'accounts'],
  queryFn: () =>
    allPages(async (page) =>
      body(await api.GET('/api/mail_accounts/', { params: { query: { ...page, ...withAccess } } })),
    ),
});

/** In the order in which they run. */
export const mailRulesQuery = queryOptions({
  queryKey: [mail, 'rules'],
  queryFn: () =>
    allPages(async (page) =>
      body(await api.GET('/api/mail_rules/', { params: { query: { ...page, ...withAccess } } })),
    ),
});

export const recordsOnPage = 50;

/** What happened to the mails of one rule, the newest first. */
export const mailRecordsQuery = (rule: number, page: number) =>
  queryOptions({
    queryKey: [mail, 'records', rule, page],
    queryFn: async ({ signal }) =>
      body(
        await api.GET('/api/processed_mail/', {
          params: { query: { rule, ordering: '-processed', page: String(page), page_size: recordsOnPage } },
          signal,
        }),
      ),
  });

export const readMailAccount = async (id: number): Promise<MailAccount> =>
  body(
    await api.GET('/api/mail_accounts/{id}/', {
      params: { path: { id }, query: withAccess },
      signal: answerLimit(),
    }),
  );

export const createMailAccount = async (account: Schemas['MailAccountRequest']) =>
  body(await api.POST('/api/mail_accounts/', { body: account }));

export const changeMailAccount = async (id: number, change: AccountChange) =>
  body(await api.PATCH('/api/mail_accounts/{id}/', { params: { path: { id } }, body: change }));

export const readMailRule = async (id: number): Promise<MailRule> =>
  body(
    await api.GET('/api/mail_rules/{id}/', {
      params: { path: { id }, query: withAccess },
      signal: answerLimit(),
    }),
  );

export const createMailRule = async (rule: Schemas['MailRuleRequest']) =>
  body(await api.POST('/api/mail_rules/', { body: rule }));

export const changeMailRule = async (id: number, change: RuleChange) =>
  body(await api.PATCH('/api/mail_rules/{id}/', { params: { path: { id } }, body: change }));

/**
 * Signs in to the mailbox, and stores nothing. The result is the reason of the server for a sign-in that did not
 * work, or nothing. This one answer has plain text and not the usual form.
 */
export async function testMailAccount(
  account: Schemas['MailAccountTestRequest'],
): Promise<string | undefined> {
  const answer = await api.POST('/api/mail_accounts/test/', { body: account });
  const reason: unknown = answer.error;
  if (answer.response.status === 400 && typeof reason === 'string' && reason) return reason;
  body(answer);
  return undefined;
}

/** The server begins soon, and the list of tasks has the result. */
export const fetchMails = async (id: number): Promise<unknown> =>
  body(await api.POST('/api/mail_accounts/{id}/process/', { params: { path: { id } }, body: {} }));

export type MailKind = 'account' | 'rule';

/** Somebody else can be faster. Then it is gone too, and that is what the user wants. */
export async function deleteMailObject(kind: MailKind, id: number): Promise<void> {
  const params = { path: { id } };
  const answer =
    kind === 'account'
      ? await api.DELETE('/api/mail_accounts/{id}/', { params })
      : await api.DELETE('/api/mail_rules/{id}/', { params });
  if (answer.response.status !== 404) body(answer);
}

/** The server may then take these mails again. */
export async function forgetMails(ids: number[]): Promise<void> {
  body(await api.POST('/api/processed_mail/bulk_delete/', { body: { mail_ids: ids } }));
}

/** An account and its rules belong together, and so do a rule and its records. */
export const loadMailAgain = (queries: QueryClient): Promise<void> =>
  queries.invalidateQueries({ queryKey: [mail] });

export const isMissing = (error: unknown): boolean =>
  error instanceof RequestError && error.kind === 'missing';
