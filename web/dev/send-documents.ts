/** Mails with documents of the synthetic archive. None of them leaves. */

import { setTimeout as wait } from 'node:timers/promises';
import type { components } from '../src/api/schema.ts';
import type { Document } from './changes.ts';

type Mail = components['schemas']['EmailDocumentsRequest'];

const answer = (body: object, status = 200, headers = {}) => Response.json(body, { status, headers });

/** What a test wants to see stands in the address before the `@`. */
const ends = {
  refused: () => answer({ detail: 'The mail was not sent. The log of the server has the reason.' }, 500),
  many: () =>
    answer({ detail: 'Too many requests. Try again in 125 seconds.' }, 429, { 'Retry-After': '125' }),
  away: () => new Response(null, { status: 504 }),
};
/** Milliseconds for an address that begins with `slow`. */
const long = 1500;

export async function sendMail(
  { documents: ids, addresses, subject, message }: Mail,
  visible: readonly Document[],
  onSent: (document: Document, addresses: string) => void,
): Promise<Response> {
  const all = addresses.split(',').map((address) => address.trim());
  const wrong = all.find((address) => !/^\S+@\S+$/.test(address));
  if (wrong !== undefined) return answer({ addresses: [`“${wrong}” is not a mail address.`] }, 400);
  if (!subject.trim()) return answer({ subject: ['This field may not be empty.'] }, 400);
  if (!message.trim()) return answer({ message: ['This field may not be empty.'] }, 400);
  const documents = visible.filter(({ id }) => ids.includes(id));
  if (documents.length < new Set(ids).size)
    return answer({ detail: 'You cannot see one of these documents.' }, 403);
  const [name = ''] = (all[0] ?? '').split('@');
  if (name.startsWith('slow')) await wait(long);
  const end = ends[name as keyof typeof ends];
  if (end) return end();
  for (const document of documents) onSent(document, all.join(', '));
  return answer({ message: 'The mail is sent.' });
}
