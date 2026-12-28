# Sign in from an application

Use the public address of your archive, including any path prefix. Append `/api/auth/headless/app/v1/` for an application or `/api/auth/headless/browser/v1/` for a web page. The paths below start there and have no trailing slash. Use HTTPS. Keep passwords, codes and tokens out of URLs and logs.

## Start a visit

1. Read `GET config`. The response lists the account settings, local second factors and public details of the configured providers. See [OpenID Connect settings](settings.md#openid-connect-settings) for the administrator's side.
2. Read `GET auth/session`. HTTP 401 with `data.flows` lists the available ways to sign in or register. HTTP 200 describes the signed-in user and the methods used for this visit.
3. Choose one of the methods below. Send a JSON object with `Content-Type: application/json`. A second sign-in during a completed session returns HTTP 409.

In an application, send the most recent `meta.session_token` in the `X-Session-Token` header for the rest of the visit. A browser keeps cookies instead. Start with `GET config` to receive the CSRF cookie. Send its value in `X-CSRFToken` on POST and DELETE from the same origin. Only the application receives credentials in JSON.

## Choose a method

| Request | Fields |
| --- | --- |
| `POST auth/login` | `username` and `password` |
| `POST auth/signup` | `username`, `password` and `email` when registration is open. An address is required for email confirmation. |
| `POST auth/provider/redirect` | Browser only. Send `provider`, `process` set to `login` and the local `callback_url`. Follow the redirect. |
| `POST auth/provider/token` | Send `provider`, `process` set to `login` and the `token` object described below. |

Use the provider ID from the configuration. An application completes the provider's code exchange with PKCE and its own registered callback. Include the configured `client_id` and signed `id_token` in `token`. Include the provider's `access_token` for user information or when the ID token binds it with `at_hash`. With only an ID token, the claims must supply the account details. Depaper accepts a nonce only in the browser exchange that started the visit.

An existing link identifies the local account. A new account requires open provider registration and enough information for automatic registration. If the person must supply details, this endpoint currently returns HTTP 400 without signing anyone in. The reference v3.6.3 returned HTTP 500 in this case. Manual registration in the application remains open in [#865](https://github.com/stokaro/depaper/issues/865).

## Finish or cancel

- HTTP 401 with a pending `mfa_authenticate` flow means the person still needs a local code. Keep the pending session. Send `POST auth/2fa/authenticate` with `code` as a string, including any leading zero. An authenticator code or an unused recovery code completes the visit. Replace the pending session token with the new one.
- When registration requires email confirmation, follow the link in the message before signing in.
- On success, `meta.is_authenticated` is true. An application receives the archive's API token in `meta.access_token`. Use it for [document requests](api.md). Reading session status later does not repeat either token.
- Send `DELETE auth/session` to cancel a pending step or end the visit. HTTP 401 lists the choices for the next visit. The API token remains valid. Remove it from the device on sign-out. To invalidate the old token everywhere, renew it in the profile.
