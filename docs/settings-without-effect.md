# Settings without an effect

These names are recognized by Depaper. A configured value can still be checked on startup. See [messages at the start](settings.md#messages-at-the-start) for the warnings and [migration](migration.md#settings-and-differences) for changes you may need to make.

| Setting | Reason |
| --- | --- |
| `GRANIAN_WORKERS` | Depaper serves requests in one process with a thread for each processor. |
| `PAPERLESS_AI_ENABLED` | Planned in [#209](https://github.com/stokaro/depaper/issues/209). |
| `PAPERLESS_AI_LLM_ALLOW_INTERNAL_ENDPOINTS` | Planned in [#209](https://github.com/stokaro/depaper/issues/209). |
| `PAPERLESS_AI_LLM_API_KEY` | Planned in [#209](https://github.com/stokaro/depaper/issues/209). |
| `PAPERLESS_AI_LLM_BACKEND` | Planned in [#209](https://github.com/stokaro/depaper/issues/209). |
| `PAPERLESS_AI_LLM_CONTEXT_SIZE` | Planned in [#209](https://github.com/stokaro/depaper/issues/209). |
| `PAPERLESS_AI_LLM_EMBEDDING_API_KEY` | Planned in [#209](https://github.com/stokaro/depaper/issues/209). |
| `PAPERLESS_AI_LLM_EMBEDDING_BACKEND` | Planned in [#209](https://github.com/stokaro/depaper/issues/209). |
| `PAPERLESS_AI_LLM_EMBEDDING_CHUNK_SIZE` | Planned in [#211](https://github.com/stokaro/depaper/issues/211). |
| `PAPERLESS_AI_LLM_EMBEDDING_ENDPOINT` | Planned in [#209](https://github.com/stokaro/depaper/issues/209). |
| `PAPERLESS_AI_LLM_EMBEDDING_MODEL` | Planned in [#209](https://github.com/stokaro/depaper/issues/209). |
| `PAPERLESS_AI_LLM_ENDPOINT` | Planned in [#209](https://github.com/stokaro/depaper/issues/209). |
| `PAPERLESS_AI_LLM_EXTRA_PARAMS` | Planned in [#209](https://github.com/stokaro/depaper/issues/209). |
| `PAPERLESS_AI_LLM_MODEL` | Planned in [#209](https://github.com/stokaro/depaper/issues/209). |
| `PAPERLESS_AI_LLM_OUTPUT_LANGUAGE` | Planned in [#209](https://github.com/stokaro/depaper/issues/209). |
| `PAPERLESS_AI_LLM_REQUEST_TIMEOUT` | Planned in [#209](https://github.com/stokaro/depaper/issues/209). |
| `PAPERLESS_APPS` | Planned in [#77](https://github.com/stokaro/depaper/issues/77). |
| `PAPERLESS_AUTO_LOGIN_USERNAME` | Planned in [#185](https://github.com/stokaro/depaper/issues/185). |
| `PAPERLESS_CACHE_BACKEND` | Depaper runs without a message broker. |
| `PAPERLESS_CHANNELS_BACKEND` | Depaper runs without a message broker. |
| `PAPERLESS_CONSUMER_ASN_BARCODE_PREFIX` | Planned in [#194](https://github.com/stokaro/depaper/issues/194). |
| `PAPERLESS_CONSUMER_BARCODE_DPI` | Planned in [#193](https://github.com/stokaro/depaper/issues/193). |
| `PAPERLESS_CONSUMER_BARCODE_MAX_PAGES` | Planned in [#193](https://github.com/stokaro/depaper/issues/193). |
| `PAPERLESS_CONSUMER_BARCODE_RETAIN_SPLIT_PAGES` | Planned in [#193](https://github.com/stokaro/depaper/issues/193). |
| `PAPERLESS_CONSUMER_BARCODE_STRING` | Planned in [#193](https://github.com/stokaro/depaper/issues/193). |
| `PAPERLESS_CONSUMER_BARCODE_TIFF_SUPPORT` | Planned in [#193](https://github.com/stokaro/depaper/issues/193). |
| `PAPERLESS_CONSUMER_BARCODE_UPSCALE` | Planned in [#193](https://github.com/stokaro/depaper/issues/193). |
| `PAPERLESS_CONSUMER_COLLATE_DOUBLE_SIDED_SUBDIR_NAME` | Planned in [#197](https://github.com/stokaro/depaper/issues/197). |
| `PAPERLESS_CONSUMER_COLLATE_DOUBLE_SIDED_TIFF_SUPPORT` | Planned in [#197](https://github.com/stokaro/depaper/issues/197). |
| `PAPERLESS_CONSUMER_ENABLE_ASN_BARCODE` | Planned in [#194](https://github.com/stokaro/depaper/issues/194). |
| `PAPERLESS_CONSUMER_ENABLE_BARCODES` | Planned in [#193](https://github.com/stokaro/depaper/issues/193). |
| `PAPERLESS_CONSUMER_ENABLE_COLLATE_DOUBLE_SIDED` | Planned in [#197](https://github.com/stokaro/depaper/issues/197). |
| `PAPERLESS_CONSUMER_ENABLE_TAG_BARCODE` | Planned in [#195](https://github.com/stokaro/depaper/issues/195). |
| `PAPERLESS_CONSUMER_STORE_BARCODE_VALUES` | Planned in [#196](https://github.com/stokaro/depaper/issues/196). |
| `PAPERLESS_CONSUMER_TAG_BARCODE_MAPPING` | Planned in [#195](https://github.com/stokaro/depaper/issues/195). |
| `PAPERLESS_CONSUMER_TAG_BARCODE_SPLIT` | Planned in [#195](https://github.com/stokaro/depaper/issues/195). |
| `PAPERLESS_CONVERT_BINARY` | Depaper reads pictures with its own image libraries. |
| `PAPERLESS_CONVERT_MEMORY_LIMIT` | The document worker has its own memory limit. |
| `PAPERLESS_CONVERT_TMPDIR` | The document worker creates a private directory for each job. |
| `PAPERLESS_DB_READ_CACHE_ENABLED` | Planned in [#222](https://github.com/stokaro/depaper/issues/222). |
| `PAPERLESS_EMAIL_GNUPG_HOME` | Planned in [#224](https://github.com/stokaro/depaper/issues/224). |
| `PAPERLESS_ENABLE_COMPRESSION` | Planned in [#182](https://github.com/stokaro/depaper/issues/182). |
| `PAPERLESS_ENABLE_FLOWER` | Planned in [#223](https://github.com/stokaro/depaper/issues/223). |
| `PAPERLESS_ENABLE_GPG_DECRYPTOR` | Planned in [#224](https://github.com/stokaro/depaper/issues/224). |
| `PAPERLESS_ENABLE_HTTP_REMOTE_USER` | Planned in [#185](https://github.com/stokaro/depaper/issues/185). |
| `PAPERLESS_ENABLE_HTTP_REMOTE_USER_API` | Planned in [#185](https://github.com/stokaro/depaper/issues/185). |
| `PAPERLESS_FILENAME_PARSE_TRANSFORMS` | Depaper reads the input file name without applying these transformations. |
| `PAPERLESS_GMAIL_OAUTH_CLIENT_ID` | Planned in [#205](https://github.com/stokaro/depaper/issues/205). |
| `PAPERLESS_GMAIL_OAUTH_CLIENT_SECRET` | Planned in [#205](https://github.com/stokaro/depaper/issues/205). |
| `PAPERLESS_GS_BINARY` | Depaper processes PDF files with PDFium and qpdf. |
| `PAPERLESS_HTTP_REMOTE_USER_HEADER_NAME` | Planned in [#185](https://github.com/stokaro/depaper/issues/185). |
| `PAPERLESS_INDEX_TASK_CRON` | Depaper updates its search index as documents change. |
| `PAPERLESS_LLM_INDEX_TASK_CRON` | Planned in [#211](https://github.com/stokaro/depaper/issues/211). |
| `PAPERLESS_NLTK_DIR` | Depaper processes text without NLTK data files. |
| `PAPERLESS_OAUTH_CALLBACK_BASE_URL` | Planned in [#205](https://github.com/stokaro/depaper/issues/205). |
| `PAPERLESS_OCR_SKIP_ARCHIVE_FILE` | `PAPERLESS_ARCHIVE_FILE_GENERATION` replaces it. |
| `PAPERLESS_OUTLOOK_OAUTH_CLIENT_ID` | Planned in [#205](https://github.com/stokaro/depaper/issues/205). |
| `PAPERLESS_OUTLOOK_OAUTH_CLIENT_SECRET` | Planned in [#205](https://github.com/stokaro/depaper/issues/205). |
| `PAPERLESS_POST_CONSUME_SCRIPT` | Planned in [#198](https://github.com/stokaro/depaper/issues/198). |
| `PAPERLESS_PRE_CONSUME_SCRIPT` | Planned in [#198](https://github.com/stokaro/depaper/issues/198). |
| `PAPERLESS_READ_CACHE_REDIS_URL` | Planned in [#222](https://github.com/stokaro/depaper/issues/222). |
| `PAPERLESS_READ_CACHE_TTL` | Planned in [#222](https://github.com/stokaro/depaper/issues/222). |
| `PAPERLESS_REDIRECT_LOGIN_TO_SSO` | Planned in [#77](https://github.com/stokaro/depaper/issues/77). |
| `PAPERLESS_REDIS` | Depaper runs without a message broker. |
| `PAPERLESS_REDIS_PREFIX` | Depaper runs without a message broker. |
| `PAPERLESS_REMOTE_OCR_ALLOW_INTERNAL_ENDPOINTS` | Planned in [#200](https://github.com/stokaro/depaper/issues/200). |
| `PAPERLESS_REMOTE_OCR_API_KEY` | Planned in [#200](https://github.com/stokaro/depaper/issues/200). |
| `PAPERLESS_REMOTE_OCR_ENDPOINT` | Planned in [#200](https://github.com/stokaro/depaper/issues/200). |
| `PAPERLESS_REMOTE_OCR_ENGINE` | Planned in [#200](https://github.com/stokaro/depaper/issues/200). |
| `PAPERLESS_REMOTE_OCR_MODE` | Planned in [#200](https://github.com/stokaro/depaper/issues/200). |
| `PAPERLESS_SANITY_TASK_CRON` | Planned in [#146](https://github.com/stokaro/depaper/issues/146). |
| `PAPERLESS_SHARE_LINK_BUNDLE_CLEANUP_CRON` | Planned in [#188](https://github.com/stokaro/depaper/issues/188). |
| `PAPERLESS_SOCIALACCOUNT_ALLOW_SIGNUPS` | Planned in [#77](https://github.com/stokaro/depaper/issues/77). |
| `PAPERLESS_SOCIALACCOUNT_PROVIDERS` | Planned in [#77](https://github.com/stokaro/depaper/issues/77). |
| `PAPERLESS_SOCIAL_ACCOUNT_DEFAULT_GROUPS` | Planned in [#77](https://github.com/stokaro/depaper/issues/77). |
| `PAPERLESS_SOCIAL_ACCOUNT_MFA_TRUSTED_AMR` | Planned in [#77](https://github.com/stokaro/depaper/issues/77). |
| `PAPERLESS_SOCIAL_ACCOUNT_SYNC_GROUPS` | Planned in [#77](https://github.com/stokaro/depaper/issues/77). |
| `PAPERLESS_SOCIAL_ACCOUNT_SYNC_GROUPS_CLAIM` | Planned in [#77](https://github.com/stokaro/depaper/issues/77). |
| `PAPERLESS_SOCIAL_ACCOUNT_SYNC_STAFF_GROUP` | Planned in [#77](https://github.com/stokaro/depaper/issues/77). |
| `PAPERLESS_SOCIAL_ACCOUNT_SYNC_SUPERUSER_GROUP` | Planned in [#77](https://github.com/stokaro/depaper/issues/77). |
| `PAPERLESS_SOCIAL_AUTO_SIGNUP` | Planned in [#77](https://github.com/stokaro/depaper/issues/77). |
| `PAPERLESS_SRC_DIR` | The compiled server runs without a directory of source files. |
| `PAPERLESS_START_TIME_S` | Depaper starts without a timestamp from the launcher. |
| `PAPERLESS_STATICDIR` | Use `DEPAPER_WEB_DIR` for the built web interface. |
| `PAPERLESS_SUPERVISORD_WORKING_DIR` | The image starts Depaper without Supervisord. |
| `PAPERLESS_TASK_WORKERS` | Planned in [#182](https://github.com/stokaro/depaper/issues/182). |
| `PAPERLESS_TIKA_ENDPOINT` | Depaper reads office files itself. |
| `PAPERLESS_TIKA_GOTENBERG_ENDPOINT` | Depaper reads office files itself. |
| `PAPERLESS_WEBHOOKS_ALLOWED_PORTS` | Planned in [#131](https://github.com/stokaro/depaper/issues/131). |
| `PAPERLESS_WEBHOOKS_ALLOWED_SCHEMES` | Planned in [#131](https://github.com/stokaro/depaper/issues/131). |
| `PAPERLESS_WEBHOOKS_ALLOW_INTERNAL_REQUESTS` | Planned in [#131](https://github.com/stokaro/depaper/issues/131). |
| `PAPERLESS_WEBSERVER_WORKERS` | Depaper serves requests in one process with a thread for each processor. |
| `PAPERLESS_WORKFLOW_SCHEDULED_TASK_CRON` | Planned in [#206](https://github.com/stokaro/depaper/issues/206). |
