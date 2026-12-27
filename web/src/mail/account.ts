/** The rules of the form for a mail account, without the page. */

import type { AccountChange, MailAccount } from './requests.ts';

export type Security = 1 | 2 | 3;

/** The names are the ones of the API. */
export interface AccountFields {
  name: string;
  imap_server: string;
  imap_port: number | null;
  imap_security: Security;
  username: string;
  password: string;
  is_token: boolean;
  character_set: string;
}

/** The port that nearly every provider has for each kind of encryption. */
const usualPorts: Record<Security, number> = { 1: 143, 2: 993, 3: 143 };

export const firstAccount: AccountFields = {
  name: '',
  imap_server: '',
  imap_port: usualPorts[2],
  imap_security: 2,
  username: '',
  password: '',
  is_token: false,
  character_set: 'UTF-8',
};

export const accountFieldsOf = (account: MailAccount): AccountFields => ({
  name: account.name,
  imap_server: account.imap_server,
  imap_port: account.imap_port,
  imap_security: account.imap_security as Security,
  username: account.username,
  // The server never shows it.
  password: '',
  is_token: account.is_token,
  character_set: account.character_set,
});

/** Another encryption mostly means another port. A port that the user has chosen stays. */
export const portAfter = (port: number | null, before: Security, next: Security): number | null =>
  port === null || port === usualPorts[before] ? usualPorts[next] : port;

const ofServer = ['imap_server', 'imap_port', 'imap_security'] as const;

/** Recheck the destination if a refresh would send a new password to another server. */
export const changedDestination = (entered: AccountFields, now: AccountFields): boolean =>
  !!entered.password && ofServer.some((name) => entered[name] !== now[name]);

/** A stored password counts only for its server. So nobody can send it to another one. */
export const needsPassword = (stored: AccountFields | undefined, now: AccountFields): boolean =>
  !now.password && (!stored || ofServer.some((name) => stored[name] !== now[name]));

/** What the server gets for a change. An empty password means that the stored one stays. */
export function accountChange({ imap_port, password, ...changes }: Partial<AccountFields>): AccountChange {
  return {
    ...changes,
    ...(typeof imap_port === 'number' && { imap_port }),
    ...(password && { password }),
  };
}

/** The API has this text for a stored password. In a request, it says that the stored one counts. */
export const storedPassword = '**********';
