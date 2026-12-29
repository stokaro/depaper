# Share links

A share link shows one file of a document to everybody who knows its address, without an account. The web interface makes, lists and deletes the links to a document on its page, and makes one link to the documents that you select in the list. Its page "Share links" has all links that you can see, also the ended ones, to find and delete the ones that nobody needs. The API has everything on this page. A [bundle](#bundles) gives several documents as one ZIP file.

| Request | What it does |
| --- | --- |
| `POST /api/share_links/` with `{"document": 15}` | makes a link. `expiration` is the time of its end, and without it the link has no end. `file_version` is `archive` or `original`. |
| `GET /api/share_links/` | lists your links, also those that have ended. A superuser sees the links of all users. |
| `GET /api/documents/15/share_links/` | lists the links to a document that have not ended, the newest first, with the links of all users |
| `POST /api/documents/15/share_links/create/` | makes a link to file 15, even if it is the first file. Accepts `expiration` and `file_version`. Only Depaper has this operation. |
| `DELETE /api/share_links/3/` | ends a link at once |
| `GET /share/<slug>` | shows the file to a visitor |

Nobody can change a link. Delete it and make another one.

The address is 50 random letters and digits, and the server chooses it. Whoever knows it can read the file, so treat it like a password. No line of the log has an address, and the history of the document has only the number of the link. The log of a [reverse proxy](reverse-proxy.md) usually has the paths of all requests, and so these addresses too.

## Which file a visitor gets

- The document page creates a link to the [version](documents.md#versions) on screen when you press **Share links**. The file ID in the dialog stays the same if somebody uploads another file. The API returns that ID in `pinned_version` for a link to one version.
- `POST /api/share_links/` still follows the newest file when given the document ID. v3.6.3 keeps sending the first file. When given the ID of a later version, this operation always sends that version.
- A new client uses `POST /api/documents/{id}/share_links/create/` to share a particular file. If the server does not support this operation, creation fails. Retrying with a document ID on the other path could share another file.
- `archive` sends the archive file, or the original if the version has no archive file. `original` always sends the original.
- When documents [become versions of another one](documents.md#changes-of-the-pages), each link goes on sending the file that it sent before.

The file has the date, the correspondent and the title in its name. A correspondent that the creator of the link cannot see is not in it. The name never follows the template of a storage path, because a template can have the names of other things.

## When a link works

**A single-document link never gives more than its creator could open now.** It stops when the account of the creator is deactivated, when it loses the permission to view documents, or when it cannot see this document anymore. It works again when the account can. A link without a creator does not work. An old installation can have one after the deletion of an account.

A link also stops while its document or its version is in the [trash](trash.md), and it comes back with it. When the document is removed for good, its links are gone.

Every address that does not work leads to the sign-in page, and the page says that the link does not work. The words are the same for a wrong address, for an ended link and for a creator without the right. Somebody who is signed in reads them in the interface.

With `link_details=true`, the lists tell a user more. Only Depaper has this:

| Field of `link_details` | Meaning |
| --- | --- |
| `state` | `works`, `expired`, `creator_without_right`, or `file_missing` if Depaper has looked for the file and has not found it |
| `creator` | The account of the creator. It is null without the permission to view users, except for your own links. |
| `can_be_deleted` | Whether you may delete the link |

## Who may do it

| Action | Who |
| --- | --- |
| Make a link | Whoever sees the document and has `view_document` and `add_sharelink` |
| See a link in the list of all links | Its creator and superusers, with `view_sharelink` |
| See the links to a document | The owner of the document, whoever has a grant to change it, and everybody if it has no owner. They need `view_document` and `view_sharelink`, and not `change_document`. |
| Delete a link | Its creator, superusers, and whoever may change its document and has `change_document`. All of them need `delete_sharelink`. |

So the owner of a document can find out who else can read it, and can end that. In v3.6.3, only the creator and superusers can delete a link. A link without a creator is only for superusers and for those who may change its document. When an account is deleted, its links stop for good, and those who can see them can still delete them.

## Bundles

A bundle is one link to several documents. The server packs them into a ZIP file, and a visitor downloads it.

| Request | What it does |
| --- | --- |
| `POST /api/share_link_bundles/` with `{"document_ids": [15, 17]}` | makes a bundle. `expiration_days` is the number of days until its end, and without it the link has no end. `file_version` is `archive` or `original`. An ID can be the one of a version, and then the bundle always has this one. |
| `GET /api/share_link_bundles/` | lists your bundles. A superuser sees those of all users. |
| `POST /api/share_link_bundles/3/rebuild/` | packs the documents again, with their newest versions and present names |
| `DELETE /api/share_link_bundles/3/` | ends the link at once, and deletes the ZIP file |
| `GET /share/<slug>` | sends the ZIP file to a visitor |

**The server packs in the background.** `status` is `pending`, `processing`, `ready` or `failed`. Until the file is ready, a visitor gets the status 202 and a short text. No upload waits for that, and one bundle is packed after the other. If the server stops in the middle, it begins again, three times at most. `last_error` says why a bundle has failed. Then a visitor gets the status 503, and you can pack it again.

The `build_share_link` task has no owner. Anyone who can view tasks can see its status. Only the bundle shows which documents belong to it and why packing failed.

**A finished ZIP is a snapshot.** Anyone with its address can still download it after a change of title, version, permissions or creator account. Moving a document or version to the trash and restoring it also leave the ZIP unchanged. The list in `documents` omits items in the trash. The `document_count` includes them. To stop sharing, delete the bundle. A document owner who cannot see the bundle can ask a superuser to do this.

A rebuild uses the current files and skips items in the trash. The creator must still be able to read each remaining item, even if a superuser ordered the rebuild. The address stays the same. A failed rebuild leaves no public download.

**Permanent deletion stops the old download.** When a shared document or version leaves the trash for good, Depaper blocks the old ZIP in the same transaction and packs the remaining documents. With none left, the bundle fails. After a merge, removing either the version in the ZIP or the version pinned by the merge stops the old download. Removing a version that is neither packed nor pinned leaves the ZIP unchanged. Unlike Depaper, paperless-ngx v3.6.3 can still send the deleted bytes. Depaper [checks old ZIP files during migration](migration.md#share-links). A failed or quarantined bundle requires an explicit rebuild.

Only the creator and superusers can pack a bundle again or delete it. They need the permission `add_sharelinkbundle` or `delete_sharelinkbundle`. A new bundle needs `add_sharelinkbundle`, `view_document` and the right to see each document.

Each night the server deletes the bundles whose links have ended, with their files. `PAPERLESS_SHARE_LINK_BUNDLE_CLEANUP_CRON` sets the time, and `disable` turns it off. A link ends at its time in any case. A bundle without an end stays until somebody deletes it, and it needs space on the disk for a copy of all its documents. `size_bytes` has the number.

The ZIP uses the names the creator can see. For example, if the creator can read a document but cannot see its correspondent, the file name omits that correspondent. A backup keeps the ZIP unchanged.

With `bundle_details=true`, each bundle gets `bundle_details` with the fields of `link_details`. Its `state` can also be `waiting` or `failed`.

## What the server sends

- The answer has only the file and its name. It sets no cookie, and it is the same with and without a session.
- `Cache-Control: no-store` keeps proxies and browsers from storing the file, and `X-Robots-Tag: noindex` keeps it out of search engines.
- A file that is not a PDF is in a sandbox, so a script in it does not run.
- A visit changes nothing and nobody counts it. Mail and chat programs often open the address in a message before a person does.

After 60 wrong addresses in a minute from one network, the answer to the next wrong one is 429. An address that works is always answered, because behind some proxies all visitors have the same network. Nobody can guess an address, with or without this limit.

`public_address` in `GET /api/ui_settings/` is `PAPERLESS_URL` with the base path, or null without that setting. A client writes `/share/<slug>` behind it. Without the setting, the web interface shows the address that the browser of the user has. So set `PAPERLESS_URL` if people outside reach the server under another name.

If your [reverse proxy](reverse-proxy.md) asks everybody for a sign-in of its own, it has to let the path `/share/` through. Otherwise a visitor without an account cannot open a link.

## After the takeover of an old installation

Depaper keeps each public address. A verified ZIP keeps its original bytes. If the file is missing, verification fails or a rebuild was interrupted, the original address stays blocked until you [review and rebuild the bundle](migration.md#share-links). If you go back to paperless-ngx and return later, [delete a link in both programs](decisions/takeover.md#files-that-both-programs-name).

Open **Share links**, then **Several documents**. A blocked ZIP shows why Depaper could not verify it. Choose **Pack again** to review the current document or version IDs. If you want everyone with the original address to have those files, choose **Rebuild and publish**. This may publish newer versions. Cancel to leave the link blocked. If the list is empty, the link cannot be reopened until it has a document to share.

Depaper checks the SHA-256 checksum of each verified ZIP before sending or removing it. A replacement file stays on disk and does not go to visitors. During an export, removal waits until the snapshot is free. Older installations recorded only the size. Their files stay on disk when a link ends. A failed task from that installation shows a general error because its original message may contain a private path.

## For developers

`crates/core/src/share_link.rs` has the rules, and `Creators::reader_for` is the place that decides whose rights a visitor to a single link has. `crates/http/src/share.rs` has the public address. The tests are in `crates/http/tests/share_links.rs`.

`crates/core/src/bundle.rs` has the rules for bundles, and `bundle/packing.rs` makes the ZIP file. The files are in `documents/share_link_bundles` in the media folder, with the address of the link as the name. `file_path` in `depaper_share_link_bundles` names the file of a bundle. `depaper_unfinished_bundle_files` names those that have to go, and Depaper deletes no other file there. The log never has the name of such a file, only the ID of its bundle.
