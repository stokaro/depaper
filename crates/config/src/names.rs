//! Every setting that Depaper knows.
//!
//! A new setting, or a setting that gets its effect, needs these checks:
//!
//! 1. Here: write `used` in place of `planned`, without the issue number and
//!    without `.checked` or `.one_of`.
//! 2. In `Settings`: a field with the type and the default, and in
//!    `Settings::read` the line that reads it. Many fields exist already.
//!    `database.rs` does the same for the database.
//! 3. In `docs/settings-without-effect.md`: keep the catalog in step with
//!    this list. Remove a row when the setting takes effect.
//! 4. Explain the active setting in `docs/settings.md` with its name in backticks.
//!    Run `DEPAPER_UPDATE_SETTINGS=1 cargo test -p depaper-config --lib the_active_settings`.
//!
//! The tests of this crate fail when one of the two is missing.

use crate::Schedule;
use crate::value::{JsonObject, Refusal, Value, unknown_choice};

pub(crate) struct Setting {
    pub name: &'static str,
    pub state: State,
    pub check: Check,
    /// Whether an empty value means that the setting is not set.
    pub accepts_empty: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    /// Depaper does what the setting says.
    Used,
    /// Depaper has no function for the setting yet. A warning says so when a
    /// user has set it. The number is the issue that will use it.
    Planned(#[allow(dead_code, reason = "it is for the reader of this file")] u16),
    /// The setting never has an effect, because Depaper has no such part.
    NotNeeded,
    /// The same. The setting is about the message broker, which is a service of
    /// its own, so the log says more about it.
    OfBroker,
    /// The same for the two services that converted office files.
    OfConverter,
    /// Settings for the optional database read cache of an old installation.
    OfReadCache,
    /// The setting never has an effect, and this text tells what to do.
    Replaced(&'static str),
}

/// How a value is checked that `Settings` has no field for. A wrong value
/// stops the start already now, as it will when the setting has its effect.
pub(crate) enum Check {
    None,
    Type(fn(&str) -> Result<(), Refusal>),
    OneOf(&'static [&'static str]),
}

impl Setting {
    const fn new(name: &'static str, state: State) -> Self {
        Self {
            name,
            state,
            check: Check::None,
            accepts_empty: false,
        }
    }

    const fn checked<T: Value>(mut self) -> Self {
        self.check = Check::Type(|text| T::parse(text).map(drop));
        self.accepts_empty = T::EMPTY_IS_UNSET;
        self
    }

    const fn one_of(mut self, values: &'static [&'static str]) -> Self {
        self.check = Check::OneOf(values);
        self
    }

    /// For a number that can be empty, because the reference starts with it.
    const fn or_empty(mut self) -> Self {
        self.accepts_empty = true;
        self
    }

    pub fn check(&self, text: &str) -> Result<(), Refusal> {
        match self.check {
            _ if self.accepts_empty && text.is_empty() => Ok(()),
            Check::None => Ok(()),
            Check::Type(check) => check(text),
            Check::OneOf(values) if values.contains(&text) => Ok(()),
            Check::OneOf(values) => Err(unknown_choice(values)),
        }
    }
}

/// Validate existing configurations even though Depaper has no read cache.
struct ReadCacheTtl;

impl Value for ReadCacheTtl {
    fn parse(text: &str) -> Result<Self, Refusal> {
        match i64::parse(text)? {
            1..=31_536_000 => Ok(Self),
            _ => Refusal::expected("a number of seconds from 1 to 31536000"),
        }
    }
}

struct PositiveInteger;

impl Value for PositiveInteger {
    fn parse(text: &str) -> Result<Self, Refusal> {
        match i64::parse(text)? {
            1.. => Ok(Self),
            _ => Refusal::expected("a whole number of at least 1"),
        }
    }
}

const fn used(name: &'static str) -> Setting {
    Setting::new(name, State::Used)
}

const fn planned(name: &'static str, issue: u16) -> Setting {
    Setting::new(name, State::Planned(issue))
}

const fn not_needed(name: &'static str) -> Setting {
    Setting::new(name, State::NotNeeded)
}

const fn of_broker(name: &'static str) -> Setting {
    Setting::new(name, State::OfBroker)
}

const fn of_converter(name: &'static str) -> Setting {
    Setting::new(name, State::OfConverter)
}

const fn replaced(name: &'static str, advice: &'static str) -> Setting {
    Setting::new(name, State::Replaced(advice))
}

pub(crate) fn find(name: &str) -> Option<&'static Setting> {
    SETTINGS.iter().find(|setting| setting.name == name)
}

