# Mail accounts and mail rules

A mail account has the login data of a mailbox. A mail rule says which mails of an account become documents, which data they get, and what happens to the mail afterward.

The API has both: `/api/mail_accounts/` ([#119](https://github.com/stokaro/depaper/issues/119)) and `/api/mail_rules/` ([#121](https://github.com/stokaro/depaper/issues/121)). Depaper can sign in to a mailbox to test an account ([#120](https://github.com/stokaro/depaper/issues/120)). In the web interface, the page "Mail" has the accounts, the rules and the processed mails. The mails that Depaper sends have their own [settings](settings.md#mail).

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
- The refresh token of a mail provider has the same protection. Only the server exchanges it with the provider. The account API never accepts or returns it.

### Connect Gmail or Outlook

1. Register the [mail application and its return address](settings.md#gmail-and-outlook) with the provider. Enable IMAP for the mailbox. Google needs offline access to mail. Microsoft needs the delegated permission `IMAP.AccessAsUser.All` and `offline_access`.
2. Sign in to Depaper in the browser. Open **Mail** and choose **Connect Gmail** or **Connect Outlook**. Each button needs its own registration and the right to add mail accounts.
3. Check the mailbox and the permissions at the provider. Return to Depaper in the same browser. A link works once for ten minutes. If it expires, start again in **Mail**.
4. Enter the full email address under **User name** and save. The provider does not supply the address. If you cannot change the account, ask an administrator to finish this step. Give the account a name you recognize. Test the connection and add a rule.

The new account belongs to the person who started the connection. Google uses `imap.gmail.com` and Outlook uses `outlook.office365.com`. Both use TLS on port 993. Depaper requests an access token and a refresh token. Without both, it creates no account. A refusal during the exchange takes you back to **Mail**. Ask an administrator to check the log and the registration. Keep authorization codes and links out of support requests and proxy logs.

Before fetching mail or testing a connection with the saved credentials, Depaper renews expired access on those servers. It also stores a new refresh token if the provider sends one. If renewal fails, Depaper logs the account number, skips that mailbox and tries again on the next run. Other accounts keep their turns. A manual password or token on another server still works as before.

Leave **Access token** empty when you edit a connected account. If you enter and save a replacement, Depaper removes the previous refresh token. It cannot renew the replacement automatically. Renaming a mailbox keeps automatic renewal.

After a database takeover, keep the same provider registrations and configure their secrets on this server. An existing account with a valid refresh token can continue without another sign-in. An export that omits secrets cannot restore access to a mailbox.

### The connection

- With TLS or STARTTLS, no login leaves without the encryption. If the server refuses STARTTLS, Depaper gives up. STARTTLS on port 993 is refused at once, because this port expects TLS from the first byte.
- The certificate must be valid for the name of the server. No setting turns this off. `PAPERLESS_EMAIL_CERTIFICATE_LOCATION` adds the authority of your own server.
- An access token (`is_token`) uses the method XOAUTH2. A user name or a password with letters outside ASCII uses PLAIN with UTF-8, and all others the command `LOGIN`.
- A server can say that it takes no login without encryption (`LOGINDISABLED`). Then Depaper does not send the password.
- `PAPERLESS_EMAIL_ALLOW_INTERNAL_HOSTS=false` refuses servers in your own network and on the computer of Depaper. One address of this kind among those of the name is enough. Depaper connects only to an address that it has checked, and does not ask for the name again.
- Each step waits 30 seconds at most, and the whole sign-in two minutes. An address that does not answer gets 10 seconds, and then the next address has its turn.
- Depaper does not trust a mail server. It has [its own small client](../crates/mail/src/imap.rs) for the part of IMAP that it needs, with a limit for the bytes of each answer. The log never has a raw answer, only the words of a refusal without the password.

### The test of an account

`POST /api/mail_accounts/test/` signs in and out. Changes in the test request stay in memory. A successful renewal of stored credentials also updates them for future fetches. The request has the fields of an account. `name` can be missing.

- Without `id`, it tests a new account. The user needs the right to add accounts.
- With `id`, it tests an existing account with the changes of the request. The user needs the right to change it. If the password has only asterisks, the stored one is used, with the same rule as for a change: only for the same server, port and security.
- A login that works gets `{"success": true}`. A wrong field gets 400 with the names of the fields, as everywhere.
- A login that fails gets 400, and a missing right or an unknown `id` gets 403. Both have plain text and no JSON. The text says whether the login is wrong, whether the server has another reason or wants encryption, whether Depaper does not trust its certificate, or that something else failed. The log has the reason, without the password.
- Two tests of one user can run at the same moment, and 20 of all users. The next one gets 429 or 503 at once.
- The IMAP test can take up to two minutes and five seconds. Renewing a token first can add another ten seconds, plus time waiting for any renewal already in progress on the same account.

## Rules

- The name is unique for each owner, and among the rules without an owner.
- **Whoever selects an account needs the right to change it.** A missing account, a hidden one and one that is only shared for viewing get the same answer. A rule keeps the account, the tags, the correspondent and the document type that it has, also when its owner cannot select them anymore.
- The actions 2 (move) and 5 (add a keyword) need `action_parameter` in the same request, also when the rule has one already.
- A keyword such as `apple:green` stands for a color of Apple Mail: red, orange, yellow, blue, green, violet or grey. Another color is refused. v3.6.3 accepts it, and then the rule fails at each run.
- A `PUT` without `action_parameter` keeps it. In v3.6.3 it is empty then, and the action has no folder.
- `maximum_age` is at most 32767 days, and `order` is a number from -32768 to 32767. A rule of an old installation can have others. They stay until somebody changes them.
- The list follows `order`, and rules with the same one follow their ID.

## How a mail comes in

### When the mails come

- The server fetches the mails of all accounts every ten minutes. `PAPERLESS_EMAIL_TASK_CRON` has another [schedule](settings.md#regular-jobs), or `disable`.
- The log of each start says how many accounts the schedule reads. **A copy of an installation reads the same mailboxes**, so turn the schedule off in a copy that you only try.
- **With `disable`, the server opens no mailbox by itself.** It also leaves the mails alone whose action was still open at its start, because they can come from a copy. After a fetch by hand, it does the actions for the new mails. Each fetch by hand also does the actions of its accounts that are still open from earlier.
- `POST /api/mail_accounts/{id}/process/` does it at once for one account, for example to try a new rule. The user needs the right to add mail accounts, and must be the owner of the account. An account without an owner is open to all of them. The right to change an account that somebody shares is not enough. The answer comes at once, and the result is in the list of tasks.
- [`mail_fetcher`](commands.md) does it for all accounts.
- Only one fetch runs at a time. A second one ends at once and says so. It is no error. If the server ends in the middle, the next fetch goes on, and nobody has to clean up.
- The accounts come one after the other. If one has a problem, the log names it with the reason, and the next one follows. The task has only the number of these accounts in `failed_accounts`, because everybody can see the tasks of the schedule. An account without an enabled rule needs no connection.
- **A mailbox with many mails comes in steps.** A fetch works for one minute with an account, or until 100 of its mails, or 1 GiB, wait for their import. Then the next account has its turn, and the task counts this one in `accounts_with_more_mails`. The server goes on by itself when half of them are imported, and the other accounts keep their turns meanwhile. All steps count as one run, also after a start by hand. `mail_fetcher` goes on until each account is at its end, or has 100 mails that wait.
- A fetch runs beside the other tasks, so a long import does not stop the mail.

### Which mails

- The rules of an account run in their order. A mail that one rule takes is not for the later rules of the same run. If a rule wants no file of a mail, the next rule can take it. With `stop_processing`, no later rule runs if this run has a file for the archive already.
- A rule reads one folder, without the folders below it. If the folder is missing, the log names the ones that the account has, and the next rule runs. For the action "move", the target must be there too, or the rule imports nothing.
- The mail server searches, so it decides what a text in a filter means. Many servers find only whole words, and some find a sender only by the whole address. `maximum_age` counts from the day when the mail came to the server, and not from the date in the mail. A text with letters outside ASCII uses the `character_set` of the account.
- A rule that marks mails takes only the ones without this mark: unread ones, ones without a flag, or ones without the keyword.
- Depaper opens the folder only for reading. A mail that it reads stays unread.

### Each mail once

- Depaper remembers each mail with its rule, its folder and its number on the server. A mail comes only once, also if somebody kills the server at any moment, and also if two runs work at the same time.
- **In a later run, a second rule can take a mail that another rule had.** If you have a last rule for all other mails, give the first rule an action that its mails do not have afterward, for example another folder. paperless-ngx does the same.
- **A folder can get new numbers**, for example when somebody creates it again. The old numbers also mean nothing any more when an account gets another server or another user name, and when a rule gets another account. Then Depaper compares the subject and the date with its records. It takes only the mails that it does not know, and the log says how many it knew. The records of an old installation are compared in the same way at the first run. A mail without a date that Depaper can read counts as new.
- If the mail server cannot give one mail, the others still come in, and the next run tries this one again. If the process that reads a mail has no memory or no time left, Depaper tries this mail again after ten minutes, an hour, six hours and a day. Then the mail gets a record with the reason.
- 100 mails or 1 GiB of files of an account wait for their import at most, so a mailbox with thousands of mails does not fill the disk, and an upload does not wait behind all of them.

### Encrypted mail

Depaper can open PGP/MIME messages during a mail fetch. This is off by default. It leaves inline encrypted text and individual encrypted attachments alone. Uploading an email file through the API also leaves it alone.

Install GnuPG separately for the service account. The Depaper image does not include it. Check that the account can run `gpg` and reach only the keys you want to use for incoming mail. Set `PAPERLESS_ENABLE_GPG_DECRYPTOR=true` to enable it. `PAPERLESS_EMAIL_GNUPG_HOME` selects a directory. With no setting, GnuPG uses the default for the service account. If an explicit path does not name a directory at startup, Depaper warns and fetches mail without decryption.

You can keep private keys outside the service. In that case provide the public keyring (`pubring.kbx` or `pubring.gpg`) and the socket of the GnuPG agent (`S.gpg-agent`). A typical location in a container is `/usr/src/paperless/.gnupg`. Access to that socket lets the service use the keys of the agent. Use a separate account and agent for mail. Depaper never asks for a passphrase. If a key needs one, the agent must already have it.

Mail filters run on the server before decryption. They see the outer subject and addresses. The rules for documents see the decrypted message. Its headers take precedence over the outer ones. When the rule keeps the whole mail, **the file in the archive is readable without the key**. Check the owner, sharing rules, backups and any later delivery actions before enabling this setting.

Depaper uses the outer headers to find a message again, mark it read or move it. The document keeps its real title and file name. Import logs hide names from the decrypted message.

If decryption fails, `mail.log` identifies the mail by number. Depaper leaves it in the mailbox without a processed record and moves on to the next message. Check the key and agent before fetching again.

### Which files

- With `attachment_type` 1, only the files count that the sender attached. With 2, the files in the text count too, for example pictures. Signatures and other parts for mail programs do not count.
- The patterns for names have commas between them. `*` stands for any letters, `?` for one, and `[a-c]` for one of some. Upper and lower case are the same, and a pattern must fit the whole name. **Spaces around a comma do not count**, unlike in paperless-ngx.
- Depaper finds the type of a file from its content, and not from its name or from what the mail says.
- With `consumption_scope` 2 or 3, the mail itself is a document. The original is the mail as the server has it, byte for byte. `pdf_layout` says which pages it gets, also when it is [read again](documents.md#reading-a-document-again) later.
- A mail can have 256 MiB, or less with `DEPAPER_MAX_UPLOAD_SIZE`. A larger one, and one with more than 500 files, gets a record with this reason.

### What the document gets

- The title is the subject or the name of the file. **A mail without a subject gives the name of the file**, and `mail` for the mail itself. A subject is only a text, also if it looks like a template.
- A correspondent from the sender is the one with exactly this name that belongs to nobody or to the owner of the rule. If there is none, Depaper creates one without an owner.
- What the mail rule gives stays. The [rules of tags, correspondents, types and paths](matching.md) then fill what is still open, and can add tags.
- The document belongs to the owner of the rule, or to nobody with `assign_owner_from_rule` off. The mail itself always belongs to the owner of the rule.

### What happens to the mail

The action of the rule comes after the import of all files, and the record comes after the action. A file that the archive has already counts as imported. If the import of one file fails, nothing happens to the mail.

- **"Delete" needs every file.** The mail stays on the server, and the record is `FAILED` with the reason, if
  - the rule wants a file that Depaper cannot read,
  - somebody has changed since the import which files the rule wants,
  - the owner of the rule has no document for one of the files any more, or it is in the trash. A [workflow](workflows.md) can give a new document to somebody else, and that is no reason to keep the mail. But if a person has given it away since then, the mail stays, or
  - another rule of the same mailbox has a problem with this mail. If the other rule still imports its files, the mail waits. Two accounts with the same server and user are one mailbox, and a mail in two folders is one mail. Only rules that have taken the mail already count. A rule that would take it in a later run does not get it any more. A mail that somebody has moved away and back, or into another folder, is still the same one. Depaper knows it by its subject and its date, so a scanner whose clock stands still can make many mails look like one, and then a problem with one of them keeps all later ones on the server.

  The other actions run in these cases, because the mail is still there afterward. The record names the files too.
- **A mail without its end stays on the server.** Some servers only estimate the size of a mail. Exchange does this [unless its administrator sets `EnableExactRFC822Size`](https://learn.microsoft.com/en-us/powershell/module/exchange/set-imapsettings), which costs it time. So Depaper takes a mail that is shorter than the server has said, and the log has the number of these mails. But "delete" does not run for it if nothing shows that its end is there. A mail with attachments has a last line that shows it. A mail that is only a text, or only a file, has no such line. So with a server that only estimates, these mails stay there, and their record names "the end of the mail". With `EnableExactRFC822Size`, Exchange says the right size, and "delete" runs for them too.
- **The mail must be the same one.** Before each action, Depaper compares the number of the folder and the header of the mail. If somebody has moved or deleted the mail, or another mail has its number, nothing happens to it. The record is `SUCCESS` and says so.
- The rule as it is now decides. If somebody has switched it off since the import, nothing happens to the mail, and the record says so.
- If the mail server is away, Depaper tries again for one day after the first attempt. If the server refuses the action for good, for example because the target folder is gone, the record is `FAILED` at once. In both cases, the documents are in the archive, and the record says that only the action is missing.
- "Move" into the folder of the rule itself does nothing. The mail would get a new number there, and would come in again at each run.
- An old mail server cannot delete one mail alone (it lacks `UIDPLUS`). There, Depaper only marks the mail as deleted, and the record says so. The command that such a server has removes all marked mails of the folder, also those of another program. To remove them yourself, use your mail program: the command is "Compact" in Thunderbird, and "Expunge" or "Purge" in others.
- On servers of Gmail, "add a keyword" adds a label. A color of Apple Mail sets the flag and up to three keywords.

### What the record says

Each mail has one record for each rule that has taken it. `/api/processed_mail/` shows them, the newest first, with the filters `rule` and `status`. A record belongs to the owner that the rule had at that time. Only they and superusers see it, or everybody with the global right if the rule had no owner.

**To handle a mail again, delete its record** with `POST /api/processed_mail/bulk_delete/`. The next run takes the mail if the rule still finds it. One record that you may not delete refuses the whole request.

- **Every record names the files that the rule wants and that Depaper cannot read**, also if the others are in the archive.
- `PROCESSED_WO_CONSUMPTION`: the mail has no file that the rule takes and that Depaper can read. If the mail has too many or too long lines, Depaper does not find all files, and the record says so.
- `SUCCESS`: all files are in the archive, and the action has run. If the record has a text, it says what a user should know in spite of the success.
- `FAILED`: a file could not be imported, or the action failed. The text says which of the two. The rule does not take the mail again.
- If only a document in the trash has the file already, the mail has failed, because the trash gets empty one day. The same holds if the owner of the rule cannot see the document that has it. The record does not say who has the file.

## Test with real mail servers

CI uses only the servers in `crates/mail/tests/common`. Each real server understands the standard in its own way, so run this test after a change of the client:

```sh
docker run -d --name dovecot -e USER_PASSWORD=<password> -p 127.0.0.1:31143:31143 dovecot/dovecot:2.4.2
docker run -d --name cyrus -p 127.0.0.1:8143:8143 ghcr.io/cyrusimap/cyrus-docker-test-server
docker run -d --name greenmail -p 127.0.0.1:3143:3143 -e GREENMAIL_OPTS="-Dgreenmail.setup.test.all \
  -Dgreenmail.hostname=0.0.0.0 -Dgreenmail.users=ada:<password>@example.org" greenmail/standalone:2.1.7
export DEPAPER_TEST_MAIL_SERVERS="localhost 31143 ada <password>, localhost 8143 user1 x, localhost 3143 ada <password>"
cargo test -p depaper-mail --test real_servers -- --include-ignored --nocapture
```

Dovecot needs `auth_allow_cleartext = yes` in a file in `/etc/dovecot/conf.d`. The server for tests of Cyrus accepts every password.

Without `DEPAPER_TEST_MAIL_SERVERS`, the test does nothing and says so. This is what `cargo xtask check --databases` and CI do.

`DEPAPER_TEST_ROUNDS=5000000 cargo test -p depaper-mail --lib no_server_can` changes good conversations at random places, and shows that no server can stop the client. Without the variable, it is 20,000 rounds.
