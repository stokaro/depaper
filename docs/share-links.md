# Share links

A share link shows one file of a document to everybody who knows its address, without an account. The API has everything on this page. The web interface has no page for links yet ([#161](https://github.com/stokaro/depaper/issues/161)). Links to several documents in one ZIP file are planned ([#188](https://github.com/stokaro/depaper/issues/188)).

| Request | What it does |
| --- | --- |
| `POST /api/share_links/` with `{"document": 15}` | makes a link. `expiration` is the time of its end, and without it the link has no end. `file_version` is `archive` or `original`. |
| `GET /api/share_links/` | lists your links, also those that have ended. A superuser sees the links of all users. |
| `GET /api/documents/15/share_links/` | lists the links to a document that have not ended, the newest first, with the links of all users |
| `DELETE /api/share_links/3/` | ends a link at once |
| `GET /share/<slug>` | shows the file to a visitor |

Nobody can change a link. Delete it and make another one.

The address is 50 random letters and digits, and the server chooses it. Whoever knows it can read the file, so treat it like a password. No line of the log has an address, and the history of the document has only the number of the link. The log of a [reverse proxy](reverse-proxy.md) usually has the paths of all requests, and so these addresses too.

## Which file a visitor gets

- A link with the ID of a document sends its newest version. A new version is in all old links at once. v3.6.3 goes on sending the first file of the original.
- A link with the ID of a [version](documents.md#versions) always sends this one.
- `archive` sends the archive file, or the original if the version has no archive file. `original` always sends the original.
- When documents [become versions of another one](documents.md#changes-of-the-pages), each link goes on sending the file that it sent before.

The file has the date, the correspondent and the title in its name. A correspondent that the creator of the link cannot see is not in it. The name never follows the template of a storage path, because a template can have the names of other things.

## When a link works

**A link never gives more than its creator could open now.** It stops when the account of the creator is deactivated, when it loses the permission to view documents, or when it cannot see this document anymore. It works again when the account can. A link without a creator does not work. An old installation can have one after the deletion of an account.

A link also stops while its document or its version is in the [trash](trash.md), and it comes back with it. When the document is removed for good, its links are gone.

An expired link leads to the sign-in page, which says that it has expired. Every other address that does not work leads there too, and the page says that the link is not valid. The answer does not say why, or whether there ever was a link.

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

## What the server sends

- The answer has only the file and its name. It sets no cookie, and it is the same with and without a session.
- `Cache-Control: no-store` keeps proxies and browsers from storing the file, and `X-Robots-Tag: noindex` keeps it out of search engines.
- A file that is not a PDF is in a sandbox, so a script in it does not run.
- A visit changes nothing and nobody counts it. Mail and chat programs often open the address in a message before a person does.

After 60 wrong addresses in a minute from one network, the answer to the next wrong one is 429. An address that works is always answered, because behind some proxies all visitors have the same network. Nobody can guess an address, with or without this limit.

`public_address` in `GET /api/ui_settings/` is `PAPERLESS_URL` with the base path, or null without that setting. A client writes `/share/<slug>` behind it.

If your [reverse proxy](reverse-proxy.md) asks everybody for a sign-in of its own, it has to let the path `/share/` through. Otherwise a visitor without an account cannot open a link.

## After the takeover of an old installation

The links of paperless-ngx keep their addresses, so those in letters and mails still work. The log says how many do not work because of their creators, see [the guide](migration.md#share-links). If you go back to paperless-ngx and return later, [delete a link in both programs](decisions/takeover.md#files-that-both-programs-name).

## For developers

`crates/core/src/share_link.rs` has the rules, and `Creators::reader_for` is the one place that decides whose rights a visitor has. `crates/http/src/share.rs` has the public address. The tests are in `crates/http/tests/share_links.rs`.
