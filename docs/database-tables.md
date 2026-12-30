# Tables of the database

This page is for contributors who build a feature on the tables. It has one line for each table, the reasons for the main choices, and the rules that a change of the data has to follow. The columns are in [`schema.yaml`](../crates/database/layout/schema.yaml), with comments. The general rules for names and types are in [the decision about the database](decisions/database.md#rules-for-the-tables), and [Database changes](database-changes.md) explains how to change a table.

Most tables have no code yet that writes them, except the takeover of an old installation. The layout holds everything that an installation of paperless-ngx v3.6.3 has, so that the takeover keeps the data of features that come later.

## Tables

The last column has the main issues that build on the table.

| Table | Content | Issues |
| --- | --- | --- |
| `depaper_installation` | One row about this installation: its UUID, the state of the takeover, the last number of a document | #18, #19 |
| **Accounts** | | |
| `depaper_users` | Accounts of people, and the internal accounts of an old installation | #24, #28, #78 |
| `depaper_groups` | Groups of users | #78 |
| `depaper_user_groups` | Members of groups | #26, #78 |
| `depaper_user_permissions` | Global permissions of a user, such as `view_document` | #26 |
| `depaper_group_permissions` | Global permissions of the members of a group | #26 |
| `depaper_user_preferences` | Settings of the web interface, one JSON object for each user | #29, #58 |
| `depaper_user_email_addresses` | Addresses that a user has confirmed or has to confirm | #75, #79 |
| `depaper_api_tokens` | The API token of a user | #24, #79 |
| `depaper_sessions` | Sessions and pending local codes. The JSON login records which steps succeeded and when. | #24, #28, #851 |
| `depaper_provider_sign_ins` | Short-lived sign-in requests. The browser has the random key, the database has its hash and the encrypted details. A request can be used once. | #77, #838 |
| `depaper_second_factors` | Authenticator app and recovery codes | #76 |
| `depaper_social_accounts` | Accounts at an identity provider that belong to a user | #77 |
| `depaper_object_user_grants` | Rights of one user on one object | #27, #171 |
| `depaper_object_group_grants` | Rights of a group on one object | #27, #171 |
| **Labels** | | |
| `depaper_tags` | Tags, with the tag above them | #38, #97 |
| `depaper_correspondents` | People and organizations | #37 |
| `depaper_document_types` | Types of documents | #37 |
| `depaper_storage_paths` | Templates for file names | #98 |
| `depaper_custom_fields` | Fields that users add to documents | #99 |
| **Documents** | | |
| `depaper_documents` | Documents, with everything that all versions have in common | #32, #33, #34, #86 |
| `depaper_document_files` | The files of a document: the first one, and one for each added version | #36, #51, #87 |
| `depaper_file_identities` | What tells whether a file is still the right one | #87, #140 |
| `depaper_document_texts` | The text of a file | #43, #48 |
| `depaper_document_barcodes` | Barcodes on the pages of a file | #196 |
| `depaper_document_tags` | Tags of documents | #32, #33 |
| `depaper_custom_field_values` | The value of a field on a document | #100, #190, #218 |
| `depaper_document_links` | Links between documents, for fields of the type `documentlink` | #100 |
| `depaper_notes` | Notes on documents, see [documents.md](documents.md#notes) | #88 |
| `depaper_history_entries` | Who changed what, see [documents.md](documents.md#history) | #89 |
| `depaper_search_stamps` | The state of each changed document for the search index, see [search.md](search.md#how-the-index-follows-the-database) | #48 |
| `depaper_share_links` | Public links to one document, see [share-links.md](share-links.md) | #96 |
| `depaper_share_link_bundles` | Public links with the checksum and version IDs of the ZIP snapshot, see [share-links.md](share-links.md#bundles) | #188 |
| `depaper_share_link_bundle_documents` | Documents of a bundle | #188 |
| `depaper_unfinished_bundle_files` | ZIP files in the media folder that have to go | #188 |
| `depaper_saved_views` | Filters of the document list with a name, see [saved-views.md](saved-views.md) | #101 |
| `depaper_saved_view_rules` | The filter rules of a saved view | #102 |
| `depaper_ocr_templates` | Templates that read zones of a page | #201 |
| `depaper_ocr_zones` | Zones of a template | #201, #202 |
| **Mail** | | |
| `depaper_mail_accounts` | Mailboxes to import from, see [mail.md](mail.md) | #119, #120, #205 |
| `depaper_mail_rules` | What to do with the mails of an account | #121 |
| `depaper_mail_rule_tags` | Tags that a rule assigns | #121 |
| `depaper_processed_mails` | Mails that a rule must not handle again | #122, #124 |
| `depaper_mails_in_work` | Mails whose files wait for their import, or whose action is due | #122, #124 |
| **Workflows** | | |
| `depaper_workflows` | Workflows, their order, local mail approval and the review flag for restored schedules, see [workflows.md](workflows.md) | #127, #131, #206 |
| `depaper_workflow_triggers` | Events that start a workflow, with simple filters | #127, #128 |
| `depaper_workflow_trigger_objects` | Tags, correspondents and other objects in the filters of a trigger | #127, #128 |
| `depaper_workflow_actions` | What a workflow does | #127, #129 |
| `depaper_workflow_action_objects` | Objects that an action assigns or removes | #127, #129 |
| `depaper_workflow_emails` | The mail of an action | #131 |
| `depaper_workflow_deliveries` | Encrypted mail and webhook requests awaiting delivery, claims, retry times and recent recipient counts. A finished delivery keeps no message | #131, #551 |
| `depaper_workflow_webhooks` | The web request of an action | #551 |
| `depaper_workflow_events` | Changed documents whose workflows have not run yet. A change writes the row in its own transaction, and a workflow never does | #128 |
| `depaper_workflow_runs` | Runs of workflows: the workflow, the document, the event and the time. A schedule acts once because of them | #128, #206 |
| **Server** | | |
| `depaper_scan_sides` | Arrival order by scanner folder, options and time left for a matching stack of backs | #197 |
| `depaper_scan_sources` | Task, sender, storage name, checksum and number of parts of an original scan | #862 |
| `depaper_scan_parts` | The current import task of each part and the source it belongs to | #862 |
| `depaper_tasks` | Records of work in the background and the request that started each reading | #40, #110, #111, #407 |
| `depaper_upload_keys` | The keys that clients send with their uploads, so that a file that is sent again is added once | #251 |
| `depaper_unfinished_imports` | What is left to do with the files of an import, see [imports.md](imports.md#a-stop-at-any-moment). A number below 0 is not a task: it has files of an [export](export.md#how-an-import-works) on their way into the archive | #39, #144 |
| `depaper_folder_files` | The files of the consumption folder whose import waits, or that are still there after it, see [below](#main-choices) | #106 |
| `depaper_unfinished_removals` | The files of documents that are gone for good, until the files are gone too, see [trash.md](trash.md#a-stop-at-any-moment). Also the files of a document that is being [read again](documents.md#reading-a-document-again). All of them wait while an [export](export.md#how-it-works) runs | #141, #118, #142 |
| `depaper_unfinished_moves` | The documents whose files perhaps need other names, and the files on their way to one, see [file-names.md](file-names.md#a-stop-at-any-moment) | #140 |
| `depaper_job_runs` | The last run of each regular job, so that a run happens once | #112 |
| `depaper_live_events` | News for open pages, for five to six minutes, see [live-connection.md](live-connection.md#how-it-works) | #83, #113 |
| `depaper_configuration` | Settings that an administrator saved in the web interface | #80 |

## Main choices

**A document and its files are two tables.** The API shows one document with a list of versions. So `depaper_documents` has what belongs to the document, such as title, tags and owner, and `depaper_document_files` has what belongs to one file, such as checksum and name. A list of documents never has to filter versions out. `current_file_id` names the newest file that is not in the trash, so a list needs no search for it.

**Documents and files have one range of numbers.** A version has a number of its own in the API, and its thumbnail is named after it. `has_own_thumbnail` says in which folder the thumbnail is: `documents/depaper-thumbnails` if Depaper made it, and otherwise `documents/thumbnails` of paperless-ngx. The first file has the number of the document. The next number comes from `depaper_installation.last_document_id`: change this row first, in the same transaction, and use the result for both tables. A number is never used again, also not after the document was deleted for good, because old links and files can contain it.

**A path can lead to a file of somebody else.** `lost_files` names the files that are not at their paths, or that are not the right ones there, see [the takeover](decisions/takeover.md#files-that-both-programs-name). Code gets a path only from `StoredVersion`, which says `Lost` then. Nobody may open, move or delete such a file for this document. Another document can have the path in the old database also if the file is the right one, so ask the old database before a file moves or goes. `has_followed_path` means that the path does not follow the document: paperless-ngx chose it after the takeover, or the files could not move after a change. It can contain a title or a label that the readers do not know, so no answer contains it.

**A path can change between a question and its answer.** The files of a document move after a change. So nobody opens a path from the database directly. `Archive::open_version` asks the database again after it has opened a file that it does not know, and finds a file that is on its way.

**Depaper knows its files by more than their paths.** `depaper_file_identities` has the number, the size and the time of the last change of each original, each archive file and each thumbnail, as the file system gives them, and the checksum of the thumbnail. The other two checksums are in `depaper_document_files`. It is a table of its own, because only the answer with a file and the comparison at the start read it. Whoever writes a new file changes the row in the same transaction. A new name needs no change, except on another disk, where the file is a copy. [takeover.md](decisions/takeover.md#files-that-both-programs-name) has the reasons.

**A file in the consumption folder has a row as long as it is there.** `depaper_folder_files` says that the import of a file waits, that the document is stored and the file is going to be deleted, or why the file stays. The row comes in the same transaction as the task of the import. So the server cannot end between the two, and only one of several watchers takes a file. `path_key` is the SHA-256 checksum of the path, because no system can keep a long text unique. A path that is not valid UTF-8 has the form `hex:` with its bytes. `folder` is the part of the path that somebody watches, because Depaper follows no links below it. The name alone decides nothing: `identity` and `checksum` say which content was tried. If an imported file has to stay and gets another name, the row gets this name before the file. A row goes when

- the server has deleted the file after the import, which is the usual end. Until then the row has the state `imported`, so the next start goes on,
- the import finds another file there or none,
- a watcher sees that the file is gone. For a file that it has not seen itself, the folder must have other entries, because an empty folder can be a share that is away.

So the table has only files that wait, and those that failed or could not be deleted and are still in the folder. Rows of a folder that nobody watches any more stay. They are as many as the files that were left there.

**A mail is in one of two tables, and never in none.** `depaper_mails_in_work` has a mail from the moment when its files are in the storage area for imports. The row comes in the transaction that adds the tasks of these imports. Each import takes itself off `imports_left` in the transaction that stores its document or its failure. When the action of the rule is done, or when an import has failed, one transaction writes the record into `depaper_processed_mails` and removes the row. A fetch skips a mail that is in one of the two, so no kill can lose a mail or import it twice. The unique index keeps two fetches at the same moment apart. `letter_key` is a sum of the message ID, because the number of a mail can belong to another one later. Three columns are for the action. `choice` is a sum of what the rule said about the files at the import, `stored_files` has the checksums of the imported files, with the document and its owner if a workflow has given it to somebody, and `failing_since` has the time of the first attempt that failed. With the first two, "delete" does not run if something of the mail is missing now.

**Each path has a number for comparisons.** Some disks take `Rent.pdf` and `rent.pdf` for one file, so [the rule for names](decisions/file-names.md#names-that-are-almost-the-same) has to find paths without regard to case. `original_path_key` and `archive_path_key` have a number for the path in a common form, and an index. The number is 0 without a path. Several paths can have the same number, so compare the paths of the rows that you find. A row of an older version has no number until the next start. Such a row can have every path.

**The text is in a table of its own.** It is often larger than all other columns together, and most queries do not need it.

**The length of the text is beside the file.** The statistics need the sum of all lengths. With 100,000 texts of 20,000 letters, that takes 16 to 200 ms with `character_count`, and up to 42 seconds without it, because the database reads all texts. `write_text()` in `crates/core` is the only place that writes a text, and it writes both. A row of an older version has no length. The server counts these texts while it runs, 200 with one statement and with a pause after it, so nobody waits for that at the start.

**The database answers the filters for a part of the text, and not the search index.** This concerns the four filters of `content` in #33, and `search` and `title_content`, which look for the same characters in the title and the text. They use `content_fold`. An index (#48) knows words, so it cannot say whether a text ends with some characters or has them in the middle of a word, and it can be behind the database after a crash. The searches `text`, `query` and `title_search` belong to the index. We measured 100,000 texts of 2,800 characters each, 280 MB together, with a word that no text has:

| | PostgreSQL 18 | MariaDB 12.3 | SQLite |
| --- | --- | --- | --- |
| `content_fold` | 0.4 s | 0.9 s | 0.8 s |
| without the column, with the functions of the database | 1.4 s | 1.2 s | only ASCII letters |

The price is space: the column is as large as the text itself.

**A link, a bundle or a note can name one version.** The old API accepts the number of a version in place of a document. Such a link sends exactly this file, also when newer ones exist, and the user who made it meant this file. So these tables have a `file_id`. Without a value, a link points to the newest version. A bundle takes that version at packing time (#96, #188). While the version is in the trash, its link is not valid and its note is hidden. When the version is deleted for good, the database deletes both.

**Rights are in two tables for all kinds of objects.** One rule, in one place, decides about documents, tags, mail accounts and all others, so there is one form of the condition to test. `object_kind` says which table `object_id` belongs to. The database cannot check this reference: who deletes an object also deletes its grants in the same transaction.

**An object without an owner is visible to everyone.** That is a rule of the contract. So a missing owner is never a harmless repair. So the server does not delete a user who still owns objects. Where the owner is a part of a unique name, the column has no `ON DELETE SET NULL`, and the database refuses it too.

**Values of custom fields have typed columns.** A number is compared as a number and a date as a date, and an index covers both. The text of a value is there as the user wrote it, folded for the search, and shortened for the order. `is_empty` tells a field without a value from a field that the document does not have.

**A link between documents has a row for each direction.** The API shows both sides. With two rows, each document can be read alone, and deleting a document removes both by the foreign key.

**A trigger and an action belong to one workflow.** The API writes them as parts of a workflow. An old installation can share one between several workflows. The takeover makes a copy for each, so a later change of one workflow does not change another one.

**Objects in filters and actions of workflows are rows with a role.** The role is the name of the field in the API, such as `filter_has_tags`. One index answers the question "which workflow uses this tag", which the server asks before it deletes the tag. It turns the workflow off then. Otherwise the workflow would lose a filter and act on more documents than before.

**The history keeps entries of deleted objects.** So the object and the document have no foreign key. `document_id` is also there for changes of notes and values, because the page of a document shows all of them.

**An entry about tags has their IDs.** The API shows a name only to somebody who may see the tag now, and it does not show the IDs. A tag without an ID counts as private or deleted, also in the entries of a development version that did not write IDs yet. They need no migration.

**JSON is text.** The three systems store and compare JSON in different ways. A query never looks into it. What a filter needs has a column.

**A setting without a row has no saved value.** The environment or the default applies then. The takeover keeps each old value as it was, also an empty text or a zero. #80 says that these two count as missing, but `false` does not.

## Rules for code that writes

- A column that ends in `_sort` or `_fold` is written together with its source, with `sort_key` and `folded` of `depaper-database`. A filter sends the text of the user through `folded` too.
- `original_path` and `archive_path` are written together with their keys. `PathColumn::values` of `depaper-database` gives both, and no other code writes these columns. A path with a wrong key looks free, and its file can be deleted.
- `modified_at` of a document changes when the API says so (#34), and the server writes it.
- A row in the trash has `deleted_at`. A document in the trash keeps its files, notes and values as they are. `deleted_at` of a file means that this version alone was deleted.
- `current_file_id` and `last_version_number` change in the transaction that adds, deletes or restores a version.
- A file is stored before its row is committed, and a row is deleted before its file. The crate `depaper-storage` explains why.
- The API shows `file_id` of a link or of a member of a bundle as `document`, if it has a value. The recorded answers of the reference have it like this.
- `name_copy` of a new saved view is 0. Other values exist only for old views with the same name and owner. A view with a new name or a new owner gets 0. The index does not find an old view with this name and another number, so the server looks for all of them first.
- The preferences of a user have IDs of saved views in a JSON text. The deletion of a view takes its ID out of the text of each user, in the transaction of the deletion. An ID without a view has no effect.
- A session is stored under the SHA-256 hash of the value in the cookie, so a copy of the database does not sign anybody in. A new password and a deactivated account end all sessions of the user.
- `depaper_sessions` also has the sign-ins that wait for the code of an authenticator app, for ten minutes at most. The hash of such a row has another prefix, so its cookie never works as a session. The right code removes the row and starts a session.
- A link for a new password is a row of `depaper_sessions` too, for one hour at most and with a prefix of its own. So everything that ends the sessions of a user also ends the link: a new password, or a deactivated account. The hash includes the mail address, so a link ends when the user gets another one.
- `result` of a task has a reason that a user can read, never a trace of the program. `input` and `result` go to clients.
- `private_input`, `claimed_by` and `attempt` of a task are for the queue (#40) and never go to a client. `private_input` has what the work needs, for example the place of an uploaded file, or the documents and the values of a bulk operation. It goes away at the end of the task, except for an import that the server interrupted. After a failure, `result` names this place too, but only within the data folder. The full path is only in the log. `claimed_by` is a random number that a process chooses at its start, so that the next start finds work whose process is gone. `attempt` counts the attempts of one import, up to three.
- The server does not delete a user who owns objects, also not with a document in the trash. It answers 400 with the number of objects of each kind. The administrator gives them to somebody else first, or sets the account inactive. paperless-ngx v3.6.3 deletes the user, and everybody can see the objects then (#78). What the server recorded for the user cannot be given away by hand: tasks go to the first active superuser, as in the takeover, and the record of a mail goes to the owner of its rule. The [share links](share-links.md) of the user stay without a creator, and do not work anymore.
- Others can have chosen a user as the owner of their new objects. When the server deletes this user, it removes the choice from their preferences, so a new object belongs to its author again. paperless-ngx v3.6.3 writes `null` there. That is also the choice "no owner", so everybody could see the new objects (#329).
- One active superuser always remains. The server answers 400 to a request that would delete the last one, set it inactive or take its rights. Without a superuser, only somebody with access to the machine could repair the accounts.
- Only a superuser changes a superuser, and only a superuser gives or takes the two flags. `is_staff` alone gives no right to manage accounts, and it protects its account less: somebody with the permission to change or delete users can change the first name, the groups and the permissions of a staff account, turn it off and delete it. If this person is not staff, or has fewer rights than the account, its user name, mail address and password stay, and it cannot be turned on again. This way nobody gets more rights than before.

## Columns with secrets

These values must not appear in a log, an error or the history. [The record about stored secrets](decisions/stored-secrets.md) says how the API treats them, and which ones are encrypted. That is built for mail accounts and for `passwords` and `headers` of workflows. #426 is about the second factor and the configuration.

| Table | Columns |
| --- | --- |
| `depaper_users` | `password_hash` |
| `depaper_api_tokens` | `token` |
| `depaper_second_factors` | `secret` |
| `depaper_mail_accounts` | `password`, `refresh_token` |
| `depaper_workflow_actions` | `passwords` |
| `depaper_workflow_webhooks` | `url`, `params`, `body`, `headers` |
| `depaper_configuration` | `value`, for example an API key |
| `depaper_share_links`, `depaper_share_link_bundles` | `slug`, because the link works without signing in |

## What the takeover leaves out

The log has a line with the number of rows for each of these cases:

- Notes, share links, field values and workflow runs that a user had deleted one by one. A user cannot restore them in paperless-ngx either. Those of a document in the trash come back with the document.
- Rows that point to an object that does not exist, for example a permission on a deleted document, a member of a bundle, or a workflow with a trigger that is gone. This includes permissions that the old database itself no longer knows. Such rows are left over from older versions.
- Tags, field values and permissions of a single version. The reference gives a new version the inbox tags and does not show them, because the tags of the document count. So this line is normal in an installation with versions.
- Second factors other than an authenticator app and recovery codes.
- Identity providers that were added in the administration pages. Depaper reads them from `PAPERLESS_SOCIALACCOUNT_PROVIDERS`.
- History entries that do not describe a change, or that are about objects without a table in Depaper.
- Settings and lists that are not readable, such as a setting that is not JSON.

The takeover does not read these, so the log does not count them:

- Login sessions. Each user signs in once more.
- Traces of the program in the results of failed tasks. The readable reason stays.
- The log of the administration pages, and keys for the confirmation of a mail address.
- The tokens that a user got from an identity provider. The account stays connected, and the provider gives a new token at the next sign-in.
- Fields of the history that the API of v3.6.3 does not show: the mail address of the user at that time (`actor_email`), the port (`remote_port`), the number of the request (`cid`), copies of the object and of the change (`serialized_data`, `changes_text`), and a reason for changes of versions (`additional_data`), which the change itself also says. The name of the object at that time (`object_repr`) is read only for custom fields, because it has their value. The user, the time, the network address and the change stay.

## What the takeover changes

The log has a line with the number of rows for each of these cases:

- A task that was waiting or running becomes a failed one with a reason, because nobody will finish it.
- A trigger or an action that several workflows share becomes one for each of them.
- A link of a custom field to a version becomes a link to its document.
- An OCR template with a version as its sample gets the document of this version. Its zones can lie on another picture then, so check them.
- Tags that are above each other in a circle become tags at the top.
- Saved views of one owner with the same name stay, and `name_copy` keeps them apart.
- A number that needs more than 32 bits becomes the nearest possible one: the page size of a saved view, the port of a mail account, the order and the days of mail rules and workflows, and the sizes and places in OCR templates. Only an old database on SQLite or MariaDB can have such numbers.
- The password and the refresh token of a mail account get the beginning `clear:`. The next start of the server [encrypts them](decisions/stored-secrets.md#secrets-in-clear-text-after-a-takeover).
- Of two tags, correspondents, document types, storage paths, OCR templates or mail rules with one name and without an owner, only the first one keeps the name. The other ones get their number behind it. This happens [with MariaDB only](decisions/takeover.md#mariadb), and the log has the old and the new name of each one.
- Share links, bundles, mail accounts, mail rules, records of mails and tasks whose owner does not exist belong to the first active superuser. A mail rule gets its number behind its name if the superuser has a rule with this name, and a second number if this name is taken too.

A right to delete one single object stays as it is. Only the administration pages of paperless-ngx could give it, and neither the API nor the interface shows it. So the log names each of them, up to ten, with the user or the group and the object (#27).

JSON and other text stay as they are written, also the order in an object. Only two are written again: the result of a task if a field had to be removed, and a history entry about tags, because it gets their IDs. A name that several tags have, or none, gets no ID, and then only superusers see it.

The history of a field value has the full text in Depaper. In v3.6.3, the API answers only `https` for a link and `A` for a value `A ` with a space at the end, while the database has the full value.
