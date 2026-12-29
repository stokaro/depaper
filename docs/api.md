# Use the REST API

The [operation index](api-operations.md) lists the methods, paths and response codes in this version. A running server describes its own version at `/api/schema/view/`. Download the description as JSON at `/api/schema/?format=json` or as YAML at `/api/schema/?format=yaml`.

See [clients and tools](clients.md) for the versions, checks and limitations of eight API integrations. The [scanner trials](clients.md#a-scanner-that-writes-to-a-folder) cover imports over FTP and SMB. The [sign-in log check](clients.md#failed-sign-ins) covers Fail2ban and CrowdSec.

## Make a request

Start with the public address of your archive. Keep the path prefix if you use a [reverse proxy](reverse-proxy.md). For example, an archive at `https://docs.example.com/archive` has the document list at `https://docs.example.com/archive/api/documents/`.

The examples below are read-only requests. You can open each path in a browser where you have signed in. A client can also send its API token in the `Authorization` header with the word `Token` and a space before the value. Keep the token out of URLs and logs.

See [Sign in from an application](application-sign-in.md) for the JSON sign-in methods, session headers and second step.

A list has a `count` and a page of `results`. Follow `next` until it is null. A user sees only objects they may read. For the examples, suppose the user can see documents called *Travel invoice* and *Ticket* and tags called *Travel* and *Home*.

## Find a document by title

```http
GET /api/documents/?title__icontains=invoice
```

The page contains *Travel invoice*. Use its `id` for operations on that [document](documents.md). A different archive may have other matches.

## Look up a tag by part of its name

```http
GET /api/tags/?name__icontains=trav
```

The result contains the tag *Travel*. The filter ignores the case of the letters.

## Complete a word

```http
GET /api/search/autocomplete/?term=invo
```

The [search](search.md) returns an array of words, here `["invoice"]`. The words can come from more than titles.

## Check for updates

Only request these endpoints when the user or administrator has enabled update checks. Either request can cause the Depaper server to contact the GitHub API for public releases of `stokaro/depaper`. GitHub sees the server's outbound IP address and a generic Depaper user agent. The request carries no credential, archive address, installed version or user data. The server never polls on its own. Both endpoints require sign-in.

The web interface calls `POST /api/ui_settings/first_visit/` with `{}` to remember the installed version for a new user. This Depaper operation requires `add_uisettings`. It fills a missing or empty `whats_new.last_seen_version` under a lock. Existing version marks and other settings stay in place. The regular `POST /api/ui_settings/` still replaces the entire object.

- `GET /api/remote_version/` returns the latest tag and `update_available`. The server compares the tag with the installed Depaper version and keeps a successful answer for 15 minutes.
- `GET /api/release_notes/` returns the notes for the installed version. Set `until` for another version. Add `since` to get releases after that version through `until`, newest first, at most 30. Use semantic versions, with or without a leading `v`. The server keeps the release list for 12 hours. It reads up to ten pages of 100 entries within a 4 MiB limit. It omits drafts and previews.

The notes include the installed `depaper_version` and the [compatibility version](decisions/reported-version.md) in `version`. The `stars` field is null. Treat release text as external content. If no releases are available or the request fails, the check returns `0.0.0` and `false`, and the notes contain an empty list. A failed request does not fill the cache.

## When a request fails

Check the path, the trailing slash and the HTTP method in the [index](api-operations.md). A 400 response can name the field to correct. For 401, check the sign-in or token. For 403, check the user's rights. A 404 can also mean the user cannot see this particular object. See the [migration guide for scripts](migration-api.md) before switching an existing client.
