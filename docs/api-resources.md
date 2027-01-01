# Add a resource to the REST API

See the [API guide](api.md) for client examples. After changing an operation, run `DEPAPER_UPDATE_DESCRIPTION=1 cargo test -p depaper-http --test description` and then `pnpm generate` in `web`. Review the changes to the [operation list](api-operations.md) and the web client together.

A resource is a kind of objects with two paths, for example `/api/document_types/` and `/api/document_types/{id}/`. This guide shows what you write for a new one, and what you get without writing it. `document_types` is the complete example. Documents have rules of their own, see [documents.md](documents.md).

The rules are in `crates/core`, and it knows nothing about HTTP. `crates/http` translates between requests and rules. It has no access to the database, so it cannot go around a rule.

## What you get for free

**Access**, from `Archive` in `crates/core/src/object.rs`:

- Each function takes the acting user (`Actor`). The server itself is `Actor::system()`.
- The global permission of the kind is checked first, and then the rights for the single object. The method of the request selects the permission.
- The rule for single objects is a part of each query. So a list, its count, its pages, `all` and a single object always agree. You name this rule, see below.
- An object that the user cannot see gives the same answer as a missing one, for each method. The contract has one exception: `root/`, `download/`, `preview/` and `thumb/` below a document, and `bulk_download/`, answer 403 for a hidden one.
- `owner`, `set_permissions`, `permissions`, `user_can_change` and `full_perms` work for each kind with the rule `Owner`. So do the unique names of an owner.
- A change locks the row and repeats all checks in its transaction. A refused request changes nothing. A transaction that the database stopped to resolve a deadlock runs again.
- Rows that exist for nobody, such as documents in the trash, are missing everywhere. `Kind::exists` has the condition.
- The grants of an object disappear with the object. A user who owns objects cannot be deleted, because everybody can see an object without an owner. Share links do not count, see [share-links.md](share-links.md#who-may-do-it).

**HTTP**, from `crates/http/src/api`:

- The order of the checks: unknown path, version and format, credential, CSRF token, global permission, method, object, content.
- The CSRF token of a session is in the header `X-CSRFToken`. A page that sends a form without a script has it in the field `csrfmiddlewaretoken`. This works for each path with `application/x-www-form-urlencoded`, and the server compares both in the same way with the cookie.
- The versions 9 and 10, the version headers, `Allow`, and JSON for every error.
- Pages with links, `page_size`, `ordering`, and the filters that you name.
- JSON, forms and forms in several parts. All wrong fields come in one answer. Unknown and read-only fields are ignored.
- `PATCH` changes only the fields that it has. `PUT` needs the required fields and removes a missing owner, except for saved views and mail accounts (`PUT_REMOVES_OWNER`). Other missing fields keep their value.
- The answer to a creation or a change is the object. A user without the permission to view these objects gets only `id`.
- `HEAD`, `OPTIONS` with a description of the fields, and the schema at `/api/schema/`.

## Steps

### 1. The rule for single objects

The global permission says who may view tags at all. The rule says which tags. `Kind::place` in `crates/core/src/access.rs` names one for each kind:

| Rule | Who may use an object |
| --- | --- |
| `Owner` | the owner, everybody with a grant, and all users if it has no owner |
| `Document` | whoever may see its document, and to change or delete it, whoever may change the document |
| `OwnerAndStaff` | the owner, staff and superusers, and all users if it has no owner. Nobody can share it. Tasks have this rule. |
| `OnlyOwner` | the owner and superusers, and all users if it has no owner. Nobody can share it. The records of mails have this rule. |
| `Everybody` | all users with the global permission |
| `Unwritten` | nobody |

Take the rule from the task of your kind, also if the table already says something. A kind has `Unwritten` while its rule is a special one that nobody has written yet. Then an `Object` of this kind does not compile, and `reader.visible(kind)` is empty also for a superuser. Write the rule in `Actor::condition` first.

Never use `Everybody` to get started. It shows the objects of all users to each other.

### 2. The object, in `crates/core`

Look at `document_type.rs` for a label with a name and a matching rule, and at `group.rs` for an object without an owner.

1. Write a type with the values of the object and derive `FromRow`. It holds what the database has, not what the API shows.
2. Write the type for the input. Each field is an `Option`, and `None` means that the field keeps its value. A new object gets the default.
3. Implement `Object` to read the objects:

   | Item | Content |
   | --- | --- |
   | `KIND` | names the table, the permissions and the rule from step 1 |
   | `IS_TREE` | whether an object can be below another one. The base then locks the table for a change and counts the objects below. |
   | `Details` | what a reader can ask for beyond the simple values, or `()` |
   | `columns` | the columns to read. A computed one gets the reader. A count of other objects must use `reader.visible(kind)`. |
   | `complete` | reads parts from other tables. It gets the reader and the details. The default does nothing. |

   Implement `Editable` if the common rules for changes fit:

   | Item | Content |
   | --- | --- |
   | `TAKEN` | the field and the text when a unique value is taken |
   | `changed` | puts the input on the old object and checks all values |
   | `values` | the columns to write |

   The other functions have an empty default. `save_parts` writes other tables, `prepare` does slow work before the transaction, `check` holds rules for who may do what, `hold_documents` locks the documents that change too, and `before_deletion` does what a foreign key cannot do. A change of an object that documents show needs an entry in the history and a mark for the search index. `label::after_change` and `label::before_deletion` do this for labels.
4. Give the type its orders (`Order::by`, or `Order::by_optional` if an object can be without a value) and filters (`Filter::text`, `Filter::new`, or `Filter::reading` if it has to read something first) as constants and functions.
5. Export the types in `lib.rs`.

Some objects are connected with others. The base cannot know these cases, so take care of them yourself:

- The input names other objects, for example the tags of a document. Call `Actor::check_references` in `check`. A hidden object gives the same problem as a missing one, and a reference that is there already stays allowed.
- A bulk action changes a list of objects. Call `Actor::require_all` with all IDs first. One hidden object in the list is an error like a missing one, and then nothing changes. [Many labels in one request](#many-labels-in-one-request) and [many documents](documents.md#many-documents-at-once) already have their own functions.
- A filter or an order uses values of another object, for example the name of the correspondent. Build it from `reader.visible(kind)`. Without that, a user can find out a hidden name letter by letter.
- The object contains other objects, for example the children of a tag. `complete` gets the reader for this.
- A rule is about more than one row, for example that a tree has no loops. The base locks only the row of the object, so `check` must lock the others.
- The database deletes more rows together with the object. Remove their grants with `sharing::remove` in `before_deletion`.

### 3. The JSON, in `crates/http/src/resources`

1. Write a type with the fields of the contract, and derive `Serialize` and `JsonSchema`. Its name in the schema comes from `#[schemars(rename = "...")]`. Leave out `owner`, `user_can_change` and `permissions`.
2. Implement `Resource` for the type from `crates/core`: the two paths, the names of the orders, the default order, the translation to the JSON, and the filters. Implement `EditableResource` for the fields of the input. A kind without `Editable` uses `readable` for its `GET` and adds its own functions for the other methods, as documents do.

   If the kind has `Details`, `details` makes them from the parameters of the request, and `parameters` describes these parameters.
3. Add one line to `router` in `resources/mod.rs`.

The code that reads fields and filters also describes them:

```rust
fn input(fields: &mut Fields<'_>) -> GroupInput {
    GroupInput {
        name: fields.field("name").required().text(150),
        permissions: fields.field("permissions").required().texts(),
    }
}
```

`Field` has `text`, `text_or_empty`, `text_or_null`, `long_text`, `secret`, `email_or_empty`, `boolean`, `choice` and `one_of` (for numbers with a name), `word` (for texts), `date`, `number_in`, `number_or_null`, `id`, `ids`, `texts`, `texts_or_null`, `time`, `time_or_null`, `object`, `objects`, `json`, `file`, `any` and `unchecked` (for a value that the core checks). `or_null` accepts `null` as a value of its own. If a type is missing, add it there and not in your resource, so that its errors and its description are the same everywhere.

A filter with a fixed list of words is `Filters::choices`. One word can stand for several values.

A field that only one version has is an `Option` with `skip_serializing_if`. Compare with `call.request.version`. In `input`, ask `fields.are_for(version)` before you read the field. [Saved views](saved-views.md) have such fields.

### 4. Tests

- `crates/http/tests/hidden_objects.rs` tests your resource without any work. It sends the same requests in two worlds. A user sees the same objects in both, but the hidden ones are different. If one answer is not the same, the user learns something about them, and the message names the user, the request and the field. One user has all permissions and sees nothing of the objects of others. There is also one user for each kind with the permissions for this kind only, so every object of another kind is hidden, also in a count. The requests use each parameter, each order and both versions. They put the ID and the full text of a hidden object into each parameter and each field that has a place for it. The test also checks that nobody changes an object that they may only see. It needs something from you in these cases:
  - The server cannot read a row, because a column needs a certain form. Add the column to `VALUES` in `common/worlds.rs`.
  - All users with the global permission may see all objects. Add the path to `FOR_EVERYBODY`, if the task says so.
  - Your resource has a hidden part that no row connects with a visible object. Add the connection in `Table::reference`.
  - An answer tells something on purpose, for example that another user has an object with the same name. Add it to `EXCEPTIONS` with the reason. The test fails when an exception is not needed anymore.
- `apps/depaper/tests/object_rights.rs` asks each operation that names an object, in its address or in its content, about an object of somebody else. The user has all global rights. The same request about an own object has to work. A usual resource needs nothing from you. In these cases, the test fails and says what to add:
  - A new field has a number. Say in `meaning` whether it names an object that can belong to somebody.
  - The request about an own object does not work, because the description does not show what the content needs. Add a content to `special_content`.
  - The right to view is enough for an operation that is no `GET`, or the operation needs something that the test does not have. Add it to `EXCEPTIONS`, with the reason or with the test that covers it.
- The test does not know what is right for the deletion of a visible object, for bulk actions, and for files and the search. Write these tests yourself.
- `crates/core/tests`: the rules of your kind, with `on_every_system!`. The common rights have their tests in `permissions.rs`, so do not repeat them.
- `crates/http/tests`: the fields and their errors. `Server` in `tests/common` runs the whole HTTP part, and compares each answer with the schema. A field without a description fails the test.
- `cargo xtask compare check <resource>/ --accept`: the same requests as to the reference. See [comparison.md](comparison.md).

## Other paths

A path that is not a resource is an `Endpoint`. It must say who may use it:

```rust
Endpoint::new("statistics/", Permission::SignedIn).get("retrieve", retrieve)
```

| Permission | Who may use the path |
| --- | --- |
| `ByMethod(kind)` | users with the permission of the method for this kind |
| `Always(right)` | users with this right, for each method |
| `Either(right, right)` | whoever has one of the two rights |
| `SignedIn` | each user |

`Endpoint::open` is for everybody. Its handler gets no actor, so it cannot read an object by mistake.

`ui_settings` is the example for data that belongs to the acting user. The functions of `Archive` in `crates/core/src/preferences.rs` take the user from the actor and never an ID, so nobody can ask for the data of another user.

A handler gets a `Call` with the actor. For `POST`, `PUT` and `PATCH` it also gets a `Body`, which is not read yet: check the rights for the object first, and then read it. The handler returns `Json`, `Created`, `Deleted`, or `Other` for a file. `Body::read_with_file` writes the file of a form to the disk while it arrives, so a large upload needs no memory. `upload.rs` shows it. The types of the content and of the answer are the description in the schema.

## Additions of Depaper

paperless-ngx does not have these. A client that does not know them gets the same answers as before. The web interface needs them.

| Addition | Where | Meaning |
| --- | --- | --- |
| `user_access=true` | `GET`, `PUT` and `PATCH` of each kind with the rule `Owner` | Each object gets `user_access` with `view`, `change`, `delete` and `share`: what this user may do with it. The answer to a change says what holds after it. A user who gives the own object away gets the object in this answer for the last time, with `view: false`, and the next request is 404. The rights for the kind count too, and the conditions are the ones that the request itself meets later. For example, `delete` is `false` for a tag with a tag of somebody else below it. Only objects that the user can see count for this, so `DELETE` can still answer 403 because of a hidden one, and a client must show that answer. So a client does not have to know the rules about owners. |
| `unchanged_since=<time>` | `PUT` and `PATCH` of a document | The `modified` that the client knows. If somebody saved the document since, the answer is 409 and nothing changes. The server compares it in the transaction of the change, behind the lock of the document. A client then reads the document, adds its own changes and sends them again. |
| `expected` in the request body | `PUT` and `PATCH` of a tag, correspondent or document type | An object with the old values to compare, using the same keys as the update. For example, `{"name":"Vehicle","expected":{"name":"Car"}}` changes the name only while it is still Car. The server compares the supplied fields under the row lock. If any of them changed, it returns 409 and saves nothing. Omitted fields are left out of the comparison. The check for `set_permissions` covers the supplied user and group lists and requires the right to share the object. |
| `remove_tags` | `PUT` and `PATCH` of a document | IDs of tags that go away with everything below them. A list in `tags` never removes a tag that the user cannot see, so this is the only way to do it. An ID that is not on the document means nothing, and the answer does not tell why. |
| `expected_removed_tags` | `PUT` and `PATCH` of a document, or `parameters` of `remove_tag` and `modify_tags` at `POST /api/documents/bulk_edit/` | Optional list of tag IDs that may disappear, including descendants. An empty list protects every tag. If any document would lose another tag, the answer is 409. A task checks again under lock and fails without changing any document if the selection would lose another tag. See [Tags](documents.md#tags). |
| `mime_type` and `has_archive_version` | each entry of `versions` of a document | The type of the original of this version, and whether it has an archive file. `mime_type` and `archived_file_name` of the document itself belong to the first file, as in v3.6.3, but clients get the newest one. So a client that shows or prints a file looks at the first entry of `versions`. An entry of the trash with a `root_document` is different: it is a single version of a document that stays, and its `versions` are the ones that the document still has. There the fields of the entry itself describe its file. `/api/documents/{id}/metadata/` has the same two facts, but it reads the file for them. |
| header `Depaper-File-Mark` | answers of `download/`, `preview/` and `thumb/` below a document, also for a part of the file and with the status 304 | Names the content of the file. Two answers with the same mark have the same file, or parts of it. Another title, date or correspondent changes the name of the file and with it the `ETag`, but not the mark. So a client that loads a file in parts compares the mark, and begins again only when it is another one. It is a text to compare, and nothing in it has a meaning. |
| `trash_cleanup_enabled` | `settings` in the answer of `GET /api/ui_settings/` | Whether the regular job empties the [trash](trash.md). With `PAPERLESS_EMPTY_TRASH_TASK_CRON=disable`, nothing happens after the days of `trash_delay`, and a client must not say so. |
| `time_zone` | `settings` in the answer of `GET /api/ui_settings/` | The name of the [time zone of the server](settings.md#time-zone), such as `Europe/Berlin`. The [periods of a query](search.md#query-language), such as `created:"this month"`, begin and end at midnight there. So a client that shows their days calculates them in this zone and not in its own. |
| `public_address` | `settings` in the answer of `GET /api/ui_settings/` | `PAPERLESS_URL` with the base path, or null without that setting. A client that shows the address of a [share link](share-links.md) begins with it. Without it, the client has only the address in its own browser. |
| `workflow_parts` | `settings` in the answer of `GET /api/ui_settings/` | An object with `triggers` and `actions`: the types that Depaper runs, with the numbers of the API. A [workflow](workflows.md) can have others. The server stores them and leaves them out, so a client has to say that a part of the workflow waits. |
| `character_count_is_complete` | the answer of `GET /api/statistics/` | False for some minutes after an update from a version that did not store the length of the texts. The server counts them while it runs, and until then `character_count` has only the sum of those that are counted. |
| `link_details=true` | `GET` of share links, and of the links to a document | Each link gets `link_details`: whether it works now, who made it, and whether this user may delete it. [Share links](share-links.md#when-a-link-works) has the values. |
| `bundle_details=true` | `GET` of [bundles](share-links.md#bundles) | The same for each bundle, as `bundle_details` |
| `is_top=true` | the list of tags | Only the found tags without another found tag above them. The others are in `children`, so each tag is in the answer once. `is_root` is another question: it leaves out a tag whose parent the search does not find, or whose parent the user cannot see. |
| `expected_ids` | `POST /api/bulk_edit_objects/` with the operation `delete` | Everything that may go, with the tags below the selected ones. If the deletion would take another object, the answer is 409 and nothing changes. The server compares behind the lock of the labels. So a client can ask a person with a number or with names, and nothing else goes away, although somebody can put a tag below a selected one in the meantime. A label that is only here and not in `objects` or below it stays. |
| `removed_options` | `PUT` and `PATCH` of a custom field | The IDs of the choices that go away on purpose. A client sends the whole list of choices, and the documents lose the value of each one that is missing. If the field has a choice that is neither in `select_options` nor here, the answer is 409 and nothing changes. The server compares behind the lock of the field. So a choice that somebody else has just added is not lost, and a client reads the field and repeats its change. |
| `POST /api/documents/counts/` | a path of its own | The [numbers of many lists](documents.md#the-numbers-of-many-lists) with one request, for the saved views in the sidebar. |
| `changed_ids=true` | `POST /api/bulk_edit_objects/` | The answer also gets `changed_ids`, with the tags below the selected ones, and `hidden_ids`: the changed objects that this user cannot see anymore. It says what is true after the request. |
| `expected_count` | `POST` to `bulk_edit/`, `delete/`, `reprocess/` and the operations on pages below `/api/documents/`, with `all` | The number of documents that the user has seen. If the selection has another number when the request arrives, the answer is 409, `detail` names both numbers, and nothing changes. So a document that somebody imports while a dialog is open does not change unseen. |
| `filters` | `POST /api/tasks/acknowledge/` with `all` | The parameters of the list of tasks, as an object. A parameter that can be there more than once can have a list: `{"all": true, "filters": {"status": ["failure", "revoked"], "task_type": "mail_fetch"}}`. Then `all` means the tasks that pass, and not every task. An unknown filter, an unknown word and an empty value are errors, because all tasks would pass without them. |
| `depaper_version` and `depaper` | the answer of `GET /api/status/` | The version of Depaper, and the [parts that only Depaper reports](system-status.md): the fetch of mails, waiting imports, the folders and missing programs. |
| `POST /api/tasks/cancel/` | a path of its own | `{"all": true}` revokes the requester's pending readings. `{"tasks": [15, 16]}` selects by numeric task ID and can include pending page operations. A superuser can add `"everyone": true` to include all owners. The answer gives `canceled`. Running tasks continue. |
| `POST /api/trash/restore/` and `GET /api/trash/restore/{id}/` | the [trash](trash.md#delete-restore-empty) | Queue a restore and follow its status without keeping the first request open. |
| `fields=id,title,duplicate_documents` | the list of documents | Fetch the titles and visible duplicates of multiple documents in one request. The list resolves duplicates when `fields` names them. |
| `date_done_before=<time>` | the list of tasks, their counts, and the `filters` above | Only tasks that have ended at this time or earlier. A client that asks a person before it dismisses many tasks sends the `date_done` of the newest one that it has counted. So a task that fails while the question is open stays visible. An old task without a known end counts too. |
| `with_choices=true` | `GET /api/tasks/status_counts/` | The answer also gets `task_types` and `trigger_sources`: how many tasks each of them has. One without a task is missing. |
| `parent_task_id` | the list and counts of tasks | The [current readings of one request](documents.md#reading-a-document-again), even if other requests ran at the same time. |
| `result_data.failed` | results of operations that can fail for individual documents | [Document IDs and reason codes](documents.md#failures-in-a-batch) for the sender and superusers. |
| `related_document_ids` | the task of the kind `reprocess_document` | The document that was read again. v3.6.3 leaves the list empty, so nobody can see there which document a failure is about. |
| `settings_in_use` | the answers of `/api/config/` | For each setting, [which value counts now](settings.md#which-value-counts) and whether it comes from the configuration, the environment or the default. |

## Many labels in one request

`POST /api/bulk_edit_objects/` deletes many tags, correspondents, document types or storage paths, or changes their owner and grants. `Archive::delete_labels` and `Archive::share_labels` in `crates/core/src/label/many.rs` have the rules:

- **All or nothing.** One problem with one object, and nothing changes. An ID that the user cannot see gets the same answer as one that does not exist. v3.6.3 answers 403 for the first one and 400 for the second one.
- **The rules of a single object.** Whoever can delete a label can also delete it together with others. So a right to delete from an old installation counts here too, and v3.6.3 ignores it for many objects. Only the owner and superusers change the grants, or everybody with the permission for the kind if there is no owner.
- **The tags below a tag** go away with it. If one of them belongs to somebody else, the answer is 403, also when the user cannot see it. New grants go to the tags below only with `all`, as in v3.6.3.
- **`all` with `filters`** leaves out the objects that the user may not delete or change. An object that somebody else has shared for changes is in the selection of `set_permissions`, and it leads to 403.
- **`merge: true`** adds grants and removes none. The owner is only for objects without one. Two such requests at the same time both count.
- **The documents** keep all other values, and their files get [new names](file-names.md#when-files-get-new-names) if the old ones had the label. They get an entry in the history and a mark for the search index, and workflows change as after the deletion of a single label. `modified` changes only if files got a new name, and the live connection has a message only for these documents.

The request holds the labels, and a deletion also holds the documents that have them, until it is complete. A request that is refused holds no document: the server checks it once before it takes a lock, and once more after that. So its time does not tell of a hidden label, and nobody waits for it. Whoever changes one of these documents waits. A request for tags holds all tags. So whoever makes a new tag, or sets any tag on any document, waits too. With SQLite, every change waits, because it has one writer.

The time grows with the number of labels and documents. The deletion of 10,000 tags on 10,000 documents took between 0.5 and 3 seconds with each of the three databases, in a debug build on busy machines, and new grants for as many tags about one second. PostgreSQL needed up to 6 seconds for the grants right after it got all these rows, as long as it had no statistics about the table. When a row lock on PostgreSQL or MariaDB holds up a request for five seconds, the change rolls back and the client gets [503](#a-server-with-too-much-to-do). The web interface sends one request, so that all labels go or none. A client that must not hold up others for so long sends portions, and each portion is complete or changes nothing.

## A client that leaves

A client can close its connection at any moment. `crates/http/src/requests.rs` gives each request its own task, and decides what happens then:

- **A request that has changed nothing** ends. It can be a read, or a change that still waits, for example for the check of a password, a lock or a place for an upload. Nobody needs its result.
- **A request that has begun to change something** comes to its end. So a handler needs no protection between two steps.

`Connection::execute` and `Connection::insert` mark the beginning of a change (`depaper_database::Changes`). Four rules follow:

- Use `execute` and `insert` for every statement that changes something, and the other functions only for reading. They need a transaction or a `Database::writer`, see the next section.
- Before a change of something else than the database, call `Changes::begin()`. An upload does not need it, because its file disappears with the request.
- Before the first change, a request can end at each `await`. What it has noted in memory needs a guard that takes it back. The count of attempts to sign in has one (`Attempt` in `crates/http/src/limit.rs`).
- Do not put a time limit or a `tokio::select!` around a statement of the database, and do not abort a task that uses the database. All of them drop the statement in the middle. A transaction is undone then, but nobody knows the end of a commit. The pool finds out which MariaDB connections it cannot use anymore, and opens new ones.

A slow list goes through `Archive::read`, and its statement in the database runs on until its limit of time.

When 100 changes go on without a client, a new change waits. Reads, the health check and the sign-in never wait for that.

## A server with too much to do

The database has only a few connections, and SQLite writes only one change at a time. So a request can come at a moment when the server gets no further.

**What a client does.** The status 503 with the header `Retry-After` means that nothing has changed. The client can send the same request again, also one that changes something, after the seconds in the header. It should give up after a few attempts, and wait longer before each one. Without the header, a 503 can come from a proxy, and then nobody knows whether something has changed. After a 500, nobody knows it either. The web interface repeats a read once by itself. It never repeats a change: it shows the text of the server, and the user sends the change again.

**Who waits for what.** `crates/database/src/turns.rs` has a line in front of the pool:

| Order | Who |
| --- | --- |
| 1 | The health check, which has only two seconds |
| 2 | Changes that have their turn to write and need a connection, because all other changes wait for them |
| 3 | Requests that have had a connection before, those that send a password or a code, and the own work of the server, such as imports and regular jobs |
| 4 | New requests |

No group can shut out another one. After three places for the groups above, the next one goes to a lower group where somebody waits. This holds for the connections and for the turn to write. With four connections or more, one of them is only for the health check. Strangers can ask for that check, so all requests for it that come at the same time share one. When a request starts work in a task of its own, wrap that work in `Changes::watch`. Otherwise it counts as work of the server, and goes before new requests.

So under load, few requests are on their way at the same time, and the others wait before they begin. A new request waits 20 seconds for a connection, and gets 503 after that. With SQLite, a change waits longer for the turn to write: as long as the setting `timeout`, which is 30 seconds. All these waits of one request together end after 30 seconds, or after `timeout` if that is longer, because many proxies give up after a minute. A request that has changed something for good waits up to a minute for each connection, because its end should not be an error.

A lock in the database adds a separate wait. With PostgreSQL and MariaDB, a request that writes waits up to five seconds for each row lock. If the change rolls back, the client gets 503 with `Retry-After: 5`. Depaper does not repeat the change after a lock timeout. Imports and scheduled jobs keep the database's usual wait. Both servers end a transaction that stays idle for a minute. With SQLite, only another program can keep a write lock, and the wait ends after `timeout`.

Whoever wants to change something first waits for the turn to write, and only then takes a connection. With SQLite, one has this turn. With PostgreSQL and MariaDB, about two thirds of the connections can have it. Otherwise, all connections would soon wait for each other's locks, and nobody could read.

- Take `Database::begin` or `Database::writer` for a change, and `Database::connection` only for reading.
- Take the next connection only after the last one is back.
- Do not hold a connection while you wait for something else: a file, a lock, another program or the client. The media folder can be a slow network share.
- PostgreSQL and MariaDB can end one of two changes that wait for each other. `repeated` in `crates/core/src/object.rs` runs such a change again for up to 30 seconds, with short random pauses.

One place makes the 503: `Error::trouble` in `depaper-core` tells the kind, and `Failure` has the status, the text and the log. The log gets the error at most once in a minute for each kind:

| Kind | Reason | What the client reads |
| --- | --- | --- |
| `Crowd` | No turn came in time, or conflicts with other changes did not end | The server has too much to do |
| `Lock` | Somebody keeps a lock for too long, perhaps another program | The same |
| `Away` | The database server gives no connection: it is away, does not answer, refuses the sign-in or has too many connections | The server cannot reach its database |

## The address of the server

Links in answers need the address that the client uses. `call.request.origin()` gives it, and `call.request.visit.client` is the client, both after the check of the proxy headers. Never read `Host`, `X-Forwarded-*` or the address of the connection in a handler. A visitor can choose the address from `origin()`, so use it only in the answer to the same request, and never store it. An address that somebody else gets, for example in a mail or a webhook, starts with `PAPERLESS_URL`, or with a name that `PAPERLESS_ALLOWED_HOSTS` has exactly. `public_address` in `crates/http/src/account_mail.rs` has this rule. [reverse-proxy.md](reverse-proxy.md) explains the rules.

## Texts and errors

- A wrong value is `Error::Invalid` with the name of the field in the API. The field `error` is for a name that is taken.
- `Error::Forbidden` tells the user what is missing. Do not use it for an object that the user cannot see.
- A database with [too much to do](#a-server-with-too-much-to-do) becomes the status 503. You do nothing for that.
- A change that is larger than MariaDB takes becomes the status 413, and nothing was sent. You do nothing for that.
- Any other error becomes the status 500. Its reason is only in the log.
- Clients show the answer of a few paths as it is, so it is plain text there. Use `Failure::Plain`, and `plain_failures()` at the endpoint for the description.
- Write the texts yourself. Clients read the status and the key, not the words. An exception must stand in the task, as for the code of the second factor (#24). Such a text is the same in every language, and is no part of the catalogs.

Each text that a person reads in an answer has a key in `crates/texts`, for the core and for HTTP. A text directly in the code does not compile. A new one needs three lines:

```rust
// crates/texts/src/text.rs
"title-too-long" => TitleTooLong { characters: usize },
```

```ftl
# crates/texts/locales/en.ftl, with a comment if the text alone is not clear
title-too-long = A title has at most { $characters } characters.
# crates/texts/locales/de.ftl
title-too-long = Ein Titel hat höchstens { $characters } Zeichen.
```

The code then says `problems.add("title", Text::TitleTooLong { characters: 128 })` or `Failure::invalid("title", Text::...)`. A few rules keep the texts translatable:

- Write complete sentences. Do not put a sentence together from pieces, because other languages have another order and other endings. If a word depends on a value, such as the kind of an object, the catalog chooses the sentence: see `missing-object`. A new kind of object needs its own line there.
- A number in front of a noun chooses the plural form: see `file-part-outside`.
- A translation can be missing. The text is English then.
- When the meaning of an English text changes, the line `# OLD: <the former text>` directly above a translation takes it out of the program, until somebody has corrected it and removed the line.

A handler does not care about the language. The answer carries its texts to the end of the request, and `crates/http/src/texts.rs` writes them in the language of the cookie or of `Accept-Language`. It adds `Content-Language` and `Vary`. `Text::to_string()` is the English text, for the log and for commands. Log lines, the API description and stored results of tasks are always English.

A new language needs only the file `crates/texts/locales/<code>.ftl`. The code has a region only if there are two forms of the language, such as `pt-BR` and `pt-PT`. The build refuses a file that is not correct, and a test compares its keys and placeholders with the code.