/// Whether Kubernetes made this variable for a service with the name
/// `paperless`. It is no setting, and so it is no spelling mistake either.
pub(crate) fn is_from_kubernetes(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("PAPERLESS_") else {
        return false;
    };
    let is_port = |rest: &str| rest.starts_with(|first: char| first.is_ascii_digit());
    rest == "SERVICE_HOST"
        || rest.starts_with("SERVICE_PORT")
        || rest.strip_prefix("PORT_").is_some_and(is_port)
}

pub(crate) static SETTINGS: &[Setting] = &[
    // Start
    used("DEPAPER_CONTAINER"),
    used("DEPAPER_MAX_CONNECTIONS"),
    used("DEPAPER_MAX_CONNECTIONS_PER_ADDRESS"),
    used("DEPAPER_MAX_UPLOAD_SIZE"),
    used("DEPAPER_PTAH"),
    used("DEPAPER_REMOTE_OCR_APPROVAL"),
    used("DEPAPER_WEB_DIR"),
    used("PAPERLESS_CONFIGURATION_PATH"),
    used("PAPERLESS_DEBUG"),
    used("PAPERLESS_SECRET_KEY"),
    used("PAPERLESS_TIME_ZONE"),
    // Web server and container
    used("PAPERLESS_BIND_ADDR"),
    used("GRANIAN_HOST"),
    used("PAPERLESS_PORT"),
    used("GRANIAN_PORT"),
    // One process answers all requests, with a thread for each processor.
    not_needed("PAPERLESS_WEBSERVER_WORKERS")
        .checked::<i64>()
        .or_empty(),
    not_needed("GRANIAN_WORKERS").checked::<i64>().or_empty(),
    used("USERMAP_UID"),
    used("USERMAP_GID"),
    used("PAPERLESS_ENABLE_COMPRESSION"),
    not_needed("PAPERLESS_SRC_DIR"),
    not_needed("PAPERLESS_START_TIME_S"),
    not_needed("PAPERLESS_SUPERVISORD_WORKING_DIR"),
    // Database
    used("PAPERLESS_DBENGINE"),
    used("PAPERLESS_DBHOST"),
    used("PAPERLESS_DBPORT"),
    used("PAPERLESS_DBNAME"),
    used("PAPERLESS_DBUSER"),
    used("PAPERLESS_DBPASS"),
    used("PAPERLESS_DB_OPTIONS"),
    used("PAPERLESS_DB_TIMEOUT"),
    used("PAPERLESS_DB_POOLSIZE"),
    used("PAPERLESS_DBSSLMODE"),
    used("PAPERLESS_DBSSLROOTCERT"),
    used("PAPERLESS_DBSSLCERT"),
    used("PAPERLESS_DBSSLKEY"),
    Setting::new("PAPERLESS_DB_READ_CACHE_ENABLED", State::OfReadCache).checked::<bool>(),
    Setting::new("PAPERLESS_READ_CACHE_TTL", State::OfReadCache).checked::<ReadCacheTtl>(),
    Setting::new("PAPERLESS_READ_CACHE_REDIS_URL", State::OfReadCache),
    // Message broker
    of_broker("PAPERLESS_REDIS"),
    of_broker("PAPERLESS_REDIS_PREFIX"),
    of_broker("PAPERLESS_CHANNELS_BACKEND"),
    of_broker("PAPERLESS_CACHE_BACKEND"),
    // Folders and files
    used("PAPERLESS_DATA_DIR"),
    used("PAPERLESS_MEDIA_ROOT"),
    used("PAPERLESS_CONSUMPTION_DIR"),
    used("PAPERLESS_SCRATCH_DIR"),
    not_needed("PAPERLESS_STATICDIR"),
    used("PAPERLESS_MODEL_FILE"),
    used("PAPERLESS_EMPTY_TRASH_DIR"),
    used("PAPERLESS_TRASH_DIR"),
    used("PAPERLESS_FILENAME_FORMAT"),
    used("PAPERLESS_FILENAME_FORMAT_REMOVE_NONE"),
    not_needed("PAPERLESS_NLTK_DIR"),
    // Log
    used("PAPERLESS_LOGGING_DIR"),
    used("PAPERLESS_LOGROTATE_MAX_SIZE"),
    used("PAPERLESS_LOGROTATE_MAX_BACKUPS"),
    // Address, proxy and cookies
    used("PAPERLESS_URL"),
    used("PAPERLESS_ALLOWED_HOSTS"),
    used("PAPERLESS_CSRF_TRUSTED_ORIGINS"),
    used("PAPERLESS_CORS_ALLOWED_HOSTS"),
    used("PAPERLESS_TRUSTED_PROXIES"),
    used("PAPERLESS_ALLAUTH_TRUSTED_PROXY_COUNT"),
    used("PAPERLESS_ALLAUTH_TRUSTED_CLIENT_IP_HEADER"),
    used("PAPERLESS_USE_X_FORWARD_HOST"),
    used("PAPERLESS_USE_X_FORWARD_PORT"),
    used("PAPERLESS_PROXY_SSL_HEADER"),
    used("PAPERLESS_FORCE_SCRIPT_NAME"),
    used("PAPERLESS_STATIC_URL"),
    used("PAPERLESS_COOKIE_PREFIX"),
    used("PAPERLESS_COOKIE_SECURE"),
    // Sign-in
    used("PAPERLESS_TOKEN_THROTTLE_RATE"),
    used("PAPERLESS_ACCOUNT_SESSION_REMEMBER"),
    used("PAPERLESS_SESSION_COOKIE_AGE"),
    used("PAPERLESS_SESSION_CLEANUP_TASK_CRON"),
    used("PAPERLESS_LOGOUT_REDIRECT_URL"),
    used("PAPERLESS_DISABLE_REGULAR_LOGIN"),
    used("PAPERLESS_REDIRECT_LOGIN_TO_SSO"),
    used("PAPERLESS_AUTO_LOGIN_USERNAME"),
    used("PAPERLESS_ENABLE_HTTP_REMOTE_USER"),
    used("PAPERLESS_ENABLE_HTTP_REMOTE_USER_API"),
    used("PAPERLESS_HTTP_REMOTE_USER_HEADER_NAME"),
    // Accounts
    used("PAPERLESS_ADMIN_USER"),
    used("PAPERLESS_ADMIN_MAIL"),
    used("PAPERLESS_ADMIN_PASSWORD"),
    used("DJANGO_SUPERUSER_PASSWORD"),
    used("PAPERLESS_ACCOUNT_ALLOW_SIGNUPS"),
    used("PAPERLESS_ACCOUNT_DEFAULT_GROUPS"),
    used("PAPERLESS_ACCOUNT_DEFAULT_HTTP_PROTOCOL"),
    used("PAPERLESS_ACCOUNT_EMAIL_UNKNOWN_ACCOUNTS"),
    used("PAPERLESS_ACCOUNT_EMAIL_VERIFICATION"),
    used("PAPERLESS_APPS"),
    used("PAPERLESS_SOCIALACCOUNT_PROVIDERS"),
    used("PAPERLESS_SOCIALACCOUNT_ALLOW_SIGNUPS"),
    used("PAPERLESS_SOCIAL_AUTO_SIGNUP"),
    used("PAPERLESS_SOCIAL_ACCOUNT_DEFAULT_GROUPS"),
    used("PAPERLESS_SOCIAL_ACCOUNT_MFA_TRUSTED_AMR"),
    used("PAPERLESS_SOCIAL_ACCOUNT_SYNC_GROUPS"),
    used("PAPERLESS_SOCIAL_ACCOUNT_SYNC_GROUPS_CLAIM"),
    used("PAPERLESS_SOCIAL_ACCOUNT_SYNC_STAFF_GROUP"),
    used("PAPERLESS_SOCIAL_ACCOUNT_SYNC_SUPERUSER_GROUP"),
    // Interface
    used("PAPERLESS_APP_TITLE"),
    used("PAPERLESS_APP_LOGO"),
    used("PAPERLESS_ENABLE_UPDATE_CHECK"),
    replaced(
        "PAPERLESS_ENABLE_FLOWER",
        "use the tasks page or /api/tasks/ to see running and finished tasks",
    ),
    // Background work
    used("PAPERLESS_TASK_WORKERS"),
    used("PAPERLESS_THREADS_PER_WORKER"),
    used("PAPERLESS_WORKER_TIMEOUT"),
    used("PAPERLESS_EMAIL_TASK_CRON"),
    used("PAPERLESS_TRAIN_TASK_CRON"),
    used("PAPERLESS_WORKFLOW_SCHEDULED_TASK_CRON"),
    used("PAPERLESS_SANITY_TASK_CRON"),
    used("PAPERLESS_EMPTY_TRASH_TASK_CRON"),
    used("PAPERLESS_SHARE_LINK_BUNDLE_CLEANUP_CRON"),
    planned("PAPERLESS_LLM_INDEX_TASK_CRON", 211).checked::<Schedule>(),
    // The search index of Depaper needs no regular care.
    not_needed("PAPERLESS_INDEX_TASK_CRON"),
    // OCR and archive files
    used("PAPERLESS_OCR_MODE"),
    used("PAPERLESS_OCR_LANGUAGE"),
    used("PAPERLESS_OCR_LANGUAGES"),
    used("PAPERLESS_ARCHIVE_FILE_GENERATION"),
    used("PAPERLESS_OCR_OUTPUT_TYPE"),
    used("PAPERLESS_OCR_COLOR_CONVERSION_STRATEGY"),
    used("PAPERLESS_OCR_IMAGE_DPI"),
    used("PAPERLESS_OCR_MAX_IMAGE_PIXELS"),
    used("PAPERLESS_MAX_IMAGE_PIXELS"),
    used("PAPERLESS_OCR_PAGES"),
    used("PAPERLESS_OCR_CLEAN"),
    used("PAPERLESS_OCR_DESKEW"),
    used("PAPERLESS_OCR_ROTATE_PAGES"),
    used("PAPERLESS_OCR_ROTATE_PAGES_THRESHOLD"),
    used("PAPERLESS_OCR_USER_ARGS"),
    replaced(
        "PAPERLESS_OCR_SKIP_ARCHIVE_FILE",
        "PAPERLESS_ARCHIVE_FILE_GENERATION replaces it",
    ),
    used("PAPERLESS_THUMBNAIL_FONT_NAME"),
    used("PAPERLESS_REMOTE_OCR_ENGINE"),
    used("PAPERLESS_REMOTE_OCR_API_KEY"),
    used("PAPERLESS_REMOTE_OCR_ENDPOINT"),
    used("PAPERLESS_REMOTE_OCR_MODE"),
    used("PAPERLESS_REMOTE_OCR_ALLOW_INTERNAL_ENDPOINTS"),
    used("PAPERLESS_TIKA_ENABLED"),
    of_converter("PAPERLESS_TIKA_ENDPOINT"),
    of_converter("PAPERLESS_TIKA_GOTENBERG_ENDPOINT"),
    not_needed("PAPERLESS_GS_BINARY"),
    not_needed("PAPERLESS_CONVERT_BINARY"),
    not_needed("PAPERLESS_CONVERT_MEMORY_LIMIT"),
    not_needed("PAPERLESS_CONVERT_TMPDIR"),
    // Import
    used("PAPERLESS_CONSUMER_DISABLE"),
    used("PAPERLESS_CONSUMER_POLLING_INTERVAL"),
    used("PAPERLESS_CONSUMER_STABILITY_DELAY"),
    used("PAPERLESS_CONSUMER_RECURSIVE"),
    used("PAPERLESS_CONSUMER_SUBDIRS_AS_TAGS"),
    used("PAPERLESS_CONSUMER_IGNORE_PATTERNS"),
    used("PAPERLESS_CONSUMER_IGNORE_DIRS"),
    used("PAPERLESS_CONSUMER_DELETE_DUPLICATES"),
    used("PAPERLESS_CONSUMER_ENABLE_BARCODES"),
    used("PAPERLESS_CONSUMER_BARCODE_TIFF_SUPPORT"),
    used("PAPERLESS_CONSUMER_BARCODE_STRING"),
    used("PAPERLESS_CONSUMER_BARCODE_RETAIN_SPLIT_PAGES"),
    used("PAPERLESS_CONSUMER_BARCODE_DPI"),
    used("PAPERLESS_CONSUMER_BARCODE_UPSCALE"),
    used("PAPERLESS_CONSUMER_BARCODE_MAX_PAGES"),
    used("PAPERLESS_CONSUMER_ENABLE_ASN_BARCODE"),
    used("PAPERLESS_CONSUMER_ASN_BARCODE_PREFIX"),
    used("PAPERLESS_CONSUMER_ENABLE_TAG_BARCODE"),
    used("PAPERLESS_CONSUMER_TAG_BARCODE_MAPPING"),
    used("PAPERLESS_CONSUMER_TAG_BARCODE_SPLIT"),
    used("PAPERLESS_CONSUMER_STORE_BARCODE_VALUES"),
    used("PAPERLESS_CONSUMER_ENABLE_COLLATE_DOUBLE_SIDED"),
    used("PAPERLESS_CONSUMER_COLLATE_DOUBLE_SIDED_SUBDIR_NAME"),
    used("PAPERLESS_CONSUMER_COLLATE_DOUBLE_SIDED_TIFF_SUPPORT"),
    used("DEPAPER_ENABLE_CONSUME_SCRIPTS"),
    used("DEPAPER_CONSUME_SCRIPT_ENV"),
    used("PAPERLESS_PRE_CONSUME_SCRIPT"),
    used("PAPERLESS_POST_CONSUME_SCRIPT"),
    // Dates and matching
    used("PAPERLESS_DATE_ORDER"),
    used("PAPERLESS_FILENAME_DATE_ORDER"),
    used("PAPERLESS_DATE_PARSER_LANGUAGES"),
    used("PAPERLESS_IGNORE_DATES"),
    used("PAPERLESS_NUMBER_OF_SUGGESTED_DATES"),
    used("PAPERLESS_MATCH_REGEX_TIMEOUT_SECONDS"),
    used("PAPERLESS_CLASSIFIER_MATCH_THRESHOLD"),
    not_needed("PAPERLESS_FILENAME_PARSE_TRANSFORMS"),
    // Search
    used("PAPERLESS_SEARCH_LANGUAGE"),
    used("PAPERLESS_ADVANCED_FUZZY_SEARCH_THRESHOLD"),
    // Trash and history
    used("PAPERLESS_EMPTY_TRASH_DELAY"),
    used("PAPERLESS_AUDIT_LOG_ENABLED"),
    // Mail
    used("PAPERLESS_EMAIL_HOST"),
    used("PAPERLESS_EMAIL_PORT"),
    used("PAPERLESS_EMAIL_HOST_USER"),
    used("PAPERLESS_EMAIL_HOST_PASSWORD"),
    used("PAPERLESS_EMAIL_FROM"),
    used("PAPERLESS_EMAIL_USE_TLS"),
    used("PAPERLESS_EMAIL_USE_SSL"),
    used("PAPERLESS_EMAIL_CERTIFICATE_LOCATION"),
    used("PAPERLESS_EMAIL_ALLOW_INTERNAL_HOSTS"),
    used("PAPERLESS_EMAIL_PARSE_DEFAULT_LAYOUT"),
    planned("PAPERLESS_ENABLE_GPG_DECRYPTOR", 224).checked::<bool>(),
    planned("PAPERLESS_EMAIL_GNUPG_HOME", 224),
    used("PAPERLESS_OAUTH_CALLBACK_BASE_URL"),
    used("PAPERLESS_GMAIL_OAUTH_CLIENT_ID"),
    used("PAPERLESS_GMAIL_OAUTH_CLIENT_SECRET"),
    used("PAPERLESS_OUTLOOK_OAUTH_CLIENT_ID"),
    used("PAPERLESS_OUTLOOK_OAUTH_CLIENT_SECRET"),
    // Webhooks
    used("PAPERLESS_WEBHOOKS_ALLOWED_SCHEMES"),
    used("PAPERLESS_WEBHOOKS_ALLOWED_PORTS"),
    used("PAPERLESS_WEBHOOKS_ALLOW_INTERNAL_REQUESTS"),
    // Language models
    planned("PAPERLESS_AI_ENABLED", 209).checked::<bool>(),
    planned("PAPERLESS_AI_LLM_BACKEND", 209).one_of(&["openai-like", "ollama"]),
    planned("PAPERLESS_AI_LLM_MODEL", 209),
    planned("PAPERLESS_AI_LLM_API_KEY", 209),
    planned("PAPERLESS_AI_LLM_ENDPOINT", 209),
    planned("PAPERLESS_AI_LLM_CONTEXT_SIZE", 209).checked::<PositiveInteger>(),
    planned("PAPERLESS_AI_LLM_REQUEST_TIMEOUT", 209).checked::<PositiveInteger>(),
    planned("PAPERLESS_AI_LLM_OUTPUT_LANGUAGE", 209),
    used("PAPERLESS_AI_LLM_ALLOW_INTERNAL_ENDPOINTS"),
    planned("PAPERLESS_AI_LLM_EXTRA_PARAMS", 209).checked::<JsonObject>(),
    planned("PAPERLESS_AI_LLM_EMBEDDING_BACKEND", 209).one_of(&[
        "openai-like",
        "ollama",
        "huggingface",
    ]),
    planned("PAPERLESS_AI_LLM_EMBEDDING_MODEL", 209),
    planned("PAPERLESS_AI_LLM_EMBEDDING_API_KEY", 209),
    planned("PAPERLESS_AI_LLM_EMBEDDING_ENDPOINT", 209),
    planned("PAPERLESS_AI_LLM_EMBEDDING_CHUNK_SIZE", 211).checked::<PositiveInteger>(),
];

