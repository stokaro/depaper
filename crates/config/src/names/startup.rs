//! Defaults for settings described in prose. Only use the empty environment
//! and the specific inputs below. Never format a password or a temporary path.
use std::collections::BTreeMap;
use std::fmt::Display;

use depaper_database::{DatabaseSettings, Encryption};

use crate::{Environment, Files, MailLayout, Settings};

type Index = BTreeMap<&'static str, String>;

fn code(value: impl Display) -> String {
    format!("`{value}`")
}

fn load(inputs: &[(&str, &str)]) -> Settings {
    let source = Environment::new(
        inputs
            .iter()
            .map(|&(name, value)| (name.into(), value.into())),
    );
    let result = source.load(Files::None);
    assert!(result.warnings.is_empty());
    result.settings.unwrap()
}

pub(super) fn values() -> Index {
    let s = load(&[]);
    let container = Environment::new([]).container().unwrap();
    let mut index = Index::from([
        (
            "DEPAPER_CONTAINER",
            format!(
                "{} outside the image, `true` in the image",
                code(container.is_container)
            ),
        ),
        (
            "DEPAPER_MAX_CONNECTIONS",
            "half the file limit, up to 4,096".into(),
        ),
        (
            "DEPAPER_MAX_CONNECTIONS_PER_ADDRESS",
            "half the connection limit".into(),
        ),
        ("DEPAPER_MAX_UPLOAD_SIZE", "no upload size limit".into()),
        ("DEPAPER_ENABLE_CONSUME_SCRIPTS", code(s.scripts.enabled)),
        ("DEPAPER_CONSUME_SCRIPT_ENV", "no extra variables".into()),
        ("DEPAPER_AI_LLM_APPROVAL", "no service approved".into()),
        ("DEPAPER_AI_CHAT_APPROVAL", "no pair approved".into()),
        (
            "DEPAPER_AI_WORKFLOW_APPROVAL",
            "no workflows approved".into(),
        ),
        (
            "DEPAPER_AI_EMBEDDING_APPROVAL",
            "no service approved".into(),
        ),
        ("PAPERLESS_AI_LLM_EMBEDDING_BACKEND", "unset".into()),
        (
            "PAPERLESS_AI_LLM_EMBEDDING_MODEL",
            "`text-embedding-3-small` or `embeddinggemma` for Ollama".into(),
        ),
        (
            "PAPERLESS_AI_LLM_EMBEDDING_ENDPOINT",
            "language model address".into(),
        ),
        (
            "PAPERLESS_AI_LLM_EMBEDDING_API_KEY",
            "language model key at the same service".into(),
        ),
        (
            "PAPERLESS_AI_LLM_EMBEDDING_CHUNK_SIZE",
            "`1024` tokens".into(),
        ),
        ("PAPERLESS_AI_ENABLED", code(s.language_model.enabled)),
        ("PAPERLESS_AI_LLM_BACKEND", "unset".into()),
        (
            "PAPERLESS_AI_LLM_MODEL",
            "`gpt-3.5-turbo` or `llama3.1` for Ollama".into(),
        ),
        (
            "PAPERLESS_AI_LLM_ENDPOINT",
            "`https://api.openai.com/v1` or `http://localhost:11434` for Ollama".into(),
        ),
        ("PAPERLESS_AI_LLM_API_KEY", "unset".into()),
        (
            "PAPERLESS_AI_LLM_OUTPUT_LANGUAGE",
            "user interface language, if set".into(),
        ),
        ("PAPERLESS_AI_LLM_REQUEST_TIMEOUT", "`120` seconds".into()),
        ("PAPERLESS_AI_LLM_CONTEXT_SIZE", "`8192` tokens".into()),
        ("PAPERLESS_AI_LLM_EXTRA_PARAMS", "`{}`".into()),
        ("PAPERLESS_PRE_CONSUME_SCRIPT", "unset".into()),
        ("PAPERLESS_POST_CONSUME_SCRIPT", "unset".into()),
        (
            "DEPAPER_PTAH",
            "next to the program, then on the search path".into(),
        ),
        ("DEPAPER_REMOTE_OCR_APPROVAL", "unset".into()),
        ("DEPAPER_WEB_DIR", "`web` next to the program".into()),
        ("DJANGO_SUPERUSER_PASSWORD", "unset".into()),
        ("GRANIAN_HOST", "use `PAPERLESS_BIND_ADDR`".into()),
        ("GRANIAN_PORT", "use `PAPERLESS_PORT`".into()),
        ("PAPERLESS_ADMIN_MAIL", code(&s.administrator.mail_address)),
        ("PAPERLESS_ADMIN_PASSWORD", "unset".into()),
        ("PAPERLESS_ADMIN_USER", "no automatic account".into()),
        ("PAPERLESS_APPS", "empty".into()),
        ("PAPERLESS_APP_LOGO", "no custom logo".into()),
        ("PAPERLESS_APP_TITLE", "no custom title".into()),
        ("PAPERLESS_AUDIT_LOG_ENABLED", code(s.keeps_history)),
        ("PAPERLESS_BIND_ADDR", code(s.listen.address)),
        (
            "PAPERLESS_CONFIGURATION_PATH",
            "try the standard paths in order".into(),
        ),
        ("PAPERLESS_DEBUG", code(s.debug)),
        (
            "PAPERLESS_EMPTY_TRASH_DELAY",
            format!("{} days", code(s.trash_delay)),
        ),
        ("PAPERLESS_ENABLE_COMPRESSION", code(s.compression)),
        ("PAPERLESS_ENABLE_UPDATE_CHECK", "each user decides".into()),
        (
            "PAPERLESS_OCR_LANGUAGES",
            "no additional languages in the container".into(),
        ),
        ("PAPERLESS_PORT", code(s.listen.port)),
        (
            "PAPERLESS_SECRET_KEY",
            "required to start the server".into(),
        ),
        ("PAPERLESS_SOCIALACCOUNT_PROVIDERS", "no providers".into()),
        (
            "PAPERLESS_TIME_ZONE",
            code(s.time_zone.iana_name().unwrap()),
        ),
        ("USERMAP_GID", "`1000` in the image".into()),
        ("USERMAP_UID", "`1000` in the image".into()),
    ]);
    assert!(s.ptah.is_none() && s.web.is_none() && s.secret_key().is_err());
    assert!(container.user.uid.is_none() && container.user.gid.is_none());
    assert!(s.administrator.name.is_none() && s.administrator.password.is_none());
    assert!(s.administrator.password_for_command.is_none());
    assert!(s.connections.most.is_none() && s.connections.most_of_address.is_none());
    assert!(s.import.largest_upload.is_none() && s.update_check.is_none());
    assert!(s.app_title.is_none() && s.app_logo.is_none() && s.sign_in.providers.is_empty());
    folders(&mut index, &s);
    imports(&mut index, &s);
    database(&mut index, &s);
    proxy(&mut index, &s);
    index
}

