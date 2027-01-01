# Settings

Depaper reads the settings of paperless-ngx v3.6.3 under their existing names, which start with `PAPERLESS_`. An environment file or a `paperless.conf` that works there works here.

Find a name in the [index of active settings](settings-index.md) or the [list of settings without an effect](settings-without-effect.md). At startup the log names the settings you supplied that this version does not use. See [messages at the start](#messages-at-the-start).

One setting is required: `PAPERLESS_SECRET_KEY`. The server signs data with it that leaves the server, and encrypts the passwords of [mail accounts](mail.md#the-password) and of [workflows](workflows.md#passwords-and-headers) with it. Use a long random text, for example the output of `openssl rand -hex 32`, and keep a copy of it. `depaper migrate` only prepares the database and works without the key.

## Sources

**Using Docker Compose?** [Apply changes to the service](install.md#change-a-local-approval). A Compose restart keeps the previous environment, including any approval you removed.

The first source that has a value wins:

1. the [application configuration](#application-configuration), for the settings that it has
2. a [secret file](#secret-files) that the environment names
3. the environment of the process
4. a secret file that the configuration file names
5. the configuration file
6. the default

## Configuration file

Depaper reads one file, the first of these that exists:

1. the path in the environment variable `PAPERLESS_CONFIGURATION_PATH`
2. `/usr/src/paperless/paperless.conf` in the container, or `paperless.conf` beside the folder `program` of a [Linux installation](linux.md#folders-and-settings)
3. `/etc/paperless.conf`
4. `/usr/local/etc/paperless.conf`

```sh
# A comment
PAPERLESS_TIME_ZONE=Europe/Berlin
export PAPERLESS_OCR_LANGUAGE="deu+eng"   # export has no meaning, and a comment can follow
PAPERLESS_FILENAME_FORMAT='{{ created_year }}/{{ title }}'
PAPERLESS_DATA_DIR=${HOME}/paperless/data
```

- Without quotes, a value ends at the end of the line or before a space with a `#`.
- With quotes, a value can have several lines. Write `\"` or `\'` for a quote and `\\` for a backslash. In double quotes, `\n`, `\r` and `\t` stand for control characters.
- `${NAME}` inserts an environment variable or an earlier line, with all kinds of quotes. `${NAME:-text}` inserts the text when there is no value.
- When a name appears twice, the last line counts.

A line that Depaper cannot read has no effect. The log has its number.

## Application configuration

`PAPERLESS_ENABLE_UPDATE_CHECK` sets the default for users who have yet to choose. Set it to `true` or `false`, or leave it unset to let each user decide in **About Depaper**. A user's choice in **Settings** under **General** takes precedence. The server reports the default in `settings.update_checking.backend_setting`, or `"default"` when you leave it unset.

With checks on, opening the interface checks for a newer version of Depaper. Choose the version at the bottom of the navigation to see release notes. The [two requests](api.md#check-for-updates) can cause the server to contact GitHub. Checks are off until the user or the administrator enables them. The setting controls the web interface. Other signed-in clients can request either endpoint independently.

Administrators change some settings while the server runs. Depaper keeps them in its database, and a takeover brings the ones of paperless-ngx along. The API has them at `/api/config/`, and the web interface has the page "Configuration" for them.

- A saved value wins over all variables. `false` is a value too. `null` removes the value, and then the variable counts again.
- A change applies to the next document and the next page. No restart is needed.
- `externally_configured_variables` lists the names of the variables `PAPERLESS_…` that are set in the environment or in the configuration file, never their values.
- An API key can be written, but nobody can read it again. The answer has only asterisks in its place.
- Reading, changing and resetting are three permissions: `view_applicationconfiguration`, `change_applicationconfiguration` and `delete_applicationconfiguration`.

| Settings | State |
| --- | --- |
| `app_title`, `app_logo` | work |
| `output_type`, `pages`, `language`, `mode`, `archive_file_generation`, `image_dpi`, `unpaper_clean`, `deskew`, `rotate_pages`, `rotate_pages_threshold`, `max_image_pixels`, `color_conversion_strategy`, `user_args` | work, for the text recognition and the archive file |
| `barcode_store_values`, `barcode_enable_tiff_support`, `barcode_upscale`, `barcode_dpi`, `barcode_max_pages` | [Read and store labels](#barcodes). |
| `barcodes_enabled` and the remaining `barcode_…` settings | Separate stacks and assign tags and archive serial numbers. |
| `remote_ocr_…` | [External OCR](#external-ocr) needs a local approval for this address and mode. |
| `ai_enabled`, `llm_…` | [Metadata suggestions](#ai) require local approval. [Indexing](#ai), chat and workflow actions each need their own approval. |

### Which value counts

A setting can have a value in three places, and an administrator should not have to guess. So the page says below each field which value counts now and where it comes from. The API has the same in `settings_in_use`, an addition of Depaper. It has an entry for each of the 45 settings:

| Field | Meaning |
| --- | --- |
| `variable` | The environment variable that belongs to the setting. |
| `has_effect` | `false` if Depaper only stores the setting, for a function that is planned. The next two fields are `null` then. |
| `source` | `configuration` for a value that is saved here, `environment` for the variable, `default`, or `user_args` if an option decides |
| `value` | What the next document or the next page gets. |

- Saved options take the place of all options in `PAPERLESS_OCR_USER_ARGS`. They override individual settings, except that an explicit pixel limit takes precedence over `max_image_mpixels`.
- For `pages`, a number counts pages from the start. Text identifies specific pages, starting at page 1. For example, `3` means the first three pages and `"3"` means only page 3. A list such as `"1-3,7,9-"` includes page 9 and all later pages. A null value means all pages.
- A variable with a [wrong value that does not stop the start](#values) does not count. The page names it, and `source` is `default`.
- A saved value that Depaper does not know does not count either. Only an old installation can have one.
- `value` is always `null` for `user_args`, because an option can contain a password. For the logo, only `source` says something.
- The answer needs `view_applicationconfiguration`, like all of `/api/config/`.

### Text recognition

A change counts for new documents. The others keep their text and their archive file until somebody [reads them again](documents.md#reading-a-document-again).

When moving an older configuration, replace `PAPERLESS_OCR_MODE=skip` or `PAPERLESS_OCR_MODE=skip_noarchive` with `PAPERLESS_OCR_MODE=auto`. Both older names select automatic recognition. To stop creating archive copies, also set `PAPERLESS_ARCHIVE_FILE_GENERATION=never`. See [fixed choices](settings-index.md#fixed-choices) for accepted names.

| Setting | Variable | Default | Meaning |
| --- | --- | --- | --- |
| `mode` | `PAPERLESS_OCR_MODE` | `auto` | When Depaper reads the picture of a page. `auto`: if the file has no usable text. `redo`: always, and visible text stays. `force`: always, and each page becomes a picture. `off`: never. |
| `language` | `PAPERLESS_OCR_LANGUAGE` | `eng` | Codes of Tesseract with `+` between them, such as `deu+eng`. The first one has the most weight. |
| `pages` | `PAPERLESS_OCR_PAGES` | all | Only so many pages from the first one are read. |
| `archive_file_generation` | `PAPERLESS_ARCHIVE_FILE_GENERATION` | `auto` | `auto`: an archive file for pictures and for files without usable text. `always` and `never` are the others. |
| `output_type` | `PAPERLESS_OCR_OUTPUT_TYPE` | `pdfa` | The format of the archive file: `pdf`, `pdfa-1`, `pdfa-2` or `pdfa-3`. `pdfa` is the same as `pdfa-2`. |
| `color_conversion_strategy` | `PAPERLESS_OCR_COLOR_CONVERSION_STRATEGY` | `RGB` | `Gray` makes an archive file without colors. With `RGB`, `LeaveColorUnchanged`, `UseDeviceIndependentColor` or `CMYK`, the colors stay. |
| `deskew` | `PAPERLESS_OCR_DESKEW` | `true` | Tilted pages become level. |
| `rotate_pages` | `PAPERLESS_OCR_ROTATE_PAGES` | `true` | Pages that lie on the side or upside down are turned. |
| `rotate_pages_threshold` | `PAPERLESS_OCR_ROTATE_PAGES_THRESHOLD` | `12` | How sure Tesseract must be about the direction before a page is turned. |
| `unpaper_clean` | `PAPERLESS_OCR_CLEAN` | `clean` | Dots and dark borders go away: `clean` only for the recognition, `clean-final` also in the archive file, `none` never. |
| `image_dpi` | `PAPERLESS_OCR_IMAGE_DPI` | none | The resolution of a picture that does not say its own. |
| `max_image_pixels` | `PAPERLESS_OCR_MAX_IMAGE_PIXELS` | 100 million | A picture with more pixels gives a warning, and one with more than twice this number is refused. The variable can be 0 for no limit. |
| `user_args` | `PAPERLESS_OCR_USER_ARGS` | none | Extra options for text recognition. See the [supported options and their effects](decisions/document-engines.md#paperless_ocr_user_args). |

Enter a JSON object such as `{"output_type":"pdfa-3","title":"Invoice"}`. In an API request, put that object in a string, for example `{"user_args":"{\"output_type\":\"pdfa-3\"}"}`. Send `null` or an empty string to use the environment again.

The options have no effect when recognition is off. They also leave office files, mail and the intermediate pages of a split or two-sided scan alone. In automatic mode, `force_ocr` and `redo_ocr` affect a scan or a PDF that needs a new archive file. They leave a PDF with usable text alone if it needs no new file.

The API refuses unknown options, unsupported switches in `unpaper_args` and the file options `input_file_or_options`, `output_file` and `sidecar`. It returns HTTP 400 and keeps the previous settings. If a known option has a wrong value, Depaper skips that option and logs its name at import. Other options still apply. For example, `{"deskew":"maybe","title":"Invoice"}` leaves the deskew setting alone and sets the title of the archive file.

`image_dpi` has the same limits as `PAPERLESS_OCR_IMAGE_DPI`, from 1 to 9600. If an old installation has saved another value, or a word that Depaper does not know, the variable counts, and the log of each import has a warning.

A language without data for Tesseract can be saved, because only an import finds out. The import of a scan then fails, and the reason names the language.

### Title and logo

The title stands in the bar above every page, in the browser window, on the page for the sign-in, and under the icon when somebody puts Depaper on a home screen. A saved title wins over `PAPERLESS_APP_TITLE`.

The logo is a JPEG, PNG, GIF or SVG file. The page saves it at once, without the button "Save". Depaper looks at the content and not at the name. It writes JPEG and PNG files again without their metadata. `PAPERLESS_MAX_IMAGE_PIXELS` is the limit for the size of the picture.

Depaper draws an SVG file itself, and stores a PNG file with 2,000 pixels on the longest side. So no browser ever loads the drawing, and the name of the logo ends with `.png`. A drawing with a script, an event handler, embedded HTML or a link to another file or server is refused, and so is one that needs more than 10 seconds or too much memory. If the server does not have the font of a text, the text gets another one. To keep its look, let the drawing program export the text as paths.

The file is in the folder `logo` of the media folder. A new logo deletes the last one that Depaper stored. A logo from the takeover, and a file that another program has put there, stays. Without a saved logo, `PAPERLESS_APP_LOGO` can name a file in this folder, such as `/logo/company.svg`. Depaper does not check this file, and it does not follow links. If the file is not there, the title stands in its place. Everybody who can reach the server can load the logo at `/logo/`, because the sign-in page shows it.

### External OCR

Only the local administrator can approve sending scans to a service.
Leave `DEPAPER_REMOTE_OCR_APPROVAL` unset to keep OCR local. After an
upgrade or migration, review the destination and who can request OCR.
To allow only a matching workflow or an explicit request, set the mode
to `workflow_only` and use the same mode and base address on every worker.

```sh
DEPAPER_REMOTE_OCR_APPROVAL="workflow_only https://ocr.example.org/"
```

The mode `always` includes every eligible document. Changing the mode,
scheme, host, port or path requires a matching local approval and a
restart. This setting stays outside the database and exports.

The [service](https://github.com/stokaro/depaper/issues/200) receives the whole file.
Use HTTPS outside a trusted private network. The worker sends a PDF only
when the archive rules call for a copy. With `auto`, a PDF with usable
text stays local. With `never`, all PDFs stay local. Eligible pictures
(JPEG, PNG, TIFF, BMP, GIF and WebP) get a service PDF even with `never`.
HEIC, office documents, mail and plain text stay local.
Signed PDFs stay local even when local processing allows signature invalidation.
For a queued request to read again, the original requester must still
own the task and have permission to change the current document.
An earlier task without a recorded requester stays local. If it asked
for remote OCR, the log explains why.

The worker requests `prebuilt-read` with API version `2024-11-30`.
It keeps the original, the returned text and the service PDF. Local OCR
options do not change the service output. The service PDF may lack PDF/A
conformance. With incomplete settings or no matching approval, the local
engine runs. A request from a workflow or a new reading then logs a warning.
Once a transfer starts, a service failure fails the task. Correct the
settings or restore connectivity before retrying.

The worker refuses redirects and checks the address again on every call.
The operation must belong to the same service and model. The total time
limit is ten minutes, with up to two minutes per request. The JSON result
can take up to 128 MiB and the PDF up to 1 GiB. The usual text size limit
also applies. An unreadable PDF or a different page count fails the task.

Enter the key when you change the host, scheme or port in the application configuration. The mask in a response means to keep the current key. It cannot authorize another service. Clearing a saved key makes the environment count again. If that would use the key at another address, change the address and key together or clear both settings in one request. A rejected request leaves all settings unchanged.

You can save the first address before entering a key. When you save a key for an address from the environment, Depaper remembers the scheme, host and port privately. A different address after a restart does not get the saved key. If a restore brings a key without its address, enter the key again for the intended service.

With internal endpoints disabled, each address of the service must be public when you save the endpoint or key. An address that cannot be resolved fails this check. You can still clear the settings if you supply no address and no key remains in the configuration or environment.

| Variable | Default | Purpose |
| --- | --- | --- |
| `PAPERLESS_REMOTE_OCR_ENGINE` | none | Use `azureai` for Azure Document Intelligence. |
| `PAPERLESS_REMOTE_OCR_ENDPOINT` | empty | HTTP or HTTPS base address. Keep credentials, queries and fragments out of the address. |
| `PAPERLESS_REMOTE_OCR_API_KEY` | empty | Key for this service. A secret file works too. |
| `PAPERLESS_REMOTE_OCR_MODE` | `always` | Select all eligible files or use `workflow_only` to require a workflow or an explicit request. |
| `PAPERLESS_REMOTE_OCR_ALLOW_INTERNAL_ENDPOINTS` | `true` | Allow a server on the internal network. |

### Barcodes

To store barcodes with each document, turn on `PAPERLESS_CONSUMER_STORE_BARCODE_VALUES`. Depaper reads the original PDF, including pages that already have text. Turn on TIFF support to read each frame of a TIFF file as a page. See [barcode metadata](imports.md#barcode-metadata) for reprocessing.

| Variable | Default | Effect |
| --- | --- | --- |
| `PAPERLESS_CONSUMER_STORE_BARCODE_VALUES` | `false` | Store the page, value and format with each file version. |
| `PAPERLESS_CONSUMER_BARCODE_TIFF_SUPPORT` | `false` | Read TIFF files too. |
| `PAPERLESS_CONSUMER_BARCODE_UPSCALE` | `0.0` | A factor above 1 enlarges the page image for recognition. |
| `PAPERLESS_CONSUMER_BARCODE_DPI` | `300` | Resolution for drawing a PDF page. |
| `PAPERLESS_CONSUMER_BARCODE_MAX_PAGES` | `0` | Read this many pages from the start. Zero reads all pages. |

The following options work independently of barcode storage. They are off by default. See [split a scan](imports.md#split-a-scan) for examples and recovery.

| Variable | Default | Effect |
| --- | --- | --- |
| `PAPERLESS_CONSUMER_ENABLE_BARCODES` | `false` | Split a stack at separator sheets. |
| `PAPERLESS_CONSUMER_BARCODE_STRING` | `PATCHT` | Match this exact text on a separator sheet. |
| `PAPERLESS_CONSUMER_BARCODE_RETAIN_SPLIT_PAGES` | `false` | Start each part with its separator sheet. |
| `PAPERLESS_CONSUMER_ENABLE_ASN_BARCODE` | `false` | Read archive serial numbers from barcodes. |
| `PAPERLESS_CONSUMER_ASN_BARCODE_PREFIX` | `ASN` | Text before an archive serial number. |
| `PAPERLESS_CONSUMER_ENABLE_TAG_BARCODE` | `false` | Assign tags from barcodes. |
| `PAPERLESS_CONSUMER_TAG_BARCODE_MAPPING` | `{"TAG:(.*)": "\\g<1>"}` | Map patterns to tag names in the order given. |
| `PAPERLESS_CONSUMER_TAG_BARCODE_SPLIT` | `false` | When splitting is enabled, start a part at each matching tag page. |

### AI

AI is off by default. An authorized client can request metadata suggestions
with `GET /api/documents/{id}/ai_suggestions/`. The user must be able to
view and change the document. The response proposes values. It does not
save changes. The ordinary `suggestions/` endpoint stays local.
[Automatic suggestions](workflows.md#use-suggestions) need separate local approval.

Run `depaper check --ai` on the server to inspect an existing Depaper
archive before you plan a transfer. After the usual checks, the command
prints the AI switch, both model services and the document count to
standard output. It counts each document once, lists the number in the
trash separately and reads the saved settings and counts from one database
snapshot. A full rebuild could include the text of documents, notes and
custom fields. The counts describe the archive at the time of the check.

The preview shows the destinations even when AI is off. A saved value,
including `false`, takes precedence over the environment. A missing, null
or blank text uses the environment. Without an embedding address, the
preview uses the language model address. With neither address set, it uses
the default for the language backend, or for the embedding backend if
that is the only one configured. The defaults are
`https://api.openai.com/v1` for `openai-like` and
`http://localhost:11434` for `ollama`. Depaper accepts `huggingface` but
has no built-in runner. The preview explains that it is unavailable.
For local embeddings, run Ollama and configure its address explicitly.

The preview reads no keys from the application configuration. If it needs
a setting from a secret file, even one it cannot read, it stops without
printing the value or guessing a default. It also refuses an address with
credentials, a query or a fragment. It does not resolve or contact the
model host, check whether
it is allowed, download a model, build an index or approve a transfer.

To allow suggestions, first review the address and document count above.
Approval also enables [inbox suggestions](documents.md#suggestions-from-a-language-model).
By default opening an inbox document in the editor requests suggestions
from the model. Check the provider's costs before granting permission.
Each request can send the file name and up to 4,000 characters of text
from the current version. It can include up to five similar documents
with their titles, up to 1,000 characters each and names of visible
labels. Notes, custom fields and original files are excluded. If an
output language is available, a second request translates the title
and new labels except correspondents.

On each server that handles requests, set `DEPAPER_AI_LLM_APPROVAL`
to the backend and base address printed after `Language model:`, including
the path. For example, `ollama http://localhost:11434/` approves that
local service. Restart the server. An upgrade or import cannot grant
approval. If the backend or address changes, review the new preview
and replace the approval. Remove it and restart to withdraw permission.
The application setting alone cannot change this decision.

If Depaper cannot read `PAPERLESS_AI_LLM_ENDPOINT_FILE`, it warns at
startup and never falls back to the default service. A saved address
still takes precedence. A key from the environment stays unavailable
until Depaper can verify its original destination.
Similarly, an unreadable `PAPERLESS_AI_LLM_API_KEY_FILE` disables the
service unless it has a saved key for that destination.

Enter the API key after choosing the backend and base address, or in the
same edit. A saved key works only with the full destination selected when
you entered it. If you change services, enter a key for the new service
or clear the saved key. Reenter keys inherited from older installations
or restored without this association. A key from the environment belongs
to the service configured in that environment. Approving a new address
does not move the key to it.

The server checks the destination again before connecting. It uses
the checked addresses directly and refuses redirects. If the service
redirects, configure its final base address and confirm it locally.
Results can stay in memory for 50 minutes. They are private to the
user. Access and the data for the question are checked on each request.

#### Index document passages

Indexing has its own approval, even when both services have the same
address. Choose the embedding backend and model. Run `depaper check --ai`
and review the address and active document count. To allow this transfer
and future updates, set `DEPAPER_AI_EMBEDDING_APPROVAL` to the complete
value after that name in the preview. Keep the spaces. Set it locally on
each server and worker that uses the index. Restart those processes.
To withdraw permission, remove the value and restart them.

The value identifies this installation, the last database takeover, the
backend, the base address and the initial active count. If the count has
changed before the first run, repeat the preview and confirmation. A new
address or backend requires a new confirmation. Keep the approval out of
trial copies. No approval comes from the application settings or an export.

With AI on and approval in place, the server queues an initial build.
It sends text from the current version of every active document, including
notes and custom fields. This can incur a charge. A change to the model,
chunk size or context size rebuilds the index at the approved service.
The application can reuse a language model key only for the same backend
and full base address. Enter a separate key for a different destination.

Depaper sends up to 16 pieces per request. Models have different tokenizers.
To bound the text before sending it, Depaper counts groups of up to three
ASCII letters or digits and counts each other character separately.
The default budget is 1,024 units per piece. It must fit the configured
context. If the model rejects a piece, the task reports a failure. Reduce
the chunk size if needed. The next update retries missing documents.

The private `depaper-llm` directory under the data directory contains text,
metadata and the numerical vectors. Protect it like the database. Suggestions
use body text from visible documents only. If the index is unavailable,
suggestions can still use the local similarity search. A trashed document
stays in the index but cannot supply an example. The server removes its
passages after final deletion even if AI is off. See the
[maintenance commands](commands.md#maintain-the-passage-index).

#### Allow automatic suggestions

Automatic suggestions have a separate permission. Run `depaper check --ai`
on this installation. Review the model address and the triggers, filters,
fields and actions of each listed workflow. The model can receive a file
name, document text and up to five examples with titles, text and labels.
Suggestions can change documents and create labels without a user present.

Set `DEPAPER_AI_WORKFLOW_APPROVAL` locally to the printed backend, address
and comma-separated entries for the workflow IDs you approve. Remove the
other entries. Keep the space before the first entry and no spaces between
entries. Restart all servers. Changing a rule, changing the destination or
restoring an export requires a new review. Remove the setting and restart
all servers to withdraw permission. Do not copy it into a trial installation.
Manual suggestions, chat and indexing have their own permissions.

#### Ask about documents

Chat needs both approved services and a separate local decision. Run
`depaper check --ai` after configuring them. Review both destinations.

To allow chat, set `DEPAPER_AI_CHAT_APPROVAL` to the full pair shown by
the command, including the spaces around the vertical bar. Restart the
server. Changing either address or backend needs a new review. Remove
the setting and restart to turn chat off without turning off suggestions.

The question goes to both services. The language model can also receive
up to five passages with their document titles, IDs and visible labels.
Passages can come from notes and custom values if the reader can view
them. Lists of linked document IDs do not supply passages. Check the
retention rules of both providers. Depaper keeps the conversation only
in the open page. Each request sends one question.

Choose **Ask about documents** in the top bar. On a document page, only
that document can supply text. Elsewhere, the search covers all documents
you can view outside the trash. Review the sources before relying on an
answer. A language model can make mistakes.

Clients can send `POST /api/documents/chat/` with `q` (1 to 4,000
characters) and an optional `document_id`. Omit the ID or use zero or
null to search all visible documents. The response is a UTF-8 stream
with type `text/event-stream` and no event framing. The optional last
part starts with two line feeds and `__PAPERLESS_CHAT_METADATA__`,
followed by JSON with a `references` list of unique IDs and titles.
Closing the connection stops the answer. A failed request to a provider
can leave a partial answer with a message and no references even on HTTP
200. An unavailable document and an invisible one both give HTTP 400.
With AI off, the server returns HTTP 400 with a plain text explanation.
Unlike the recorded HTML response, this error uses `private, no-store`
and sets no new CSRF cookie.

#### Model connections

The network setting below applies when an administrator saves a new
address for either model in the application configuration. Set it on
the server. With `false`, a name must resolve and every address must be
public. This also excludes the translation prefix `64:ff9b::/96`.
If either address fails, the whole edit is rejected. You can still
clear an old address. This check does not connect to a model.

| Variable | Default | Purpose |
| --- | --- | --- |
| `PAPERLESS_AI_LLM_ALLOW_INTERNAL_ENDPOINTS` | `true` | Allow model servers on the local network. |

Startup already checks the two sizes and the timeout. If you have set a size or
timeout to zero or a negative number, remove that setting or give it a
positive whole number before upgrading. A mistake stops startup even
when AI is off.

| Variable | Purpose |
| --- | --- |
| `PAPERLESS_AI_ENABLED` | Enable the AI features. |
| `PAPERLESS_AI_LLM_BACKEND` | Type of language model service. |
| `PAPERLESS_AI_LLM_EXTRA_PARAMS` | JSON object merged into each language request. These values take precedence. |
| `PAPERLESS_AI_LLM_ENDPOINT` | Address of the language model service. |
| `PAPERLESS_AI_LLM_API_KEY` | Key for access to the language model. |
| `PAPERLESS_AI_LLM_MODEL` | Name of the language model. |
| `PAPERLESS_AI_LLM_CONTEXT_SIZE` | Maximum context length in tokens, at least 1. |
| `PAPERLESS_AI_LLM_OUTPUT_LANGUAGE` | Language of the response. |
| `PAPERLESS_AI_LLM_REQUEST_TIMEOUT` | Time to wait for a response in seconds, at least 1. |
| `PAPERLESS_AI_LLM_EMBEDDING_BACKEND` | Type of service for the search index. |
| `PAPERLESS_AI_LLM_EMBEDDING_ENDPOINT` | Address of that service. |
| `PAPERLESS_AI_LLM_EMBEDDING_API_KEY` | Key for access to that service. |
| `PAPERLESS_AI_LLM_EMBEDDING_MODEL` | Name of the model that represents text as numbers. |
| `PAPERLESS_AI_LLM_EMBEDDING_CHUNK_SIZE` | [Estimated token budget](#index-document-passages) per piece, at least 1. |

## Values

| Type | Syntax |
| --- | --- |
| Truth value | `true`, `1`, `t`, `y`, `yes`, or `false`, `0`, `f`, `n`, `no`, in upper or lower case |
| Number | digits, for some settings with a decimal point. A single underscore can stand between two digits, as in `1_000`. |
| List | items with commas between them |
| Choice | one of the listed values, in exactly this spelling |
| Path | absolute, or relative to the working directory of the program |
| Schedule | a [cron expression](#regular-jobs) with five fields, or `disable` |
| JSON | an object or an array, or for `PAPERLESS_OCR_USER_ARGS` any JSON text |

An invalid value can stop startup even for a setting without an effect. The log names each variable with a wrong value. For JSON it gives the line and the column. It never shows a value that can be a secret.

An empty value is a wrong truth value, number, choice or JSON text. For addresses, ports, paths and texts it means that the setting is not set. There are some exceptions:

- An empty `PAPERLESS_DBHOST` or `PAPERLESS_SECRET_KEY` stops the start. With an empty host, SQLite would be another archive, and an empty one.
- An empty `PAPERLESS_DATA_DIR` or `PAPERLESS_MEDIA_ROOT` stops the start for the same reason: the usual folder would get a new archive.
- With PostgreSQL or MariaDB, an empty `PAPERLESS_DBNAME` or `PAPERLESS_DBSSLMODE` stops the start, and so does an empty `sslmode` or `ssl_mode` in `PAPERLESS_DB_OPTIONS`. With the default mode, the connection could be without encryption.
- An empty `PAPERLESS_DBPASS` is an empty password.
- An empty `PAPERLESS_ALLOWED_HOSTS` is an empty list: the server answers only under the name of `PAPERLESS_URL` and under `localhost`, `127.0.0.1` and `[::1]`.
- These numbers and choices can be empty, and then they are not set: `PAPERLESS_DB_TIMEOUT`, `PAPERLESS_DB_POOLSIZE`, `PAPERLESS_TOKEN_THROTTLE_RATE`, `PAPERLESS_SEARCH_LANGUAGE`, `DEPAPER_MAX_UPLOAD_SIZE`, `DEPAPER_MAX_CONNECTIONS`, `DEPAPER_MAX_CONNECTIONS_PER_ADDRESS`, `PAPERLESS_WEBSERVER_WORKERS`, `GRANIAN_WORKERS`, `USERMAP_UID`, `USERMAP_GID`, and the JSON text of `PAPERLESS_OCR_USER_ARGS`.

The log says at the start which database Depaper uses.

Some wrong values for the text recognition and for dates give only a warning, because paperless-ngx starts with them too. Then the default counts:

- `PAPERLESS_DATE_ORDER` and `PAPERLESS_FILENAME_DATE_ORDER`: anything but the three letters `D`, `M` and `Y`
- `PAPERLESS_OCR_IMAGE_DPI`: a whole number below 1 or above 9600
- `PAPERLESS_OCR_ROTATE_PAGES_THRESHOLD`: `nan`, `inf` or a number below 0
- `PAPERLESS_OCR_COLOR_CONVERSION_STRATEGY`: an empty or unknown value
- `PAPERLESS_OCR_USER_ARGS`: JSON that is not an object, an unknown option, or an option with a wrong value. The other options keep their effect.

## Database

For a database server, `PAPERLESS_DBNAME` and `PAPERLESS_DBUSER` each default to `paperless`. Set `PAPERLESS_DBPASS` to the password for that user or use a [secret file](#secret-files). Set `PAPERLESS_DBPORT` to use a port other than 5432 for PostgreSQL or 3306 for MariaDB.

`DEPAPER_PTAH` selects the executable for database migrations. Otherwise Depaper looks for Ptah next to the server program and then on the search path. Depaper checks the version before it runs a migration.

Without `PAPERLESS_DBENGINE`, Depaper uses PostgreSQL when `PAPERLESS_DBHOST` is set, and SQLite otherwise. `PAPERLESS_DB_OPTIONS` has the details of the connection, as pairs with commas between them:

```sh
PAPERLESS_DBENGINE=postgresql
PAPERLESS_DBHOST=db.example.com
PAPERLESS_DB_OPTIONS=connect_timeout=20,sslrootcert=/run/secrets/database-authority,sslmode=verify-full
```

| Option | System | Older variable | Meaning |
| --- | --- | --- | --- |
| `sslmode` | PostgreSQL | `PAPERLESS_DBSSLMODE` | `disable`, `allow`, `prefer` (default), `require`, `verify-ca` or `verify-full` |
| `sslrootcert`, `sslcert`, `sslkey` | PostgreSQL | `PAPERLESS_DBSSLROOTCERT`, `PAPERLESS_DBSSLCERT`, `PAPERLESS_DBSSLKEY` | Files: certificate authority, client certificate and its key. `sslrootcert=system` takes the authorities of the operating system. |
| `ssl_mode` | MariaDB | `PAPERLESS_DBSSLMODE` | `DISABLED`, `PREFERRED` (default), `REQUIRED`, `VERIFY_CA` or `VERIFY_IDENTITY` |
| `ssl.ca`, `ssl.cert`, `ssl.key` | MariaDB | `PAPERLESS_DBSSLROOTCERT`, `PAPERLESS_DBSSLCERT`, `PAPERLESS_DBSSLKEY` | Files: certificate authority, client certificate and its key |
| `pool.max_size`, `pool.min_size` | PostgreSQL, MariaDB | `PAPERLESS_DB_POOLSIZE` for the maximum | Connections of the server while it answers requests, at most 10 by default. One of them only shows other servers that this one runs, so the server needs two, also when the setting says 1. Use 5 or more. Then one connection is only for the health check, and a busy server does not look broken. With 2, a slow search or list takes the only connection for the work, and all other requests that need the database wait until it ends. |
| `connect_timeout` | PostgreSQL, MariaDB | `PAPERLESS_DB_TIMEOUT` | Seconds until an attempt to connect ends, 10 by default |
| `timeout` | SQLite | `PAPERLESS_DB_TIMEOUT` | Seconds that a change waits for another one, 30 by default |

- While the server works with mails, it opens up to three connections more than `pool.max_size`. They hold the locks for a fetch, for the next step with a large mailbox, and for the actions of the mail rules, so that two servers do not do the same.
- **A proxy such as PgBouncer must give Depaper whole sessions**, so its `pool_mode` must be `session`. The locks of Depaper belong to a session. With another session for each transaction, they would mean nothing, and two servers could do the same task. This follows from how the locks work. Nobody has tested it.
- An option wins over the older variable. The older variables still work, and the log asks you to replace each of them.
- An option that Depaper does not know has no effect, and the log names it. The log also says which part of the text has no `=`.
- When the database does not get on with its work, requests get the status 503. The log names the reason at most once in a minute, in a line with "the status 503 because of the database":
  - "nobody gave a connection back within 20s": usually the machine is too slow for the work, or the disk is. More connections help only with PostgreSQL and MariaDB, and only when their server has free processors.
  - "there is no connection to": the database server is away, or refuses the connection. The text after it is the answer of that server, or of the network.
  - "database is locked": another program changes the SQLite file and does not come to an end.
- [api-resources.md](api-resources.md#a-server-with-too-much-to-do) says what a client does then.
- With MariaDB, `max_allowed_packet` of the server limits the text of a document to a little less than half of it, because the text is stored a second time for searches. The default is 16 MiB, so about 8 MB of text. A longer text gets an error that names the limit, and nothing changes. The history keeps the old and the new text of a change together, and a line break or a quotation mark needs two bytes there. So a shorter text can be refused too, if the document has a long text already. An administrator of MariaDB can raise it, for example with `max_allowed_packet=256M` in the section `[mariadb]` of its configuration. That is enough for the longest text that Depaper accepts, 64 MiB. Start Depaper again after a change with `SET GLOBAL max_allowed_packet`, because open connections keep the old limit. The limits of PostgreSQL and SQLite are far above that.
- `init_command` and `transaction_mode` for SQLite have no effect. Depaper sets the journal and the transactions itself.
- A client certificate needs both files, the certificate and its key. If one is missing, the start stops and names it. All connections show the certificate, also those of the migrations.
- `verify-ca` and `VERIFY_CA` with a file for the authority do not check that the certificate of the server is for its host name. They also accept the certificate authorities of the operating system, and the log has a warning about it. An authority without a mode means the same. `VERIFY_CA` without a file takes the authorities of the operating system, and then Depaper checks the host name too. Use `verify-full` or `VERIFY_IDENTITY` if the certificate has the right name.
- A certificate authority or a client certificate turns encryption on, and an authority also turns on the check of the server. With `prefer` or `require` alone, nobody checks who the server is.
- The certificate of the server must contain its host name as a "subject alternative name" and have X.509 version 3. The server must support TLS 1.2 or later.
- In the default mode (`prefer` or `PREFERRED`), Depaper tries an encrypted connection at the start. If the server has no encryption, or has something older, Depaper connects without encryption, and the log has a warning with the reason. The migrations and all later connections do the same as this first one. `sslmode=require` or `ssl_mode=REQUIRED` refuses such a server, and `disable` or `DISABLED` turns the warning off.
- When the server loses its encryption while Depaper runs in the default mode, new connections fail until the next start. Nothing is sent without encryption before the log has the warning.

## Container

The image sets `DEPAPER_CONTAINER` in the environment to enable container startup checks and folder preparation. Outside the image it defaults to false.

`USERMAP_UID` and `USERMAP_GID` are the IDs of the user that runs Depaper in the container. [image.md](image.md) describes them, the ports and the health check. They count only in the environment, not in a configuration file.

`PAPERLESS_OCR_LANGUAGES` has the languages of the text recognition that the start adds to those of the image, with spaces between them, for example `pol chi-tra`. See [other languages](image.md#other-languages).

`PAPERLESS_WEBSERVER_WORKERS` and `GRANIAN_WORKERS` have no effect. One process answers all requests, with a thread for each processor.

`PAPERLESS_ENABLE_COMPRESSION` defaults to `true`. A client that accepts gzip can receive smaller copies of static files. Large JSON lists of documents, tags, correspondents, types, storage paths and custom fields can also use gzip for same-origin requests and clients that send an authorization header. The server compresses lists between 1 KiB and 16 MiB when a compression slot is free and the result is smaller. It leaves sign-in and account pages, files and live updates alone. Set the option to `false` to turn off both kinds of compression.

## Folders and logs

Use absolute paths. The default `PAPERLESS_DATA_DIR` is `/usr/src/paperless/data` and the default `PAPERLESS_MEDIA_ROOT` is `/usr/src/paperless/media`. Keep both on persistent storage. In an installation with the [Linux package](linux.md#folders-and-settings), the defaults are `data`, `media` and `consume` beside the folder `program`, for example `/opt/paperless/data`. A relative path begins in `program` there. `PAPERLESS_SCRATCH_DIR` defaults to a folder called `paperless` in the system temporary directory.

`PAPERLESS_LOGGING_DIR` defaults to the `log` folder under the data directory. Each log rotates at `PAPERLESS_LOGROTATE_MAX_SIZE` bytes (1,048,576 by default), keeping `PAPERLESS_LOGROTATE_MAX_BACKUPS` older files (20 by default). See [log settings](logs.md#settings) for the effect of zero.

## Time zone

`PAPERLESS_TIME_ZONE` is a name from the IANA time zone database, for example `Europe/Berlin`. The default is `UTC`, and an unknown name stops the start. The variable `TZ` of the container has no effect.

- The API returns points in time with the offset of this zone, and the lines of the log begin with such a time. If a wrong setting stops the start, the log uses UTC.
- "Today" and other days in filters and in the search are days of this zone.
- A new document without a [printed date](imports.md#the-date-on-the-paper) gets the day of its file in this zone, and a printed date after today in this zone does not count. The date of a document is only a day. It never moves, whatever the zone of the server or of the browser is.
- Regular jobs run by the clock of this zone.

The database has points in time in UTC. So another zone changes how they are shown and nothing else.

## File names

| Setting | Default | Meaning |
| --- | --- | --- |
| `PAPERLESS_FILENAME_FORMAT` | empty | The template for the names of files, such as `{{ created_year }}/{{ title }}`. [file-names.md](file-names.md) describes it. Without one, a file has the number of its document. A new template counts for new documents and for each document that somebody changes. [`document_renamer`](file-names.md#all-documents-at-once) moves all other files. |
| `PAPERLESS_FILENAME_FORMAT_REMOVE_NONE` | `false` | With `true`, a missing value disappears from the name. Otherwise it is the word `none`. |

A mistake in the template does not stop the start. The log names it, and files get their default names. The old form `{created_year}/{title}` works, and the log shows the new form.

## Regular jobs

| Setting | Default | Job |
| --- | --- | --- |
| `PAPERLESS_SESSION_CLEANUP_TASK_CRON` | `0 3 * * *` | Remove the sessions that are over |
| `PAPERLESS_LLM_INDEX_TASK_CRON` | `10 2 * * *` | Update the [passage index](#index-document-passages) and retry failures. Use `disable` to stop the daily run. Updates after changes continue. |
| `PAPERLESS_EMPTY_TRASH_TASK_CRON` | `0 1 * * *` | Remove documents for good that have been in the [trash](trash.md) for too long |
| `PAPERLESS_SANITY_TASK_CRON` | `30 0 * * sun` | Look for damaged and missing files, see [the check of the files](file-check.md) |
| `PAPERLESS_TRAIN_TASK_CRON` | `5 */1 * * *` | Learn from the documents which labels new ones need, see [automatic-matching.md](automatic-matching.md) |
| `PAPERLESS_WORKFLOW_SCHEDULED_TASK_CRON` | `5 * * * *` | Check which documents are due for a [scheduled workflow](workflows.md#run-a-workflow-on-a-schedule). Use `disable` to stop the checks. |
| `PAPERLESS_EMAIL_TASK_CRON` | every ten minutes | [Fetch the mails](mail.md#when-the-mails-come) of all accounts. Without a value, each installation has minutes of its own, so that not all ask the mail providers in the same one |
| `PAPERLESS_SHARE_LINK_BUNDLE_CLEANUP_CRON` | `0 2 * * *` | Delete the [bundles](share-links.md#bundles) whose share links have ended, with their ZIP files |

An expression has five fields: minute, hour, day of the month, month, and day of the week. A field is `*`, a number, a range such as `1-5`, a step such as `*/10`, or a list of these with commas. Months and days of the week also have English names, short or in full, such as `jan`, `january` and `sun`. `0 3 * * mon` is every Monday at 03:00. `disable` turns the job off.

- A day counts when the day of the month **and** the day of the week fit, as in paperless-ngx. Many other programs take a day when one of the two fits.
- After a stop of the server, a job that was due meanwhile runs once, and not once for each missed time. After a change of the schedule or of the time zone, a job can also start at once, if the new schedule has a time since the last run. paperless-ngx does the same.
- When the clock changes to summer time, a job in the hour that is left out runs one hour later. In the hour that comes twice in autumn, jobs run only the first time.
- Two servers with one database do each run once. They need the same settings.
- A job with a record in the list of tasks waits for its turn there. The check of the files, the learning and the fetch of mails have places of their own beside the other work. If a job still waits at its next time, the older run ends with the status `revoked`.

The other schedules of paperless-ngx (`PAPERLESS_*_CRON`) have no effect yet, because Depaper cannot do their work. Their syntax is checked at the start, and a warning in the log names them. `PAPERLESS_INDEX_TASK_CRON` stays without effect, because the search index needs no regular job.

## First administrator

`PAPERLESS_ADMIN_MAIL` supplies the mail address for the account created from the settings. It defaults to `root@localhost`.

While the archive has no account and no document, the sign-in page has a link to a form. **The first person who fills it in becomes the administrator**, so do that before others can open the server. The log has a warning until then. The form does not depend on any setting. After the first account or the first document it is closed, also for two visitors at the same moment.

These settings create the account without the form:

```sh
PAPERLESS_ADMIN_USER=admin
PAPERLESS_ADMIN_PASSWORD_FILE=/run/secrets/administrator
PAPERLESS_ADMIN_MAIL=admin@example.com
```

With `PAPERLESS_ADMIN_USER`, a start creates this administrator if there is no user with the name and no superuser. A name such as `my admin`, which a new user cannot have, works here with a warning in the log. It never changes an existing account, so another password in the settings has no effect later. `depaper manage_superuser` does the same without the server, with `admin` as the default name.

`depaper createsuperuser` creates another superuser at any time, also while the server runs. This is the way back when no administrator can sign in. `depaper changepassword <user>` sets a new password for an existing account, and [commands.md](commands.md) has all commands. `createsuperuser` asks for the name, the mail address and the password. For scripts, use `--noinput --username <name>` and put the password into `DJANGO_SUPERUSER_PASSWORD`. Without this variable, the command uses `PAPERLESS_ADMIN_PASSWORD`.

## Address and proxy

The server listens on the unspecified IPv6 address (`::`) and port 8000 by default. `GRANIAN_HOST` takes precedence over `PAPERLESS_BIND_ADDR` for the IP address. `GRANIAN_PORT` takes precedence over `PAPERLESS_PORT`. A Kubernetes service address in `PAPERLESS_PORT` is ignored.

On Linux outside the container, systemd can open one TCP socket for
`depaper serve`. So a service that runs as an ordinary user can answer on
port 80. The [Linux package](linux.md#port-80) has the two units for it.

When systemd passes the socket to this process, its address and port take
precedence over the settings above. Depaper still checks the settings.
Multiple sockets, a connected socket or a different socket type stop the
start. Without a socket for this process the server opens the configured
port itself. The startup log shows the address in either case.

List your proxies in `PAPERLESS_TRUSTED_PROXIES`. Use the [proxy settings](reverse-proxy.md#the-settings) to choose which information Depaper accepts from them. When several installations share a host, use `PAPERLESS_COOKIE_PREFIX` to give each one its own cookie names.

| Purpose | Settings |
| --- | --- |
| Additional origins for session requests or for scripts reading responses | `PAPERLESS_CSRF_TRUSTED_ORIGINS`, `PAPERLESS_CORS_ALLOWED_HOSTS` |
| Determine the client IP address | `PAPERLESS_ALLAUTH_TRUSTED_PROXY_COUNT`, `PAPERLESS_ALLAUTH_TRUSTED_CLIENT_IP_HEADER` |
| Read the public host, port or protocol from forwarded headers | `PAPERLESS_USE_X_FORWARD_HOST`, `PAPERLESS_USE_X_FORWARD_PORT`, `PAPERLESS_PROXY_SSL_HEADER` |
| Serve the application or its static files under a path prefix | `PAPERLESS_FORCE_SCRIPT_NAME`, `PAPERLESS_STATIC_URL` |
| Restrict cookies to HTTPS | `PAPERLESS_COOKIE_SECURE` |

Set `PAPERLESS_URL` to the public address, for example `https://docs.example.com`. Without it and without `PAPERLESS_ALLOWED_HOSTS`, Depaper answers under every host name, and the log has a warning.

[reverse-proxy.md](reverse-proxy.md) has the settings for a proxy, for HTTPS and for a path such as `/paperless`, with tested configurations for nginx, Traefik and Caddy.

## Connections

Everybody who reaches the port can open connections, also without an account. So their number has a limit, and the server closes the silent ones. Only Depaper has these settings, and most installations need none of them.

| Setting | Meaning |
| --- | --- |
| `DEPAPER_MAX_CONNECTIONS` | The most connections at the same time. The default is half of the files that the process can open, and at most 4,096. With the usual limit of 1,024 files, this is 512. |
| `DEPAPER_MAX_CONNECTIONS_PER_ADDRESS` | The most connections from one address, half of the number above by default. A network `/64` of IPv6 counts as one address. The addresses in `PAPERLESS_TRUSTED_PROXIES` have no such limit. |

The server never takes more connections than half of the files that the process can open, whatever the setting says. The archive and the database need the other half. If this makes the number smaller than the setting, or if the process can open fewer than 1,024 files, the log says so at the start. `ulimit -n` shows the limit for files, and `ulimits` in a compose file changes it.

At a maximum, the server closes one connection for each new one. First it takes those that wait for their next request, and then those where the server waits for the client:

- The head or the content of a request has not arrived completely.
- The client still sends the rest of a refused upload.
- The client does not take its answer as fast as the server sends it.

The address with the most of these connections loses one first. For a request through a trusted proxy, this is the address of the visitor. Of one address, the client goes that is slow for the longest time. 4 KiB in a second are enough not to be slow.

A crowd with a new address for each connection can still take the place of a visitor who pauses, because no address has many connections then. Only a firewall or a proxy in front of Depaper helps against that.

These never lose their connection because of a maximum: an upload that the user may send, an answer of the API to a signed-in user, for example a download, and a request while the server works on it. If there is none to close, a new connection of an address with too many is refused, and any other one waits for a place. The log has one line in a minute for each maximum.

These times are fixed:

| What | Time |
| --- | --- |
| The head of a request | 30 seconds |
| The content of a request without a file | 30 seconds of silence. In total 30 seconds, and one more for each 4 KiB that have arrived. |
| An upload | one minute of silence, and no limit in total |
| A client that takes nothing of an answer | 5 minutes. Only Linux has this limit. |
| Silence between two requests | 3 minutes |
| A [live connection](live-connection.md) whose client does not answer | 90 seconds |

On a slow line, a download goes on for as long as it takes, if 2 KB arrive in a second. With less than that, or after a pause of 5 minutes, it can break off, and the browser has to start it again. A proxy has its own limits, and can end a slow download earlier.

## Sign-in

| Setting | Default | Meaning |
| --- | --- | --- |
| `PAPERLESS_SESSION_COOKIE_AGE` | `1814400` | How long a session lasts, in seconds from the sign-in |
| `PAPERLESS_ACCOUNT_SESSION_REMEMBER` | `true` | With `false`, the session ends with the browser |
| `PAPERLESS_SESSION_CLEANUP_TASK_CRON` | `0 3 * * *` | When Depaper removes old sessions from the database, see [regular jobs](#regular-jobs). An old session never works, with or without this job. |
| `PAPERLESS_LOGOUT_REDIRECT_URL` | empty | Where the browser goes after the sign-out |
| `PAPERLESS_ENABLE_HTTP_REMOTE_USER` | `false` | Allow a [trusted proxy](reverse-proxy.md#sign-in-at-the-proxy) to sign users in on web pages. API calls can use the session cookie. |
| `PAPERLESS_ENABLE_HTTP_REMOTE_USER_API` | `false` | Also accept the proxy identity on API calls. This switch works on its own. |
| `PAPERLESS_HTTP_REMOTE_USER_HEADER_NAME` | `HTTP_REMOTE_USER` | CGI name of the identity header. For example, `HTTP_X_AUTH_USER` selects `X-Auth-User`. |
| `PAPERLESS_AUTO_LOGIN_USERNAME` | empty | Sign visitors without a session in as this existing user. **Every visitor gets all of this user's permissions.** Use only on a private installation for one person. |
| `PAPERLESS_DISABLE_REGULAR_LOGIN` | `false` | With `true`, nobody can sign in with a password on the page. The API keeps passwords and tokens. |
| `PAPERLESS_TOKEN_THROTTLE_RATE` | `5/min` | How many requests for a token one address may send |

You can protect [your account](profile.md) with an authenticator app. Open "Your account" in the user menu, scan the QR code and enter the first code from the app. Save the ten recovery codes when they appear. You can only see them once. Apps and recovery codes from an existing installation of paperless-ngx keep working.

From then on, the sign-in asks for a code after the password, on a second page, within ten minutes. One of the recovery codes works there too, but not in the API. Each code works once. Basic authentication does not work for such an account. An app gets its token from `POST /api/token/` with the additional field `code`, and existing tokens keep working.

A superuser helps somebody who has lost the phone and the recovery codes with `POST /api/users/<id>/deactivate_totp/`. The account then needs only the password.

After five wrong passwords or codes for one account within five minutes, both pages refuse more attempts for this account, also with the right password or code. `POST /api/token/` has a limit of its own for wrong codes, with the same numbers. An app with a wrong clock does not close the pages.

A check of a password needs 64 MiB of memory. At most four run at the same time, and fewer on a computer with less than seven processors. The others wait for a few seconds. An API token needs no such check, so use one for a program that sends many requests. [The decision about passwords](decisions/passwords.md) has the details.

The pages and the errors of the API use the language in the cookie `django_language`, then the languages of the browser or the app (`Accept-Language`), then English. `POST /api/ui_settings/` sets this cookie when a user saves a `language`, and removes it when the user saves an empty one for the language of the browser. So the sign-in page has the same language after the sign-out. `GET /api/ui_settings/` sets the cookie too, if the user has saved a language and the browser has no cookie or the one of another user. A request with an API token gets no cookie. `PAPERLESS_COOKIE_PREFIX` changes the name of this cookie too. There are texts in English and German.

Test [OpenID Connect](#openid-connect-settings) in another browser before setting `PAPERLESS_DISABLE_REGULAR_LOGIN=true`. With passwords off, a browser needs a working identity provider. To restore password sign-in, set this to `false` and restart Depaper.

A new `PAPERLESS_SECRET_KEY` ends all sessions. The passwords of users and the API tokens stay valid. The passwords of [mail accounts](mail.md#the-password) and the [passwords and headers of workflows](workflows.md#passwords-and-headers) are lost, and somebody has to enter them again.

Depaper writes the address of each failed attempt to the log. The line for a failed attempt is the same as in paperless-ngx, so a filter for the texts works with both. The time and the level before it have another form:

```
2026-12-23T09:15:30.123456+01:00  INFO paperless.auth: Login failed for user `anna` from IP `203.0.113.7`.
2026-12-23T09:15:42.654321+01:00  INFO paperless.auth: Login failed for user `anna` from private IP `192.168.1.20`.
```

### OpenID Connect settings

To describe a service that already has accounts in the archive, include `allauth.socialaccount.providers.openid_connect` in the comma-separated list `PAPERLESS_APPS`. This name selects the built-in provider. Depaper never runs Python modules. A different module name gives a warning.

Set `PAPERLESS_SOCIALACCOUNT_PROVIDERS` to a JSON object. Prefer a private file and set `PAPERLESS_SOCIALACCOUNT_PROVIDERS_FILE` to its path. Keep the client secret out of logs and examples shared with others. Put the following keys inside `openid_connect`.

| Key | Meaning |
| --- | --- |
| `APPS` | One entry for each provider, in the order to use on the sign-in page |
| `SCOPE` | List of scopes. The default is `openid`, `profile` and `email`. |
| `OAUTH_PKCE_ENABLED` | Set to `true` for a provider that uses PKCE. The default is `false`. |

Each entry in `APPS` needs a unique `provider_id`, a display `name`, a `client_id`, a `secret` and a `settings` object. For a public client, set `secret` to the empty string, set `OAUTH_PKCE_ENABLED` to `true` and omit `settings.token_auth_method`. Keep each ID with the same issuer after a move. An account link identifies the person by this ID and the subject from the provider. Register the callback under `/accounts/oidc/{provider_id}/login/callback/` at the public address of the archive, including any path prefix.

Use the issuer's HTTPS address or its discovery address ending in `/.well-known/openid-configuration` for `settings.server_url`. Reserve HTTP for an isolated test. The address must have no credentials, query or fragment. The optional `settings.token_auth_method` can be `client_secret_basic` or `client_secret_post`. The user identifier is `sub`. Set `settings.fetch_userinfo` to `false` to rely on the signed ID token alone.

If another service in `PAPERLESS_APPS` also has provider settings, Depaper stops at startup. Other modules with no matching provider settings give a warning. See the [decision about Python services](decisions/python-services.md). A browser visit to a provider expires after ten minutes. All servers that handle the visit need the same database, provider settings and `PAPERLESS_SECRET_KEY`. The browser and the profile support OpenID Connect. Applications can also [sign in over JSON](application-sign-in.md).

| Setting | Default | Effect |
| --- | --- | --- |
| `PAPERLESS_REDIRECT_LOGIN_TO_SSO` | `false` | Begin with the first provider automatically. Open `/accounts/login/?loggedout=1` for the other choices. |
| `PAPERLESS_SOCIALACCOUNT_ALLOW_SIGNUPS` | `true` | Let a new identity create an account without a password. Turn this off to admit only linked identities, including on an empty installation. |
| `PAPERLESS_SOCIAL_AUTO_SIGNUP` | `false` | Skip the form when both the name and mail address are available. An address alone never connects two accounts. |
| `PAPERLESS_SOCIAL_ACCOUNT_DEFAULT_GROUPS` | empty | Add these existing groups to those of `PAPERLESS_ACCOUNT_DEFAULT_GROUPS` at registration. Separate names with commas. |
| `PAPERLESS_SOCIAL_ACCOUNT_MFA_TRUSTED_AMR` | `mfa` | A method in this list satisfies the second step only when it appears in the signed ID token. Separate methods with commas. |
| `PAPERLESS_SOCIAL_ACCOUNT_SYNC_GROUPS_CLAIM` | `groups` | Name of the group claim. User information takes precedence over the ID token. A string names one group. |
| `PAPERLESS_SOCIAL_ACCOUNT_SYNC_GROUPS` | `false` | At sign-in, replace all memberships with the matching local groups, including memberships set by hand. A missing or empty claim clears them all. Only a superuser may rename groups when this is on. |
| `PAPERLESS_SOCIAL_ACCOUNT_SYNC_SUPERUSER_GROUP` | empty | Give superuser and staff rights to members of this group. Remove superuser rights from everyone else who signs in through a provider. |
| `PAPERLESS_SOCIAL_ACCOUNT_SYNC_STAFF_GROUP` | empty | Give staff rights to members and superusers. Remove them from other users who sign in through a provider. |

The two role settings work even with group synchronization off. The first account on an empty installation starts as an administrator. On later visits the provider can remove even the last administrator. If the archive asks for a local code, group and role changes wait until that code succeeds. Canceling leaves the account unchanged.

Depaper writes a warning when the last active administrator loses those rights. To recover, run `depaper createsuperuser` on the server. If necessary, enable password sign-in as described above, then open `/accounts/login/?loggedout=1` and use the new account. Correct the group assignment at the provider before turning passwords off again.

### Account change notices

When [outgoing mail](#mail) is available, Depaper tells the account owner about a password change, a new API token, a change of mail address or the removal of the second factor. This covers the web interface and the API, including changes by an administrator. The server command `depaper changepassword` sends no notice. The message gives the event, the time in UTC and the client's IP address when known. It uses the account language and contains no credentials.

Check that each account has the right address. Depaper uses the address on file just before the change, even if it is unconfirmed. When the password and address change together, both notices go to the previous address. If that address was empty, neither notice goes out. A separate confirmation link for the new address follows the verification setting below.

Each server sends at most one notice of each kind per account in five minutes. It records the change before sending. A delivery failure leaves the change in place. The log gives a reason without quoting the recipient or the mail server's reply.

### New accounts and forgotten passwords

| Setting | Default | Meaning |
| --- | --- | --- |
| `PAPERLESS_ACCOUNT_ALLOW_SIGNUPS` | `false` | With `true`, everybody who can open the server can create an account. It has no permissions of its own. |
| `PAPERLESS_ACCOUNT_DEFAULT_GROUPS` | empty | The groups of such an account, with commas between the names. The log names a group that does not exist. |
| `PAPERLESS_ACCOUNT_EMAIL_VERIFICATION` | `optional` | What a new account does with its mail address. `optional` sends a link to confirm it, and the account works without that. With `mandatory`, nobody can sign in before the address is confirmed, also not over the API. `none` sends nothing. |
| `PAPERLESS_ACCOUNT_EMAIL_UNKNOWN_ACCOUNTS` | `true` | Somebody asks for a new password with an address that no account has. With `true`, this address gets a mail that says so. |
| `PAPERLESS_ACCOUNT_DEFAULT_HTTP_PROTOCOL` | `https` | The protocol of the links in mails, `https` or `http`, if `PAPERLESS_URL` is not set |

The sign-in page has a link for a new password if the server can send [mail](#mail). The answer to this form is the same for each address. The form for a new account does say that another user has an address, so with `PAPERLESS_ACCOUNT_ALLOW_SIGNUPS=true` a visitor can find out who has an account. A link works once and for one hour. The mail does not have the user name, but the page behind the link shows it. The new password ends all sessions of the user. An authenticator app stays: the next sign-in asks for its code.

API tokens stay valid after a new password, with one exception. Somebody can sign up with the address of another person and take a token. So if nobody has confirmed the address of such an account, the new password removes the token. The link then counts as the confirmation, and the next new password keeps the token. An address that an administrator has set needs no confirmation. One that a user writes into the [own profile](profile.md) does, and the same rule applies until then. An account from paperless-ngx can have an address without a confirmation, and then the same rule applies.

An address gets at most three mails for a new password in 15 minutes, and three to confirm it. Many mail servers put the mail for `anna+1@example.org` into the mailbox of `anna@example.org`. So all addresses with a plus sign that belong to one mailbox get three of each kind together. They take nothing from `anna@example.org` itself. The page does not say when a mail is missing for this reason, but the log does. One client can cause such mails 20 times in ten minutes, with the forms for new passwords and new accounts and with a sign-in that needs a confirmation. Without the [addresses of your proxies](reverse-proxy.md), all visitors behind a proxy count as one client.

`mandatory` needs a server for mail. Without one, Depaper asks nobody to confirm anything. It counts only for accounts from the form, not for those that an administrator or a command creates. A user who has confirmed one address, or never had to, can sign in with a new one before its confirmation. If the mail for the first account does not arrive, repair the settings and sign in again with the right password. Another link leaves then, within the limits above. `depaper createsuperuser` works too.

With `PAPERLESS_DISABLE_REGULAR_LOGIN=true`, nobody can get a new password by mail. If a provider is active, only a provider can register the first account in a browser. Without a provider, the local form remains available for the first account of an empty archive.

## Mail

| Setting | Default | Meaning |
| --- | --- | --- |
| `PAPERLESS_EMAIL_HOST` | `localhost` | The SMTP server that takes the mails of Depaper |
| `PAPERLESS_EMAIL_PORT` | `25` | Its port, often 587 with `PAPERLESS_EMAIL_USE_TLS` and 465 with `PAPERLESS_EMAIL_USE_SSL` |
| `PAPERLESS_EMAIL_HOST_USER` | empty | The user name. Without it, or without a password, Depaper sends without a login. |
| `PAPERLESS_EMAIL_HOST_PASSWORD` | empty | The password. A [secret file](#secret-files) keeps it out of the environment. |
| `PAPERLESS_EMAIL_FROM` | the user name | The sender, for example `Archive <archive@example.com>` |
| `PAPERLESS_EMAIL_USE_TLS` | `false` | Begin without encryption and change to it with STARTTLS, before the login |
| `PAPERLESS_EMAIL_USE_SSL` | `false` | Encrypt from the first byte |
| `PAPERLESS_ENABLE_GPG_DECRYPTOR` | `false` | Use a separately installed GnuPG for [PGP/MIME messages](mail.md#encrypted-mail) when fetching mail. This can put decrypted content into the archive. |
| `PAPERLESS_EMAIL_GNUPG_HOME` | empty | GnuPG directory of the service account. Without a setting, GnuPG uses its usual directory. |
| `PAPERLESS_EMAIL_CERTIFICATE_LOCATION` | empty | A PEM file with more certificates that Depaper trusts, for example the one of your own authority. It counts for the servers of [mail accounts](mail.md#the-connection) too. |
| `PAPERLESS_EMAIL_ALLOW_INTERNAL_HOSTS` | `true` | Whether the server of a mail account can be in your own network or on the computer of Depaper. Turn it off if you do not trust everybody who can add mail accounts. It does not count for `PAPERLESS_EMAIL_HOST`. |

Depaper sends mail if `PAPERLESS_EMAIL_HOST` is not `localhost`, or if there is a user name. `GET /api/ui_settings/` says so in `email_enabled`.

- With one of the two settings for encryption, nothing leaves without it, also not if the server does not offer it. With both, Depaper sends nothing, because they exclude each other.
- The certificate of the server must be valid for the name in `PAPERLESS_EMAIL_HOST`. No setting turns this off. `PAPERLESS_EMAIL_CERTIFICATE_LOCATION` adds certificates and replaces none. A certificate that a server signed itself works if it is not also one for an authority. `openssl req -x509` makes one for both, so add `-addext basicConstraints=critical,CA:FALSE`. paperless-ngx documents this setting only for reading mailboxes.
- After 30 seconds without a word from the server, Depaper ends the attempt. Only [workflow mail](workflows.md#send-mail) retries temporary failures. The log omits passwords.
- Account messages leave after the visitor receives an answer. When a user [sends documents](documents.md#send-documents-by-mail), the request waits for the mail server.

Set `PAPERLESS_URL` for links in mail. Without it, a workflow has no public address and `{{ doc_url }}` is empty. For account mail, Depaper can use the host name of the request if `PAPERLESS_ALLOWED_HOSTS` has exactly this name. `*` and `.example.com` are insufficient because a stranger could choose the name. Without such a name, no account mail with a link leaves, and the log says why.

## Gmail and Outlook

Register a web application with each provider you use. Give it the public address of the archive followed by the installation prefix and `/api/oauth/callback/`. For a server at `https://docs.example.org` with `PAPERLESS_FORCE_SCRIPT_NAME=/files`, register `https://docs.example.org/files/api/oauth/callback/`. Use the same host when opening Depaper. The browser needs its session cookie when it returns.

| Setting | Default | Meaning |
| --- | --- | --- |
| `PAPERLESS_GMAIL_OAUTH_CLIENT_ID` | empty | Google web client ID |
| `PAPERLESS_GMAIL_OAUTH_CLIENT_SECRET` | empty | Google client secret |
| `PAPERLESS_OUTLOOK_OAUTH_CLIENT_ID` | empty | Microsoft application ID |
| `PAPERLESS_OUTLOOK_OAUTH_CLIENT_SECRET` | empty | Microsoft client secret value |
| `PAPERLESS_OAUTH_CALLBACK_BASE_URL` | public address | Use this address instead of `PAPERLESS_URL` for the return from either provider. Leave out the installation prefix. |

Use [secret files](#secret-files) for both secrets. A connection needs an address and both credentials for that provider. [Mail](mail.md) explains how to connect an account.

## Webhooks

Only a superuser can configure a workflow that sends webhooks. Check the
address, fields and file option together before approving an older rule.
These settings limit the requests that can leave this server.

| Setting | Default | Meaning |
| --- | --- | --- |
| `PAPERLESS_WEBHOOKS_ALLOWED_SCHEMES` | `http,https` | Comma-separated schemes. Use `https` to require TLS. An empty list blocks every request. |
| `PAPERLESS_WEBHOOKS_ALLOWED_PORTS` | Empty | Comma-separated ports from 1 to 65535. An empty list allows every port. Without an explicit port, HTTP uses 80 and HTTPS uses 443. |
| `PAPERLESS_WEBHOOKS_ALLOW_INTERNAL_REQUESTS` | `false` | Allow requests to this machine or a private network. Unlike paperless-ngx, Depaper requires an explicit opt-in even when installed without Compose. |

With internal requests off, every address of a host must be public.
Depaper uses only addresses from that check. Turn on internal requests
only if you intend to give workflow administrators that access.

## Imports

`PAPERLESS_TASK_WORKERS` is the number of ordinary tasks the server can run at once. The default is one. Tasks with dedicated slots, such as training the classifier, can still run alongside imports.

`PAPERLESS_THREADS_PER_WORKER` sets how many pages of one document can use OCR at once. If it is zero or absent, Depaper divides the processors available to the process by the number of workers, rounds down and uses at least one. Each Tesseract process uses one thread. With two workers and three threads each, up to six pages can use OCR together. The OCR option `jobs` can lower the per-document limit. File identification and previews have two places each.

Increasing the number of workers can use more memory and temporary storage. The queue still takes the oldest eligible tasks across users. A large batch can delay another user's imports.

[imports.md](imports.md) explains what an import does and how it ends. The settings for text recognition and archive files (`PAPERLESS_OCR_*`, `PAPERLESS_ARCHIVE_FILE_GENERATION`) work too. A language without data stops the start. If Tesseract is missing, the server starts with a warning, and the import of a scan fails with the reason.

| Setting | Meaning |
| --- | --- |
| `PAPERLESS_CONSUMER_DELETE_DUPLICATES` | `true` refuses a file that the archive has already, and deletes it. By default it becomes a second document. The only copy in the archive can be [in the trash](imports.md#the-same-file-again). |
| `PAPERLESS_WORKER_TIMEOUT` | Seconds until an import ends with a failure, 1800 by default. 0 is no limit. |
| `PAPERLESS_TIKA_ENABLED` | `false` refuses [office files](imports.md#office-files). By default they are imported. |
| `PAPERLESS_EMAIL_PARSE_DEFAULT_LAYOUT` | Which pages a [mail](imports.md#mails) gets, `1` by default. `1`: the header with the plain text, then the HTML. `2`: the HTML first. `3`: only the HTML. `4`: only the header with the plain text. Another value stops the start. |
| `PAPERLESS_MAX_IMAGE_PIXELS` | A picture import fails if a frame exceeds this many pixels, even with OCR off. The default is 100 million. Set 0 for no limit. This setting also applies to logos and previews. The [OCR limit](#application-configuration) is separate. |
| `PAPERLESS_MATCH_REGEX_TIMEOUT_SECONDS` | How long the search for one [regular expression](matching.md#regular-expressions) in one document may take, 0.1 seconds by default. It counts the time of the processor, not the time on the clock, and not the preparation of the expression. After it, the rule does not fit this document, and the log has a warning with the expression. |
| `PAPERLESS_DATE_ORDER` | How to read a [date on the paper](imports.md#the-date-on-the-paper) such as `03/04/2021`: the letters `D`, `M` and `Y` in one order, `DMY` by default |
| `PAPERLESS_FILENAME_DATE_ORDER` | The same for a date in the name of the file. Without it, Depaper does not look there. |
| `PAPERLESS_DATE_PARSER_LANGUAGES` | The languages for the names of months, for example `fr+nl`, or `fr-CA+nl` with a region. Without it, the languages of `PAPERLESS_OCR_LANGUAGE` count, or all of them if none has names here. An unknown language stops the start. |
| `PAPERLESS_IGNORE_DATES` | Dates that say nothing about a document, for example your birthday, with commas between them: `03.04.1980,1982-12-31`. They have the forms and the order of the other dates, without a comma inside. Write the year with four digits: `01.02.63` is in 2063. |
| `PAPERLESS_NUMBER_OF_SUGGESTED_DATES` | How many dates of its text a document has as [suggestions](documents.md#suggestions) at most, 3 by default. 0 turns them off. |
| `PAPERLESS_CLASSIFIER_MATCH_THRESHOLD` | How certain the [automatic matching](automatic-matching.md#what-a-new-document-gets) must be of a correspondent, a type or a storage path, 0.3 by default. 0 is no limit. |
| `PAPERLESS_MODEL_FILE` | Where the server keeps [what it has learned](automatic-matching.md#the-files), `classification_model.pickle` in the data directory by default. Depaper replaces the ending with `.depaper` and makes a folder with this name, so that the old file stays as it is. |
| `PAPERLESS_THUMBNAIL_FONT_NAME` | Font file for text thumbnails. Without this setting, Depaper tries `/usr/share/fonts/liberation/LiberationSerif-Regular.ttf`. If the file is missing or unusable, it uses its built-in font. It logs a warning only if you chose the file. |
| `DEPAPER_MAX_UPLOAD_SIZE` | The largest upload in MiB, for example `200`. By default, and with 0, there is no limit. Only Depaper has this setting. |

### Consumption folder

[imports.md](imports.md#the-consumption-folder) explains which files become documents, and how to set up a scanner.

| Setting | Meaning |
| --- | --- |
| `PAPERLESS_CONSUMPTION_DIR` | The folder. In the container it is `/usr/src/paperless/consume`. It must not [lead to files of the archive](imports.md#where-the-folder-can-be). |
| `PAPERLESS_CONSUMER_DISABLE` | `true` leaves all files in the folder alone. The folder does not need to exist then. |
| `PAPERLESS_CONSUMER_STABILITY_DELAY` | Seconds without a change until a file counts as complete, 5 by default. `0.5` is possible. A file [without an end](imports.md#a-file-without-an-end) waits longer. |
| `PAPERLESS_CONSUMER_POLLING_INTERVAL` | Seconds between two looks at the whole folder. By default, and with 0, the system tells Depaper about changes. Use it for a share where the usual 45 seconds are too long or too short. An SMB share with less than 45 seconds needs [a mount option](imports.md#how-depaper-finds-the-files). |
| `PAPERLESS_CONSUMER_RECURSIVE` | `true` takes files from all folders below it too. |
| `PAPERLESS_CONSUMER_ENABLE_COLLATE_DOUBLE_SIDED` | With recursive watching, `true` joins [fronts and backs](imports.md#scan-both-sides-in-two-passes) in a scanner folder. Off by default. |
| `PAPERLESS_CONSUMER_COLLATE_DOUBLE_SIDED_SUBDIR_NAME` | Name of the folder component that marks a two-pass scan, by default `double-sided`. |
| `PAPERLESS_CONSUMER_COLLATE_DOUBLE_SIDED_TIFF_SUPPORT` | With pairing on, `true` also accepts TIFF stacks. Off by default. |
| `PAPERLESS_CONSUMER_SUBDIRS_AS_TAGS` | `true` gives each document the names of its folders as tags. It needs the setting before. |
| `PAPERLESS_CONSUMER_IGNORE_PATTERNS` | A JSON array of [regular expressions](migration.md#the-consumption-folder), for example `["^draft-", "\\.part\\.pdf$"]`. Depaper leaves a file alone if one of them fits a part of its name. Folders are not in the name. |
| `PAPERLESS_CONSUMER_IGNORE_DIRS` | A JSON array of names, for example `["private"]`. Depaper does not look into a folder below the consumption folder that has exactly one of these names. |

A wrong value or a pattern with a mistake stops the start, because Depaper would otherwise import what you want to keep out.

## Import scripts

`PAPERLESS_PRE_CONSUME_SCRIPT` and `PAPERLESS_POST_CONSUME_SCRIPT` each name
one executable file. Leave the path empty to skip that step. On an upgrade
or a migration, Depaper keeps the paths and warns about each inactive
script. Review both files on every worker before setting
`DEPAPER_ENABLE_CONSUME_SCRIPTS` to `true` in the local server configuration.
Restart the workers after a change. The setting is off by default.

Scripts run as the server user. They can read stored documents, change
files and contact other systems. Keep them outside the consumption and
media folders and outside data, scratch and trash. Only the administrator should be able to change the scripts
or their parent directories.

The script receives `PATH`, `TZ`, the public server URL when configured
and variables for the document. Use `DEPAPER_CONSUME_SCRIPT_ENV` for a
comma-separated list of extra environment variable names your scripts
need. List only nonsecret values. Review this list when migrating.
Depaper leaves other variables out so a script cannot accidentally
print a database password, a service token or a secret key.

See the [variables and recovery steps](imports.md#import-scripts) and
[migration checklist](migration.md#review-import-scripts).

## Trash

[trash.md](trash.md) explains what happens with a deleted document.

| Setting | Meaning |
| --- | --- |
| `PAPERLESS_EMPTY_TRASH_DELAY` | Days until the server removes a deleted document for good, 30 by default and at least 1. `PAPERLESS_EMPTY_TRASH_TASK_CRON` with `disable` stops this. |
| `PAPERLESS_EMPTY_TRASH_DIR` | A folder that gets the originals of removed documents. Without it, they are deleted. It must exist. The older name `PAPERLESS_TRASH_DIR` works too. |

## Search

`PAPERLESS_SEARCH_LANGUAGE` is the language whose word forms the search knows, for example `de` or `german`. Without it, the first language of `PAPERLESS_OCR_LANGUAGE` counts. The next start after a change builds a new index, and [search.md](search.md) says what a search finds meanwhile. `PAPERLESS_INDEX_TASK_CRON` has no effect, because the index needs no regular job.

`PAPERLESS_ADVANCED_FUZZY_SEARCH_THRESHOLD` lets the search find words with a small typing error. It is a number, usually between 0 and 1, and it also leaves weak documents out: 0 shows all, and 1 only the best. Without it, the search finds only words without an error, and shows all documents. [search.md](search.md#typing-errors) has examples. A value above 1 counts as 1. An empty value and `0,5` with a comma stop the start.

## Secret files

Each setting that begins with `PAPERLESS_` or `DEPAPER_` can come from a file. A variable with `_FILE` at the end of its name contains the path of the file, and the content of that file becomes the value. This is how Docker secrets work:

```yaml
environment:
  PAPERLESS_DBPASS_FILE: /run/secrets/database
```

- The file replaces a value that is set directly. If the two are different, the log has a warning.
- Depaper removes one newline at the end of the file, because most editors add one. paperless-ngx keeps it.
- If the file cannot be read, the start stops, because the default could mean another archive or less protection. The start goes on with a warning if the setting also has a value, if it has no effect in this version, or if it is about the [first administrator](#first-administrator). So you can remove the file with this password after the first start. The same is true for the user, the password, the port and the options of a database server if the archive is in SQLite. But if `PAPERLESS_DBHOST_FILE` or `PAPERLESS_DBENGINE_FILE` cannot be read, nobody knows which database is meant, and the start stops.
- An empty variable, such as `PAPERLESS_DBPASS_FILE=`, counts as not set, and the log has a warning.
- If `PAPERLESS_SECRET_KEY_FILE` cannot be read, the server does not start. The commands do not need the key, so they work, except for [`document_create_classifier`](commands.md).
- The log does not show the content. If a message is about the value, it says `[content of PAPERLESS_DBNAME_FILE]` in its place. The exceptions are values that cannot be a password, such as a number, a port, the code of a language or a time zone that Depaper knows.
- `PAPERLESS_MODEL_FILE` and `PAPERLESS_OCR_SKIP_ARCHIVE_FILE` are settings of their own and do not name a secret file.

In the [container](image.md), a file that the environment names can belong to root and have the mode 0400. A file that `paperless.conf` names is read with the rights of the server, because the server may be able to change `paperless.conf`. If only root can read such a file, the start stops and says so. The way out is to name the file in the environment, or to give the server the right to read it.

paperless-ngx has this rule only in its container and only for the environment. Depaper has it everywhere, so that a service of systemd can use it too, and so that the program does not have to find out whether it runs in a container. An installation can have such a variable in a place where paperless-ngx ignored it. Then Depaper uses the file, or stops and names the variable if there is none.

## Checks at the start

The server checks the installation before it changes anything. `depaper check` does the same checks and nothing else, also while the server runs. Its exit code is 0 if there is no error.

The checks go on after a mistake, so the log has all errors of the settings, the folders and the programs at once. Depaper asks the database last, and only if each setting has a right value. So a mistake in the database can appear after you have corrected the others. Each of these stops the start:

- A setting has a wrong value, or `PAPERLESS_SECRET_KEY` is missing.
- Depaper cannot write to the data, media, consumption or trash folder. The message names the folder and its setting. If no setting names the consumption folder, it counts only when a folder of the host or a volume with a name is mounted at the usual place.
- One of these folders does not exist. In the container, this is no mistake for the data, media and consumption folders: the start creates them. So a wrong path, such as `PAPERLESS_DATA_DIR=/other` or one with a space too many, gives a new and empty archive inside the container. The log has a warning that the folder is not mounted. Look for it after each change of a path. The start creates a folder as root only if the environment names it itself. If the path comes from a secret file or from `paperless.conf`, the user of the server creates the folder, and the start stops if this user has no right to do it.
- Tesseract has no data for a language in `PAPERLESS_OCR_LANGUAGE`. In the container, `PAPERLESS_OCR_LANGUAGES` adds [other languages](image.md#other-languages), and the check knows which ones will come.
- The built web interface is not where `DEPAPER_WEB_DIR` says.
- The database cannot be reached, belongs to a newer version of Depaper, or has old data that Depaper [cannot take over](migration.md).

The [commands](commands.md) do the same checks, but they need neither the secret key nor the web interface.

These are only warnings:

- Depaper cannot write to the folder for the [log files](logs.md).
- A program that reads documents is not installed. Then Depaper refuses the files that need it.
- `PAPERLESS_DEBUG` is on.
- `PAPERLESS_AUDIT_LOG_ENABLED` is off, but the archive has a history of its documents. The old entries stay, and new changes are not recorded. The API answers a question for the history with the status 400.
- A setting is deprecated or has no effect. The message names the replacement.

In the container, a database that starts at the same time has 60 seconds to answer.

## Messages at the start

See [settings without an effect](settings-without-effect.md) for all settings that Depaper recognizes and does not use.

| Message | Meaning |
| --- | --- |
| `Depaper does not know these settings` | There is no such setting. Look for a spelling mistake. |
| `Depaper works without a message broker` | `PAPERLESS_REDIS` or another setting of the broker is set. Depaper connects to no broker. If no other program uses it, you can remove its service, and the settings `PAPERLESS_REDIS`, `PAPERLESS_REDIS_PREFIX`, `PAPERLESS_CHANNELS_BACKEND` and `PAPERLESS_CACHE_BACKEND`. |
| `Depaper reads office files itself` | `PAPERLESS_TIKA_ENDPOINT` or `PAPERLESS_TIKA_GOTENBERG_ENDPOINT` is set. Depaper connects to neither of the two. If no other program uses them, you can [remove both services](migration.md#tika-and-gotenberg) and the settings. |
| `Depaper does not need these settings` | They belong to a part that Depaper does not have, such as the folder for the files of the old web interface. You can remove them. |

`PAPERLESS_DEBUG=true` makes the console more detailed. The [log files](logs.md) always have these messages. Answers of the server never show internals, with or without it.