#[cfg(test)]
mod choices;
#[cfg(test)]
mod defaults;
#[cfg(test)]
mod startup;

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn the_migration_guide_lists_every_known_setting_with_no_effect() {
        let guide = include_str!("../../../docs/settings-without-effect.md");
        let documented: BTreeSet<_> = guide
            .lines()
            .filter_map(|line| line.strip_prefix("| `")?.split_once("` |"))
            .map(|(name, _)| name)
            .collect();
        let without_effect: BTreeSet<_> = SETTINGS
            .iter()
            .filter(|setting| setting.state != State::Used)
            .map(|setting| setting.name)
            .collect();
        assert_eq!(documented, without_effect);
    }

    #[test]
    fn the_active_settings_have_an_index_and_instructions() {
        use std::fmt::Write as _;
        use std::path::Path;

        let guide = include_str!("../../../docs/settings.md");
        let defaults = defaults::checked(guide).unwrap();
        let mut startup = startup::values();
        let mut active: Vec<_> = SETTINGS
            .iter()
            .filter(|setting| setting.state == State::Used)
            .map(|setting| setting.name)
            .collect();
        active.sort_unstable();
        let mut index = String::from(
            "# Active settings\n\n\
             See [Settings](settings.md) for precedence and [Settings without an effect](settings-without-effect.md) for inactive names.\n\n\
             <!-- Generated by the config tests from the setting names and the guide. -->\n\n\
             These defaults apply when a setting is absent. Leave the variable out to get its default. [An empty value](settings.md#values) can have a different effect or stop startup. The image and your service may supply their own values. Follow the links for precedence and exceptions.\n\n\
             | Setting | Default | Instructions |\n\
             | --- | --- | --- |\n",
        );
        let mut missing = Vec::new();
        for name in active {
            let code = format!("`{name}`");
            let sections = guide.split("\n## ");
            let section = sections
                .filter(|section| section.contains(&code))
                .filter_map(|section| section.lines().next())
                .min_by_key(|title| match *title {
                    "Checks at the start" | "Values" | "Secret files" => 1,
                    _ => 0,
                });
            let Some(title) = section else {
                missing.push(name);
                continue;
            };
            let title = title.trim_start_matches("# ");
            let anchor = title.to_ascii_lowercase().replace(' ', "-");
            let value = defaults
                .get(name)
                .map(|value| (*value).to_owned())
                .or_else(|| startup.remove(name))
                .unwrap_or_else(|| panic!("No startup default for {name}"));
            writeln!(
                index,
                "| {code} | {value} | [{title}](settings.md#{anchor}) |"
            )
            .unwrap();
        }
        assert!(
            missing.is_empty(),
            "Missing in docs/settings.md: {missing:?}"
        );
        assert!(startup.is_empty(), "Unused defaults: {:?}", startup.keys());
        choices::append(&mut index);
        assert!(index.contains("| `PAPERLESS_EMPTY_TRASH_DELAY` | `30` days |"));
        assert!(index.contains("| `PAPERLESS_DBHOST` | unset,"));
        assert!(index.contains("| `PAPERLESS_CONSUMER_IGNORE_DIRS` | `[]` |"));
        assert!(index.contains("| `PAPERLESS_DBPORT` | PostgreSQL `5432`, MariaDB `3306` |"));
        assert!(index.contains("| `PAPERLESS_SECRET_KEY` | required to start the server |"));
        for line in index.lines().take_while(|line| !line.starts_with("## ")) {
            if line.starts_with("| `") {
                let value = line.split('|').nth(2).unwrap().trim();
                assert!(!value.is_empty() && value != "—", "No default in {line}");
            }
        }
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/settings-index.md");
        if std::env::var_os("DEPAPER_UPDATE_SETTINGS").is_some() {
            std::fs::write(path, index).unwrap();
        } else {
            assert!(
                std::fs::read_to_string(path).unwrap_or_default() == index,
                "Update docs/settings-index.md with DEPAPER_UPDATE_SETTINGS=1"
            );
        }
    }

    #[test]
    fn each_name_is_in_the_list_once() {
        for setting in SETTINGS {
            let entries = SETTINGS.iter().filter(|other| other.name == setting.name);
            assert_eq!(entries.count(), 1, "{}", setting.name);
        }
    }

    #[test]
    fn the_program_reads_each_setting_that_is_marked_as_used() {
        let readers = [
            include_str!("database.rs"),
            include_str!("providers.rs"),
            include_str!("settings.rs"),
            include_str!("sources.rs"),
        ]
        .concat();
        for setting in SETTINGS
            .iter()
            .filter(|setting| setting.state == State::Used)
        {
            assert!(
                readers.contains(&format!("\"{}\"", setting.name)),
                "{}",
                setting.name
            );
        }
    }

    /// A compose file can have a variable without a value. paperless-ngx v3.6.3
    /// was started once with each name of the list above and an empty value.
    /// With these names it ends at the start.
    const STOPS_THE_REFERENCE: &[&str] = &[
        "PAPERLESS_DEBUG",
        "PAPERLESS_SECRET_KEY",
        "PAPERLESS_TIME_ZONE",
        "PAPERLESS_ENABLE_COMPRESSION",
        "PAPERLESS_DBENGINE",
        "PAPERLESS_DBHOST",
        "PAPERLESS_DB_TIMEOUT",
        "PAPERLESS_DB_READ_CACHE_ENABLED",
        "PAPERLESS_READ_CACHE_TTL",
        "PAPERLESS_FILENAME_FORMAT_REMOVE_NONE",
        "PAPERLESS_LOGROTATE_MAX_SIZE",
        "PAPERLESS_LOGROTATE_MAX_BACKUPS",
        "PAPERLESS_ALLAUTH_TRUSTED_PROXY_COUNT",
        "PAPERLESS_USE_X_FORWARD_HOST",
        "PAPERLESS_USE_X_FORWARD_PORT",
        "PAPERLESS_PROXY_SSL_HEADER",
        "PAPERLESS_COOKIE_SECURE",
        "PAPERLESS_ACCOUNT_SESSION_REMEMBER",
        "PAPERLESS_SESSION_COOKIE_AGE",
        "PAPERLESS_SESSION_CLEANUP_TASK_CRON",
        "PAPERLESS_DISABLE_REGULAR_LOGIN",
        "PAPERLESS_REDIRECT_LOGIN_TO_SSO",
        "PAPERLESS_ENABLE_HTTP_REMOTE_USER",
        "PAPERLESS_ENABLE_HTTP_REMOTE_USER_API",
        "PAPERLESS_ACCOUNT_ALLOW_SIGNUPS",
        "PAPERLESS_ACCOUNT_EMAIL_UNKNOWN_ACCOUNTS",
        "PAPERLESS_SOCIALACCOUNT_PROVIDERS",
        "PAPERLESS_SOCIALACCOUNT_ALLOW_SIGNUPS",
        "PAPERLESS_SOCIAL_AUTO_SIGNUP",
        "PAPERLESS_SOCIAL_ACCOUNT_SYNC_GROUPS",
        "PAPERLESS_ENABLE_UPDATE_CHECK",
        "PAPERLESS_TASK_WORKERS",
        "PAPERLESS_THREADS_PER_WORKER",
        "PAPERLESS_WORKER_TIMEOUT",
        "PAPERLESS_EMAIL_TASK_CRON",
        "PAPERLESS_TRAIN_TASK_CRON",
        "PAPERLESS_WORKFLOW_SCHEDULED_TASK_CRON",
        "PAPERLESS_SANITY_TASK_CRON",
        "PAPERLESS_EMPTY_TRASH_TASK_CRON",
        "PAPERLESS_SHARE_LINK_BUNDLE_CLEANUP_CRON",
        "PAPERLESS_LLM_INDEX_TASK_CRON",
        "PAPERLESS_OCR_MODE",
        "PAPERLESS_ARCHIVE_FILE_GENERATION",
        "PAPERLESS_OCR_OUTPUT_TYPE",
        "PAPERLESS_OCR_IMAGE_DPI",
        "PAPERLESS_OCR_MAX_IMAGE_PIXELS",
        "PAPERLESS_MAX_IMAGE_PIXELS",
        "PAPERLESS_OCR_PAGES",
        "PAPERLESS_OCR_CLEAN",
        "PAPERLESS_OCR_DESKEW",
        "PAPERLESS_OCR_ROTATE_PAGES",
        "PAPERLESS_OCR_ROTATE_PAGES_THRESHOLD",
        "PAPERLESS_REMOTE_OCR_MODE",
        "PAPERLESS_REMOTE_OCR_ALLOW_INTERNAL_ENDPOINTS",
        "PAPERLESS_TIKA_ENABLED",
        "PAPERLESS_CONSUMER_POLLING_INTERVAL",
        "PAPERLESS_CONSUMER_STABILITY_DELAY",
        "PAPERLESS_CONSUMER_RECURSIVE",
        "PAPERLESS_CONSUMER_SUBDIRS_AS_TAGS",
        "PAPERLESS_CONSUMER_IGNORE_PATTERNS",
        "PAPERLESS_CONSUMER_IGNORE_DIRS",
        "PAPERLESS_CONSUMER_DELETE_DUPLICATES",
        "PAPERLESS_CONSUMER_ENABLE_BARCODES",
        "PAPERLESS_CONSUMER_BARCODE_TIFF_SUPPORT",
        "PAPERLESS_CONSUMER_BARCODE_RETAIN_SPLIT_PAGES",
        "PAPERLESS_CONSUMER_BARCODE_DPI",
        "PAPERLESS_CONSUMER_BARCODE_UPSCALE",
        "PAPERLESS_CONSUMER_BARCODE_MAX_PAGES",
        "PAPERLESS_CONSUMER_ENABLE_ASN_BARCODE",
        "PAPERLESS_CONSUMER_ENABLE_TAG_BARCODE",
        "PAPERLESS_CONSUMER_TAG_BARCODE_MAPPING",
        "PAPERLESS_CONSUMER_TAG_BARCODE_SPLIT",
        "PAPERLESS_CONSUMER_STORE_BARCODE_VALUES",
        "PAPERLESS_CONSUMER_ENABLE_COLLATE_DOUBLE_SIDED",
        "PAPERLESS_CONSUMER_COLLATE_DOUBLE_SIDED_TIFF_SUPPORT",
        "PAPERLESS_NUMBER_OF_SUGGESTED_DATES",
        "PAPERLESS_MATCH_REGEX_TIMEOUT_SECONDS",
        "PAPERLESS_CLASSIFIER_MATCH_THRESHOLD",
        "PAPERLESS_SEARCH_LANGUAGE",
        "PAPERLESS_ADVANCED_FUZZY_SEARCH_THRESHOLD",
        "PAPERLESS_EMPTY_TRASH_DELAY",
        "PAPERLESS_AUDIT_LOG_ENABLED",
        "PAPERLESS_EMAIL_PORT",
        "PAPERLESS_EMAIL_USE_TLS",
        "PAPERLESS_EMAIL_USE_SSL",
        "PAPERLESS_EMAIL_CERTIFICATE_LOCATION",
        "PAPERLESS_EMAIL_ALLOW_INTERNAL_HOSTS",
        "PAPERLESS_EMAIL_PARSE_DEFAULT_LAYOUT",
        "PAPERLESS_ENABLE_GPG_DECRYPTOR",
        "PAPERLESS_WEBHOOKS_ALLOW_INTERNAL_REQUESTS",
        "PAPERLESS_AI_ENABLED",
        "PAPERLESS_AI_LLM_BACKEND",
        "PAPERLESS_AI_LLM_CONTEXT_SIZE",
        "PAPERLESS_AI_LLM_REQUEST_TIMEOUT",
        "PAPERLESS_AI_LLM_ALLOW_INTERNAL_ENDPOINTS",
        "PAPERLESS_AI_LLM_EXTRA_PARAMS",
        "PAPERLESS_AI_LLM_EMBEDDING_BACKEND",
        "PAPERLESS_AI_LLM_EMBEDDING_CHUNK_SIZE",
    ];

    #[test]
    fn an_empty_value_stops_the_start_only_where_it_stops_the_reference() {
        let mut stops = Vec::new();
        for Setting { name, .. } in SETTINGS {
            let loaded = crate::load([((*name).into(), "".into())]);
            if let Err(problems) = loaded.settings {
                let problems = problems.to_string();
                assert!(problems.contains(name), "{name}: {problems}");
                stops.push(*name);
            }
        }
        let others = stops.iter();
        let others: Vec<_> = others
            .filter(|name| !STOPS_THE_REFERENCE.contains(name))
            .collect();
        // The reference uses another folder then. Depaper would begin a new and
        // empty archive in the usual one.
        assert_eq!(others, [&"PAPERLESS_DATA_DIR", &"PAPERLESS_MEDIA_ROOT"]);
        // Here the reference stops, and the value has a clear meaning.
        let starts = STOPS_THE_REFERENCE.iter();
        let starts: Vec<_> = starts.filter(|name| !stops.contains(name)).collect();
        assert_eq!(
            starts,
            [
                &"PAPERLESS_DB_TIMEOUT",
                &"PAPERLESS_SEARCH_LANGUAGE",
                &"PAPERLESS_EMAIL_PORT",
                &"PAPERLESS_EMAIL_CERTIFICATE_LOCATION",
            ]
        );
    }
}
