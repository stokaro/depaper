import type { Myself } from '../api/client.ts';

/** The server puts so many documents into one mail at most. */
export const mostMailed = 100;

/** Whether an administrator has set up a mail server. */
export const canMail = ({ settings }: Pick<Myself, 'settings'>): boolean => settings.email_enabled === true;
