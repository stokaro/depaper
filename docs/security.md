# What protects an archive

[Report a security issue privately](../SECURITY.md). The reporting guide explains what to include and what to leave out.

**Treat each copy of an archive as private.** The database and search index can hold the text of the documents. File names and log messages can reveal details too. A person who controls the server can read the entire archive. Application permissions apply to people who use Depaper through its web interface and API.

## Before opening the archive

1. Set a private `PAPERLESS_SECRET_KEY` and keep a recoverable copy apart from the database backup. Use separate credentials for a trial.
2. Review [the proxy settings](reverse-proxy.md#which-headers-count). Limit the hosts the server accepts, trust only the actual proxies and use secure cookies over HTTPS. Keep request paths containing share links out of proxy logs.
3. Review who may change workflows, connect mail accounts or change application settings. A [workflow editor](workflows.md#who-should-have-the-right-to-change-workflows) can give someone access to every document. Treat that role as an archive administrator.
4. Check [public links](share-links.md). **Delete the bundle to stop sharing a finished ZIP.** Moving a document to the trash or changing its permissions leaves this download available. A single-document link follows different rules.
5. Check who can read the original files, indexes, backups, logs, configuration and working folders outside the application. Include the account that runs backups and anyone who can read the destination.

## Which copies need protection

| Copy | What a reader can learn | What to keep in mind |
| --- | --- | --- |
| Database in use | Extracted text, metadata, user password hashes, authenticator secrets and recovery seeds | Depaper encrypts mail passwords, workflow secrets and the three application API keys with a key derived from the server secret. This protects selected values only. See [stored secrets](decisions/stored-secrets.md#what-this-does-not-protect) and [passwords](decisions/passwords.md). |
| Server volumes | Originals, derived files, thumbnails, searchable content and public ZIP files | Keep the database, data and media from the same point in time. Stop writers before copying them. Preserve the matching configuration and protect the server secret separately. |
| Previous installation and its backups | The old tables can still contain readable secrets | A takeover leaves those tables in place. Check `depaper old-database report` and keep the [rollback copy](migration.md#go-back-to-paperless-ngx) private. Starting Depaper does not update earlier backups. |
| [Portable export](export.md#who-can-read-it) | Documents, metadata, password hashes and, without a passphrase, credentials and authenticator secrets | [Protect credentials](export.md#protect-credentials), store the passphrase separately and restrict access to the whole backup. The export omits API tokens, sessions, tasks and [other state](export.md#what-is-not-in-it). |
| Logs and support files | Names, addresses, paths and details of failed operations | Review the [log contents](logs.md) before sharing them. Use invented documents to reproduce a problem. |

**For a restore trial**, isolate the copy from live mail and the scanner folder before starting it. Use [the migration checklist](migration.md#before-you-begin). After [importing an export](export.md#import-an-export), check public links and review the number of documents due for each disabled scheduled workflow before enabling it. Check mail rules before fetching mail again. An export lacks the list of messages already processed.

## Threats and checks

Each row has one case, what protects against it, and the test that shows it. CI runs these tests for each change. [#64](https://github.com/stokaro/depaper/issues/64) has the list of the cases. [What is open](#what-is-open) names what has no protection yet.

### Someone without an account

| Case | Protection | Tests |
| --- | --- | --- |
| Guesses a password or a code at the sign-in | The [limits](settings.md#sign-in) count wrong passwords and codes. The page does not say which accounts exist. | [sign-in](../crates/http/tests/sign_in.rs), [second step](../crates/http/tests/second_step.rs), [API credentials](../crates/http/tests/authentication.rs) |
| Asks for a new password of somebody else | The answer is the same with and without an account. A link works once, and never leads to another server. | [password reset](../crates/http/tests/new_password.rs) |
| Tries addresses of share links | An address has 50 random characters, and wrong ones have a limit. The answer does not say why a link does not work. Who knows a working address can read its content. | [single files](../crates/http/tests/share_links.rs), [bundles](../crates/http/tests/share_link_bundles.rs) |
| Reads error messages | An error of the server has one general text. The reason, with its folders and names, is only in the log. | [missing files](../crates/http/tests/document_files.rs), [search for secrets](#secrets-in-logs-and-answers) |
| Listens to live messages | The connection needs a session and a known origin, and ends with the session. Each message goes only to those who may see its object. | [live connections](../crates/http/tests/live.rs) |
| Opens very many connections | Each address has a limit, and a silent connection ends. | [connections](../crates/http/tests/connections.rs) |

A single-document link checks the current access of its creator. A bundle has a snapshot. Permanent removal of a document blocks the old ZIP. A suspect ZIP from a migration stays unavailable until someone checks it and requests a rebuild.

### Someone with access to part of the archive

Three tests read the [list of all operations](api-operations.md) from the server, so a new operation is in them without any work:

1. [A visitor and an account without rights](../crates/http/tests/hidden_objects.rs) send each operation. The usual answers are 401 and 403. The test names the exceptions, such as the own profile.
2. [A user with every global right](../apps/depaper/tests/object_rights.rs) sends each operation that names an object, in its address or in its content: about a hidden object of somebody else, about one that the user may only view, and about an own one. The first two are refused, and the last one works. The test fails for a new operation or a new field until somebody has given it what it needs. Each exception has its reason in the code.
3. [Two archives](../crates/http/tests/hidden_objects.rs) differ only in what the reader cannot see. Each operation gives the same answer in both, also with each filter and each order.

| Case | Protection | Tests |
| --- | --- | --- |
| Lists, counts, filters | The right to view is a part of each query. | the three tests above |
| Search, suggestions of words | The index finds, and the database decides what the reader may see. | [search](../crates/http/tests/search_secrets.rs), [quick search](../crates/http/tests/quick_search.rs) |
| Statistics | Each user counts the own objects. The whole archive needs a right of its own. | [statistics](../crates/http/tests/statistics.rs) |
| Files, previews, thumbnails | Each request checks the document again. | [files](../crates/http/tests/document_files.rs) |
| Suggestions for a document | They name only labels that the reader can see. | [suggestions](../crates/http/tests/suggestions.rs) |
| Answers of a language model | Depaper checks the rights before it sends a text, and again before it returns an answer, also one from the cache. The sources are only documents of the reader. | [model suggestions](../crates/http/tests/suggestions.rs), [chat](../crates/http/tests/suggestions/chat.rs) |
| Tasks | A task belongs to one user. It can say that work took place, without naming a hidden document. | [tasks](../crates/http/tests/tasks.rs) |
| History | It needs the right to change the document. Names of hidden objects are not in it. | [history](../crates/http/tests/history.rs) |
| Actions on many documents | Each document needs the right, also at the moment when the task runs. | [bulk edits](../crates/http/tests/bulk_documents.rs), [running tasks](../apps/depaper/tests/bulk_edits.rs) |

A hidden object usually looks like a missing one. Some [requests for files return 403](api-resources.md#what-you-get-for-free), so an ID can show that a document exists.

### Someone who can change rules or settings

| Case | Protection | Tests |
| --- | --- | --- |
| Workflows | **There is none against the editor of a workflow.** The server carries out the actions, so [this right opens the whole archive](workflows.md#who-should-have-the-right-to-change-workflows). A manual run also checks the rights of its user for each document. Only a superuser can configure mails and webhooks. | [changes](../crates/http/tests/workflow_changes.rs), [manual runs](../apps/depaper/tests/workflow_by_hand.rs) |
| Mail accounts | A stored password belongs to its server, port and security mode. Another destination needs the password again. Only the owner and superusers can fetch. | [mail accounts](../crates/http/tests/mail_connection.rs) |
| Storage paths | A name never leads out of the folder for documents, and never replaces a file of another document. A preview of a name shows no hidden label. | [templates](../crates/file-names/tests/language.rs), [moves of files](../crates/storage/tests/change.rs), [storage paths](../apps/depaper/tests/storage_paths.rs) |
| Application configuration | It needs a right of its own. A new address for text recognition needs the key again. Files go to another service only after a local approval. | [configuration](../crates/http/tests/configuration.rs) |

A rule can send original files to its fixed recipients. Restored actions need local approval. A database copy can contain live rules and encrypted messages waiting for delivery. Disable both kinds of delivery before [starting a trial copy](migration.md#workflows).

### Templates and regular expressions of users

| Case | Protection | Tests |
| --- | --- | --- |
| A template for file names | It sees a fixed list of values, and no file, variable or function of the server. A process of its own evaluates it, with limits for steps, memory and time. | [limits](../crates/file-names/tests/limits.rs) |
| A regular expression that takes very long | At its [time limit](matching.md#regular-expressions), it ends and does not match. Other rules go on. | [matching](../crates/matching/tests/rules.rs) |

### Requests to an address that a user enters

| Case | Protection | Tests |
| --- | --- | --- |
| Webhooks | Only superusers enter them. Without `PAPERLESS_WEBHOOKS_ALLOW_INTERNAL_REQUESTS`, each address of the host must be public, and Depaper connects only to an address that it has checked. It follows no redirect. | [webhooks](../crates/http/src/webhooks/tests.rs) |
| Mail servers | `PAPERLESS_EMAIL_ALLOW_INTERNAL_HOSTS=false` refuses the own network. The error has a general text, so it does not describe what listens there. | [mail servers](../crates/mail/tests/mailboxes.rs), [answers](../crates/http/tests/mail_connection.rs) |
| Language models | `PAPERLESS_AI_LLM_ALLOW_INTERNAL_ENDPOINTS=false` refuses the own network. A new address needs a local approval before it gets a document. | [model services](../crates/http/tests/suggestions.rs), [settings](../crates/http/tests/configuration.rs) |
| Text recognition by a service | `PAPERLESS_REMOTE_OCR_ALLOW_INTERNAL_ENDPOINTS=false` refuses the own network. A key never goes to another host than the one it was entered for. | [settings](../crates/http/tests/configuration.rs), [requests](../apps/depaper/tests/remote_ocr/mod.rs) |

**Internal addresses are allowed for mail, language models and text recognition,** because many installations have these services at home. Turn them off if you do not trust everybody who can enter an address.

### A file from an unknown sender

| Case | Protection | Tests |
| --- | --- | --- |
| Attacks a fault in a library | Each foreign format is read in a child process that lives for one document. It reads no other file, has no network and starts nothing that it has written. [Where this works](decisions/server-architecture.md#where-a-child-process-gives-up-its-rights) has the trials. The log says at the start what is missing. | [rights](../crates/child/src/rights.rs), [hostile files](../crates/processing/tests/engines/hostile.rs), [container](../image/test/run.sh), [service](../install/test-systemd.py) |
| Uses all memory, time or disk space | Each child process has limits for memory, time and the size of a file, and a folder that goes away. The server never reads the content itself. | [limits](../crates/processing/tests/engines/limits.rs), [full disk](../crates/http/tests/full_disk.rs) |
| Becomes ten gigabytes when somebody reads it | The import ends with its reason, and Depaper keeps the file. Meanwhile, other requests get their answers. The test imports a PDF, a picture, two letters, two tables and a mail of this kind. | [growing files](../apps/depaper/tests/growing_files/mod.rs) |
| Has a script for the browser of the reader | HTML and SVG files cannot be imported. Other files come with the type that Depaper has found, `nosniff`, and a policy with a sandbox. A PDF has no sandbox, because the PDF viewers of the browsers do not work in one. They run the scripts of a PDF without access to the page, and no test of ours covers that. An SVG logo becomes a picture. | [scripts in three browsers](../web/proxies/active-content.spec.ts), [headers](../crates/http/tests/document_files.rs) |

### A stolen database, backup or export

[Which copies need protection](#which-copies-need-protection) says what a reader of each copy learns.

| Case | Protection | Tests |
| --- | --- | --- |
| Passwords of users | Only hashes are stored, see [passwords](decisions/passwords.md). | [sign-in](../crates/core/tests/sign_in.rs) |
| Passwords of mail accounts, secrets of workflows, API keys of the configuration | They are encrypted with a key that is not in the database, and bound to their place. Nobody can move one to another account or server. | [mail accounts](../crates/core/tests/mail_accounts.rs), [workflows](../crates/core/tests/workflow_changes.rs) |
| An export | With a passphrase, its credentials are encrypted. | [exports](../apps/depaper/tests/export_imports.rs) |
| Sessions | The database has only a keyed hash, which opens no session. | [sign-in](../crates/core/tests/sign_in.rs) |
| Texts, names, API tokens, secrets of authenticator apps | **They are readable.** Protect each copy of the database. | |

### Another site in the same browser

| Case | Protection | Tests |
| --- | --- | --- |
| Sends a change with the session of the reader | A change through a session needs a CSRF token and a known origin. The cookies have `SameSite`. | [session requests](../crates/http/tests/authentication.rs), [origins](../crates/http/tests/proxy.rs) |
| Reads an answer | Only the origins in the settings can read one. | [origins](../crates/http/tests/proxy.rs) |
| Puts Depaper into a frame | Each page allows only its own origin. | [pages](../crates/http/tests/web.rs) |
| Opens the live connection | The server refuses an unknown origin. | [live connections](../crates/http/tests/live.rs) |
| Uses another host name for the server | The server answers only to the names in the settings. | [proxy headers](../crates/http/tests/proxy.rs) |

Keep the public address consistent across the proxy and the application.

### Secrets in logs and answers

The tests make a new random password for each account, and note each password, token, key and session of the run. They keep the console output, the log files, the results of the tasks and the answers of the API. At the end, `cargo xtask check` looks for each of these secrets in all of these texts, as it is and in base 64, base 32 and hexadecimal. `cargo xtask compare check` does the same for the comparison suite. Two tests put a known text into each of these places, and the search fails if it does not find them.

A few answers give users their own secrets on purpose: a new token, the profile, the sign-in of an app, and the passwords and headers of a workflow for its editor. The search leaves these out. The tests of these functions show who gets them.

Codes with six or eight digits are too short for this search. So are names and texts of documents: [the log can have names](logs.md#who-can-read-them).

## What is open

- The response time for private reports, see [SECURITY.md](../SECURITY.md#following-up).
- The secrets of authenticator apps are readable in the database, see [stored secrets](decisions/stored-secrets.md#what-this-does-not-protect).
- On a kernel without Landlock, a child process could read other files of the account of the server. Depaper goes on, and the log has a warning.
