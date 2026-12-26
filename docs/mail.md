# Mail accounts and mail rules

A mail account has the login data of a mailbox. A mail rule says which mails of an account become documents, which data they get, and what happens to the mail afterward.

The API has both: `/api/mail_accounts/` ([#119](https://github.com/stokaro/depaper/issues/119)) and `/api/mail_rules/` ([#121](https://github.com/stokaro/depaper/issues/121)). Depaper can sign in to a mailbox to test an account ([#120](https://github.com/stokaro/depaper/issues/120)). **It does not read a mailbox yet.** The import comes with [#122](https://github.com/stokaro/depaper/issues/122) to [#125](https://github.com/stokaro/depaper/issues/125), and the pages with [#169](https://github.com/stokaro/depaper/issues/169). The mails that Depaper sends have their own [settings](settings.md#mail).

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

### The connection

- With TLS or STARTTLS, no login leaves without the encryption. If the server refuses STARTTLS, Depaper gives up. STARTTLS on port 993 is refused at once, because this port expects TLS from the first byte.
- The certificate must be valid for the name of the server. No setting turns this off. `PAPERLESS_EMAIL_CERTIFICATE_LOCATION` adds the authority of your own server.
- An access token (`is_token`) uses the method XOAUTH2. A user name or a password with letters outside ASCII uses PLAIN with UTF-8, and all others the command `LOGIN`.
- A server can say that it takes no login without encryption (`LOGINDISABLED`). Then Depaper does not send the password.
- `PAPERLESS_EMAIL_ALLOW_INTERNAL_HOSTS=false` refuses servers in your own network and on the computer of Depaper. One address of this kind among those of the name is enough. Depaper connects only to an address that it has checked, and does not ask for the name again.
- Each step waits 30 seconds at most, and the whole sign-in two minutes. An address that does not answer gets 10 seconds, and then the next address has its turn.
- Depaper does not trust a mail server. It has [its own small client](../crates/mail/src/imap.rs) for the part of IMAP that it needs, with a limit for the bytes of each answer. The log never has a raw answer, only the words of a refusal without the password.

### The test of an account

`POST /api/mail_accounts/test/` signs in and out, and stores nothing. The request has the fields of an account. `name` can be missing.

- Without `id`, it tests a new account. The user needs the right to add accounts.
- With `id`, it tests an existing account with the changes of the request. The user needs the right to change it. If the password has only asterisks, the stored one is used, with the same rule as for a change: only for the same server, port and security.
- A login that works gets `{"success": true}`. A wrong field gets 400 with the names of the fields, as everywhere.
- A login that fails gets 400, and a missing right or an unknown `id` gets 403. Both have plain text and no JSON. The text says whether the login is wrong, whether the server has another reason or wants encryption, whether Depaper does not trust its certificate, or that something else failed. The log has the reason, without the password.
- Two tests of one user can run at the same moment, and 20 of all users. The next one gets 429 or 503 at once.
- The answer comes after two minutes and five seconds at the latest.
- An access token that has expired is not renewed yet ([#205](https://github.com/stokaro/depaper/issues/205)).

## Rules

- The name is unique for each owner, and among the rules without an owner.
- **Whoever selects an account needs the right to change it.** A missing account, a hidden one and one that is only shared for viewing get the same answer. A rule keeps the account, the tags, the correspondent and the document type that it has, also when its owner cannot select them anymore.
- The actions 2 (move) and 5 (add a keyword) need `action_parameter` in the same request, also when the rule has one already.
- A keyword such as `apple:green` stands for a color of Apple Mail: red, orange, yellow, blue, green, violet or grey. Another color is refused. v3.6.3 accepts it, and then the rule fails at each run.
- A `PUT` without `action_parameter` keeps it. In v3.6.3 it is empty then, and the action has no folder.
- `maximum_age` is at most 32767 days, and `order` is a number from -32768 to 32767. A rule of an old installation can have others. They stay until somebody changes them.
- The list follows `order`, and rules with the same one follow their ID.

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
