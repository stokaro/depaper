# Administration bookmarks

For [#187](https://github.com/stokaro/depaper/issues/187) we choose A for phase 1. After sign-in, `/admin/` leads to personal settings. A second editor for database rows could bypass document and permission checks. Staff status still applies to logs and system monitoring. It does not grant access to other accounts' settings.

Plan B after phase 1 through the regular API with explicit permissions. The [migration guide](../migration.md#administration) gives alternatives for now.

| Former tool | Decision |
| --- | --- |
| Tokens and sessions across accounts | Plan listing and revocation. Drop reading or issuing another user's token. |
| Linked accounts | Plan listing and removal, with groups and authentication methods only. Drop full provider responses. |
| Database configuration of providers | Drop it. Takeover reports these entries. |
| Confirmed addresses | Drop manual confirmation of another person's address. |
| Second factors | Administrators can disable a factor through account management. |
| History across the archive | Plan a combined history with document permissions. |

Keep user, group and object permissions in their normal editors. The takeover report already names exceptional delete grants and permissions that could not be transferred. Review these before switching.