fn folders(index: &mut Index, s: &Settings) {
    let dirs = &s.directories;
    let inputs = &s.consumption;
    let duplex = load(&[
        ("PAPERLESS_CONSUMER_RECURSIVE", "true"),
        ("PAPERLESS_CONSUMER_ENABLE_COLLATE_DOUBLE_SIDED", "true"),
    ]);
    index.extend([
        (
            "PAPERLESS_CONSUMPTION_DIR",
            code(dirs.consumption.display()),
        ),
        ("PAPERLESS_DATA_DIR", code(dirs.data.display())),
        ("PAPERLESS_MEDIA_ROOT", code(dirs.media.display())),
        (
            "PAPERLESS_LOGGING_DIR",
            "`log` under the data directory".into(),
        ),
        (
            "PAPERLESS_LOGROTATE_MAX_SIZE",
            format!("{} bytes", code(s.log_files.size)),
        ),
        (
            "PAPERLESS_LOGROTATE_MAX_BACKUPS",
            code(s.log_files.older_files),
        ),
        (
            "PAPERLESS_MODEL_FILE",
            "`classification_model.pickle` under data, stored as a `.depaper` folder".into(),
        ),
        (
            "PAPERLESS_SCRATCH_DIR",
            "`paperless` under the system temporary directory".into(),
        ),
        (
            "PAPERLESS_EMPTY_TRASH_DIR",
            "no copy on permanent deletion".into(),
        ),
        (
            "PAPERLESS_TRASH_DIR",
            "use `PAPERLESS_EMPTY_TRASH_DIR`".into(),
        ),
        ("PAPERLESS_CONSUMER_DISABLE", code(!inputs.is_on)),
        ("PAPERLESS_CONSUMER_RECURSIVE", code(inputs.is_recursive)),
        (
            "PAPERLESS_CONSUMER_SUBDIRS_AS_TAGS",
            code(inputs.makes_tags_of_folders),
        ),
        (
            "PAPERLESS_CONSUMER_DELETE_DUPLICATES",
            code(s.import.deletes_duplicates),
        ),
        ("PAPERLESS_CONSUMER_IGNORE_DIRS", "`[]`".into()),
        ("PAPERLESS_CONSUMER_IGNORE_PATTERNS", "`[]`".into()),
        ("PAPERLESS_CONSUMER_POLLING_INTERVAL", "automatic".into()),
        (
            "PAPERLESS_CONSUMER_STABILITY_DELAY",
            format!("{} seconds", code(inputs.delay.as_secs_f64())),
        ),
        (
            "PAPERLESS_CONSUMER_ENABLE_COLLATE_DOUBLE_SIDED",
            code(inputs.two_sided.is_some()),
        ),
        (
            "PAPERLESS_CONSUMER_COLLATE_DOUBLE_SIDED_SUBDIR_NAME",
            code(duplex.consumption.two_sided.unwrap()),
        ),
        (
            "PAPERLESS_CONSUMER_COLLATE_DOUBLE_SIDED_TIFF_SUPPORT",
            code(inputs.two_sided_tiff),
        ),
    ]);
    assert!(dirs.trash.is_none() && dirs.scratch.ends_with("paperless"));
    assert_eq!(s.log_files.folder, dirs.data.join("log"));
    assert_eq!(
        s.automatic.folder,
        dirs.data.join("classification_model.depaper")
    );
    assert!(
        inputs.interval.is_none()
            && inputs.ignored_files.is_empty()
            && inputs.ignored_folders.is_empty()
    );
}

