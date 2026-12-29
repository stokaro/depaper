# The live connection

An open page of the web interface can hear about news from the server without asking. It opens a WebSocket connection at `/ws/status/`, below the path of `PAPERLESS_FORCE_SCRIPT_NAME`. The server sends messages in JSON, and ignores client messages unless the page asks for the upload panel. This page describes the messages for clients first, and then what a developer needs for a new one.

Nothing may need this connection. Some proxies do not let it through, and a message gets lost when the connection breaks. A client that wants to be sure asks the API after each new connection, and while it has none.

## Who can open it

- The request needs the cookie of a session. An API token does not count.
- If the request has an `Origin`, it must be the server itself or an address in `PAPERLESS_CSRF_TRUSTED_ORIGINS`. Every browser sends this header, so the page of another server cannot listen with the session of a visitor. The log names a refused address.

Other requests get the status 403.

One user can have 50 of these connections, and all users together half of the [connections of the server](settings.md#connections). More of them get the status 503, and `detail` has the reason. A page without the connection asks the server from time to time instead.

The server sends a ping of the WebSocket protocol every 30 seconds. Browsers and libraries answer it by themselves. If nothing arrives for 90 seconds, the client is gone, and the server closes the connection. A client that has nothing to say stays connected.

The connection ends when the session ends: after a sign-out, a new password, the end of its time, or when an administrator deactivates the account. No message about a later event goes out. These are the codes of the end:

| Code | Reason |
| --- | --- |
| 1001 | The server stops. |
| 1008 | The session is over. |
| 1013 | The client is so slow that too much waits for it. It can connect again. |

## Messages

Each message is an object with a `type` and, except for the first one here, with `data`.

| Type | When | Who gets it |
| --- | --- | --- |
| `heartbeat` | at once, and then every 30 seconds | every connection |
| `status_update` | at each step of an import | who can see the new document. Before it exists: the owner of the import, superusers, and for an import without an owner everybody with the permission to view documents. As soon as a [workflow](workflows.md#who-learns-of-it) has given the document an owner or rights: the people who will see it, and the user who has sent the file |
| `document_updated` | after a change of a document, also when the change of another object caused it: a tag that gets a parent gives it to all of its documents, a link between two documents changes both, and a custom field or a choice that is deleted takes the values with it. A document that comes back from the trash, or loses a link because the other document goes for good, counts as changed too | who can see the document |
| `documents_deleted` | after a move to the trash | who could see the document |
| `bulk_operation_status` | at the end of an [operation for many documents](documents.md#many-documents-at-once) or for [pages](documents.md#changes-of-the-pages), in the transaction of the change | who started the operation |

The server looks up the rights when it sends the message, and not when the connection opens. So somebody who gets access hears of the next change, and somebody who loses it hears nothing more.

### `status_update`

```json
{
  "type": "status_update",
  "data": {
    "filename": "scan.pdf",
    "task_id": "7c1f6f6e-2f0b-4a4b-9a55-0d4f0c6f2b1e",
    "current_progress": 20,
    "max_progress": 100,
    "status": "WORKING",
    "message": "parsing_document",
    "document_id": null,
    "owner_id": 3,
    "users_can_view": [],
    "groups_can_view": []
  }
}
```

`task_id` is the answer of the upload. `owner_id`, `users_can_view` and `groups_can_view` are those of the document, or those that it will get.

| `message` | `status` | `current_progress` |
| --- | --- | --- |
| `new_file` | `STARTED` | 0 |
| `parsing_document` | `WORKING` | 20 |
| `generating_thumbnail` | `WORKING` | 70 |
| `parse_date`, only if the upload has no `created` | `WORKING` | 90 |
| `save_document` | `WORKING` | 95 |
| `finished`, with the `document_id` of the new document or `null` for a completed scan with separate tasks | `SUCCESS` | 100 |
| Instructions to scan the backs after the first pass of a [two-sided scan](imports.md#scan-both-sides-in-two-passes), with `document_id` set to `null` | `SUCCESS` | 100 |
| `file_not_found`, `unsupported_type`, `document_already_exists`, `document_already_exists_in_trash`, `asn_already_exists`, `asn_already_exists_in_trash`, `asn_value_out_of_range`, or `failed` for every other reason | `FAILED` | 100 |

- There is exactly one message with `SUCCESS` or `FAILED`. When it arrives, the API already shows the document and the result of the task. The task has the reason in words.
- When the server stops during an import, another task does the work again ([imports.md](imports.md#a-stop-at-any-moment)). The first task then has no last message. The next one starts with `new_file`, and `next_task_id` of the first one leads to it.
- For a new version of a document, `document_id` is the ID of the version. The document keeps its date, so Depaper skips `parse_date` even when v3.6.3 sends that step. Only the user who sent it and superusers get the messages of this import. Everybody else who can see the document gets `document_updated` at its end, with the ID of the document.
- `document_id` is `null` for a user who has sent the file and may not see the document, for example without the permission to view documents, or because a workflow has given it to somebody else. `owner_id` is this user then, and nothing says who has the document.
- Whether a document with the same content or number is in the trash is said only to an owner who can see that document.

### Upload panel

The web interface opens `/ws/status/?imports=1`. Clients that omit the query get the messages above without changes. The panel adds `own_import` to `status_update`. It tells whether the user sent the file, even when a workflow or another person changed its owner.

The server sends `import_tasks` with an array in `data`. The first message lists up to 50 recent file imports, newest first. Further messages cover imports that start or end. Each row has `id`, `task_id`, `status`, `input_data.filename` and the parts of `result_data` needed to show the outcome. The server checks the right to view tasks and includes only the user's own imports, even for an administrator. Without permission, `data` is `null` for both `import_tasks` and `import_lookup`. The panel stops tracking accepted files and lets the user dismiss them.

To catch up after a disconnect, the panel can send `{"type":"import_lookup","data":["7c1f6f6e-2f0b-4a4b-9a55-0d4f0c6f2b1e"]}`. Send one to 50 task IDs per request. The answer has type `import_lookup` and the same rows and permission checks as `import_tasks`. The panel follows `next_task_id` across restarts. Until the first list arrives it can fall back to the HTTP API, for example behind a proxy that drops the query.

### `document_updated` and `documents_deleted`

```json
{"type": "document_updated", "data": {"document_id": 16, "modified": "2026-12-01T10:20:30.123456Z", "owner_id": 3, "users_can_view": [4], "groups_can_view": []}}
{"type": "documents_deleted", "data": {"documents": [16]}}
```

`modified` has the form of the API. Each document has a message of its own, and a change of a tag can bring thousands of them. A document that changes several times within a moment has one message with the newest state.

### `bulk_operation_status`

```json
{"type": "bulk_operation_status", "data": {"task_id": "0b1d6a1e-6f0c-4d6c-9f43-5a6d7c8e9f00", "status": "failure", "operation": "add_tag", "error": "Nothing was changed. You cannot see these documents anymore, or they are gone: 12, 15."}}
```

`status` is `success` or `failure`, and `error` is empty after a success. The messages about the changed documents come first. Operations that make new files, for example `rotate`, end when the files wait for their import. The messages of these imports come later, as after an upload. `reprocess` ends when each document has its task. A `document_updated` comes when a document has its new text, and one more when it has its new thumbnail.

## How it works

The code is in [`crates/core/src/live`](../crates/core/src/live/mod.rs), and [`crates/http/src/live.rs`](../crates/http/src/live.rs) has the connection itself.

1. Whoever changes something writes an event into `depaper_live_events`, in the same transaction. The event has only what the message cannot look up later, for example the numbers of up to 1000 documents.
2. After the commit, `Archive::ring` wakes the connections of this server. Other servers with the same database look for new events every 500 ms, as long as somebody is connected to them.
3. One task in each server reads the new events for all its connections. For each group of events it looks up the sessions first, and then the rights. This order matters: a session that ended before an event cannot get it.
4. Each connection has a queue for the messages of 100 looks. When it is full, the connection ends, and the client starts again.

The server looks every minute for events that are older than five minutes, and deletes them. An ID of an event can become visible after a higher one, when two transactions run at the same time, so the reader waits up to a minute for a gap.

To send something new:

- Write the event in the transaction of the change, with `Event::write`, and call `ring` after the commit. An event of a transaction that fails does not exist.
- For a change of documents, call `document::touch`. It sets the time of the last change and writes the event. `crates/core/tests/search_stamps.rs` fails when a function changes this time without an event.
- Decide in `reader.rs` who gets it. Never put something into a message that its reader could not get from the API.
- Add the form of the message to `crates/http/src/live.rs` and to this page, and a case to `comparison/cases/live.yaml`.
