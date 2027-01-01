# Clients and tools tested with Depaper

On December 28, 2026, we ran the following releases against paperless-ngx v3.6.3, then against a development build of Depaper. For the first three clients we used API version 10 and a fresh archive for each run. The [version trial](../trials/client-versions/README.md) checks what the programs do with different server version numbers.

| Client | Reference | Depaper | Additional checks |
| --- | --- | --- | --- |
| [pypaperless 6.0.4](https://pypi.org/project/pypaperless/6.0.4/) | Passed | Passed | Added a note, set a custom field and read a saved view created through the API. |
| [paperless-ngx-mcp 3.6.1](https://www.npmjs.com/package/paperless-ngx-mcp/v/3.6.1) | Passed | Passed | Added a note, set a custom field, created a saved view with a filter and read all three back. |
| [paperless-cli 2.1.4](https://crates.io/crates/paperless-cli/2.1.4) | Passed | Passed | Found the upload in the task list and checked the original on disk. |

Each trial obtained a token with a test account. The client listed documents, uploaded an invented service report, waited for the import task, found the word `Marlowe` and downloaded the original. The bytes matched. Each client changed the title and read it back. We checked task polling. None of the three programs opens the live connection for progress messages. [Accounts with few rights](#accounts-with-few-rights) have a trial of their own. These trials do not cover mobile applications.

## Accounts with few rights

On January 1, 2027, we gave the same three releases two accounts that are no administrators. An administrator made two documents. Both accounts may view the first one, and nobody else may see the second one. The reader has only rights to view. The writer may also add and change documents and notes.

| What the client did | Reader | Writer |
| --- | --- | --- |
| List the documents, search for `Marlowe` | Only the shared document | The shared document and its own |
| Download the shared original | Same bytes | Same bytes |
| Open or download the hidden document | Refused | Refused |
| Upload a file, see it and change its title | Upload refused | Done |
| Change the title of the shared or the hidden document | Refused | Refused |

All three clients gave the same results with paperless-ngx v3.6.3 and with Depaper at `a2adbddb8`, on Linux arm64. After each run the titles of both documents were as before. To repeat it, install the three clients as [below](#repeat-a-trial) and use an empty, disposable server with the administrator `admin`:

```sh
python trials/clients/check_rights.py http://127.0.0.1:8000 \
    target/client-samples/text-base-fonts.pdf target/client-samples/scan-gray.pdf
```

The [trial](../trials/clients/check_rights.py) makes the accounts and the documents itself, prints a table and ends with `All checks passed`. It signs in several times, so set `PAPERLESS_TOKEN_THROTTLE_RATE=1000/min` on both servers.

## What to watch for

- When the MCP client receives an empty list of filters for a new view, it leaves out `filter_rules`. The reference refuses that request with HTTP 400. Give it a filter, for example rule 20 with value `Marlowe`. The Python trial sends an explicit empty list directly through the API before reading the view with the library.
- Depaper sorts saved views without regard to case. The reference can put `Open invoices` before `all contracts`. Look up a view by its ID.
- We used the command line on the loopback address. A trial over plain HTTP with a container name failed in the client before it listed documents. Use the local address below for the disposable test.

## Repeat a trial

Use an empty, disposable server and a test administrator. Each run leaves the document and its changes there. **Never point these trials at an archive you use.** Run each program against its own fresh server. Disconnect the test environment from the internet after installing the clients.

From the repository root, make the [sample files](../crates/test-documents/README.md) once. The following commands assume a new directory and an existing `target` folder.

```sh
cargo run --locked -p depaper-test-documents -- target/client-samples
```

Install the clients in a disposable environment. We used Python 3.13, Node.js 24 and the Rust toolchain of the repository.

```sh
python3.13 -m venv target/client-env
. target/client-env/bin/activate
python -m pip install --only-binary=:all: pypaperless==6.0.4
npm install --prefix target/client-env --ignore-scripts paperless-ngx-mcp@3.6.1
cargo install --locked --root target/client-env paperless-cli@2.1.4
export PATH="$PWD/target/client-env/node_modules/.bin:$PWD/target/client-env/bin:$PATH"
```

Set `TEST_PASSWORD` in the environment to the temporary password. Replace the port and user in **one** of these commands. The programs keep the token out of command arguments and print the steps.

```sh
python trials/clients/check_python.py http://127.0.0.1:8000 admin target/client-samples/text-base-fonts.pdf
node trials/clients/check_tools.mjs http://127.0.0.1:8000 admin target/client-samples/text-base-fonts.pdf
python trials/clients/check_command.py http://127.0.0.1:8000 admin target/client-samples/text-base-fonts.pdf
```

The [Python](../trials/clients/check_python.py), [MCP](../trials/clients/check_tools.mjs) and [command line](../trials/clients/check_command.py) trials print `All checks passed` at the end. Discard the test archive and unset `TEST_PASSWORD`. The [comparison suite](comparison.md) replays [representative requests](../comparison/cases/clients.yaml) in the shared test archive without installing the clients.

## Proxy sign-in with Authelia

On December 29, 2026, we checked the [proxy sign-in settings](reverse-proxy.md#sign-in-at-the-proxy) on Linux arm64 with Authelia 4.39.28. Each row used a fresh paperless-ngx v3.6.3 archive first, then a fresh Depaper archive built from tree `c2a654b56`. The client used HTTPS and API version 10.

| Request path | Who consulted Authelia | Reference | Depaper |
| --- | --- | --- | --- |
| Caddy 2.11.9 to archive | Caddy with ForwardAuth | Passed | Passed |
| nginx 1.30.9 to archive | nginx with AuthRequest | Passed | Passed |
| Traefik 3.8.3 to archive | Traefik with ForwardAuth | Passed | Passed |
| Caddy 2.11.9 to Apache HTTP Server 2.4.72 to archive | Caddy with ForwardAuth | Passed | Passed |

Apache was the last proxy in a chain. We did not test a direct Apache integration with Authelia.

To repeat a check, isolate the services and use only temporary credentials. Keep all archive ports private.

1. Give the same test name different passwords in Authelia and the archive. Make the archive user an administrator. Set `PAPERLESS_ENABLE_HTTP_REMOTE_USER_API=true` and set `PAPERLESS_TRUSTED_PROXIES` to the address of the last proxy.
2. Configure Authelia for one factor with Basic authentication at the authorization endpoint. Have the first proxy drop any incoming `Remote-User`, authenticate the request with Authelia and forward only the verified name to the archive. Remove `Authorization` before passing the request on. Keep the public host name at each hop.
3. Request `/api/profile/` through the proxy without credentials or cookies. Expect HTTP 401. With the Authelia credentials, request `/api/ui_settings/`. Check the name and the session cookie. Keep sending the credentials to the proxy on each request.
4. List the empty archive. Upload `text-base-fonts.pdf` from the samples above. Poll the task until it succeeds, then download the original and compare its bytes. Change the title, add a note, set a text field and save a view with a content filter. Read each change back and search for `Marlowe`. We checked task polling only. Browser notifications and mobile applications need separate checks.

## Failed sign-ins

On December 29, 2026, we checked the [application log](logs.md) on paperless-ngx v3.6.3 and then on Depaper at `ea9df5ae0`. Both ran on a private network. The tools below ran offline on Linux arm64.

| Tool | Reference | Depaper |
| --- | --- | --- |
| Fail2ban 1.1.0 with the [published filter for 1.16.6 and later](https://github.com/paperless-ngx/paperless-ngx/wiki/Using-Security-Tools-with-Paperless-ngx) | One match with the client address | Same |
| CrowdSec 1.4.6 with [the Paperless parser](https://hub.crowdsec.net/author/andreasbrett/collections/paperless-ngx) | One `paperless_ngx_failed_auth` event with the client address | Same |

**Recognition and blocking are separate.** CrowdSec recognized the failed sign-in and then excluded the private client address under its usual rules. No firewall or ban was part of this test. Behind a reverse proxy, [check which address Depaper records](reverse-proxy.md#which-headers-count) before enabling a ban.

### Repeat the log check

1. Start a disposable archive and a separate test client. Sign in as a test administrator with the staff flag at `POST /api/token/`. Check `GET /api/logs/paperless/` with that token. The successful sign-in should give no failure.
2. On the same client, submit one incorrect password for an invented name such as `trial.reader`. Expect HTTP 400. Fetch the log again. Check for one new failure with the address of the client. Neither the password nor the token should appear.
3. Put just that line and one unrelated informational line in a private test file. Keep the date, level and source. Install the published Fail2ban filter and the CrowdSec parser `andreasbrett/paperless-ngx-logs` on the test machine.
4. Give both tools the absolute paths of the test files. The example uses a private directory. The Debian build of CrowdSec used its local API. We ran that API with `crowdsec -no-cs -no-capi` in a container disconnected from the network.

```sh
fail2ban-regex -o ip "$PWD/events.log" "$PWD/paperless.conf"
cscli explain --file "$PWD/events.log" --type paperless-ngx -v
```

The first command should print only the client address. In the second, check `evt.Meta.log_type` and `evt.Meta.source_ip`. The unrelated line should produce neither value. Keep the output private because it includes sign-in details.

## A scanner that writes to a folder

On December 29, 2026, we tested two ways to [deliver a scan](imports.md#set-up-a-scanner) on Linux arm64. Each file server shared the archive's local consumption folder. A client in another container played the part of the scanner. We ran both transfers against paperless-ngx v3.6.3 first, then against Depaper built from `ea9df5ae0`. Each transfer used a fresh archive.

| Transfer | Client | File server | Reference | Depaper |
| --- | --- | --- | --- | --- |
| FTP | curl 8.14.1 | pyftpdlib 2.0.1 | Passed | Passed |
| SMB | smbclient 4.22.11 | Samba 4.22.11 | Passed | Passed |

Both servers left `scan.tmp` alone for seven seconds. After the rename to `scan.pdf`, each made one document, reported one successful import and removed the file from the folder. The original download matched all 555,707 bytes of `scan-gray.pdf`. English recognition gave 1,129 characters on the reference and 1,124 on Depaper. This checks that the page has text. It does not measure recognition accuracy.

These results cover the transfer and the import. We did not test a physical scanner, a network mount on the archive host, interruptions, or a scanner that writes directly to the final name.

### Repeat the folder trial

Use an isolated network with no published ports. FTP sends its password and file in clear text. Use only temporary credentials and the invented [sample](#repeat-a-trial). Run the archive as `archive` on port 8000, with `PAPERLESS_OCR_LANGUAGE=eng` and `PAPERLESS_OCR_OUTPUT_TYPE=pdf`. Give the file server `inbox` the same folder as the archive's `/usr/src/paperless/consume`. Allow a test user named `scanner` to write there. The archive must be able to read and remove the files.

Use Node.js 24 to run [the check](../trials/clients/check_scanner.mjs) inside the network. Give only the check the test administrator's password in `TRIAL_ADMIN`. Give the transfer client the scanner's password in `UPLOAD_PASSWORD`.

1. Run `node trials/clients/check_scanner.mjs ready` to check the empty archive.
2. Transfer the sample as `scan.tmp` with one of the commands below. Wait seven seconds. Check that the temporary file is still there and run `node trials/clients/check_scanner.mjs pending`.
3. Rename the file with the matching command. Run `node trials/clients/check_scanner.mjs final /tmp/sample.pdf` with the original sample at that path. The check uses API version 10. Verify that neither name remains in the folder.

For FTP, use port 2121 and the consumption folder as the user's root.

```sh
curl -fsS --user "scanner:$UPLOAD_PASSWORD" -T /tmp/sample.pdf ftp://inbox:2121/scan.tmp
# Wait and check the archive before renaming.
curl -fsS --user "scanner:$UPLOAD_PASSWORD" -Q "RNFR scan.tmp" -Q "RNTO scan.pdf" ftp://inbox:2121/ -o /dev/null
```

For SMB, call the share `inbox`.

```sh
PASSWD="$UPLOAD_PASSWORD" smbclient //inbox/inbox -U scanner -m SMB3 -c "put /tmp/sample.pdf scan.tmp"
# Wait and check the archive before renaming.
PASSWD="$UPLOAD_PASSWORD" smbclient //inbox/inbox -U scanner -m SMB3 -c "rename scan.tmp scan.pdf"
```

Discard the trial data and credentials before repeating the test with the other transfer.

## A scanner that uploads through the API

On December 29, 2026, we ran [Scan Station 0.6.0](https://github.com/BenBoffie/scan-station/releases/tag/v0.6.0) in Chromium on Linux arm64. We used its photo input to make a one-page PDF. This checks the client, the archive connection and the upload status. We did not use a physical scanner or camera.

| Archive | Status in Scan Station | Saved metadata | Original compared with Scan Station's saved upload |
| --- | --- | --- | --- |
| paperless-ngx v3.6.3 | In Paperless | All five fields matched | All 153,260 bytes matched |
| Depaper development build `ea9df5ae0` | In Paperless | All five fields matched | All 153,260 bytes matched |

The task succeeded on both servers. Searching for `Marlowe` found one document in each archive. The recognized text had the same words in the same order. Depaper left out five blank lines between paragraphs.

Compare against the saved upload. **Download PDF** makes a separate file before upload. In a second trial we waited almost three seconds between the two actions. The earlier file differed from the upload on both servers, but each archive returned exactly the bytes Scan Station saved for the upload.

### Repeat the API upload

1. Start a temporary archive and a fresh Scan Station on a private network. Use English OCR, `PAPERLESS_OCR_MODE=skip` and `PAPERLESS_OCR_OUTPUT_TYPE=pdf`. Create a temporary administrator for the trial. Create the correspondent `Marlowe Street`, document type `Inspection` and tag `Service`.
2. Set `SCANSTATION_PAPERLESS_URL` to the archive address without `/api/`, `SCANSTATION_TOKEN` to the test account's API token and `SCANSTATION_PASSWORD` to a separate password. Give Scan Station an empty, writable folder in `SCANSTATION_COPY_DIR` for its copies of uploaded files. Sign in on port 8765.
3. Choose **Photo as a new document** and select `ordinary/page.png` from the samples above. Keep the whole page. Enter `Scanner trial 1004` as the title and March 16, 2026 as the date. Choose the three values from step 1.
4. Choose **Upload this document**. Wait for the client to show **In Paperless**. Check the task, search for `Marlowe` and verify all five fields in the archive. Download the original. Use `cmp` to compare it with the copy in `SCANSTATION_COPY_DIR`.
5. Discard the test network, volumes and credentials. Repeat on the other server.

## Document counters

On December 28, 2026, we also checked two read-only clients on Linux arm64 with Python 3.13. We used one fresh paperless-ngx v3.6.3 archive first, then a fresh Depaper development build. We uploaded the same `text-base-fonts.pdf` through the API. Both archives went from zero documents to one.

| Client | Reference | Depaper |
| --- | --- | --- |
| [prometheus-paperless-exporter 0.0.10](https://github.com/hansmi/prometheus-paperless-exporter/releases/tag/v0.0.10) | Both document counts were 1, no warnings | Both document counts were 1, no warnings |
| [Home Assistant 2026.12.3](https://www.home-assistant.io/integrations/paperless_ngx/) | Setup succeeded, 1 document | Setup succeeded, 1 document |

- The exporter ran with its default collectors. A local scrape gave 31 distinct names beginning with `paperless_` on both servers. We checked `paperless_documents` and `paperless_statistics_documents_total`. The character totals differed, 1,129 on v3.6.3 and 1,124 on Depaper. The test checks the number of documents even when the extracted text differs.
- On both servers we saw seven sensors. They covered documents, inbox, total and available storage, database, Redis and the last archive check. The inbox was `unknown`, the archive check showed `warning` and the database and Redis showed `ok`. This was a fresh archive with no inbox tag and no completed archive check. The [earlier version trial](decisions/reported-version.md) used simulated replies.
- The clients ran on a private network without internet access. We skipped remote version checks and notifications. No public Prometheus server or existing Home Assistant account is needed.

### Repeat the monitor trial

Use an isolated network with a fresh test archive named `reference` on port 8000 and a fresh Home Assistant 2026.12.3 named `home` on port 8123. Keep the ports private. The trial creates the first Home Assistant user and saves a test API token there. Discard both installations after each run.

1. Prepare the same sample PDF as above. Use an empty archive, a test administrator and English recognition with `PAPERLESS_OCR_MODE=skip` and `PAPERLESS_OCR_OUTPUT_TYPE=pdf`.
2. In a separate test environment, check the published exporter archive against the checksums in the release, then install the executable in `PATH`. Use Python 3.13. Join only the test network.
3. Set `TEST_PASSWORD` to the temporary archive password. Run the [trial](../trials/clients/check_monitors.py) from the repository root. Replace `admin` with the test account name if necessary.

```sh
python3 trials/clients/check_monitors.py http://reference:8000 admin target/client-samples/text-base-fonts.pdf http://home:8123
```

Look for `All checks passed`. The script starts the exporter on the loopback address, reads the two counts and stops the exporter. It then checks that the new Home Assistant integration reports one document and a working database. Unset `TEST_PASSWORD` and discard the test data before repeating with the other server.

## Homepage dashboard

On December 28, 2026, we checked the [Homepage v2.11.0 widget](https://gethomepage.dev/widgets/services/paperlessngx/) in Chromium on Linux arm64. We used a fresh paperless-ngx v3.6.3 archive first, then a Depaper development build. Both servers returned HTTP 200 for `GET /api/statistics/?format=json` at each step. The widget sent no API version.

| State of the test archive | Inbox on both servers | Total on both servers |
| --- | --- | --- |
| Empty, no inbox tag | Dash | 0 |
| One service report, no inbox tag | Dash | 1 |
| The report has an inbox tag | 1 | 1 |

To repeat the check, use a private test network. Give the dashboard a token for the test account. Set `HOMEPAGE_ALLOWED_HOSTS` to the host and port you use to open Homepage. In `services.yaml`, replace the example address and token below. Keep the file private.

```yaml
- Study:
    - Archive:
        href: http://archive:8000/
        widget:
          type: paperlessngx
          url: http://archive:8000
          key: REPLACE_WITH_TEST_TOKEN
```

Open the dashboard. Upload `text-base-fonts.pdf` to the archive and wait for the import task to finish. Reload the dashboard. Create a tag with `is_inbox_tag` set to `true`, assign it to the report and reload again. Compare the two counters with the table. Discard the archive and the dashboard configuration after the test.

The [comparison suite](../comparison/cases/clients.yaml) checks both counts with and without `?format=json` for an administrator and a viewer under API versions 9 and 10.

## Go and Rust libraries

On December 28, 2026, we ran two more clients on an isolated network. The server was paperless-ngx v3.6.3 first, then a development build of Depaper. We started each server with a fresh archive, English OCR and PDF output. We obtained a test token through `POST /api/token/`. Both programs ran outside Depaper.

### Paperhooks

The [Paperhooks Go client v0.0.18](https://pkg.go.dev/github.com/hansmi/paperhooks@v0.0.18/pkg/client) passed on both servers with its default API version 9. We used the client library alone. We did not start a webhook service.

To repeat the check, use a temporary Go module, install `github.com/hansmi/paperhooks/pkg/client@v0.0.18` and create a client with the archive address and `TokenAuth`. Use a disposable administrator and the service report from the sample set above.

1. Check that `ListDocuments` is empty. Call `UploadDocument` with `text-base-fonts.pdf` as `sample.pdf` and the title `Workshop`.
2. Call `WaitForTask` with the returned task ID and a two-minute limit. Check that the task succeeded and the list has one document with the given title.
3. Filter the list with `Content.ContainsIgnoringCase` set to `Marlowe`. Check the ID. Compare `DownloadDocumentOriginal` with the bytes sent.
4. Use `PatchDocument` to change the title to `Greenhouse service`. Create a string field named `Building` with `CreateCustomField`. Make a second patch with its ID and the value `Orchard`.
5. Check the title and field with `GetDocument`. We also read them back through the HTTP API and checked the final task status.

### paperless-rs

We used [paperless-rs 0.1.5](https://docs.rs/paperless-rs/0.1.5/paperless_rs/) from a separate test program. Start with the document left by the Go trial. Use token authentication and the document ID from the API. Run each read separately so one decoding error does not stop the rest. The results below were the same on both servers.

| Document state | Request through the client | Result on both servers |
| --- | --- | --- |
| One string field | Download the original | The bytes matched the upload. |
| One string field | Read the notes list | The empty list was readable. |
| One string field | List, get by ID or search for `Marlowe` | The library expects a string for the field ID. The API returns a number ([#829](https://github.com/stokaro/depaper/issues/829)). |
| No fields or notes | Get by ID | The ID and title matched. |
| No fields or notes | List or search for `Marlowe` | The library requires an `all` key missing from the response ([#828](https://github.com/stokaro/depaper/issues/828)). |
| One note and no fields | List, get by ID, search or read notes | The library expects strings. Each note is an object ([#830](https://github.com/stokaro/depaper/issues/830)). |

For the middle step send `{"custom_fields":[]}` in a PATCH to the **test document only**. Check the empty list in the response. Then POST `{"note":"Willow"}` to the document's `notes/` endpoint and verify the note through the API. The trial covered reads in this Rust release. The Go client handled the upload and metadata changes.

## Paperless-AI with an external archive

On December 29, 2026, we ran [Paperless-AI 4.13.1](https://github.com/clusterzx/paperless-ai/releases/tag/v4.13.1)
on Linux arm64 with paperless-ngx v3.6.3 first, then with a development build
of Depaper (`ea9df5ae0`). We used two empty, disposable archives. Each run had a fresh
add-on database. We tested the add-on's HTTP API with the external archive.

| Check through Paperless-AI | Result on both servers |
| --- | --- |
| Sign in and list documents | The add-on issued an app token. The list was empty. |
| Upload the service report | The archive had one document. The ID and full text in the add-on matched it. |
| Search the document text | `q=ninety` found the report. `q=definitelyabsentborealis` found nothing. |
| Download the original | The bytes matched the uploaded PDF. |
| Change the title | A separate read from the archive returned the new title. |
| Read a custom field, then edit the title again | The add-on showed `Orchard`. The archive kept the field after the edit. |
| Add a note | The add-on returned HTTP 409 with `not_supported_by_backend`. Neither archive got a note. |

### Repeat the add-on trial

1. Use a private test network without Internet access. Start a fresh archive,
   get an API token for a disposable administrator and set `PAPERLESS_AI_ARCHIVE=paperless`,
   `PAPERLESS_API_URL` and `PAPERLESS_API_TOKEN` in the add-on. Use the archive's
   URL ending in `/api`. **Set `DISABLE_AUTOMATIC_PROCESSING=yes` before starting
   the add-on.** We set `AI_PROVIDER=ollama`, `OLLAMA_MODEL=trial` and
   `OLLAMA_API_URL` to an unused address on the test network. No model was running.
2. Set `PAPERLESS_AI_ADMIN_USERNAME` and `PAPERLESS_AI_ADMIN_PASSWORD` for
   this run. Start `clusterzx/paperless-ai:4.13.1`. Send its credentials as
   `username` and `password` with `deviceName` in a JSON POST to `/api/auth/token`.
   Use the returned `token` in `x-api-key` for the add-on only.
3. Check `GET /api/documents` in the add-on. Send the [sample](#repeat-a-trial)
   `text-base-fonts.pdf` as `Marlowe.pdf` in the multipart field `file` to
   `POST /api/documents/upload`. Wait for the document to appear in the archive.
4. Use `GET /api/documents?q=<word>` in the add-on for both words in the table.
   Check the ID and read `GET /api/documents/<id>` and
   `GET /api/documents/<id>/file?original=true`. Compare the first response
   with the archive and the second with the sample file.
5. Send `{"title":"Boiler inspection"}` in a PATCH to `/api/documents/<id>`
   in the add-on. Verify the change directly in the archive using API version 10.
6. To check the note limitation, POST `{"text":"Inspect again in March"}` to
   `/api/documents/<id>/notes` in the add-on. Check the notes list in the archive.
7. In the archive, create a string field called `Building` and set it to
   `Orchard` for the report. Read the report through the add-on. Change just
   its title again and check the field in the archive.

Discard both installations after the trial. We did not test a language model,
automated classification, live progress, saved views or restricted accounts.

## Paperless Telegram Bot

On 2026-12-31 we tested the archive client from
[paperless-telegram-bot 0.8.0](https://pypi.org/project/paperless-telegram-bot/0.8.0/)
on paperless-ngx v3.6.3 first, then on Depaper at `88643a693`. We used the
released Python package unchanged. We called its `PaperlessClient` directly.
The trial covered archive requests only. It sent no messages to Telegram.

| Check | Result on both archives |
| --- | --- |
| Connect with a test token | The client read the versions and the user list. The recent list was empty. |
| Upload a report and wait for its task | The task succeeded. The report appeared in recent documents and in the inbox. |
| Search the document text | `ninety` found the report. `definitelyabsentborealis` found nothing. |
| Read statistics | One document, one in the inbox, one correspondent, two tags and one document type. |
| Change the title, tags, correspondent and type, then clear the inbox tag | The inbox count fell to zero. The other tag and all edits remained. |
| Download before and after the edit | The original matched the sample byte for byte both times. |
| Upload the same file again with the default settings | A second task succeeded. The archive had two documents. |

The two tags came back in different orders after the edit. Compare their IDs
as a set. Depaper also returned
[`character_count_is_complete`](api-resources.md) in statistics. The client
accepted both replies.

To repeat the trial with Python 3.13, use an isolated network and a new archive
for each server. Use only a temporary administrator and an invented file.

1. Get the test token from `POST /api/token/`. Create an inbox tag named
   `Scanned`. Pass the server URL and the token to
   `paperless_bot.api.client.PaperlessClient`. Call `probe` and `refresh_cache`.
2. Create the tag `Orchard`, the correspondent `Reader` and the document type
   `Report` through the client. Upload [the sample](#repeat-a-trial)
   `text-base-fonts.pdf` as `Marlowe.pdf` with the title `Service report`.
   It has a text layer. We used skip mode on the reference and turned OCR off
   on Depaper.
3. Call `wait_for_task`, refresh the cache and check the lists, searches,
   counts and download in the table.
4. Call `update_document` with the title `North`, both tag IDs and the new
   correspondent and type IDs. Call `remove_inbox_tag`. Verify the fields
   with `GET /api/documents/<id>/` at API version 10 and download again.
5. Repeat the upload. Check the task and document count. Close the client
   and discard both test installations.

This trial did not cover chat commands, delivery to a phone, restricted users
or the [option to delete duplicates](imports.md).
