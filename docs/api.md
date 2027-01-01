# Use the REST API

The [operation index](api-operations.md) lists the methods, paths and response codes in this version. A running server describes its own version at `/api/schema/view/`. Download the description as JSON at `/api/schema/?format=json` or as YAML at `/api/schema/?format=yaml`.

See [clients and tools](clients.md) for the versions, checks and limitations of eight API integrations. The [scanner trials](clients.md#a-scanner-that-writes-to-a-folder) cover imports over FTP and SMB. The [sign-in log check](clients.md#failed-sign-ins) covers Fail2ban and CrowdSec.

## Make a request

Start with the public address of your archive. Keep the path prefix if you use a [reverse proxy](reverse-proxy.md). For example, an archive at `https://docs.example.com/archive` has the document list at `https://docs.example.com/archive/api/documents/`.

A program sends the API token of a user in the `Authorization` header, with the word `Token` and a space before the value. Each user finds the token in [Your account](profile.md). An application that asks for a name and a password can get it from `POST /api/token/`, see [Sign in from an application](application-sign-in.md) for the other ways. Keep the token out of URLs and logs. A user sees and changes through the API only what the same user may see and change in the web interface.

The examples for a shell need [curl](https://curl.se/) 7.76 or later and [jq](https://jqlang.org/). Run these two blocks first. Replace the address in the first line with that of your archive, without a slash at the end.

```sh
server=https://docs.example.com
api() {
    curl --fail-with-body --silent --show-error \
        --header "Authorization: Token $token" \
        --header 'Accept: application/json; version=10' "$@"
}
```

The second block asks for the token, so that it does not get into the history of the shell.

```sh
printf 'API token: '
read -r token
```

The function `api` sends the token with each request. A request that fails ends with an error and prints the answer.

On a computer that other people use, they can see the token in the list of processes while curl runs. Use a program that sends the header itself there.

`version` in the `Accept` header names the version of the API. Depaper has the versions 9 and 10. Without one, the answer has the form of the newest version, so name it in a script that has to work for years.

A list has a `count` and a page of `results`. Follow `next` until it is null. You can also open the address of a list in a browser where you have signed in.

## Add a file and get it back

These steps go from a file to a document and back. Put a file with the name `scan.pdf` into the current folder, and use an invented document.

Send the file. The answer is the number of a task, because the import runs after the request.

```sh
task=$(api --form document=@scan.pdf --form title='Gas bill' \
    "$server/api/documents/post_document/" | jq --raw-output .)
```

Wait until the task has ended. `status` is `pending`, `started`, `success`, `failure` or `revoked`.

```sh
state=pending
while [ "$state" = pending ] || [ "$state" = started ]; do
    sleep 1
    api --output task.json "$server/api/tasks/?task_id=$task"
    state=$(jq --raw-output '.results[0].status' task.json)
done
jq '.results[0].result_data' task.json
id=$(jq --exit-status '.results[0].related_document_ids[0]' task.json)
```

After a failure, `result_data` has the reason, and the server [keeps the file](imports.md#the-file-after-a-failure). If the server stops during an import, `next_task_id` in `result_data` names the task that goes on. A program that sends files unattended should also [send a key](imports.md#send-a-file-again), so that it can repeat an upload without a second document.

Read the document, and change its title. `PATCH` changes only the fields that you send.

```sh
api "$server/api/documents/$id/" | jq '{id, title, created, tags}'
api --request PATCH --header 'Content-Type: application/json' \
    --data '{"title": "Gas bill for March"}' "$server/api/documents/$id/" | jq .title
```

Download the original, and compare it with the file that you sent. `cmp` prints nothing if both are the same.

```sh
api --output original.pdf "$server/api/documents/$id/download/?original=true"
cmp scan.pdf original.pdf
```

Move the document to the [trash](trash.md).

```sh
api --request DELETE "$server/api/documents/$id/"
```

## Read lists

The next examples only read. Each one is the method and the path of a request. Suppose that the user can see documents called *Travel invoice* and *Ticket* and tags called *Travel* and *Home*.

### Find a document by title

```http
GET /api/documents/?title__icontains=invoice
```

The page contains *Travel invoice*. Use its `id` for operations on that [document](documents.md). A different archive may have other matches.

### Look up a tag by part of its name

```http
GET /api/tags/?name__icontains=trav
```

The result contains the tag *Travel*. The filter ignores the case of the letters.

With the function from above, this is `api "$server/api/tags/?name__icontains=trav"`.

### Complete a word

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
