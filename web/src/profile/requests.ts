import { api, body, longestSilence, RequestError } from '../api/client.ts';
import type { components } from '../api/schema.ts';

type Schemas = components['schemas'];
export type Profile = Omit<Schemas['Profile'], 'password' | 'auth_token'>;
export type ProfileChange = Schemas['PatchedProfileInputRequest'];
export type NewApp = Schemas['NewAuthenticatorApp'];

/** The token is not one of them. It only comes when somebody wants to see or copy it. */
const fields =
  'email,first_name,last_name,has_usable_password,password_sign_in_enabled,is_mfa_enabled,has_auth_token,social_accounts';

// A pending change keeps the dialog open for its answer. Bound that wait even if the connection stalls.
const limit = () => AbortSignal.timeout(longestSilence);

export const providers = async () => body(await api.GET('/api/profile/social_account_providers/'));

export const disconnect = async (id: number) =>
  body(await api.POST('/api/profile/disconnect_social_account/', { signal: limit(), body: { id } }));

export const readProfile = async (): Promise<Profile> =>
  body(await api.GET('/api/profile/', { signal: limit(), params: { query: { fields } } }));

export const changeProfile = async (change: ProfileChange): Promise<Profile> =>
  body(await api.PATCH('/api/profile/', { signal: limit(), params: { query: { fields } }, body: change }));

/** Nothing if the user has none yet. */
export async function readToken(): Promise<string | null> {
  const query = { fields: 'auth_token' };
  return body(await api.GET('/api/profile/', { params: { query } })).auth_token ?? null;
}

/** The old token is invalid at once. */
export const renewToken = async (): Promise<string> =>
  body(await api.POST('/api/profile/generate_auth_token/', { signal: limit(), body: {} }));

export const newApp = async (): Promise<NewApp> => body(await api.GET('/api/profile/totp/'));

/** The recovery codes, or nothing for a wrong code. No other answer has them. */
export async function turnOn(secret: string, code: string): Promise<string[] | undefined> {
  const answer = body(await api.POST('/api/profile/totp/', { signal: limit(), body: { secret, code } }));
  if (answer.success === false) return undefined;
  if (!answer.success || !answer.recovery_codes?.length) throw new Error('Missing recovery codes');
  return answer.recovery_codes;
}

/** It is off already if the server finds none. */
export async function turnOff(): Promise<void> {
  try {
    body(await api.DELETE('/api/profile/totp/', { signal: limit() }));
  } catch (error) {
    if (!(error instanceof RequestError && error.kind === 'missing')) throw error;
  }
}
