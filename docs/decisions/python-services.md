# Python services after a move

## Decision

Depaper recognizes the settings for Flower and for extra modules in [#223](https://github.com/stokaro/depaper/issues/223). It does not run Python.

### Watching tasks

With `PAPERLESS_ENABLE_FLOWER=1`, the server starts and logs a warning. Use the tasks page or `/api/tasks/` with the usual access rights. They show running and finished tasks. Flower monitors Python workers. It cannot observe the workers in this server. Depaper opens no port for it and supplies no Flower metrics.

### Loading modules

An entry in `PAPERLESS_APPS` alone never loads code or prevents startup. The name `allauth.socialaccount.providers.openid_connect` enables [OpenID Connect](../settings.md#openid-connect-settings) when the administrator also supplies the matching settings in `PAPERLESS_SOCIALACCOUNT_PROVIDERS`. Keeping both switches lets an operator leave the settings in place while the service is off.

Other module names give a warning. There is one further check on the provider settings. If they explicitly configure a sign-in service that is enabled but unsupported, startup fails as described in [#77](https://github.com/stokaro/depaper/issues/77). Otherwise a move could leave people with no way to sign in and no explanation. The error omits credentials.

### A folder with two names

Both names for the [trash folder](../settings.md#trash) work. When both are set, `PAPERLESS_TRASH_DIR` takes precedence over `PAPERLESS_EMPTY_TRASH_DIR`.
