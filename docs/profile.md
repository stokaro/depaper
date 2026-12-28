# The own account

Each user can change the own name, mail address and password, see and renew the API token, and remove links to identity providers. This needs no permission, because all requests are about the user who sends them. The user name, the groups, the rights and the status need somebody who [manages accounts](api-resources.md).

Open "Your account" in the user menu to edit your profile. Save applies your name, email address and password. Creating a token or changing the second step of sign-in takes effect immediately, even if you cancel the other edits.

The dialog shows connected accounts only when the server offers identity providers. Save or discard profile edits before choosing **Connect**. Confirm the service on the next page. Return in the same browser session to finish linking. A link from an archive takeover works with the same provider ID and issuer.

## API

| Request | Answer |
| --- | --- |
| `GET /api/profile/` | The own account, see below |
| `PATCH /api/profile/` | Changes `email`, `password`, `first_name` and `last_name`, and leaves out what is not in the request. All other fields are ignored. The answer is the account after the change. |
| `POST /api/profile/generate_auth_token/` | A JSON text with a new API token. The old one is invalid at once. |
| `GET`, `POST`, `DELETE /api/profile/totp/` | Begins the setup of an authenticator app, turns it on, and turns it off |
| `GET /api/profile/social_account_providers/` | The configured identity providers in name order. Each entry has a display name and a local address for connecting the account. |
| `POST /api/profile/disconnect_social_account/` with `{"id": 3}` | Removes a link and answers with its number |

| Field | Meaning |
| --- | --- |
| `email`, `first_name`, `last_name` | They can be empty. |
| `password` | Always `**********`. A new one follows the [rules for passwords](decisions/passwords.md). Only asterisks are no change. |
| `auth_token` | The API token, or null if the user has none yet |
| `social_accounts` | The links: `id`, `provider` with its ID in the settings, and `name`, which is what the person is called there |
| `has_usable_password` | True if the account has a usable password, even when the server does not allow password sign-in. |
| `is_mfa_enabled` | Whether a sign-in needs a code of an app |

`fields` chooses the fields of the answer, for example `/api/profile/?fields=email,first_name`. **Ask without `auth_token` if you do not need the token.** Then it is not in the answer. `has_auth_token` says whether there is one, and is in the answer only if `fields` names it. Likewise, request `password_sign_in_enabled` by name to learn whether the server accepts passwords in the browser.

## What each change ends

| Change | Sessions | API token |
| --- | --- | --- |
| New password | all end, also the one that has changed it | stays |
| New API token | stay | the old one ends, and each app with it has to sign in again |
| New mail address | stay | stays, but see below |

- **Nobody asks for the present password.** The API has no field for it, so other clients could not send one. Whoever finds an open browser can change the account. So each of these changes is in the [log](logs.md), with the name of the user and the address of the visitor, and never with the password, the token or the mail address.
- **Was a stranger in the account? Then set a new password and create a new token.** The password alone does not end an app of the stranger.
- **A new password counts at once.** A request that was signed in before it, and arrives at the account after it, changes nothing and gets 401. The same is true for an account that somebody turns off.
- **A new mail address waits for its confirmation.** The server sends a link to it, if it [can send mail](settings.md#new-accounts-and-forgotten-passwords). Nobody has to use the link for the next sign-in, so a typing mistake shuts nobody out. But until then, nobody knows whose address it is. So the first new password over a link in a mail also removes the token.
- **The last way to sign in stays.** When [password sign-in](settings.md#sign-in) is available, a user without a password must set one before removing the only link. With `PAPERLESS_DISABLE_REGULAR_LOGIN=true`, even a user with a password must keep the last link. The API returns 400 and explains why under `id`. This also applies to links from a takeover.

## Differences from paperless-ngx v3.6.3

- `fields` and `has_auth_token` are new.
- The last link stays if the user has no usable password or the web interface does not allow password sign-in.
- `disconnect_social_account` without a number, or with a wrong one, gives 400 with the reason as JSON.