fn imports(index: &mut Index, s: &Settings) {
    index.extend([
        ("PAPERLESS_ADVANCED_FUZZY_SEARCH_THRESHOLD", "off".into()),
        (
            "PAPERLESS_CLASSIFIER_MATCH_THRESHOLD",
            code(s.automatic.limit),
        ),
        ("PAPERLESS_DATE_ORDER", code(s.dates.order)),
        (
            "PAPERLESS_DATE_PARSER_LANGUAGES",
            "OCR languages, or all if none match".into(),
        ),
        (
            "PAPERLESS_FILENAME_DATE_ORDER",
            "skip dates in file names".into(),
        ),
        ("PAPERLESS_IGNORE_DATES", "empty".into()),
        (
            "PAPERLESS_NUMBER_OF_SUGGESTED_DATES",
            code(s.dates.suggested),
        ),
        ("PAPERLESS_EMAIL_PARSE_DEFAULT_LAYOUT", code(1)),
        (
            "PAPERLESS_MATCH_REGEX_TIMEOUT_SECONDS",
            format!("{} seconds", code(s.import.expression_time.as_secs_f64())),
        ),
        ("PAPERLESS_MAX_IMAGE_PIXELS", "100 million".into()),
        ("PAPERLESS_SEARCH_LANGUAGE", "first OCR language".into()),
        ("PAPERLESS_TASK_WORKERS", code(s.task_workers)),
        (
            "PAPERLESS_THREADS_PER_WORKER",
            "available CPUs divided by workers, at least one".into(),
        ),
        (
            "PAPERLESS_THUMBNAIL_FONT_NAME",
            "Liberation Serif at the standard path, then the built-in font".into(),
        ),
        ("PAPERLESS_TIKA_ENABLED", code(s.import.takes_office_files)),
        (
            "PAPERLESS_WORKER_TIMEOUT",
            format!("{} seconds", code(s.import.time.unwrap().as_secs())),
        ),
    ]);
    assert!(s.search_threshold.is_none());
    assert_eq!(
        s.search_language,
        depaper_search::Language::of_text_recognition(&s.ocr.language)
    );
    assert_eq!(
        s.dates.languages,
        depaper_dates::Languages::of_text_recognition(&s.ocr.language)
    );
    assert!(s.dates.order_in_file_names.is_none() && s.dates.ignored.is_empty());
    assert!(
        s.threads_per_worker.is_none()
            && s.thumbnail_font.is_none()
            && s.max_image_pixels.is_none()
    );
    assert_eq!(s.import.mail_layout, MailLayout::HeaderFirst);
    assert_eq!(
        s.import.mail_layout,
        load(&[("PAPERLESS_EMAIL_PARSE_DEFAULT_LAYOUT", "1")])
            .import
            .mail_layout
    );
}

