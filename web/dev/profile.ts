import type { components } from '../src/api/schema.ts';
import type { Archive } from './archive.ts';

type Profile = components['schemas']['Profile'];

/** This stand-in has no clock for codes, so one code is always the right one. */
export const rightCode = '123456';
export const secretOfApp = 'JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP';
export const recoveryCodes = Array.from({ length: 10 }, (_, index) => `4f1c-9a2e-0b7${index}`);

/** A picture with the form of a QR code, but no camera can read it. */
const picture =
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 29 29"><path fill="#fff" d="M0 0h29v29H0z"/>' +
  '<path d="M4 4h7v7H4zM18 4h7v7h-7zM4 18h7v7H4zM13 13h3v3h-3zM18 18h2v2h-2zM22 22h3v3h-3z"/></svg>';

const json = (body: unknown, status = 200): Response => Response.json(body, { status });

/** The own account of the reader, with the rules that the dialog meets. */
export function createProfile(archive: Archive) {
  const tokens = new Map<number, string>([[1, 'a1b2c3d4e5f60718293a4b5c6d7e8f9001122334']]);
  let made = 0;
  return async (request: Request, path: string | undefined, id: number): Promise<Response> => {
    const known = archive.users.find((one) => one.id === id);
    // Tests with fewer rights are often users that no list has.
    const user = known ?? { ...archive.users[0], id, email: '', first_name: '', last_name: '' };
    const { method } = request;
    const sent = method === 'POST' || method === 'PATCH' ? await request.json().catch(() => ({})) : {};
    if (path === 'generate_auth_token') {
      made += 1;
      tokens.set(id, `new-token-number-${made}`);
      return json(tokens.get(id));
    }
    if (path === 'totp') {
      if (method === 'GET')
        return json({
          url: `otpauth://totp/anna?secret=${secretOfApp}`,
          qr_svg: picture,
          secret: secretOfApp,
        });
      if (method === 'DELETE') {
        if (!user.is_mfa_enabled) return json({ detail: 'Not found.' }, 404);
        user.is_mfa_enabled = false;
        return json(true);
      }
      const isRight = sent.code === rightCode && sent.secret === secretOfApp;
      if (isRight) user.is_mfa_enabled = true;
      return json({ success: isRight, recovery_codes: isRight ? recoveryCodes : null });
    }
    if (path) return json(path === 'social_account_providers' ? [] : { detail: 'Not found.' });
    if (sent.password && sent.password.length < 8)
      return json({ password: ['A password needs at least 8 characters.'] }, 400);
    if (sent.email && !sent.email.includes('@')) return json({ email: ['This is no mail address.'] }, 400);
    for (const name of ['email', 'first_name', 'last_name'] as const) {
      if (sent[name] !== undefined) user[name] = sent[name];
    }
    const profile: Profile = {
      email: user.email ?? '',
      password: '**********',
      first_name: user.first_name ?? '',
      last_name: user.last_name ?? '',
      auth_token: tokens.get(id) ?? null,
      social_accounts: [],
      has_usable_password: true,
      is_mfa_enabled: user.is_mfa_enabled === true,
      has_auth_token: tokens.has(id),
    };
    const wanted = new URL(request.url).searchParams.get('fields')?.split(',');
    return json(
      Object.fromEntries(Object.entries(profile).filter(([name]) => wanted?.includes(name) ?? true)),
    );
  };
}
