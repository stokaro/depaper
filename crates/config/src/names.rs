//! Every setting that Depaper knows.
//!
//! A new setting, or a setting that gets its effect, needs two changes:
//!
//! 1. Here: write `used` in place of `planned`, without the issue number and
//!    without `.checked` or `.one_of`.
//! 2. In `Settings`: a field with the type and the default, and in
//!    `Settings::read` the line that reads it. Many fields exist already.
//!    `database.rs` does the same for the database.
//!
//! The tests of this crate fail when one of the two is missing.

use crate::Schedule;
use crate::value::{
    JsonObject, JsonTexts, OptionalJsonObject, Port, Refusal, Value, unknown_choice,
};

pub(crate) struct Setting {
    pub name: &'static str,
    pub state: State,
    pub check: Check,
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
        }
    }

    const fn checked<T: Value>(mut self) -> Self {
        self.check = Check::Type(|text| T::parse(text).map(drop));
        self
    }

    const fn one_of(mut self, values: &'static [&'static str]) -> Self {
        self.check = Check::OneOf(values);
        self
    }

    pub fn check(&self, text: &str) -> Result<(), Refusal> {
        match self.check {
            Check::None => Ok(()),
            Check::Type(check) => check(text),
            Check::OneOf(values) if values.contains(&text) => Ok(()),
            Check::OneOf(values) => Err(unknown_choice(values)),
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

const fn replaced(name: &'static str, advice: &'static str) -> Setting {
    Setting::new(name, State::Replaced(advice))
}

pub(crate) fn find(name: &str) -> Option<&'static Setting> {
    SETTINGS.iter().find(|setting| setting.name == name)
}

pub(crate) static SETTINGS: &[Setting] = &[
    // Start
    used("DEPAPER_PTAH"),
    used("PAPERLESS_CONFIGURATION_PATH"),
    used("PAPERLESS_DEBUG"),
    used("PAPERLESS_SECRET_KEY"),
    planned("PAPERLESS_TIME_ZONE", 72),
    // Web server and container
    used("PAPERLESS_BIND_ADDR"),
    used("GRANIAN_HOST"),
    used("PAPERLESS_PORT"),
    used("GRANIAN_PORT"),
    planned("PAPERLESS_WEBSERVER_WORKERS", 23).checked::<i64>(),
    planned("GRANIAN_WORKERS", 23).checked::<i64>(),
    planned("USERMAP_UID", 23).checked::<u32>(),
    planned("USERMAP_GID", 23).checked::<u32>(),
    planned("PAPERLESS_ENABLE_COMPRESSION", 182).checked::<bool>(),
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
    planned("PAPERLESS_DB_READ_CACHE_ENABLED", 222).checked::<bool>(),
    planned("PAPERLESS_READ_CACHE_TTL", 222).checked::<i64>(),
    planned("PAPERLESS_READ_CACHE_REDIS_URL", 222),
    // Message broker
    not_needed("PAPERLESS_REDIS"),
    not_needed("PAPERLESS_REDIS_PREFIX"),
    not_needed("PAPERLESS_CHANNELS_BACKEND"),
    not_needed("PAPERLESS_CACHE_BACKEND"),
    // Folders and files
    used("PAPERLESS_DATA_DIR"),
    planned("PAPERLESS_MEDIA_ROOT", 51),
    planned("PAPERLESS_CONSUMPTION_DIR", 51),
    planned("PAPERLESS_SCRATCH_DIR", 51),
    planned("PAPERLESS_STATICDIR", 51),
    planned("PAPERLESS_MODEL_FILE", 104),
    planned("PAPERLESS_EMPTY_TRASH_DIR", 141),
    planned("PAPERLESS_TRASH_DIR", 141),
    planned("PAPERLESS_FILENAME_FORMAT", 138),
    planned("PAPERLESS_FILENAME_FORMAT_REMOVE_NONE", 139).checked::<bool>(),
    not_needed("PAPERLESS_NLTK_DIR"),
    // Log
    planned("PAPERLESS_LOGGING_DIR", 147),
    planned("PAPERLESS_LOGROTATE_MAX_SIZE", 147).checked::<i64>(),
    planned("PAPERLESS_LOGROTATE_MAX_BACKUPS", 147).checked::<i64>(),
    // Address, proxy and cookies
    planned("PAPERLESS_URL", 31),
    planned("PAPERLESS_ALLOWED_HOSTS", 31),
    planned("PAPERLESS_CSRF_TRUSTED_ORIGINS", 31),
    planned("PAPERLESS_CORS_ALLOWED_HOSTS", 31),
    planned("PAPERLESS_TRUSTED_PROXIES", 31),
    planned("PAPERLESS_ALLAUTH_TRUSTED_PROXY_COUNT", 31),
    planned("PAPERLESS_ALLAUTH_TRUSTED_CLIENT_IP_HEADER", 31),
    planned("PAPERLESS_USE_X_FORWARD_HOST", 31),
    planned("PAPERLESS_USE_X_FORWARD_PORT", 31),
    planned("PAPERLESS_PROXY_SSL_HEADER", 31),
    planned("PAPERLESS_FORCE_SCRIPT_NAME", 31),
    planned("PAPERLESS_STATIC_URL", 31),
    planned("PAPERLESS_COOKIE_PREFIX", 31),
    planned("PAPERLESS_COOKIE_SECURE", 31),
    // Sign-in
    planned("PAPERLESS_TOKEN_THROTTLE_RATE", 24),
    planned("PAPERLESS_ACCOUNT_SESSION_REMEMBER", 28),
    planned("PAPERLESS_SESSION_COOKIE_AGE", 28),
    planned("PAPERLESS_SESSION_CLEANUP_TASK_CRON", 28),
    planned("PAPERLESS_LOGOUT_REDIRECT_URL", 28),
    planned("PAPERLESS_DISABLE_REGULAR_LOGIN", 28),
    planned("PAPERLESS_REDIRECT_LOGIN_TO_SSO", 28),
    planned("PAPERLESS_AUTO_LOGIN_USERNAME", 185),
    planned("PAPERLESS_ENABLE_HTTP_REMOTE_USER", 185).checked::<bool>(),
    planned("PAPERLESS_ENABLE_HTTP_REMOTE_USER_API", 185).checked::<bool>(),
    planned("PAPERLESS_HTTP_REMOTE_USER_HEADER_NAME", 185),
    // Accounts
    planned("PAPERLESS_ADMIN_USER", 82),
    planned("PAPERLESS_ADMIN_MAIL", 82),
    planned("PAPERLESS_ADMIN_PASSWORD", 82),
    planned("DJANGO_SUPERUSER_PASSWORD", 82),
    planned("PAPERLESS_ACCOUNT_ALLOW_SIGNUPS", 75).checked::<bool>(),
    planned("PAPERLESS_ACCOUNT_DEFAULT_GROUPS", 75),
    planned("PAPERLESS_ACCOUNT_DEFAULT_HTTP_PROTOCOL", 75),
    planned("PAPERLESS_ACCOUNT_EMAIL_UNKNOWN_ACCOUNTS", 75).checked::<bool>(),
    planned("PAPERLESS_ACCOUNT_EMAIL_VERIFICATION", 75),
    planned("PAPERLESS_APPS", 77),
    planned("PAPERLESS_SOCIALACCOUNT_PROVIDERS", 77).checked::<JsonObject>(),
    planned("PAPERLESS_SOCIALACCOUNT_ALLOW_SIGNUPS", 77).checked::<bool>(),
    planned("PAPERLESS_SOCIAL_AUTO_SIGNUP", 77).checked::<bool>(),
    planned("PAPERLESS_SOCIAL_ACCOUNT_DEFAULT_GROUPS", 77),
    planned("PAPERLESS_SOCIAL_ACCOUNT_MFA_TRUSTED_AMR", 76),
    planned("PAPERLESS_SOCIAL_ACCOUNT_SYNC_GROUPS", 77).checked::<bool>(),
    planned("PAPERLESS_SOCIAL_ACCOUNT_SYNC_GROUPS_CLAIM", 77),
    planned("PAPERLESS_SOCIAL_ACCOUNT_SYNC_STAFF_GROUP", 77),
    planned("PAPERLESS_SOCIAL_ACCOUNT_SYNC_SUPERUSER_GROUP", 77),
    // Interface
    planned("PAPERLESS_APP_TITLE", 29),
    planned("PAPERLESS_APP_LOGO", 29),
    planned("PAPERLESS_ENABLE_UPDATE_CHECK", 29),
    planned("PAPERLESS_ENABLE_FLOWER", 223),
    // Background work
    planned("PAPERLESS_TASK_WORKERS", 182).checked::<i64>(),
    planned("PAPERLESS_THREADS_PER_WORKER", 43),
    planned("PAPERLESS_WORKER_TIMEOUT", 182).checked::<i64>(),
    planned("PAPERLESS_EMAIL_TASK_CRON", 112).checked::<Schedule>(),
    planned("PAPERLESS_TRAIN_TASK_CRON", 112).checked::<Schedule>(),
    planned("PAPERLESS_WORKFLOW_SCHEDULED_TASK_CRON", 112).checked::<Schedule>(),
    planned("PAPERLESS_SANITY_TASK_CRON", 112).checked::<Schedule>(),
    planned("PAPERLESS_EMPTY_TRASH_TASK_CRON", 112).checked::<Schedule>(),
    planned("PAPERLESS_SHARE_LINK_BUNDLE_CLEANUP_CRON", 112).checked::<Schedule>(),
    planned("PAPERLESS_LLM_INDEX_TASK_CRON", 112).checked::<Schedule>(),
    // The search index of Depaper needs no regular care.
    not_needed("PAPERLESS_INDEX_TASK_CRON"),
    // OCR and archive files
    planned("PAPERLESS_OCR_MODE", 43),
    planned("PAPERLESS_OCR_LANGUAGE", 43),
    planned("PAPERLESS_OCR_LANGUAGES", 70),
    planned("PAPERLESS_ARCHIVE_FILE_GENERATION", 44),
    planned("PAPERLESS_OCR_OUTPUT_TYPE", 44),
    planned("PAPERLESS_OCR_COLOR_CONVERSION_STRATEGY", 44),
    planned("PAPERLESS_OCR_IMAGE_DPI", 45),
    planned("PAPERLESS_OCR_MAX_IMAGE_PIXELS", 45),
    planned("PAPERLESS_MAX_IMAGE_PIXELS", 45),
    planned("PAPERLESS_OCR_PAGES", 114).checked::<i64>(),
    planned("PAPERLESS_OCR_CLEAN", 114).one_of(&["clean", "clean-final", "none"]),
    planned("PAPERLESS_OCR_DESKEW", 114).checked::<bool>(),
    planned("PAPERLESS_OCR_ROTATE_PAGES", 114).checked::<bool>(),
    planned("PAPERLESS_OCR_ROTATE_PAGES_THRESHOLD", 114).checked::<f64>(),
    planned("PAPERLESS_OCR_USER_ARGS", 199).checked::<OptionalJsonObject>(),
    replaced(
        "PAPERLESS_OCR_SKIP_ARCHIVE_FILE",
        "PAPERLESS_ARCHIVE_FILE_GENERATION replaces it",
    ),
    planned("PAPERLESS_THUMBNAIL_FONT_NAME", 46),
    planned("PAPERLESS_REMOTE_OCR_ENGINE", 200),
    planned("PAPERLESS_REMOTE_OCR_API_KEY", 200),
    planned("PAPERLESS_REMOTE_OCR_ENDPOINT", 200),
    planned("PAPERLESS_REMOTE_OCR_MODE", 200).one_of(&["always", "workflow_only"]),
    planned("PAPERLESS_REMOTE_OCR_ALLOW_INTERNAL_ENDPOINTS", 200).checked::<bool>(),
    planned("PAPERLESS_TIKA_ENABLED", 116).checked::<bool>(),
    planned("PAPERLESS_TIKA_ENDPOINT", 116),
    planned("PAPERLESS_TIKA_GOTENBERG_ENDPOINT", 116),
    not_needed("PAPERLESS_GS_BINARY"),
    not_needed("PAPERLESS_CONVERT_BINARY"),
    not_needed("PAPERLESS_CONVERT_MEMORY_LIMIT"),
    not_needed("PAPERLESS_CONVERT_TMPDIR"),
    // Import
    planned("PAPERLESS_CONSUMER_DISABLE", 106),
    planned("PAPERLESS_CONSUMER_POLLING_INTERVAL", 106).checked::<f64>(),
    planned("PAPERLESS_CONSUMER_STABILITY_DELAY", 106).checked::<f64>(),
    planned("PAPERLESS_CONSUMER_RECURSIVE", 107).checked::<bool>(),
    planned("PAPERLESS_CONSUMER_SUBDIRS_AS_TAGS", 107).checked::<bool>(),
    planned("PAPERLESS_CONSUMER_IGNORE_PATTERNS", 107).checked::<JsonTexts>(),
    planned("PAPERLESS_CONSUMER_IGNORE_DIRS", 107).checked::<JsonTexts>(),
    planned("PAPERLESS_CONSUMER_DELETE_DUPLICATES", 108).checked::<bool>(),
    planned("PAPERLESS_CONSUMER_ENABLE_BARCODES", 193).checked::<bool>(),
    planned("PAPERLESS_CONSUMER_BARCODE_TIFF_SUPPORT", 193).checked::<bool>(),
    planned("PAPERLESS_CONSUMER_BARCODE_STRING", 193),
    planned("PAPERLESS_CONSUMER_BARCODE_RETAIN_SPLIT_PAGES", 193).checked::<bool>(),
    planned("PAPERLESS_CONSUMER_BARCODE_DPI", 193).checked::<i64>(),
    planned("PAPERLESS_CONSUMER_BARCODE_UPSCALE", 193).checked::<f64>(),
    planned("PAPERLESS_CONSUMER_BARCODE_MAX_PAGES", 193).checked::<i64>(),
    planned("PAPERLESS_CONSUMER_ENABLE_ASN_BARCODE", 194).checked::<bool>(),
    planned("PAPERLESS_CONSUMER_ASN_BARCODE_PREFIX", 194),
    planned("PAPERLESS_CONSUMER_ENABLE_TAG_BARCODE", 195).checked::<bool>(),
    planned("PAPERLESS_CONSUMER_TAG_BARCODE_MAPPING", 195).checked::<JsonObject>(),
    planned("PAPERLESS_CONSUMER_TAG_BARCODE_SPLIT", 195).checked::<bool>(),
    planned("PAPERLESS_CONSUMER_STORE_BARCODE_VALUES", 196).checked::<bool>(),
    planned("PAPERLESS_CONSUMER_ENABLE_COLLATE_DOUBLE_SIDED", 197).checked::<bool>(),
    planned("PAPERLESS_CONSUMER_COLLATE_DOUBLE_SIDED_SUBDIR_NAME", 197),
    planned("PAPERLESS_CONSUMER_COLLATE_DOUBLE_SIDED_TIFF_SUPPORT", 197).checked::<bool>(),
    planned("PAPERLESS_PRE_CONSUME_SCRIPT", 198),
    planned("PAPERLESS_POST_CONSUME_SCRIPT", 198),
    // Dates and matching
    planned("PAPERLESS_DATE_ORDER", 109),
    planned("PAPERLESS_FILENAME_DATE_ORDER", 109),
    planned("PAPERLESS_DATE_PARSER_LANGUAGES", 105),
    planned("PAPERLESS_IGNORE_DATES", 109),
    planned("PAPERLESS_NUMBER_OF_SUGGESTED_DATES", 105).checked::<i64>(),
    planned("PAPERLESS_MATCH_REGEX_TIMEOUT_SECONDS", 103).checked::<f64>(),
    planned("PAPERLESS_CLASSIFIER_MATCH_THRESHOLD", 104).checked::<f64>(),
    not_needed("PAPERLESS_FILENAME_PARSE_TRANSFORMS"),
    // Search
    planned("PAPERLESS_SEARCH_LANGUAGE", 136).one_of(&[
        "ar",
        "arabic",
        "da",
        "danish",
        "de",
        "german",
        "el",
        "greek",
        "en",
        "english",
        "es",
        "spanish",
        "fi",
        "finnish",
        "fr",
        "french",
        "hu",
        "hungarian",
        "it",
        "italian",
        "nl",
        "dutch",
        "no",
        "norwegian",
        "pt",
        "portuguese",
        "ro",
        "romanian",
        "ru",
        "russian",
        "sv",
        "swedish",
        "ta",
        "tamil",
        "tr",
        "turkish",
    ]),
    planned("PAPERLESS_ADVANCED_FUZZY_SEARCH_THRESHOLD", 136).checked::<f64>(),
    // Trash and history
    planned("PAPERLESS_EMPTY_TRASH_DELAY", 86).checked::<i64>(),
    planned("PAPERLESS_AUDIT_LOG_ENABLED", 89).checked::<bool>(),
    // Mail
    planned("PAPERLESS_EMAIL_HOST", 126),
    planned("PAPERLESS_EMAIL_PORT", 126).checked::<Port>(),
    planned("PAPERLESS_EMAIL_HOST_USER", 126),
    planned("PAPERLESS_EMAIL_HOST_PASSWORD", 126),
    planned("PAPERLESS_EMAIL_FROM", 126),
    planned("PAPERLESS_EMAIL_USE_TLS", 126).checked::<bool>(),
    planned("PAPERLESS_EMAIL_USE_SSL", 126).checked::<bool>(),
    planned("PAPERLESS_EMAIL_CERTIFICATE_LOCATION", 120),
    planned("PAPERLESS_EMAIL_ALLOW_INTERNAL_HOSTS", 120).checked::<bool>(),
    planned("PAPERLESS_EMAIL_PARSE_DEFAULT_LAYOUT", 117).one_of(&["1", "2", "3", "4"]),
    planned("PAPERLESS_ENABLE_GPG_DECRYPTOR", 224).checked::<bool>(),
    planned("PAPERLESS_EMAIL_GNUPG_HOME", 224),
    planned("PAPERLESS_OAUTH_CALLBACK_BASE_URL", 205),
    planned("PAPERLESS_GMAIL_OAUTH_CLIENT_ID", 205),
    planned("PAPERLESS_GMAIL_OAUTH_CLIENT_SECRET", 205),
    planned("PAPERLESS_OUTLOOK_OAUTH_CLIENT_ID", 205),
    planned("PAPERLESS_OUTLOOK_OAUTH_CLIENT_SECRET", 205),
    // Webhooks
    planned("PAPERLESS_WEBHOOKS_ALLOWED_SCHEMES", 131),
    planned("PAPERLESS_WEBHOOKS_ALLOWED_PORTS", 131),
    planned("PAPERLESS_WEBHOOKS_ALLOW_INTERNAL_REQUESTS", 131).checked::<bool>(),
    // Language models
    planned("PAPERLESS_AI_ENABLED", 209).checked::<bool>(),
    planned("PAPERLESS_AI_LLM_BACKEND", 209).one_of(&["openai-like", "ollama"]),
    planned("PAPERLESS_AI_LLM_MODEL", 209),
    planned("PAPERLESS_AI_LLM_API_KEY", 209),
    planned("PAPERLESS_AI_LLM_ENDPOINT", 209),
    planned("PAPERLESS_AI_LLM_CONTEXT_SIZE", 209).checked::<i64>(),
    planned("PAPERLESS_AI_LLM_REQUEST_TIMEOUT", 209).checked::<i64>(),
    planned("PAPERLESS_AI_LLM_OUTPUT_LANGUAGE", 209),
    planned("PAPERLESS_AI_LLM_ALLOW_INTERNAL_ENDPOINTS", 209).checked::<bool>(),
    planned("PAPERLESS_AI_LLM_EXTRA_PARAMS", 209).checked::<JsonObject>(),
    planned("PAPERLESS_AI_LLM_EMBEDDING_BACKEND", 209).one_of(&[
        "openai-like",
        "ollama",
        "huggingface",
    ]),
    planned("PAPERLESS_AI_LLM_EMBEDDING_MODEL", 209),
    planned("PAPERLESS_AI_LLM_EMBEDDING_API_KEY", 209),
    planned("PAPERLESS_AI_LLM_EMBEDDING_ENDPOINT", 209),
    planned("PAPERLESS_AI_LLM_EMBEDDING_CHUNK_SIZE", 211).checked::<i64>(),
];

#[cfg(test)]
mod tests {
    use super::*;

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
}