fn database(index: &mut Index, s: &Settings) {
    // Selecting a host alone changes the default engine. These inputs are
    // parsed locally and never open a connection.
    let host = ("PAPERLESS_DBHOST", "db.example");
    let DatabaseSettings::Sqlite { timeout, .. } = &s.database else {
        panic!("Expected SQLite")
    };
    let DatabaseSettings::Postgres(pg) = load(&[host]).database else {
        panic!("Expected PostgreSQL")
    };
    let DatabaseSettings::MariaDb(maria) =
        load(&[host, ("PAPERLESS_DBENGINE", "mariadb")]).database
    else {
        panic!("Expected MariaDB")
    };
    assert_eq!(pg.name, maria.name);
    assert_eq!(pg.user, maria.user);
    assert_eq!(pg.connections.max, maria.connections.max);
    assert_eq!(pg.connect_timeout, maria.connect_timeout);
    for server in [&pg, &maria] {
        assert_eq!(server.encryption, Encryption::Preferred);
        assert!(server.client_certificate.is_none());
    }
    index.extend([
        (
            "PAPERLESS_DBENGINE",
            "SQLite, or PostgreSQL with a host".into(),
        ),
        (
            "PAPERLESS_DBHOST",
            "unset, an empty host can stop startup".into(),
        ),
        ("PAPERLESS_DBNAME", code(pg.name)),
        ("PAPERLESS_DBUSER", code(pg.user)),
        ("PAPERLESS_DBPASS", "built-in password, set your own".into()),
        (
            "PAPERLESS_DBPORT",
            format!("PostgreSQL {}, MariaDB {}", code(pg.port), code(maria.port)),
        ),
        (
            "PAPERLESS_DBSSLMODE",
            "PostgreSQL `prefer`, MariaDB `PREFERRED`".into(),
        ),
        ("PAPERLESS_DBSSLROOTCERT", "no custom authority".into()),
        ("PAPERLESS_DBSSLCERT", "no client certificate".into()),
        ("PAPERLESS_DBSSLKEY", "no client key".into()),
        ("PAPERLESS_DB_OPTIONS", "no overrides".into()),
        ("PAPERLESS_DB_POOLSIZE", code(pg.connections.max)),
        (
            "PAPERLESS_DB_TIMEOUT",
            format!(
                "SQLite {} seconds, servers {} seconds",
                code(timeout.as_secs()),
                code(pg.connect_timeout.as_secs())
            ),
        ),
    ]);
}

fn proxy(index: &mut Index, s: &Settings) {
    let p = &s.proxy;
    index.extend([
        ("PAPERLESS_URL", "empty".into()),
        (
            "PAPERLESS_ALLOWED_HOSTS",
            "any host unless a public URL is set".into(),
        ),
        ("PAPERLESS_TRUSTED_PROXIES", "empty".into()),
        ("PAPERLESS_ALLAUTH_TRUSTED_CLIENT_IP_HEADER", "empty".into()),
        (
            "PAPERLESS_ALLAUTH_TRUSTED_PROXY_COUNT",
            "use the trusted proxy list".into(),
        ),
        ("PAPERLESS_COOKIE_PREFIX", "empty".into()),
        ("PAPERLESS_COOKIE_SECURE", code(p.cookie_secure)),
        ("PAPERLESS_CORS_ALLOWED_HOSTS", "empty".into()),
        ("PAPERLESS_CSRF_TRUSTED_ORIGINS", "empty".into()),
        ("PAPERLESS_FORCE_SCRIPT_NAME", "no path prefix".into()),
        ("PAPERLESS_PROXY_SSL_HEADER", "no header".into()),
        ("PAPERLESS_STATIC_URL", "no custom path".into()),
        ("PAPERLESS_USE_X_FORWARD_HOST", code(p.use_forwarded_host)),
        ("PAPERLESS_USE_X_FORWARD_PORT", code(p.use_forwarded_port)),
    ]);
    assert!(p.url.is_none() && p.allowed_hosts.is_none() && p.trusted_proxies.is_empty());
    assert!(p.trusted_proxy_count.is_none() && p.client_address_header.is_none());
    assert!(p.https_header.is_none() && p.static_url.is_none());
    assert_eq!(p.base_path, crate::BasePath::default());
    assert!(p.cors_allowed_origins.is_empty() && p.csrf_trusted_origins.is_empty());
    assert!(p.cookie_prefix.is_empty());
}
