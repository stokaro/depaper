# Stored secrets of accounts and workflows

Issue: [#132](https://github.com/stokaro/depaper/issues/132). Date: 2026-12-26.

Approval: the owner asked on 2026-12-24 to work through the backlog, the record follows the recommendation of the issue, and the owner gives feedback after a test of the whole result.

Depaper needs some secrets in clear text again: it signs in to a mail server with the password of a mail account, opens a protected PDF file with a password of a workflow, and sends the headers of a webhook. So it cannot store a hash of them, as for the [passwords of users](passwords.md).

## Decision

| Question | Choice |
| --- | --- |
| When does Depaper use a stored mail password after a change of the account? | Only for the server, the port and the security mode that it was entered for. |
| Who may read the passwords and the headers in the actions of a workflow? | Option C of the issue: whoever may change workflows gets the values. Everybody else gets ten asterisks for each of them. |
| How are the secrets stored? | Option B: encrypted, with a key that comes from `PAPERLESS_SECRET_KEY`. |

All three are built ([#119](https://github.com/stokaro/depaper/issues/119), [#120](https://github.com/stokaro/depaper/issues/120), [#127](https://github.com/stokaro/depaper/issues/127), [#443](https://github.com/stokaro/depaper/issues/443)).

### A password belongs to its server

A stored password belongs to the server, the port and the security mode that it was entered for. So a request that changes one of them must also have the real password. Otherwise the answer is 400 with an error for `password`, and nothing changes. The same holds for a [test](../mail.md#the-test-of-an-account) with the `id` of an account, and Depaper contacts nobody then.

Clients that change other fields notice nothing. They can still leave the password out, or send back the asterisks.

The refresh token of a mail provider goes away when the server changes, because it belongs to the old one.

### Workflows

| Option | Result | Reason |
| --- | --- | --- |
| A: everybody who sees a workflow gets the values | rejected | In Depaper, only somebody who may change a workflow may read them. |
| B: nobody gets them | rejected | A script that reads a workflow and creates it on another server would lose them without a message. |
| C: only who may change workflows gets them | chosen | Such a script normally has an account with all rights, so it keeps working. |

Two rights lead to a change: `change_workflow`, and `change_workflowaction` for the path of a single action. Whoever has one of them could send a header to an own server, so both let a user read the values.

A header belongs to the address of its webhook, as a password belongs to its server. A request that changes the address must have the values of the headers again. Ten asterisks stand for a stored value only with the same address and the same name.

### The form in the database

| Option | Result | Reason |
| --- | --- | --- |
| A: clear text | rejected | Each copy of the database would have the passwords. |
| B: encrypted | chosen | A copy of the database alone shows no secret. |

The issue connected option B with the way back to paperless-ngx. That way uses the old tables, and Depaper does not write to them ([takeover.md](takeover.md#the-way-back)). So nothing speaks against it.

```text
sealed:1:<Base64 of 12 random bytes, the encrypted secret and 16 bytes of a checksum>
```

- **The algorithm** is AES-256-GCM of `ring`, which Depaper has already. The key comes from `PAPERLESS_SECRET_KEY` through HKDF with SHA-256, with a name of its own. So it is another key than the one that signs the sessions.
- **The secret is bound to its place.** The table, the number of the account, the column, the server, the port and the security mode are a part of the checksum. Somebody who can write to the database, but does not have the key, cannot move a password to another account, and cannot send it to another server.
- **In a workflow, each value is encrypted alone.** So the number of the passwords and the names of the headers stay readable without the key, for the asterisks and after a change of the key. A header is bound to its name and to the address of its webhook. The encrypted text is JSON, because a header can also be a number.
- **The number after `sealed`** is for another form later.

## What this does not protect

- **The old data of a takeover has all secrets in clear text**, and so does each backup of it. Depaper does not change the old tables. A stolen database shows nothing only after somebody has removed them. `depaper old-database report` says it.
- Whoever has the database and the key can read everything. The key is often in the compose file, so do not keep both in one backup that others can read.
- Whoever controls the running server can read everything.
- **Second factors ([#426](https://github.com/stokaro/depaper/issues/426)).** We choose A for now. Authenticator secrets and recovery seeds remain readable in the database. Keep database copies private. A lost server key must not lock every administrator out of the archive. Revisit B once there is a local recovery command.

## Configuration keys

Depaper encrypts the three API keys in the [application configuration](../settings.md#application-configuration) on write, with the same seal as mail passwords. Each setting name has a different binding. The first server start seals existing values under a row lock. After a server key change, the warning names the affected setting. Restore the previous server key or enter a replacement API key. An export opens each key for the manifest and reports unreadable ones as missing. Protect the export and older backups as carefully as the live archive.

## The key

- **No key, or the example `change-me`:** the server does not start, and the message says how to make a key. This was so before. Commands can start without a key. An export that needs to open a stored secret and a restore that needs to protect one require the key. A restore protects the values in the transaction that writes the records.
- **Another key:** nobody can read the stored passwords anymore. The server starts, all accounts and rules are there, and only the passwords are lost. The log of each start names the accounts and the workflows, and somebody has to enter the values again. With the old key, the old passwords work again.
- **Two servers** of one archive need the same key.

There is no command that changes the key of all stored secrets. A mail password can be entered again, and an installation has few of them.

## Secrets in clear text after a takeover

The takeover runs in `depaper migrate` too, and there it has no key. So it copies each secret with the beginning `clear:`. The next start of the server encrypts all secrets without the beginning `sealed:1:`, one account and one action after the other, each in a transaction of its own. If that fails, the log says it, the server starts as usual and uses the secret, and the next start tries it again.

The beginning `clear:` is always there. So a real password that begins like an encrypted one stays a password.

## What follows

- **[#213](https://github.com/stokaro/depaper/issues/213), exports.** A [protected export](../export.md#protect-credentials) opens secrets and encrypts them with a separate passphrase. The import seals credentials under the destination key. An export without a passphrase still contains readable credentials.
- **Errors and logs.** Only encrypted values get into a statement for the database, because an error of the database can have parts of a row. No message has a secret or its encrypted form.
