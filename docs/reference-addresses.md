# Addresses of the reference documentation

If a bookmark, a script or an old note leads to `docs.paperless-ngx.com/`, look up the rest of the address here. The link leads to the page of this guide with the same subject. The behavior can be different, and the [migration guide](migration.md) names the differences.

The addresses are those that the tasks of Depaper refer to. If one is missing, [tell us](https://github.com/stokaro/depaper/issues/new/choose).

## Start page

| Address | In Depaper |
| --- | --- |
| the start page | [The guide](README.md) |
| `#features` | [Everything on the start page of the guide](README.md) |
| `#screenshots` | [Pictures of the interface](../screenshots/web-interface/) |

## Setup

| Address | In Depaper |
| --- | --- |
| `setup/` | [Install with Docker Compose](install.md) or [as a Linux service](linux.md) |
| `setup/#docker` | [Install with Docker Compose](install.md#manual-installation) |
| `setup/#docker_script` | [Guided installation](install.md#guided-installation) |
| `setup/#bare_metal` | [Linux without containers](linux.md) |
| `setup/#advanced_compose` | [User and folders of the container](image.md#user-and-folders), [own scripts](image.md#own-scripts) |
| `setup/#less-powerful-devices` | [Memory](image.md#memory), [workers and threads](settings.md#imports) |

## Usage

| Address | In Depaper |
| --- | --- |
| `usage/` | [Daily use](README.md#daily-use) |
| `usage/#architecture` | [How the server works](decisions/server-architecture.md) |
| `usage/#adding-documents-to-paperless-ngx` | [Imports](imports.md) |
| `usage/#the-consumption-directory` | [The consumption folder](imports.md#the-consumption-folder) |
| `usage/#web-ui-upload` | [Upload a file](first-steps.md#upload-and-find-the-page) |
| `usage/#incoming-mail` | [Mail accounts and mail rules](mail.md) |
| `usage/#oauth-email-setup` | [Connect Gmail or Outlook](mail.md#connect-gmail-or-outlook) |
| `usage/#processed-mail` | [What the record of a mail says](mail.md#what-the-record-says) |
| `usage/#rest-api` | [Use the REST API](api.md) |
| `usage/#document-suggestions` | [Suggestions](documents.md#suggestions) |
| `usage/#ai-features`, `usage/#ai-enhanced-suggestions` | [Suggestions from a language model](documents.md#suggestions-from-a-language-model) |
| `usage/#document-chat` | [Ask about documents](settings.md#ask-about-documents) |
| `usage/#duplicate-documents` | [The same file again](imports.md#the-same-file-again) |
| `usage/#the-web-ui` | [Daily use](README.md#daily-use) |
| `usage/#dashboard` | [The dashboard and the sidebar](saved-views.md#the-dashboard-and-the-sidebar) |
| `usage/#document-list` | [Filters](documents.md#filters), [saved views](saved-views.md) |
| `usage/#document-detail` | [Read and change documents](documents.md) |
| `usage/#document-file-versions` | [Versions](documents.md#versions) |
| `usage/#pdf-actions` | [Editing a PDF](documents.md#editing-a-pdf) |
| `usage/#management-lists` | [Rules for new documents](matching.md) |
| `usage/#nested-tags` | [Tags](documents.md#tags) |
| `usage/#custom-fields` | [Custom fields](documents.md#custom-fields) |
| `usage/#ocr-templates` | [Read fields from a form](ocr-templates.md) |
| `usage/#remote-ocr` | [External OCR](settings.md#external-ocr) |
| `usage/#document-history` | [History](documents.md#history) |
| `usage/#document-trash` | [The trash](trash.md) |
| `usage/#share-links` | [Share links](share-links.md) |
| `usage/#sharing-documents-from-paperless-ngx` | [Share links](share-links.md) and [documents by mail](documents.md#send-documents-by-mail) |
| `usage/#email-sharing` | [Send documents by mail](documents.md#send-documents-by-mail) |
| `usage/#permissions`, `usage/#object-permissions` | [Rules for access to an object](api-resources.md#1-the-rule-for-single-objects) |
| `usage/#global-permissions`, `usage/#default-permissions`, `usage/#users-and-groups` | [Users and groups in the web interface](migration.md#users-and-groups-in-the-web-interface) |
| `usage/#password-reset` | [Forgotten passwords](settings.md#new-accounts-and-forgotten-passwords) |
| `usage/#two-factor-authentication` | [A second step at the sign-in](settings.md#sign-in) |
| `usage/#workflows` | [Workflows](workflows.md) |
| `usage/#workflow-trigger-types` | [When workflows run](workflows.md#when-they-run) |
| `usage/#workflow-trigger-filters` | [The filters](workflows.md#the-filters) |
| `usage/#workflow-action-types`, `usage/#workflow-action-assignment`, `usage/#workflow-action-removal`, `usage/#workflow-action-move-to-trash`, `usage/#workflow-action-password-removal`, `usage/#workflow-action-remote-ocr` | [The actions](workflows.md#the-actions) |
| `usage/#workflow-action-email` | [Send mail](workflows.md#send-mail) |
| `usage/#workflow-action-webhook` | [Send a webhook](workflows.md#send-a-webhook) |
| `usage/#workflow-action-apply-ai-suggestions` | [Use suggestions](workflows.md#use-suggestions) |
| `usage/#workflow-placeholders` | [Placeholders](workflows.md#placeholders) |
| `usage/#workflow-permissions` | [Who should have the right to change workflows](workflows.md#who-should-have-the-right-to-change-workflows) |
| `usage/#running-a-workflow-manually` | [Run a workflow by hand](workflows.md#run-a-workflow-by-hand) |
| `usage/#basic-usage_searching`, `usage/#document-searches` | [Search](search.md) |
| `usage/#global-search` | [Search from any page](search.md#search-from-any-page) |
| `usage/#searching-by-field` | [Query language](search.md#query-language) |
| `usage/#searching-by-date` | [Dates in a search](search.md#dates) |
| `usage/#searching-notes`, `usage/#searching-custom-fields`, `usage/#searching-barcodes` | [Notes, custom fields and barcodes](search.md#notes-custom-fields-and-barcodes) |
| `usage/#keyboard-shortcuts-hotkeys` | [Keyboard](accessibility.md#keyboard) |
| `usage/#usage-recommended-workflow` | [Daily use](README.md#daily-use) |
| `usage/#admin-status` | [System status](system-status.md) |

## Configuration

| Address | In Depaper |
| --- | --- |
| `configuration/` | [Settings](settings.md), [by name](settings-index.md) |
| `configuration/#database` | [Database](settings.md#database) |
| `configuration/#message-broker` | [The message broker is not needed](migration.md#the-message-broker) |
| `configuration/#paths-and-folders`, `configuration/#logging` | [Folders and logs](settings.md#folders-and-logs) |
| `configuration/#hosting-and-security` | [What protects an archive](security.md), [address and proxy](settings.md#address-and-proxy) |
| `configuration/#authentication` | [Sign-in](settings.md#sign-in) |
| `configuration/#ocr` | [Text recognition](settings.md#text-recognition) |
| `configuration/#remote-ocr` | [External OCR](settings.md#external-ocr) |
| `configuration/#tika` | [Office files need no other service](migration.md#tika-and-gotenberg) |
| `configuration/#software_tweaks` | [Imports](settings.md#imports), [regular jobs](settings.md#regular-jobs) |
| `configuration/#barcodes` | [Barcodes](settings.md#barcodes) |
| `configuration/#collate` | [Scan both sides in two passes](imports.md#scan-both-sides-in-two-passes) |
| `configuration/#email-sending` | [Mail](settings.md#mail) |
| `configuration/#email_oauth` | [Gmail and Outlook](settings.md#gmail-and-outlook) |
| `configuration/#workflow-webhooks` | [Webhooks](settings.md#webhooks) |
| `configuration/#ai` | [AI](settings.md#ai) |
| `configuration/#docker` | [Container](settings.md#container) |
| `configuration/#frontend-settings` | [Title and logo](settings.md#title-and-logo), [updates](settings.md#application-configuration) |

## Administration

| Address | In Depaper |
| --- | --- |
| `administration/` | [Administration](README.md#administration) |
| `administration/#backup` | [Make a backup](export.md#make-a-backup) |
| `administration/#migrating-restoring` | [Restore an export](export.md#import-an-export) or [take over a copy of the database](migration.md) |
| `administration/#updating`, `administration/#docker-updating` | [Identify a build](image.md#identify-a-build) |
| `administration/#bare-metal-updating` | [Update the Linux service](linux.md#update) |
| `administration/#database-upgrades` | [Database](settings.md#database) |
| `administration/#management-commands` | [Commands](commands.md) |
| `administration/#exporter` | [Exports](export.md#options) |
| `administration/#importer` | [Import an export](export.md#import-an-export) |
| `administration/#retagger` | [Apply matching rules again](commands.md#apply-matching-rules-again) |
| `administration/#thumbnails`, `administration/#archiver` | [Commands that read documents again](commands.md#commands-that-work) |
| `administration/#index` | [A new search index](search.md#a-new-index) |
| `administration/#llm-index` | [Maintain the passage index](commands.md#maintain-the-passage-index) |
| `administration/#renamer` | [All file names at once](file-names.md#all-documents-at-once) |
| `administration/#sanity-checker` | [The check of the files](file-check.md) |
| `administration/#fetching-e-mail` | [When the mails come](mail.md#when-the-mails-come) |
| `administration/#fuzzy_duplicate` | [Find nearly identical documents](commands.md#find-nearly-identical-documents) |
| `administration/#prune-history` | [`prune_audit_logs`](commands.md#commands-that-work) |
| `administration/#create-superuser` | [First administrator](settings.md#first-administrator) |

## Advanced usage

| Address | In Depaper |
| --- | --- |
| `advanced_usage/` | [Administration](README.md#administration) |
| `advanced_usage/#matching` | [Rules for new documents](matching.md) |
| `advanced_usage/#automatic-matching` | [Automatic matching](automatic-matching.md) |
| `advanced_usage/#consume-hooks`, `advanced_usage/#pre-consume-script`, `advanced_usage/#post-consume-script`, `advanced_usage/#docker-consume-hooks` | [Import scripts](imports.md#import-scripts) |
| `advanced_usage/#file-name-handling` | [File names](file-names.md) |
| `advanced_usage/#filename-format-variables`, `advanced_usage/#filename-templates` | [Variables of a template](file-names.md#variables) |
| `advanced_usage/#storage-paths` | [Storage paths](file-names.md#storage-paths) |
| `advanced_usage/#celery-monitoring` | [System status](system-status.md) |
| `advanced_usage/#custom-container-initialization` | [Own scripts at the start](image.md#own-scripts) |
| `advanced_usage/#mysql-caveats` | [Database](settings.md#database) |
| `advanced_usage/#barcodes`, `advanced_usage/#document-splitting` | [Split a scan](imports.md#split-a-scan), [serial numbers and tags](imports.md#serial-numbers-and-tags) |
| `advanced_usage/#barcode-contents` | [Barcode metadata](imports.md#barcode-metadata) |
| `advanced_usage/#collate` | [Scan both sides in two passes](imports.md#scan-both-sides-in-two-passes) |
| `advanced_usage/#openid-connect-and-social-authentication` | [OpenID Connect](settings.md#openid-connect-settings) |
| `advanced_usage/#remote-user-authentication` | [Sign-in at the proxy](reverse-proxy.md#sign-in-at-the-proxy) |
| `advanced_usage/#gpg-decryptor` | [Encrypted mail](mail.md#encrypted-mail) |
| `advanced_usage/#parser-plugins` | [Custom file processors](migration.md#custom-file-processors) |
| `advanced_usage/#pdf-recovery` | [Damaged and incomplete files](imports.md#a-file-without-an-end) |
| `advanced_usage/#ai-features`, `advanced_usage/#ai-assisted-suggestions`, `advanced_usage/#ai-security-notes` | [AI and its approvals](settings.md#ai) |
| `advanced_usage/#document-chat` | [Ask about documents](settings.md#ask-about-documents) |
| `advanced_usage/#the-llm-index-rag-and-similar-documents` | [Index document passages](settings.md#index-document-passages) |

## API

| Address | In Depaper |
| --- | --- |
| `api/` | [Use the REST API](api.md) |
| `api/#authorization` | [Make a request](api.md#make-a-request) |
| `api/#api-versioning` | [The version in a request](api.md#make-a-request) |
| `api/#documents`, `api/#objects` | [List of operations](api-operations.md) |
| `api/#permissions` | [Owners and permissions](migration-api.md#owners-and-permissions) |
| `api/#searching-for-documents` | [Search](search.md) |
| `api/#apisearchautocomplete` | [Complete a word](api.md#complete-a-word) |
| `api/#filtering-by-custom-fields` | [Queries for custom fields](documents.md#queries-for-custom-fields) |
| `api/#file-uploads` | [Add a file and get it back](api.md#add-a-file-and-get-it-back) |
| `api/#document-versions` | [Versions](documents.md#versions) |
| `api/#bulk-editing` | [Many documents at once](documents.md#many-documents-at-once) |
| `api/#document-editing-operations` | [Changes of the pages](documents.md#changes-of-the-pages) |

## Other pages

| Address | In Depaper |
| --- | --- |
| `faq/` | [Common questions](README.md#common-questions) |
| `troubleshooting/` | [Troubleshooting](README.md#troubleshooting) |
| `troubleshooting/#convert-uuid-field` | [`convert_mariadb_uuid`](commands.md#commands-that-work) |
| `migration-v3/` | [From paperless-ngx to Depaper](migration.md#versions) |
| `migration-v3/#database-advanced-options` | [`PAPERLESS_DB_OPTIONS`](settings.md#database) |
| `migration-v3/#search-index-whoosh-tantivy` | [Differences of the search](search.md#differences-from-v363) |
| `development/` | [Contribute to Depaper](../CONTRIBUTING.md) |
| `development/#localization` | [Translations](translations.md) |

## Settings

The anchor is the name of the setting. This list has all names that Depaper knows, also those without an effect.

<!-- Generated by the config tests from the setting names. -->

| Address | In Depaper |
| --- | --- |
| `configuration/#PAPERLESS_ACCOUNT_ALLOW_SIGNUPS` | [New accounts and forgotten passwords](settings.md#new-accounts-and-forgotten-passwords) |
| `configuration/#PAPERLESS_ACCOUNT_DEFAULT_GROUPS` | [New accounts and forgotten passwords](settings.md#new-accounts-and-forgotten-passwords) |
| `configuration/#PAPERLESS_ACCOUNT_DEFAULT_HTTP_PROTOCOL` | [New accounts and forgotten passwords](settings.md#new-accounts-and-forgotten-passwords) |
| `configuration/#PAPERLESS_ACCOUNT_EMAIL_UNKNOWN_ACCOUNTS` | [New accounts and forgotten passwords](settings.md#new-accounts-and-forgotten-passwords) |
| `configuration/#PAPERLESS_ACCOUNT_EMAIL_VERIFICATION` | [New accounts and forgotten passwords](settings.md#new-accounts-and-forgotten-passwords) |
| `configuration/#PAPERLESS_ACCOUNT_SESSION_REMEMBER` | [Sign-in](settings.md#sign-in) |
| `configuration/#PAPERLESS_ADMIN_MAIL` | [First administrator](settings.md#first-administrator) |
| `configuration/#PAPERLESS_ADMIN_PASSWORD` | [First administrator](settings.md#first-administrator) |
| `configuration/#PAPERLESS_ADMIN_USER` | [First administrator](settings.md#first-administrator) |
| `configuration/#PAPERLESS_ADVANCED_FUZZY_SEARCH_THRESHOLD` | [Search](settings.md#search) |
| `configuration/#PAPERLESS_AI_ENABLED` | [Model connections](settings.md#model-connections) |
| `configuration/#PAPERLESS_AI_LLM_ALLOW_INTERNAL_ENDPOINTS` | [Model connections](settings.md#model-connections) |
| `configuration/#PAPERLESS_AI_LLM_API_KEY` | [Model connections](settings.md#model-connections) |
| `configuration/#PAPERLESS_AI_LLM_BACKEND` | [Model connections](settings.md#model-connections) |
| `configuration/#PAPERLESS_AI_LLM_CONTEXT_SIZE` | [Model connections](settings.md#model-connections) |
| `configuration/#PAPERLESS_AI_LLM_EMBEDDING_API_KEY` | [Model connections](settings.md#model-connections) |
| `configuration/#PAPERLESS_AI_LLM_EMBEDDING_BACKEND` | [Model connections](settings.md#model-connections) |
| `configuration/#PAPERLESS_AI_LLM_EMBEDDING_CHUNK_SIZE` | [Model connections](settings.md#model-connections) |
| `configuration/#PAPERLESS_AI_LLM_EMBEDDING_ENDPOINT` | [Model connections](settings.md#model-connections) |
| `configuration/#PAPERLESS_AI_LLM_EMBEDDING_MODEL` | [Model connections](settings.md#model-connections) |
| `configuration/#PAPERLESS_AI_LLM_ENDPOINT` | [Model connections](settings.md#model-connections) |
| `configuration/#PAPERLESS_AI_LLM_EXTRA_PARAMS` | [Model connections](settings.md#model-connections) |
| `configuration/#PAPERLESS_AI_LLM_MODEL` | [Model connections](settings.md#model-connections) |
| `configuration/#PAPERLESS_AI_LLM_OUTPUT_LANGUAGE` | [Model connections](settings.md#model-connections) |
| `configuration/#PAPERLESS_AI_LLM_REQUEST_TIMEOUT` | [Model connections](settings.md#model-connections) |
| `configuration/#PAPERLESS_ALLAUTH_TRUSTED_CLIENT_IP_HEADER` | [Address and proxy](settings.md#address-and-proxy) |
| `configuration/#PAPERLESS_ALLAUTH_TRUSTED_PROXY_COUNT` | [Address and proxy](settings.md#address-and-proxy) |
| `configuration/#PAPERLESS_ALLOWED_HOSTS` | [Address and proxy](settings.md#address-and-proxy) |
| `configuration/#PAPERLESS_APPS` | [OpenID Connect settings](settings.md#openid-connect-settings) |
| `configuration/#PAPERLESS_APP_LOGO` | [Title and logo](settings.md#title-and-logo) |
| `configuration/#PAPERLESS_APP_TITLE` | [Title and logo](settings.md#title-and-logo) |
| `configuration/#PAPERLESS_ARCHIVE_FILE_GENERATION` | [Text recognition](settings.md#text-recognition) |
| `configuration/#PAPERLESS_AUDIT_LOG_ENABLED` | [Checks at the start](settings.md#checks-at-the-start) |
| `configuration/#PAPERLESS_AUTO_LOGIN_USERNAME` | [Sign-in](settings.md#sign-in) |
| `configuration/#PAPERLESS_BIND_ADDR` | [Address and proxy](settings.md#address-and-proxy) |
| `configuration/#PAPERLESS_CACHE_BACKEND` | [No effect](settings-without-effect.md) |
| `configuration/#PAPERLESS_CHANNELS_BACKEND` | [No effect](settings-without-effect.md) |
| `configuration/#PAPERLESS_CLASSIFIER_MATCH_THRESHOLD` | [Imports](settings.md#imports) |
| `configuration/#PAPERLESS_CONFIGURATION_PATH` | [Configuration file](settings.md#configuration-file) |
| `configuration/#PAPERLESS_CONSUMER_ASN_BARCODE_PREFIX` | [Barcodes](settings.md#barcodes) |
| `configuration/#PAPERLESS_CONSUMER_BARCODE_DPI` | [Barcodes](settings.md#barcodes) |
| `configuration/#PAPERLESS_CONSUMER_BARCODE_MAX_PAGES` | [Barcodes](settings.md#barcodes) |
| `configuration/#PAPERLESS_CONSUMER_BARCODE_RETAIN_SPLIT_PAGES` | [Barcodes](settings.md#barcodes) |
| `configuration/#PAPERLESS_CONSUMER_BARCODE_STRING` | [Barcodes](settings.md#barcodes) |
| `configuration/#PAPERLESS_CONSUMER_BARCODE_TIFF_SUPPORT` | [Barcodes](settings.md#barcodes) |
| `configuration/#PAPERLESS_CONSUMER_BARCODE_UPSCALE` | [Barcodes](settings.md#barcodes) |
| `configuration/#PAPERLESS_CONSUMER_COLLATE_DOUBLE_SIDED_SUBDIR_NAME` | [Consumption folder](settings.md#consumption-folder) |
| `configuration/#PAPERLESS_CONSUMER_COLLATE_DOUBLE_SIDED_TIFF_SUPPORT` | [Consumption folder](settings.md#consumption-folder) |
| `configuration/#PAPERLESS_CONSUMER_DELETE_DUPLICATES` | [Imports](settings.md#imports) |
| `configuration/#PAPERLESS_CONSUMER_DISABLE` | [Consumption folder](settings.md#consumption-folder) |
| `configuration/#PAPERLESS_CONSUMER_ENABLE_ASN_BARCODE` | [Barcodes](settings.md#barcodes) |
| `configuration/#PAPERLESS_CONSUMER_ENABLE_BARCODES` | [Barcodes](settings.md#barcodes) |
| `configuration/#PAPERLESS_CONSUMER_ENABLE_COLLATE_DOUBLE_SIDED` | [Consumption folder](settings.md#consumption-folder) |
| `configuration/#PAPERLESS_CONSUMER_ENABLE_TAG_BARCODE` | [Barcodes](settings.md#barcodes) |
| `configuration/#PAPERLESS_CONSUMER_IGNORE_DIRS` | [Consumption folder](settings.md#consumption-folder) |
| `configuration/#PAPERLESS_CONSUMER_IGNORE_PATTERNS` | [Consumption folder](settings.md#consumption-folder) |
| `configuration/#PAPERLESS_CONSUMER_POLLING_INTERVAL` | [Consumption folder](settings.md#consumption-folder) |
| `configuration/#PAPERLESS_CONSUMER_RECURSIVE` | [Consumption folder](settings.md#consumption-folder) |
| `configuration/#PAPERLESS_CONSUMER_STABILITY_DELAY` | [Consumption folder](settings.md#consumption-folder) |
| `configuration/#PAPERLESS_CONSUMER_STORE_BARCODE_VALUES` | [Barcodes](settings.md#barcodes) |
| `configuration/#PAPERLESS_CONSUMER_SUBDIRS_AS_TAGS` | [Consumption folder](settings.md#consumption-folder) |
| `configuration/#PAPERLESS_CONSUMER_TAG_BARCODE_MAPPING` | [Barcodes](settings.md#barcodes) |
| `configuration/#PAPERLESS_CONSUMER_TAG_BARCODE_SPLIT` | [Barcodes](settings.md#barcodes) |
| `configuration/#PAPERLESS_CONSUMPTION_DIR` | [Consumption folder](settings.md#consumption-folder) |
| `configuration/#PAPERLESS_CONVERT_BINARY` | [No effect](settings-without-effect.md) |
| `configuration/#PAPERLESS_CONVERT_MEMORY_LIMIT` | [No effect](settings-without-effect.md) |
| `configuration/#PAPERLESS_CONVERT_TMPDIR` | [No effect](settings-without-effect.md) |
| `configuration/#PAPERLESS_COOKIE_PREFIX` | [Address and proxy](settings.md#address-and-proxy) |
| `configuration/#PAPERLESS_COOKIE_SECURE` | [Address and proxy](settings.md#address-and-proxy) |
| `configuration/#PAPERLESS_CORS_ALLOWED_HOSTS` | [Address and proxy](settings.md#address-and-proxy) |
| `configuration/#PAPERLESS_CSRF_TRUSTED_ORIGINS` | [Address and proxy](settings.md#address-and-proxy) |
| `configuration/#PAPERLESS_DATA_DIR` | [Folders and logs](settings.md#folders-and-logs) |
| `configuration/#PAPERLESS_DATE_ORDER` | [Imports](settings.md#imports) |
| `configuration/#PAPERLESS_DATE_PARSER_LANGUAGES` | [Imports](settings.md#imports) |
| `configuration/#PAPERLESS_DBENGINE` | [Database](settings.md#database) |
| `configuration/#PAPERLESS_DBHOST` | [Database](settings.md#database) |
| `configuration/#PAPERLESS_DBNAME` | [Database](settings.md#database) |
| `configuration/#PAPERLESS_DBPASS` | [Database](settings.md#database) |
| `configuration/#PAPERLESS_DBPORT` | [Database](settings.md#database) |
| `configuration/#PAPERLESS_DBSSLCERT` | [Database](settings.md#database) |
| `configuration/#PAPERLESS_DBSSLKEY` | [Database](settings.md#database) |
| `configuration/#PAPERLESS_DBSSLMODE` | [Database](settings.md#database) |
| `configuration/#PAPERLESS_DBSSLROOTCERT` | [Database](settings.md#database) |
| `configuration/#PAPERLESS_DBUSER` | [Database](settings.md#database) |
| `configuration/#PAPERLESS_DB_OPTIONS` | [Database](settings.md#database) |
| `configuration/#PAPERLESS_DB_POOLSIZE` | [Database](settings.md#database) |
| `configuration/#PAPERLESS_DB_READ_CACHE_ENABLED` | [No effect](settings-without-effect.md) |
| `configuration/#PAPERLESS_DB_TIMEOUT` | [Database](settings.md#database) |
| `configuration/#PAPERLESS_DEBUG` | [Checks at the start](settings.md#checks-at-the-start) |
| `configuration/#PAPERLESS_DISABLE_REGULAR_LOGIN` | [Sign-in](settings.md#sign-in) |
| `configuration/#PAPERLESS_EMAIL_ALLOW_INTERNAL_HOSTS` | [Mail](settings.md#mail) |
| `configuration/#PAPERLESS_EMAIL_CERTIFICATE_LOCATION` | [Mail](settings.md#mail) |
| `configuration/#PAPERLESS_EMAIL_FROM` | [Mail](settings.md#mail) |
| `configuration/#PAPERLESS_EMAIL_GNUPG_HOME` | [Mail](settings.md#mail) |
| `configuration/#PAPERLESS_EMAIL_HOST` | [Mail](settings.md#mail) |
| `configuration/#PAPERLESS_EMAIL_HOST_PASSWORD` | [Mail](settings.md#mail) |
| `configuration/#PAPERLESS_EMAIL_HOST_USER` | [Mail](settings.md#mail) |
| `configuration/#PAPERLESS_EMAIL_PARSE_DEFAULT_LAYOUT` | [Imports](settings.md#imports) |
| `configuration/#PAPERLESS_EMAIL_PORT` | [Mail](settings.md#mail) |
| `configuration/#PAPERLESS_EMAIL_TASK_CRON` | [Regular jobs](settings.md#regular-jobs) |
| `configuration/#PAPERLESS_EMAIL_USE_SSL` | [Mail](settings.md#mail) |
| `configuration/#PAPERLESS_EMAIL_USE_TLS` | [Mail](settings.md#mail) |
| `configuration/#PAPERLESS_EMPTY_TRASH_DELAY` | [Trash](settings.md#trash) |
| `configuration/#PAPERLESS_EMPTY_TRASH_DIR` | [Trash](settings.md#trash) |
| `configuration/#PAPERLESS_EMPTY_TRASH_TASK_CRON` | [Regular jobs](settings.md#regular-jobs) |
| `configuration/#PAPERLESS_ENABLE_COMPRESSION` | [Container](settings.md#container) |
| `configuration/#PAPERLESS_ENABLE_FLOWER` | [No effect](settings-without-effect.md) |
| `configuration/#PAPERLESS_ENABLE_GPG_DECRYPTOR` | [Mail](settings.md#mail) |
| `configuration/#PAPERLESS_ENABLE_HTTP_REMOTE_USER` | [Sign-in](settings.md#sign-in) |
| `configuration/#PAPERLESS_ENABLE_HTTP_REMOTE_USER_API` | [Sign-in](settings.md#sign-in) |
| `configuration/#PAPERLESS_ENABLE_UPDATE_CHECK` | [Application configuration](settings.md#application-configuration) |
| `configuration/#PAPERLESS_FILENAME_DATE_ORDER` | [Imports](settings.md#imports) |
| `configuration/#PAPERLESS_FILENAME_FORMAT` | [File names](settings.md#file-names) |
| `configuration/#PAPERLESS_FILENAME_FORMAT_REMOVE_NONE` | [File names](settings.md#file-names) |
| `configuration/#PAPERLESS_FILENAME_PARSE_TRANSFORMS` | [No effect](settings-without-effect.md) |
| `configuration/#PAPERLESS_FORCE_SCRIPT_NAME` | [Address and proxy](settings.md#address-and-proxy) |
| `configuration/#PAPERLESS_GMAIL_OAUTH_CLIENT_ID` | [Gmail and Outlook](settings.md#gmail-and-outlook) |
| `configuration/#PAPERLESS_GMAIL_OAUTH_CLIENT_SECRET` | [Gmail and Outlook](settings.md#gmail-and-outlook) |
| `configuration/#PAPERLESS_GS_BINARY` | [No effect](settings-without-effect.md) |
| `configuration/#PAPERLESS_HTTP_REMOTE_USER_HEADER_NAME` | [Sign-in](settings.md#sign-in) |
| `configuration/#PAPERLESS_IGNORE_DATES` | [Imports](settings.md#imports) |
| `configuration/#PAPERLESS_INDEX_TASK_CRON` | [No effect](settings-without-effect.md) |
| `configuration/#PAPERLESS_LLM_INDEX_TASK_CRON` | [Regular jobs](settings.md#regular-jobs) |
| `configuration/#PAPERLESS_LOGGING_DIR` | [Folders and logs](settings.md#folders-and-logs) |
| `configuration/#PAPERLESS_LOGOUT_REDIRECT_URL` | [Sign-in](settings.md#sign-in) |
| `configuration/#PAPERLESS_LOGROTATE_MAX_BACKUPS` | [Folders and logs](settings.md#folders-and-logs) |
| `configuration/#PAPERLESS_LOGROTATE_MAX_SIZE` | [Folders and logs](settings.md#folders-and-logs) |
| `configuration/#PAPERLESS_MATCH_REGEX_TIMEOUT_SECONDS` | [Imports](settings.md#imports) |
| `configuration/#PAPERLESS_MAX_IMAGE_PIXELS` | [Imports](settings.md#imports) |
| `configuration/#PAPERLESS_MEDIA_ROOT` | [Folders and logs](settings.md#folders-and-logs) |
| `configuration/#PAPERLESS_MODEL_FILE` | [Imports](settings.md#imports) |
| `configuration/#PAPERLESS_NLTK_DIR` | [No effect](settings-without-effect.md) |
| `configuration/#PAPERLESS_NUMBER_OF_SUGGESTED_DATES` | [Imports](settings.md#imports) |
| `configuration/#PAPERLESS_OAUTH_CALLBACK_BASE_URL` | [Gmail and Outlook](settings.md#gmail-and-outlook) |
| `configuration/#PAPERLESS_OCR_CLEAN` | [Text recognition](settings.md#text-recognition) |
| `configuration/#PAPERLESS_OCR_COLOR_CONVERSION_STRATEGY` | [Text recognition](settings.md#text-recognition) |
| `configuration/#PAPERLESS_OCR_DESKEW` | [Text recognition](settings.md#text-recognition) |
| `configuration/#PAPERLESS_OCR_IMAGE_DPI` | [Text recognition](settings.md#text-recognition) |
| `configuration/#PAPERLESS_OCR_LANGUAGE` | [Text recognition](settings.md#text-recognition) |
| `configuration/#PAPERLESS_OCR_LANGUAGES` | [Container](settings.md#container) |
| `configuration/#PAPERLESS_OCR_MAX_IMAGE_PIXELS` | [Text recognition](settings.md#text-recognition) |
| `configuration/#PAPERLESS_OCR_MODE` | [Text recognition](settings.md#text-recognition) |
| `configuration/#PAPERLESS_OCR_OUTPUT_TYPE` | [Text recognition](settings.md#text-recognition) |
| `configuration/#PAPERLESS_OCR_PAGES` | [Text recognition](settings.md#text-recognition) |
| `configuration/#PAPERLESS_OCR_ROTATE_PAGES` | [Text recognition](settings.md#text-recognition) |
| `configuration/#PAPERLESS_OCR_ROTATE_PAGES_THRESHOLD` | [Text recognition](settings.md#text-recognition) |
| `configuration/#PAPERLESS_OCR_SKIP_ARCHIVE_FILE` | [No effect](settings-without-effect.md) |
| `configuration/#PAPERLESS_OCR_USER_ARGS` | [Text recognition](settings.md#text-recognition) |
| `configuration/#PAPERLESS_OUTLOOK_OAUTH_CLIENT_ID` | [Gmail and Outlook](settings.md#gmail-and-outlook) |
| `configuration/#PAPERLESS_OUTLOOK_OAUTH_CLIENT_SECRET` | [Gmail and Outlook](settings.md#gmail-and-outlook) |
| `configuration/#PAPERLESS_PORT` | [Address and proxy](settings.md#address-and-proxy) |
| `configuration/#PAPERLESS_POST_CONSUME_SCRIPT` | [Import scripts](settings.md#import-scripts) |
| `configuration/#PAPERLESS_PRE_CONSUME_SCRIPT` | [Import scripts](settings.md#import-scripts) |
| `configuration/#PAPERLESS_PROXY_SSL_HEADER` | [Address and proxy](settings.md#address-and-proxy) |
| `configuration/#PAPERLESS_READ_CACHE_REDIS_URL` | [No effect](settings-without-effect.md) |
| `configuration/#PAPERLESS_READ_CACHE_TTL` | [No effect](settings-without-effect.md) |
| `configuration/#PAPERLESS_REDIRECT_LOGIN_TO_SSO` | [OpenID Connect settings](settings.md#openid-connect-settings) |
| `configuration/#PAPERLESS_REDIS` | [No effect](settings-without-effect.md) |
| `configuration/#PAPERLESS_REDIS_PREFIX` | [No effect](settings-without-effect.md) |
| `configuration/#PAPERLESS_REMOTE_OCR_ALLOW_INTERNAL_ENDPOINTS` | [External OCR](settings.md#external-ocr) |
| `configuration/#PAPERLESS_REMOTE_OCR_API_KEY` | [External OCR](settings.md#external-ocr) |
| `configuration/#PAPERLESS_REMOTE_OCR_ENDPOINT` | [External OCR](settings.md#external-ocr) |
| `configuration/#PAPERLESS_REMOTE_OCR_ENGINE` | [External OCR](settings.md#external-ocr) |
| `configuration/#PAPERLESS_REMOTE_OCR_MODE` | [External OCR](settings.md#external-ocr) |
| `configuration/#PAPERLESS_SANITY_TASK_CRON` | [Regular jobs](settings.md#regular-jobs) |
| `configuration/#PAPERLESS_SCRATCH_DIR` | [Folders and logs](settings.md#folders-and-logs) |
| `configuration/#PAPERLESS_SEARCH_LANGUAGE` | [Search](settings.md#search) |
| `configuration/#PAPERLESS_SECRET_KEY` | [Settings](settings.md#settings) |
| `configuration/#PAPERLESS_SESSION_CLEANUP_TASK_CRON` | [Regular jobs](settings.md#regular-jobs) |
| `configuration/#PAPERLESS_SESSION_COOKIE_AGE` | [Sign-in](settings.md#sign-in) |
| `configuration/#PAPERLESS_SHARE_LINK_BUNDLE_CLEANUP_CRON` | [Regular jobs](settings.md#regular-jobs) |
| `configuration/#PAPERLESS_SOCIALACCOUNT_ALLOW_SIGNUPS` | [OpenID Connect settings](settings.md#openid-connect-settings) |
| `configuration/#PAPERLESS_SOCIALACCOUNT_PROVIDERS` | [OpenID Connect settings](settings.md#openid-connect-settings) |
| `configuration/#PAPERLESS_SOCIAL_ACCOUNT_DEFAULT_GROUPS` | [OpenID Connect settings](settings.md#openid-connect-settings) |
| `configuration/#PAPERLESS_SOCIAL_ACCOUNT_MFA_TRUSTED_AMR` | [OpenID Connect settings](settings.md#openid-connect-settings) |
| `configuration/#PAPERLESS_SOCIAL_ACCOUNT_SYNC_GROUPS` | [OpenID Connect settings](settings.md#openid-connect-settings) |
| `configuration/#PAPERLESS_SOCIAL_ACCOUNT_SYNC_GROUPS_CLAIM` | [OpenID Connect settings](settings.md#openid-connect-settings) |
| `configuration/#PAPERLESS_SOCIAL_ACCOUNT_SYNC_STAFF_GROUP` | [OpenID Connect settings](settings.md#openid-connect-settings) |
| `configuration/#PAPERLESS_SOCIAL_ACCOUNT_SYNC_SUPERUSER_GROUP` | [OpenID Connect settings](settings.md#openid-connect-settings) |
| `configuration/#PAPERLESS_SOCIAL_AUTO_SIGNUP` | [OpenID Connect settings](settings.md#openid-connect-settings) |
| `configuration/#PAPERLESS_SRC_DIR` | [No effect](settings-without-effect.md) |
| `configuration/#PAPERLESS_START_TIME_S` | [No effect](settings-without-effect.md) |
| `configuration/#PAPERLESS_STATICDIR` | [No effect](settings-without-effect.md) |
| `configuration/#PAPERLESS_STATIC_URL` | [Address and proxy](settings.md#address-and-proxy) |
| `configuration/#PAPERLESS_SUPERVISORD_WORKING_DIR` | [No effect](settings-without-effect.md) |
| `configuration/#PAPERLESS_TASK_WORKERS` | [Imports](settings.md#imports) |
| `configuration/#PAPERLESS_THREADS_PER_WORKER` | [Imports](settings.md#imports) |
| `configuration/#PAPERLESS_THUMBNAIL_FONT_NAME` | [Imports](settings.md#imports) |
| `configuration/#PAPERLESS_TIKA_ENABLED` | [Imports](settings.md#imports) |
| `configuration/#PAPERLESS_TIKA_ENDPOINT` | [No effect](settings-without-effect.md) |
| `configuration/#PAPERLESS_TIKA_GOTENBERG_ENDPOINT` | [No effect](settings-without-effect.md) |
| `configuration/#PAPERLESS_TIME_ZONE` | [Time zone](settings.md#time-zone) |
| `configuration/#PAPERLESS_TOKEN_THROTTLE_RATE` | [Sign-in](settings.md#sign-in) |
| `configuration/#PAPERLESS_TRAIN_TASK_CRON` | [Regular jobs](settings.md#regular-jobs) |
| `configuration/#PAPERLESS_TRASH_DIR` | [Trash](settings.md#trash) |
| `configuration/#PAPERLESS_TRUSTED_PROXIES` | [Address and proxy](settings.md#address-and-proxy) |
| `configuration/#PAPERLESS_URL` | [Address and proxy](settings.md#address-and-proxy) |
| `configuration/#PAPERLESS_USE_X_FORWARD_HOST` | [Address and proxy](settings.md#address-and-proxy) |
| `configuration/#PAPERLESS_USE_X_FORWARD_PORT` | [Address and proxy](settings.md#address-and-proxy) |
| `configuration/#PAPERLESS_WEBHOOKS_ALLOWED_PORTS` | [Webhooks](settings.md#webhooks) |
| `configuration/#PAPERLESS_WEBHOOKS_ALLOWED_SCHEMES` | [Webhooks](settings.md#webhooks) |
| `configuration/#PAPERLESS_WEBHOOKS_ALLOW_INTERNAL_REQUESTS` | [Webhooks](settings.md#webhooks) |
| `configuration/#PAPERLESS_WEBSERVER_WORKERS` | [No effect](settings-without-effect.md) |
| `configuration/#PAPERLESS_WORKER_TIMEOUT` | [Imports](settings.md#imports) |
| `configuration/#PAPERLESS_WORKFLOW_SCHEDULED_TASK_CRON` | [Regular jobs](settings.md#regular-jobs) |
