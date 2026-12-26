# Mail accounts and mail rules

A mail account has the login data of a mailbox. A mail rule says which mails of an account become documents, which data they get, and what happens to the mail afterward.

The API has both: `/api/mail_accounts/` ([#119](https://github.com/stokaro/depaper/issues/119)) and `/api/mail_rules/` ([#121](https://github.com/stokaro/depaper/issues/121)). **Depaper does not read a mailbox yet.** The connection and its test come with [#120](https://github.com/stokaro/depaper/issues/120), the import with [#122](https://github.com/stokaro/depaper/issues/122) to [#125](https://github.com/stokaro/depaper/issues/125), and the pages with [#169](https://github.com/stokaro/depaper/issues/169). The mails that Depaper sends have their own [settings](settings.md#mail).

Both follow the [common rules](api-resources.md) for lists, owners, access and versions. The fields are in the description of the API at `/api/schema/view/`. This page has what the description does not say.

## Accounts

- The name is unique in the whole installation, also when the other account belongs to somebody else.
- The port is a number from 1 to 65535. v3.6.3 also accepts others. An old account can lack a port.
- The list follows the IDs.
- A `PUT` without an owner keeps the owner, as in v3.6.3. A rule loses it.
- When somebody deletes an account, its rules and the records of their mails go too. The documents stay.

### The password

- Every answer has ten asterisks in its place. A client can send them back, in any number, and the stored password stays.
- **The stored password counts only for its server.** A request that changes `imap_server`, `imap_port` or `imap_security` must also have the real password. Otherwise the answer is 400, and nothing changes.
- The database has it only encrypted, with a key from `PAPERLESS_SECRET_KEY`. After a change of this key, nobody can read it, the log of the start names the account, and somebody has to enter the password again. [The record about stored secrets](decisions/stored-secrets.md) has the details and the limits.
- The refresh token of a mail provider is stored in the same way. No request and no answer has it.

## Rules

- The name is unique for each owner, and among the rules without an owner.
- **Whoever selects an account needs the right to change it.** A missing account, a hidden one and one that is only shared for viewing get the same answer. A rule keeps the account, the tags, the correspondent and the document type that it has, also when its owner cannot select them anymore.
- The actions 2 (move) and 5 (add a keyword) need `action_parameter` in the same request, also when the rule has one already.
- A keyword such as `apple:green` stands for a color of Apple Mail: red, orange, yellow, blue, green, violet or grey. Another color is refused. v3.6.3 accepts it, and then the rule fails at each run.
- A `PUT` without `action_parameter` keeps it. In v3.6.3 it is empty then, and the action has no folder.
- `maximum_age` is at most 32767 days, and `order` is a number from -32768 to 32767. A rule of an old installation can have others. They stay until somebody changes them.
- The list follows `order`, and rules with the same one follow their ID.
