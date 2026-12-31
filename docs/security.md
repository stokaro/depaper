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

The [security baseline](https://github.com/stokaro/depaper/issues/64) covers permissions at three levels. The tests below check visitors and accounts without grants across the API. Checking the rights on an individual object also requires a fixture for that resource. A response time for private reports remains open.

### Someone without an account

- Sign-in and password reset pages avoid disclosing which accounts exist. The [sign-in limits](settings.md#sign-in) apply to wrong passwords and codes. See [sign-in](../crates/http/tests/sign_in.rs), [second step](../crates/http/tests/second_step.rs) and [password reset](../crates/http/tests/new_password.rs).
- Live messages require a session. The server checks the origin and limits who can see an upload. See [live connections](../crates/http/tests/live.rs).
- Anyone who knows a working public address can read its content. A single-document link checks the creator's current access. A bundle stores a snapshot. Permanent removal blocks the old ZIP. A suspect ZIP from a migration stays unavailable until someone checks it and requests a rebuild. See [single files](../crates/http/tests/share_links.rs) and [bundles](../crates/http/tests/share_link_bundles.rs).

### Someone with access to part of the archive

The [permission tests](../crates/http/tests/hidden_objects.rs) send every method in the [API index](api-operations.md) twice, first without signing in and then with an account that has no global grants. A new method gets both checks. The usual replies are 401 and 403. The test names exceptions such as the public token request, the user's own profile and searches limited to visible results. A separate test compares replies in two archives that differ only in what the reader cannot see.

The server checks global rights and access to individual objects. An ID or a count can reveal a document even when the file stays hidden. A hidden object usually looks like a missing one. Some [file requests return 403](api-resources.md#what-you-get-for-free). Check [permissions](../crates/http/tests/permissions.rs), [hidden objects](../crates/http/tests/hidden_objects.rs), [statistics](../crates/http/tests/statistics.rs), [search](../crates/http/tests/search_secrets.rs), [suggestions](../crates/http/tests/suggestions.rs) and [files and thumbnails](../crates/http/tests/document_files.rs).

Access can change during work. [Bulk edits](../crates/http/tests/bulk_documents.rs), [tasks](../crates/http/tests/tasks.rs) and [history](../crates/http/tests/history.rs) have their own rules. A task may show that work took place without listing the documents. [Model suggestions](settings.md#ai) require local approval of the provider. Depaper checks permissions before sending examples and before returning an answer, even from the cache. [Chat](settings.md#ask-about-documents) requires separate local approval of both addresses. Each question goes to both services. The language model also receives matching passages. Depaper checks the reader's access to the document, notes, custom fields and labels again before transfer and before returning sources.

### Someone who can change rules or settings

- Workflows run with the authority of the server. A manual run also checks the user's rights for each document. See [manual runs](../apps/depaper/tests/workflow_by_hand.rs), [storage paths](../apps/depaper/tests/storage_paths.rs) and [configuration](../crates/http/tests/configuration.rs).
- A stored mail password belongs to its server, port and security mode. Changing the destination requires the password again. To exclude local and internal destinations for mail accounts, see [connection settings](mail.md#the-connection) and [mail tests](../crates/http/tests/mail_connection.rs). Review outbound access separately for each service.
- Only a superuser can configure [workflow mail](workflows.md#send-mail) or [webhooks](workflows.md#send-a-webhook). A rule can send original files to its fixed recipients. Restored actions need local approval. A database copy can contain live rules and encrypted messages waiting for delivery. Disable both kinds of delivery before [starting a trial copy](migration.md#workflows). Keep internal requests off unless workflow administrators may contact services on that network.
- Templates see a limited set of values and have [resource limits](../crates/file-names/tests/limits.rs). When a [regular expression](matching.md#regular-expressions) reaches its time limit, the rule does not match that document. See [matching tests](../crates/matching/tests/rules.rs).

### A file from an unknown sender

A file can use up processing time, memory or disk space. [Document processing](decisions/document-engines.md) uses private working folders and limits. Limits depend on the format and the program. See [engine limits](../crates/processing/tests/engines/limits.rs) and [full disks](../crates/http/tests/full_disk.rs). [#64](https://github.com/stokaro/depaper/issues/64) tracks isolation from the network and checks for files that expand during processing.

Uploaded content also reaches browsers. File responses tell browsers to use the declared content type. The content security policy depends on the type. The tests distinguish PDFs from other formats and check sandboxing for [shared images](../crates/http/tests/share_links.rs) and [document files](../crates/http/tests/document_files.rs).

### Another site in the same browser

Requests that change data through a session need a CSRF token. The server checks which address and origin it can trust. Keep the public address consistent across the proxy and the application. See [session requests](../crates/http/tests/authentication.rs), [proxy headers](../crates/http/tests/proxy.rs) and [live connections](../crates/http/tests/live.rs).
