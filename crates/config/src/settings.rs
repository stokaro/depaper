use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv6Addr};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::time::Duration;

use depaper_database::{DatabaseSettings, Password};
use depaper_dates::{Date, DateOrder, Languages};
use depaper_mail::{Encryption, MailSettings};
use depaper_search::Language;
use jiff::tz::TimeZone;
use url::Url;

use crate::database;
use crate::sources::Values;
use crate::value::{
    AbsolutePath, AnyNumber, CookiePrefix, ExistingFile, Id, JsonTexts, LanguageCodes,
    OptionalJson, OwnPort, TagMapping,
};
use crate::value::{Port, Value};
use crate::{
    ArchiveFileGeneration, BasePath, Cleaning, ColorConversion, HttpsHeader, INSTALLATION,
    MOST_DPI, MailLayout, OcrMode, OutputType, Problems, Rate, Schedule, SecretKey,
};

/// Defaults for requests to a language model. The approval is local to
/// this installation and must never come from the application database.
#[derive(Clone, Default)]
pub struct LanguageModel {
    pub enabled: bool,
    pub backend: Option<String>,
    /// An unreadable address must never select the backend's public default.
    pub endpoint: Option<Result<String, &'static str>>,
    pub model: Option<String>,
    /// An unreadable key cannot authorize an anonymous request.
    pub api_key: Option<Result<String, &'static str>>,
    pub language: Option<String>,
    pub context: Option<i64>,
    pub timeout: Option<i64>,
    pub extra: serde_json::Map<String, serde_json::Value>,
    pub approval: Option<String>,
    pub embedding_backend: Option<String>,
    pub embedding_model: Option<String>,
    pub embedding_endpoint: Option<Result<String, &'static str>>,
    pub embedding_key: Option<Result<String, &'static str>>,
    pub embedding_approval: Option<String>,
    pub chat_approval: Option<String>,
    pub workflow_approval: Option<String>,
    pub chunk_size: Option<i64>,
    pub internal: bool,
}

impl std::fmt::Debug for LanguageModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LanguageModel").finish_non_exhaustive()
    }
}

impl LanguageModel {
    fn read(values: &mut Values) -> Self {
        let setting = |values: &mut Values, name: &'static str| {
            if values.is_unread(name) {
                Some(Err(name))
            } else {
                values.get_filled(name).map(Ok)
            }
        };
        // The checks for choices, positive numbers and JSON run in check_names.
        let extra = values
            .get_filled::<String>("PAPERLESS_AI_LLM_EXTRA_PARAMS")
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Self {
            enabled: values.get("PAPERLESS_AI_ENABLED").unwrap_or(false),
            backend: values.get_filled("PAPERLESS_AI_LLM_BACKEND"),
            endpoint: setting(values, "PAPERLESS_AI_LLM_ENDPOINT"),
            model: values.get_filled("PAPERLESS_AI_LLM_MODEL"),
            api_key: setting(values, "PAPERLESS_AI_LLM_API_KEY"),
            language: values.get_filled("PAPERLESS_AI_LLM_OUTPUT_LANGUAGE"),
            context: values.get("PAPERLESS_AI_LLM_CONTEXT_SIZE"),
            timeout: values.get("PAPERLESS_AI_LLM_REQUEST_TIMEOUT"),
            extra,
            approval: values.get_filled("DEPAPER_AI_LLM_APPROVAL"),
            embedding_backend: values.get_filled("PAPERLESS_AI_LLM_EMBEDDING_BACKEND"),
            embedding_model: values.get_filled("PAPERLESS_AI_LLM_EMBEDDING_MODEL"),
            embedding_endpoint: setting(values, "PAPERLESS_AI_LLM_EMBEDDING_ENDPOINT"),
            embedding_key: setting(values, "PAPERLESS_AI_LLM_EMBEDDING_API_KEY"),
            embedding_approval: values.get_filled("DEPAPER_AI_EMBEDDING_APPROVAL"),
            chat_approval: values.get_filled("DEPAPER_AI_CHAT_APPROVAL"),
            workflow_approval: values.get_filled("DEPAPER_AI_WORKFLOW_APPROVAL"),
            chunk_size: values.get("PAPERLESS_AI_LLM_EMBEDDING_CHUNK_SIZE"),
            internal: values
                .get("PAPERLESS_AI_LLM_ALLOW_INTERNAL_ENDPOINTS")
                .unwrap_or(true),
        }
    }
}

/// The settings from the environment and the files. Many of them have no
/// effect yet, see `names.rs`.
#[derive(Clone, Debug)]
pub struct Settings {
    /// The reason if there is none, see `Settings::secret_key`.
    secret_key: Result<SecretKey, String>,
    /// Whether the log contains more. Answers never do.
    pub debug: bool,
    /// The program that applies the migrations. Without it, Depaper searches.
    pub ptah: Option<PathBuf>,
    /// The folder with the built web interface. Without it, Depaper searches.
    pub web: Option<PathBuf>,
    pub time_zone: TimeZone,
    pub listen: Listen,
    pub container_folders: Vec<ContainerFolder>,
    pub database: DatabaseSettings,
    pub directories: Directories,
    pub log_files: LogSettings,
    pub proxy: Proxy,
    pub sign_in: SignIn,
    pub accounts: Accounts,
    pub administrator: Administrator,
    pub app_title: Option<String>,
    pub app_logo: Option<String>,
    /// Whether the history gets the changes of documents.
    pub keeps_history: bool,
    /// Whether to look for new versions. Without it, each user decides.
    pub update_check: Option<bool>,
    /// How many days a deleted document stays in the trash.
    pub trash_delay: i64,
    /// When the server looks for documents that have been there for so long.
    pub trash_schedule: Schedule,
    /// When the server looks for documents that are due for a workflow.
    pub workflow_schedule: Schedule,
    pub automatic: Automatic,
    /// When the server fetches the mails of all accounts. Without a value, it is every
    /// ten minutes.
    pub mail_schedule: Option<Schedule>,
    /// When the server looks for damaged and missing files.
    pub sanity_schedule: Schedule,
    /// Full comparison with the approved embedding index.
    pub embedding_schedule: Schedule,
    /// When the server removes the bundles whose links have ended.
    pub bundle_schedule: Schedule,
    pub ocr: Ocr,
    pub remote_ocr: RemoteOcr,
    pub import: Import,
    pub scripts: ImportScripts,
    pub dates: Dates,
    pub consumption: Consumption,
    pub connections: Connections,
    /// The template for the names of the files, as the administrator wrote it.
    /// It can have a mistake.
    pub file_name_format: Option<String>,
    /// Whether a missing value disappears from the name of a file.
    pub file_names_remove_missing: bool,
    /// The search finds all forms of a word in this language. Without it, only
    /// the same form.
    pub search_language: Option<Language>,
    /// With a value, the search also finds words with a small typing error, and
    /// leaves out documents that are weaker than this beside the best one, which
    /// has 1.
    pub search_threshold: Option<f64>,
    /// The font of the thumbnail of a text file.
    pub thumbnail_font: Option<PathBuf>,
    /// The most pixels of a picture that the server opens. 0 is no limit.
    pub max_image_pixels: Option<i64>,
    /// The number of ordinary tasks the queue can run together. At least one.
    pub task_workers: usize,
    /// How many pages of one document are read at the same time. By default
    /// the workers divide the available processors between them.
    pub threads_per_worker: Option<u32>,
    /// Serve smaller copies of static files and eligible API lists.
    pub compression: bool,
    /// The names of all variables `PAPERLESS_…` in the environment and in the
    /// configuration file, in their order.
    pub variables: Vec<String>,
    /// The ones of them whose value is wrong, so that the default counts. The log has a
    /// warning for each one.
    pub without_effect: Vec<String>,
    /// The server for outgoing mail.
    pub mail: MailSettings,
    /// Ask an administrator-installed GnuPG to open PGP/MIME messages.
    pub decrypt_mail: bool,
    /// The local keyring, or the default directory of the service account.
    pub gnupg_home: Option<PathBuf>,
    pub mail_providers: MailProviders,
    /// Whether the mail server of a mail account can be in a home network or on
    /// this computer.
    pub allows_internal_mail_servers: bool,
    /// Whether an administrator may save a local model service address.
    pub allows_internal_model_servers: bool,
    /// Only for the offline preview in `check --ai`.
    pub model_defaults: crate::ModelDefaults,
    pub language_model: LanguageModel,
    pub webhook_schemes: Vec<String>,
    pub webhook_ports: Vec<u16>,
    pub webhook_internal: bool,
}

/// Where the server accepts connections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listen {
    pub address: IpAddr,
    pub port: u16,
}

/// What root needs at the start of the container. Only the environment sets it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Container {
    /// The image sets this. Then a process of root becomes this user.
    pub is_container: bool,
    pub user: ContainerUser,
    pub folders: Vec<ContainerFolder>,
}

/// The IDs of the user `paperless` in the container, if they are not 1000.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ContainerUser {
    pub uid: Option<u32>,
    pub gid: Option<u32>,
}

/// A folder that the start of the container creates and gives to its user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContainerFolder {
    /// The absolute path as somebody wrote it. `Directories` has followed its
    /// links already, but root must look at each of them.
    pub path: PathBuf,
    /// The setting with this path. Some folders have a fixed place.
    pub setting: Option<&'static str>,
    /// Whether documents are lost when this folder is not in a volume.
    pub keeps_documents: bool,
    /// Whether nobody else may look into it.
    pub is_private: bool,
}

/// The folders of an installation. The paths are absolute.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Directories {
    pub data: PathBuf,
    pub media: PathBuf,
    pub consumption: PathBuf,
    pub scratch: PathBuf,
    /// Gets the originals of removed documents. Without it, they are deleted.
    pub trash: Option<PathBuf>,
    /// The folders that must exist before a start, with their settings: those
    /// that every installation has, and those that a setting names. Nobody needs
    /// the consumption folder if nobody looks there.
    pub needed: Vec<(&'static str, PathBuf)>,
}

/// The log files and how much they hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogSettings {
    /// Depaper creates it if it is missing.
    pub folder: PathBuf,
    /// The bytes of one file. 0 is no limit.
    pub size: u64,
    /// How many older files stay for each log.
    pub older_files: u32,
}

/// How the server is reached, and which hosts and pages it trusts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proxy {
    /// The public address.
    pub url: Option<Url>,
    /// Without it and without `url`, every host name is allowed. With an
    /// empty list, only the names of this computer are.
    pub allowed_hosts: Option<Vec<String>>,
    pub csrf_trusted_origins: Vec<String>,
    pub cors_allowed_origins: Vec<String>,
    pub trusted_proxies: Vec<String>,
    /// Without it, the length of `trusted_proxies` counts.
    pub trusted_proxy_count: Option<u32>,
    pub client_address_header: Option<String>,
    pub use_forwarded_host: bool,
    pub use_forwarded_port: bool,
    pub https_header: Option<HttpsHeader>,
    pub base_path: BasePath,
    pub static_url: Option<String>,
    pub cookie_prefix: String,
    pub cookie_secure: bool,
}

/// How users sign in, and how long they stay signed in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignIn {
    /// Only the immediate reverse proxy can assert this name when a list is set.
    pub remote_user: bool,
    pub remote_user_api: bool,
    pub remote_header: String,
    /// The account to use when a visitor has no session. Never creates one.
    pub auto_login: Option<String>,
    pub token_rate: Rate,
    /// Whether the session survives the end of the browser.
    pub remember: bool,
    pub session_age: Duration,
    pub session_cleanup: Schedule,
    pub logout_redirect_url: Option<String>,
    pub disable_passwords: bool,
    pub redirect_to_provider: bool,
    /// External sign-in services in configuration order.
    pub providers: Vec<crate::Provider>,
    pub sync_groups: bool,
    pub group_claim: String,
    pub staff_group: Option<String>,
    pub superuser_group: Option<String>,
    /// Authentication methods in a signed ID token that satisfy the second step.
    pub trusted_methods: Vec<String>,
    pub provider_sign_up: bool,
    pub automatic_sign_up: bool,
    pub provider_groups: Vec<String>,
}

/// Who can make an account, and which mails about accounts leave the server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Accounts {
    /// Everybody can make an account. Without it, only the first visitor of an
    /// empty archive can.
    pub allow_sign_up: bool,
    /// The names of the groups that a new account joins.
    pub default_groups: Vec<String>,
    /// Whether links in mails begin with `https` while `Proxy::url` is not set.
    pub https_links: bool,
    pub confirmation: Confirmation,
    /// Whether an address without an account gets a mail that says so, when
    /// somebody asks for a new password for it.
    pub answers_unknown_addresses: bool,
}

/// Whether the owner of a new account must show that the mail address is right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confirmation {
    /// No mail asks for it.
    Off,
    Optional,
    /// Nobody signs in to the account before that.
    Required,
}

/// The first administrator of a new installation.
#[derive(Clone, Debug)]
pub struct Administrator {
    /// Without it, the start creates nobody.
    pub name: Option<String>,
    pub mail_address: String,
    pub password: Option<Password>,
    /// Only for the command `createsuperuser --noinput`.
    pub password_for_command: Option<Password>,
}

/// How many connections the server has at the same time. Without a number, the
/// server chooses one that fits the process.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Connections {
    pub most: Option<NonZeroU32>,
    /// For one address of a client.
    pub most_of_address: Option<NonZeroU32>,
}

/// Import hooks can run with the authority of the server. Keep both paths
/// when reading a migrated configuration, even before local approval.
#[derive(Clone, Debug)]
pub struct ImportScripts {
    pub enabled: bool,
    pub variables: Vec<String>,
    pub before: Option<PathBuf>,
    pub after: Option<PathBuf>,
}

impl ImportScripts {
    fn read(values: &mut Values) -> Self {
        let enabled = values
            .get_filled("DEPAPER_ENABLE_CONSUME_SCRIPTS")
            .unwrap_or(false);
        let path = |values: &mut Values, name| {
            let path = values.get_filled::<AbsolutePath>(name)?.0;
            if !enabled {
                values.warnings.push(format!(
                    "{name} is set but will not run. Review the script and set \
                     DEPAPER_ENABLE_CONSUME_SCRIPTS=true to allow import scripts."
                ));
            }
            Some(path)
        };
        Self {
            enabled,
            variables: values.get("DEPAPER_CONSUME_SCRIPT_ENV").unwrap_or_default(),
            before: path(values, "PAPERLESS_PRE_CONSUME_SCRIPT"),
            after: path(values, "PAPERLESS_POST_CONSUME_SCRIPT"),
        }
    }
}

/// How new documents get into the archive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Import {
    /// Whether a file that the archive has already is refused.
    pub deletes_duplicates: bool,
    /// How long the import of one document may take. Without it, there is no
    /// limit.
    pub time: Option<Duration>,
    /// The most bytes of one upload.
    pub largest_upload: Option<u64>,
    /// Whether files of Word, PowerPoint and other office programs are imported.
    pub takes_office_files: bool,
    /// For a mail that no rule has another layout for.
    pub mail_layout: MailLayout,
    /// The processor time for one regular expression and one document.
    pub expression_time: Duration,
}

/// How the import reads the printed date of a document.
#[derive(Clone, Debug, PartialEq)]
pub struct Dates {
    pub order: DateOrder,
    /// Without it, nobody looks for a date in the name of the file.
    pub order_in_file_names: Option<DateOrder>,
    pub languages: Languages,
    /// Dates that say nothing about a document, for example a birthday.
    pub ignored: BTreeSet<Date>,
    /// How many dates of a document are suggested at most.
    pub suggested: usize,
}

/// How the server learns which labels new documents need.
#[derive(Clone, Debug, PartialEq)]
pub struct Automatic {
    /// When it learns.
    pub schedule: Schedule,
    /// The folder for what it has learned. The file of an old installation has another
    /// ending, so that nobody reads or replaces it.
    pub folder: PathBuf,
    /// How certain it must be of a correspondent, a type or a storage path. 0 accepts all
    /// that are more probable than none.
    pub limit: f32,
}

/// Which files of the consumption folder become documents, and when.
#[derive(Clone, Debug, PartialEq)]
pub struct Consumption {
    pub is_on: bool,
    /// The time between two looks at the folder. Without it, the system tells
    /// Depaper about changes.
    pub interval: Option<Duration>,
    /// How long nobody may have changed a file.
    pub delay: Duration,
    /// Whether the folders below it count too.
    pub is_recursive: bool,
    pub makes_tags_of_folders: bool,
    /// A folder component marking stacks of front and back pages.
    pub two_sided: Option<String>,
    pub two_sided_tiff: bool,
    /// Regular expressions for the names of files that are no documents.
    pub ignored_files: Vec<String>,
    /// The names of folders without documents.
    pub ignored_folders: Vec<String>,
}

/// The service named by the server administrator. A partial configuration
/// is valid. In particular, a key can come from a secret file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteOcr {
    pub azure: bool,
    pub endpoint: Option<Url>,
    pub api_key: Option<Password>,
    pub workflow_only: bool,
    pub allow_internal: bool,
    approval: Option<OcrApproval>,
}

/// This choice belongs to the installation. A database or export must
/// never be able to supply it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct OcrApproval {
    endpoint: Url,
    workflow_only: bool,
}

impl OcrApproval {
    fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split_whitespace();
        let workflow_only = match parts.next()? {
            "always" => false,
            "workflow_only" => true,
            _ => return None,
        };
        let endpoint = Url::parse(parts.next()?).ok()?;
        if parts.next().is_some() || !RemoteOcr::accepts(&endpoint) {
            return None;
        }
        Some(Self {
            endpoint,
            workflow_only,
        })
    }
}

impl Default for RemoteOcr {
    fn default() -> Self {
        Self::read(&mut Values::default())
    }
}

impl RemoteOcr {
    /// Check the exact destination and mode after applying saved settings.
    pub fn approves(&self, endpoint: &Url, workflow_only: bool) -> bool {
        self.approval.as_ref().is_some_and(|choice| {
            choice.workflow_only == workflow_only && choice.endpoint == *endpoint
        })
    }

    /// A base address is used to build the service paths. A key belongs in
    /// the request header, never in the address that the API shows.
    pub fn accepts(url: &Url) -> bool {
        matches!(url.scheme(), "http" | "https")
            && url.has_host()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
    }

    fn read(values: &mut Values) -> Self {
        use crate::value::RemoteMode;

        const APPROVAL: &str = "DEPAPER_REMOTE_OCR_APPROVAL";
        let approval = values.get_filled::<String>(APPROVAL).and_then(|text| {
            let choice = OcrApproval::parse(&text);
            if choice.is_none() {
                values.problems.push(format!(
                    "{APPROVAL} needs always or workflow_only followed by a space and the exact HTTP or HTTPS base address"
                ));
            }
            choice
        });
        let endpoint = values.get::<Url>("PAPERLESS_REMOTE_OCR_ENDPOINT").filter(|url| {
            if Self::accepts(url) {
                return true;
            }
            values.problems.push(
                "PAPERLESS_REMOTE_OCR_ENDPOINT needs an HTTP or HTTPS base address without credentials, query or fragment".into(),
            );
            false
        });
        Self {
            azure: values
                .get_filled::<String>("PAPERLESS_REMOTE_OCR_ENGINE")
                .as_deref()
                == Some("azureai"),
            endpoint,
            api_key: values
                .get_filled::<String>("PAPERLESS_REMOTE_OCR_API_KEY")
                .map(Password::new),
            workflow_only: values.get_or::<RemoteMode>("PAPERLESS_REMOTE_OCR_MODE", "always")
                == RemoteMode::WorkflowOnly,
            allow_internal: values.get_or("PAPERLESS_REMOTE_OCR_ALLOW_INTERNAL_ENDPOINTS", "true"),
            approval,
        }
    }
}

/// How the text of a document is read and how archive files are made.
#[derive(Clone, Debug, PartialEq)]
pub struct Ocr {
    pub barcode_split: bool,
    pub barcode_separator: String,
    pub barcode_retain: bool,
    pub barcode_asn: bool,
    pub barcode_prefix: String,
    pub barcode_tags: bool,
    pub barcode_mapping: String,
    pub barcode_split_tags: bool,
    pub store_barcodes: bool,
    pub barcode_tiff: bool,
    pub barcode_dpi: u32,
    pub barcode_max_pages: u32,
    pub barcode_upscale: f64,
    pub mode: OcrMode,
    /// Tesseract codes, joined with `+`.
    pub language: String,
    /// The names of languages that the start of the container adds, separated by
    /// spaces.
    pub added_languages: String,
    pub archive_files: ArchiveFileGeneration,
    pub output_type: OutputType,
    pub colors: ColorConversion,
    /// Up to [`MOST_DPI`].
    pub image_dpi: Option<NonZeroU32>,
    /// The most pixels of a picture for OCR. 0 is no limit.
    pub max_image_pixels: Option<f64>,
    /// How many of the first pages are read. 0 and less stand for all pages.
    pub pages: i64,
    pub cleaning: Cleaning,
    /// Whether pages that are a little skewed are leveled.
    pub deskew: bool,
    /// Whether pages that lie on their side or on their head are turned.
    pub rotate: bool,
    /// How sure the text recognition must be about the direction.
    pub rotate_threshold: f64,
    /// More options, as the text of a JSON object. It can be empty.
    pub user_arguments: String,
}

impl Settings {
    /// Reads all settings. The result is valid when `values` has no problems.
    pub(crate) fn read(values: &mut Values) -> Self {
        let directories = Directories::read(values);
        let ocr = Ocr::read(values);
        let debug = values.get("PAPERLESS_DEBUG").unwrap_or(false);
        if debug {
            values.warnings.push(
                "PAPERLESS_DEBUG is on, so the console has many more lines; turn it off when you do \
                 not look for a problem"
                    .into(),
            );
        }
        let proxy = Proxy::read(values);
        Self {
            secret_key: values.secret_key(),
            debug,
            ptah: values.get_filled("DEPAPER_PTAH"),
            web: values.get_filled("DEPAPER_WEB_DIR"),
            time_zone: values.get("PAPERLESS_TIME_ZONE").unwrap_or(TimeZone::UTC),
            listen: Listen::read(values),
            container_folders: ContainerFolder::read_all(values),
            database: database::read(values, &directories.data),
            automatic: Automatic::read(values, &directories.data),
            log_files: LogSettings::read(values, &directories.data),
            directories,
            mail_providers: MailProviders::read(values, &proxy),
            proxy,
            sign_in: SignIn::read(values),
            accounts: Accounts::read(values),
            administrator: Administrator::read(values),
            app_title: values.get_filled("PAPERLESS_APP_TITLE"),
            app_logo: values.get_filled("PAPERLESS_APP_LOGO"),
            keeps_history: values.get("PAPERLESS_AUDIT_LOG_ENABLED").unwrap_or(true),
            update_check: values.get("PAPERLESS_ENABLE_UPDATE_CHECK"),
            trash_delay: values
                .get("PAPERLESS_EMPTY_TRASH_DELAY")
                .map_or(30, |days: i64| days.max(1)),
            trash_schedule: values.get_or("PAPERLESS_EMPTY_TRASH_TASK_CRON", "0 1 * * *"),
            mail_schedule: values.get("PAPERLESS_EMAIL_TASK_CRON"),
            sanity_schedule: values.get_or("PAPERLESS_SANITY_TASK_CRON", "30 0 * * sun"),
            embedding_schedule: values.get_or("PAPERLESS_LLM_INDEX_TASK_CRON", "10 2 * * *"),
            bundle_schedule: values.get_or("PAPERLESS_SHARE_LINK_BUNDLE_CLEANUP_CRON", "0 2 * * *"),
            workflow_schedule: values.get_or("PAPERLESS_WORKFLOW_SCHEDULED_TASK_CRON", "5 * * * *"),
            search_language: values
                .get_filled("PAPERLESS_SEARCH_LANGUAGE")
                .or_else(|| Language::of_text_recognition(&ocr.language)),
            search_threshold: values.get("PAPERLESS_ADVANCED_FUZZY_SEARCH_THRESHOLD"),
            dates: Dates::read(values, &ocr.language),
            ocr,
            remote_ocr: RemoteOcr::read(values),
            import: Import::read(values),
            scripts: ImportScripts::read(values),
            consumption: Consumption::read(values),
            connections: Connections::read(values),
            file_name_format: values.get_filled("PAPERLESS_FILENAME_FORMAT"),
            file_names_remove_missing: values
                .get("PAPERLESS_FILENAME_FORMAT_REMOVE_NONE")
                .unwrap_or(false),
            thumbnail_font: values.get_filled("PAPERLESS_THUMBNAIL_FONT_NAME"),
            max_image_pixels: values.get_usable(
                "PAPERLESS_MAX_IMAGE_PIXELS",
                "a whole number from 0",
                |limit: i64| (limit >= 0).then_some(limit),
            ),
            task_workers: values
                .get_usable(
                    "PAPERLESS_TASK_WORKERS",
                    "a positive whole number",
                    |n: i64| u32::try_from(n).ok().filter(|n| *n > 0),
                )
                .unwrap_or(1) as usize,
            threads_per_worker: values.get("PAPERLESS_THREADS_PER_WORKER"),
            compression: values.get("PAPERLESS_ENABLE_COMPRESSION").unwrap_or(true),
            variables: values.variables(),
            without_effect: Vec::new(),
            mail: mail(values),
            decrypt_mail: values
                .get("PAPERLESS_ENABLE_GPG_DECRYPTOR")
                .unwrap_or(false),
            gnupg_home: values
                .get("PAPERLESS_EMAIL_GNUPG_HOME")
                .map(|AbsolutePath(path)| path),
            allows_internal_mail_servers: values
                .get("PAPERLESS_EMAIL_ALLOW_INTERNAL_HOSTS")
                .unwrap_or(true),
            allows_internal_model_servers: values
                .get("PAPERLESS_AI_LLM_ALLOW_INTERNAL_ENDPOINTS")
                .unwrap_or(true),
            model_defaults: values.model_defaults(),
            language_model: LanguageModel::read(values),
            webhook_schemes: values
                .get::<Vec<String>>("PAPERLESS_WEBHOOKS_ALLOWED_SCHEMES")
                .unwrap_or_else(|| vec!["http".into(), "https".into()])
                .into_iter()
                .map(|scheme| scheme.to_ascii_lowercase())
                .collect(),
            webhook_ports: values
                .get("PAPERLESS_WEBHOOKS_ALLOWED_PORTS")
                .unwrap_or_default(),
            webhook_internal: values
                .get("PAPERLESS_WEBHOOKS_ALLOW_INTERNAL_REQUESTS")
                .unwrap_or(false),
        }
    }

    /// The key that signs data which leaves the server. The server needs it.
    /// A command that signs nothing works without it, so that a job which only
    /// prepares the database does not have to know the key.
    pub fn secret_key(&self) -> Result<&SecretKey, Problems> {
        let key = self.secret_key.as_ref();
        key.map_err(|reason| Problems(vec![reason.clone()]))
    }
}

impl Listen {
    pub(crate) fn read(values: &mut Values) -> Self {
        let address = values
            .get("GRANIAN_HOST")
            .or(values.get_filled("PAPERLESS_BIND_ADDR"));
        let port = values.get_filled("GRANIAN_PORT").map(|Port(port)| port);
        let own = match values.get_filled("PAPERLESS_PORT") {
            Some(OwnPort::Port(port)) => Some(port),
            Some(OwnPort::OfKubernetes) => {
                values.warnings.push(
                    "PAPERLESS_PORT has the address of a service of Kubernetes, which has no \
                     effect; set GRANIAN_PORT for another port than 8000"
                        .into(),
                );
                None
            }
            None => None,
        };
        Self {
            address: address.unwrap_or(Ipv6Addr::UNSPECIFIED.into()),
            port: port.or(own).unwrap_or(8000),
        }
    }
}

impl Directories {
    fn read(values: &mut Values) -> Self {
        let home = Path::new(INSTALLATION);
        // The usual folder would get a new and empty archive.
        for (name, folder) in [
            ("PAPERLESS_DATA_DIR", "data"),
            ("PAPERLESS_MEDIA_ROOT", "media"),
        ] {
            values.refuse_empty(name, &home.join(folder).display().to_string());
        }
        let data = values.get_filled("PAPERLESS_DATA_DIR");
        let data = data.unwrap_or_else(|| home.join("data"));
        let media = values.get_filled("PAPERLESS_MEDIA_ROOT");
        let media = media.unwrap_or_else(|| home.join("media"));
        let consumption = values.get_filled::<PathBuf>("PAPERLESS_CONSUMPTION_DIR");
        // Two names for the same. The first one wins.
        let trash = ["PAPERLESS_TRASH_DIR", "PAPERLESS_EMPTY_TRASH_DIR"]
            .into_iter()
            .find_map(|name| Some((name, values.get_filled(name)?)));
        let mut needed = vec![
            ("PAPERLESS_DATA_DIR", data.clone()),
            ("PAPERLESS_MEDIA_ROOT", media.clone()),
        ];
        needed.extend(Some("PAPERLESS_CONSUMPTION_DIR").zip(consumption.clone()));
        needed.extend(trash.clone());
        Self {
            data,
            media,
            consumption: consumption.unwrap_or_else(|| home.join("consume")),
            scratch: values
                .get_filled("PAPERLESS_SCRATCH_DIR")
                .unwrap_or_else(scratch),
            trash: trash.map(|(_, folder)| folder),
            needed,
        }
    }
}

const LOG_FOLDER: &str = "PAPERLESS_LOGGING_DIR";

impl LogSettings {
    fn read(values: &mut Values, data: &Path) -> Self {
        Self {
            folder: values
                .get_filled(LOG_FOLDER)
                .unwrap_or_else(|| data.join("log")),
            size: values
                .get("PAPERLESS_LOGROTATE_MAX_SIZE")
                .unwrap_or(1024 * 1024),
            older_files: values.get("PAPERLESS_LOGROTATE_MAX_BACKUPS").unwrap_or(20),
        }
    }
}

fn scratch() -> PathBuf {
    std::env::temp_dir().join("paperless")
}

impl Container {
    pub(crate) fn read(values: &mut Values) -> Self {
        Self {
            is_container: values.get("DEPAPER_CONTAINER").unwrap_or(false),
            user: ContainerUser {
                uid: values.get_filled("USERMAP_UID").map(|Id(id)| id),
                gid: values.get_filled("USERMAP_GID").map(|Id(id)| id),
            },
            folders: ContainerFolder::read_all(values),
        }
    }
}

impl ContainerFolder {
    fn read_all(values: &mut Values) -> Vec<Self> {
        let home = Path::new(INSTALLATION);
        let of_settings = [
            ("PAPERLESS_DATA_DIR", home.join("data"), true),
            ("PAPERLESS_MEDIA_ROOT", home.join("media"), true),
            ("PAPERLESS_CONSUMPTION_DIR", home.join("consume"), false),
            ("PAPERLESS_SCRATCH_DIR", scratch(), false),
        ];
        let of_settings = of_settings.map(|(setting, default, keeps_documents)| Self {
            path: values
                .get_filled(setting)
                .map_or(default, |AbsolutePath(path)| path),
            setting: Some(setting),
            keeps_documents,
            is_private: false,
        });
        // The usual one is in the data folder.
        let log = values.get_filled(LOG_FOLDER);
        let log = log.map(|AbsolutePath(path)| Self {
            path,
            setting: Some(LOG_FOLDER),
            keeps_documents: false,
            is_private: false,
        });
        // For exports, and for the keys of encrypted mail.
        let fixed = [("export", false), (".gnupg", true)].map(|(name, is_private)| Self {
            path: home.join(name),
            setting: None,
            keeps_documents: false,
            is_private,
        });
        of_settings.into_iter().chain(log).chain(fixed).collect()
    }
}

/// The two applications an administrator can register for fetching mail.
/// A callback always uses the configured public address, never the Host header.
#[derive(Clone, Debug)]
pub struct MailProviders {
    pub callback: Option<String>,
    pub gmail: Option<MailClient>,
    pub outlook: Option<MailClient>,
}

#[derive(Clone, Debug)]
pub struct MailClient {
    pub client_id: String,
    pub secret: Password,
}

impl MailProviders {
    fn read(values: &mut Values, proxy: &Proxy) -> Self {
        const BASE: &str = "PAPERLESS_OAUTH_CALLBACK_BASE_URL";
        let base = values.get_filled::<Url>(BASE);
        let callback = base.as_ref().or(proxy.url.as_ref()).and_then(|url| {
            if !matches!(url.scheme(), "http" | "https")
                || !url.username().is_empty() || url.password().is_some()
                || url.query().is_some() || url.fragment().is_some()
            {
                if base.is_some() {
                    values.problems.push(format!("{BASE} needs an HTTP or HTTPS address without credentials, query or fragment"));
                }
                return None;
            }
            let prefix = proxy.base_path.as_str();
            let root = url.as_str().trim_end_matches('/');
            let root = root.strip_suffix(prefix).unwrap_or(root);
            Some(format!("{root}{prefix}/api/oauth/callback/"))
        });
        let mut client = |id, key| {
            let client_id = values.get_filled::<String>(id);
            let secret = values.get_filled::<String>(key);
            Some(MailClient {
                client_id: client_id?,
                secret: Password::new(secret?),
            })
        };
        Self {
            callback,
            gmail: client(
                "PAPERLESS_GMAIL_OAUTH_CLIENT_ID",
                "PAPERLESS_GMAIL_OAUTH_CLIENT_SECRET",
            ),
            outlook: client(
                "PAPERLESS_OUTLOOK_OAUTH_CLIENT_ID",
                "PAPERLESS_OUTLOOK_OAUTH_CLIENT_SECRET",
            ),
        }
    }
}

impl Proxy {
    fn read(values: &mut Values) -> Self {
        Self {
            url: values.get_filled("PAPERLESS_URL"),
            allowed_hosts: values.get("PAPERLESS_ALLOWED_HOSTS"),
            csrf_trusted_origins: values
                .get("PAPERLESS_CSRF_TRUSTED_ORIGINS")
                .unwrap_or_default(),
            // The reference trusts http://localhost:8000 here. That serves its
            // development and nobody else, see #31.
            cors_allowed_origins: values
                .get("PAPERLESS_CORS_ALLOWED_HOSTS")
                .unwrap_or_default(),
            trusted_proxies: values.get("PAPERLESS_TRUSTED_PROXIES").unwrap_or_default(),
            trusted_proxy_count: values.get("PAPERLESS_ALLAUTH_TRUSTED_PROXY_COUNT"),
            client_address_header: values.get_filled("PAPERLESS_ALLAUTH_TRUSTED_CLIENT_IP_HEADER"),
            use_forwarded_host: values.get("PAPERLESS_USE_X_FORWARD_HOST").unwrap_or(false),
            use_forwarded_port: values.get("PAPERLESS_USE_X_FORWARD_PORT").unwrap_or(false),
            https_header: values.get("PAPERLESS_PROXY_SSL_HEADER"),
            base_path: values
                .get("PAPERLESS_FORCE_SCRIPT_NAME")
                .unwrap_or_default(),
            static_url: values.get_filled("PAPERLESS_STATIC_URL"),
            cookie_prefix: values
                .get("PAPERLESS_COOKIE_PREFIX")
                .map(|CookiePrefix(prefix)| prefix)
                .unwrap_or_default(),
            cookie_secure: values.get("PAPERLESS_COOKIE_SECURE").unwrap_or(false),
        }
    }
}

impl SignIn {
    fn read(values: &mut Values) -> Self {
        let remote_user = values
            .get("PAPERLESS_ENABLE_HTTP_REMOTE_USER")
            .unwrap_or(false);
        let remote_user_api = values
            .get("PAPERLESS_ENABLE_HTTP_REMOTE_USER_API")
            .unwrap_or(false);
        let remote_header = remote_header(values, remote_user || remote_user_api);
        Self {
            remote_user,
            remote_user_api,
            remote_header,
            auto_login: values.get_filled("PAPERLESS_AUTO_LOGIN_USERNAME"),
            token_rate: values
                .get_filled("PAPERLESS_TOKEN_THROTTLE_RATE")
                .unwrap_or(Rate {
                    count: 5,
                    period: Duration::from_mins(1),
                }),
            remember: values
                .get("PAPERLESS_ACCOUNT_SESSION_REMEMBER")
                .unwrap_or(true),
            // Three weeks.
            session_age: Duration::from_secs(
                values
                    .get("PAPERLESS_SESSION_COOKIE_AGE")
                    .unwrap_or(1_814_400),
            ),
            session_cleanup: values.get_or("PAPERLESS_SESSION_CLEANUP_TASK_CRON", "0 3 * * *"),
            logout_redirect_url: values.get_filled("PAPERLESS_LOGOUT_REDIRECT_URL"),
            disable_passwords: values
                .get("PAPERLESS_DISABLE_REGULAR_LOGIN")
                .unwrap_or(false),
            redirect_to_provider: values
                .get("PAPERLESS_REDIRECT_LOGIN_TO_SSO")
                .unwrap_or(false),
            providers: crate::providers::providers(values),
            provider_sign_up: values
                .get("PAPERLESS_SOCIALACCOUNT_ALLOW_SIGNUPS")
                .unwrap_or(true),
            automatic_sign_up: values.get("PAPERLESS_SOCIAL_AUTO_SIGNUP").unwrap_or(false),
            provider_groups: values
                .get("PAPERLESS_SOCIAL_ACCOUNT_DEFAULT_GROUPS")
                .unwrap_or_default(),
            sync_groups: values
                .get("PAPERLESS_SOCIAL_ACCOUNT_SYNC_GROUPS")
                .unwrap_or(false),
            group_claim: values.get_or("PAPERLESS_SOCIAL_ACCOUNT_SYNC_GROUPS_CLAIM", "groups"),
            staff_group: values.get_filled("PAPERLESS_SOCIAL_ACCOUNT_SYNC_STAFF_GROUP"),
            superuser_group: values.get_filled("PAPERLESS_SOCIAL_ACCOUNT_SYNC_SUPERUSER_GROUP"),
            trusted_methods: values.get_or("PAPERLESS_SOCIAL_ACCOUNT_MFA_TRUSTED_AMR", "mfa"),
        }
    }
}

/// Convert once, at startup. Never normalize the names on incoming requests.
fn remote_header(values: &mut Values, enabled: bool) -> String {
    const SETTING: &str = "PAPERLESS_HTTP_REMOTE_USER_HEADER_NAME";
    let cgi: String = values
        .get(SETTING)
        .unwrap_or_else(|| "HTTP_REMOTE_USER".into());
    if let Some(name) = cgi.strip_prefix("HTTP_")
        && !name.is_empty()
        && name.len() <= 255
        && name
            .bytes()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
    {
        return name.replace('_', "-").to_ascii_lowercase();
    }
    if enabled {
        values.problems.push(format!(
            "{SETTING} needs a CGI header name such as HTTP_REMOTE_USER"
        ));
    }
    String::new()
}

pub(crate) const PROTOCOLS: &[(&str, bool)] = &[("https", true), ("http", false)];
pub(crate) const CONFIRMATIONS: &[(&str, Confirmation)] = &[
    ("optional", Confirmation::Optional),
    ("mandatory", Confirmation::Required),
    ("none", Confirmation::Off),
];

impl Accounts {
    fn read(values: &mut Values) -> Self {
        Self {
            allow_sign_up: values
                .get("PAPERLESS_ACCOUNT_ALLOW_SIGNUPS")
                .unwrap_or(false),
            default_groups: values
                .get("PAPERLESS_ACCOUNT_DEFAULT_GROUPS")
                .unwrap_or_default(),
            https_links: choice(values, "PAPERLESS_ACCOUNT_DEFAULT_HTTP_PROTOCOL", PROTOCOLS),
            confirmation: choice(
                values,
                "PAPERLESS_ACCOUNT_EMAIL_VERIFICATION",
                CONFIRMATIONS,
            ),
            answers_unknown_addresses: values
                .get("PAPERLESS_ACCOUNT_EMAIL_UNKNOWN_ACCOUNTS")
                .unwrap_or(true),
        }
    }
}

/// The meaning of a word. The first one is the default.
fn choice<T: Copy>(values: &mut Values, name: &'static str, words: &[(&str, T)]) -> T {
    let default = words[0].1;
    if !values.is_filled(name) {
        return default;
    }
    let names: Vec<_> = words.iter().map(|(word, _)| *word).collect();
    let meaning = |text: String| {
        let text = text.trim().to_lowercase();
        let word = words.iter().find(|(word, _)| *word == text);
        word.map(|(_, meaning)| *meaning)
    };
    let expected = format!("one of {}", names.join(", "));
    let meaning = values.get_usable(name, &expected, meaning);
    meaning.unwrap_or(default)
}

fn mail(values: &mut Values) -> MailSettings {
    let defaults = MailSettings::default();
    let password: Option<String> = values.get_filled("PAPERLESS_EMAIL_HOST_PASSWORD");
    let starts_later = values.get("PAPERLESS_EMAIL_USE_TLS").unwrap_or(false);
    let from_start = values.get("PAPERLESS_EMAIL_USE_SSL").unwrap_or(false);
    let settings = MailSettings {
        host: values
            .get_filled("PAPERLESS_EMAIL_HOST")
            .unwrap_or(defaults.host),
        port: values
            .get("PAPERLESS_EMAIL_PORT")
            .map_or(defaults.port, |Port(port)| port),
        user: values
            .get_filled("PAPERLESS_EMAIL_HOST_USER")
            .unwrap_or_default(),
        password: password
            .map(depaper_mail::Password::new)
            .unwrap_or_default(),
        sender: values.get_filled("PAPERLESS_EMAIL_FROM"),
        encryption: match (starts_later, from_start) {
            (false, false) => Encryption::Off,
            (true, false) => Encryption::StartTls,
            (false, true) => Encryption::Tls,
            (true, true) => Encryption::Both,
        },
        certificates: values
            .get("PAPERLESS_EMAIL_CERTIFICATE_LOCATION")
            .map(|ExistingFile(path)| path),
    };
    values.warnings.extend(settings.warnings());
    settings
}

impl Administrator {
    fn read(values: &mut Values) -> Self {
        let mut password = |name| values.get_filled::<String>(name).map(Password::new);
        Self {
            password: password("PAPERLESS_ADMIN_PASSWORD"),
            password_for_command: password("DJANGO_SUPERUSER_PASSWORD"),
            name: values.get_filled("PAPERLESS_ADMIN_USER"),
            mail_address: values
                .get_filled("PAPERLESS_ADMIN_MAIL")
                .unwrap_or_else(|| "root@localhost".into()),
        }
    }
}

impl Connections {
    fn read(values: &mut Values) -> Self {
        Self {
            most: values.get_filled("DEPAPER_MAX_CONNECTIONS"),
            most_of_address: values.get_filled("DEPAPER_MAX_CONNECTIONS_PER_ADDRESS"),
        }
    }
}

impl Consumption {
    fn read(values: &mut Values) -> Self {
        // The clock of the program cannot count very long times.
        const LONGEST: f64 = 365.0 * 24.0 * 3600.0;
        let time = |seconds: Option<f64>| {
            let seconds = seconds.filter(|seconds| *seconds > 0.0)?;
            Some(Duration::from_secs_f64(seconds.min(LONGEST)))
        };
        let delay = values.get_or("PAPERLESS_CONSUMER_STABILITY_DELAY", "5");
        let is_recursive = values.get("PAPERLESS_CONSUMER_RECURSIVE").unwrap_or(false);
        let collate = values
            .get("PAPERLESS_CONSUMER_ENABLE_COLLATE_DOUBLE_SIDED")
            .unwrap_or(false);
        let name = values
            .get_filled("PAPERLESS_CONSUMER_COLLATE_DOUBLE_SIDED_SUBDIR_NAME")
            .unwrap_or_else(|| "double-sided".to_owned());
        let texts = |texts: Option<JsonTexts>| texts.map_or_else(Vec::new, |JsonTexts(all)| all);
        Self {
            is_on: !values
                .get_filled("PAPERLESS_CONSUMER_DISABLE")
                .unwrap_or(false),
            interval: time(values.get("PAPERLESS_CONSUMER_POLLING_INTERVAL")),
            delay: time(Some(delay)).unwrap_or_default(),
            is_recursive,
            two_sided: (is_recursive && collate).then_some(name),
            two_sided_tiff: values
                .get("PAPERLESS_CONSUMER_COLLATE_DOUBLE_SIDED_TIFF_SUPPORT")
                .unwrap_or(false),
            makes_tags_of_folders: values
                .get("PAPERLESS_CONSUMER_SUBDIRS_AS_TAGS")
                .unwrap_or(false),
            ignored_files: texts(values.get("PAPERLESS_CONSUMER_IGNORE_PATTERNS")),
            ignored_folders: texts(values.get("PAPERLESS_CONSUMER_IGNORE_DIRS")),
        }
    }
}

impl Import {
    fn read(values: &mut Values) -> Self {
        const MEBIBYTE: u64 = 1024 * 1024;
        let time = values.get("PAPERLESS_WORKER_TIMEOUT").unwrap_or(1800i64);
        let largest = values.get_filled::<u32>("DEPAPER_MAX_UPLOAD_SIZE");
        Self {
            deletes_duplicates: values
                .get("PAPERLESS_CONSUMER_DELETE_DUPLICATES")
                .unwrap_or(false),
            time: u64::try_from(time)
                .ok()
                .filter(|seconds| *seconds > 0)
                .map(Duration::from_secs),
            largest_upload: largest
                .filter(|size| *size > 0)
                .map(|size| u64::from(size) * MEBIBYTE),
            takes_office_files: values.get("PAPERLESS_TIKA_ENABLED").unwrap_or(true),
            mail_layout: values
                .get("PAPERLESS_EMAIL_PARSE_DEFAULT_LAYOUT")
                .unwrap_or(MailLayout::HeaderFirst),
            expression_time: expression_time(values),
        }
    }
}

impl Dates {
    fn read(values: &mut Values, ocr_language: &str) -> Self {
        let order = date_order(values, "PAPERLESS_DATE_ORDER", "DMY counts");
        let order = order.unwrap_or(DateOrder::DMY);
        let without = "no name of a file is searched for a date";
        let languages = values
            .get_filled("PAPERLESS_DATE_PARSER_LANGUAGES")
            .unwrap_or_else(|| Languages::of_text_recognition(ocr_language));
        Self {
            order,
            order_in_file_names: date_order(values, "PAPERLESS_FILENAME_DATE_ORDER", without),
            ignored: ignored_dates(values, order, &languages),
            suggested: values
                .get("PAPERLESS_NUMBER_OF_SUGGESTED_DATES")
                .map_or(3, |number: i64| usize::try_from(number).unwrap_or(0)),
            languages,
        }
    }
}

impl Automatic {
    fn read(values: &mut Values, data: &Path) -> Self {
        const LIMIT: &str = "PAPERLESS_CLASSIFIER_MATCH_THRESHOLD";
        let old = values.get_filled("PAPERLESS_MODEL_FILE");
        let old = old.unwrap_or_else(|| data.join("classification_model.pickle"));
        let limit = values.get::<f64>(LIMIT).unwrap_or(0.3);
        if limit > 1.0 {
            values.warnings.push(format!(
                "{LIMIT}={limit} is more than 1, so no correspondent, document type or storage \
                 path is ever certain enough for an automatic assignment"
            ));
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "nobody sees the difference"
        )]
        Self {
            schedule: values.get_or("PAPERLESS_TRAIN_TASK_CRON", "5 */1 * * *"),
            folder: old.with_extension("depaper"),
            limit: limit.max(0.0) as f32,
        }
    }
}

/// The reference starts with a wrong order too, so this is no reason to stop.
fn date_order(values: &mut Values, name: &'static str, without: &str) -> Option<DateOrder> {
    let text: String = values.get_filled(name)?;
    let order = text.parse();
    if order.is_err() {
        values.warnings.push(format!(
            "{name} has no effect, because it must have each of the letters D, M and Y once, for \
             example YMD; so {without}"
        ));
    }
    order.ok()
}

fn ignored_dates(values: &mut Values, order: DateOrder, languages: &Languages) -> BTreeSet<Date> {
    const NAME: &str = "PAPERLESS_IGNORE_DATES";
    let text: String = values.get(NAME).unwrap_or_default();
    let now = TimeZone::UTC.to_datetime(jiff::Timestamp::now());
    let this_year = i32::from(now.year());
    let mut ignored = BTreeSet::new();
    for (place, entry) in (1..).zip(text.split(',')) {
        if entry.trim().is_empty() {
            continue;
        }
        match depaper_dates::read(entry, order, languages) {
            Ok(date) => {
                let year = date.year();
                if year > this_year && !entry.contains(&year.to_string()) {
                    values.warnings.push(format!(
                        "the entry at place {place} in {NAME} is a day of the year {year}; for an \
                         earlier one, write the year with four digits"
                    ));
                }
                ignored.insert(date);
            }
            Err(error) => values.problems.push(format!(
                "{NAME} has a wrong entry at place {place}: {error}; write the dates in the order \
                 {order}, with commas between them, for example 03.04.2021,2019-12-31"
            )),
        }
    }
    ignored
}

fn expression_time(values: &mut Values) -> Duration {
    const NAME: &str = "PAPERLESS_MATCH_REGEX_TIMEOUT_SECONDS";
    const DEFAULT: Duration = Duration::from_millis(100);
    const LONGEST: Duration = Duration::from_hours(1);
    let Some(seconds) = values.get::<f64>(NAME) else {
        return DEFAULT;
    };
    match Duration::try_from_secs_f64(seconds) {
        Ok(time) if !time.is_zero() => time.min(LONGEST),
        Err(_) if seconds > 0.0 => LONGEST,
        _ => {
            values.warnings.push(format!(
                "{NAME}={seconds} leaves no time for any expression, so Depaper uses 0.1"
            ));
            DEFAULT
        }
    }
}

impl Ocr {
    fn read(values: &mut Values) -> Self {
        let advice = match values.get::<String>("PAPERLESS_OCR_MODE").as_deref() {
            Some("skip") => Some("skip is deprecated, write auto instead"),
            Some("skip_noarchive") => Some(
                "skip_noarchive is deprecated, write auto instead, and set \
                 PAPERLESS_ARCHIVE_FILE_GENERATION=never if you do not want archive files",
            ),
            _ => None,
        };
        let warning = advice.map(|advice| format!("PAPERLESS_OCR_MODE={advice}"));
        values.warnings.extend(warning);
        // A message names the ones that nobody knows.
        let added: String = values.get("PAPERLESS_OCR_LANGUAGES").unwrap_or_default();
        for language in added.split_whitespace() {
            values.hide("PAPERLESS_OCR_LANGUAGES", language);
        }
        let settings = Self {
            mode: values.get("PAPERLESS_OCR_MODE").unwrap_or(OcrMode::Auto),
            language: values
                .get("PAPERLESS_OCR_LANGUAGE")
                .map_or_else(|| "eng".into(), |LanguageCodes(codes)| codes),
            added_languages: added,
            archive_files: values
                .get("PAPERLESS_ARCHIVE_FILE_GENERATION")
                .unwrap_or(ArchiveFileGeneration::Auto),
            output_type: values
                .get("PAPERLESS_OCR_OUTPUT_TYPE")
                .unwrap_or(OutputType::PdfA),
            colors: values
                .get_usable(
                    "PAPERLESS_OCR_COLOR_CONVERSION_STRATEGY",
                    "RGB, LeaveColorUnchanged, UseDeviceIndependentColor, Gray or CMYK",
                    |text: String| ColorConversion::parse(&text).ok(),
                )
                .unwrap_or(ColorConversion::Rgb),
            image_dpi: values.get_usable(
                "PAPERLESS_OCR_IMAGE_DPI",
                &format!("a whole number from 1 to {MOST_DPI}"),
                |number: i64| {
                    let number = u32::try_from(number).ok()?;
                    NonZeroU32::new(number).filter(|_| number <= MOST_DPI)
                },
            ),
            max_image_pixels: values.get_usable(
                "PAPERLESS_OCR_MAX_IMAGE_PIXELS",
                "a number from 0",
                |pixels: f64| (pixels >= 0.0).then_some(pixels),
            ),
            pages: values.get("PAPERLESS_OCR_PAGES").unwrap_or(0),
            barcode_split: values
                .get("PAPERLESS_CONSUMER_ENABLE_BARCODES")
                .unwrap_or(false),
            barcode_separator: values
                .get("PAPERLESS_CONSUMER_BARCODE_STRING")
                .unwrap_or_else(|| "PATCHT".into()),
            barcode_retain: values
                .get("PAPERLESS_CONSUMER_BARCODE_RETAIN_SPLIT_PAGES")
                .unwrap_or(false),
            barcode_asn: values
                .get("PAPERLESS_CONSUMER_ENABLE_ASN_BARCODE")
                .unwrap_or(false),
            barcode_prefix: values
                .get("PAPERLESS_CONSUMER_ASN_BARCODE_PREFIX")
                .unwrap_or_else(|| "ASN".into()),
            barcode_tags: values
                .get("PAPERLESS_CONSUMER_ENABLE_TAG_BARCODE")
                .unwrap_or(false),
            barcode_mapping: values
                .get("PAPERLESS_CONSUMER_TAG_BARCODE_MAPPING")
                .map_or_else(
                    || r#"{"TAG:(.*)": "\\g<1>"}"#.into(),
                    |TagMapping(text)| text,
                ),
            barcode_split_tags: values
                .get("PAPERLESS_CONSUMER_TAG_BARCODE_SPLIT")
                .unwrap_or(false),
            store_barcodes: values
                .get("PAPERLESS_CONSUMER_STORE_BARCODE_VALUES")
                .unwrap_or(false),
            barcode_tiff: values
                .get("PAPERLESS_CONSUMER_BARCODE_TIFF_SUPPORT")
                .unwrap_or(false),
            barcode_dpi: values
                .get_usable(
                    "PAPERLESS_CONSUMER_BARCODE_DPI",
                    "a positive whole number",
                    |dpi: i64| u32::try_from(dpi).ok().filter(|n| *n > 0),
                )
                .unwrap_or(300),
            barcode_max_pages: values
                .get_usable(
                    "PAPERLESS_CONSUMER_BARCODE_MAX_PAGES",
                    "a whole number from 0",
                    |pages: i64| u32::try_from(pages).ok(),
                )
                .unwrap_or(0),
            barcode_upscale: values
                .get_usable(
                    "PAPERLESS_CONSUMER_BARCODE_UPSCALE",
                    "a number from 0",
                    |scale: f64| (scale.is_finite() && scale >= 0.0).then_some(scale),
                )
                .unwrap_or(0.0),
            cleaning: values.get("PAPERLESS_OCR_CLEAN").unwrap_or(Cleaning::Clean),
            deskew: values.get("PAPERLESS_OCR_DESKEW").unwrap_or(true),
            rotate: values.get("PAPERLESS_OCR_ROTATE_PAGES").unwrap_or(true),
            rotate_threshold: values
                .get_usable(
                    "PAPERLESS_OCR_ROTATE_PAGES_THRESHOLD",
                    "a number from 0",
                    |AnyNumber(number)| (number.is_finite() && number >= 0.0).then_some(number),
                )
                .unwrap_or(12.0),
            user_arguments: values
                .get("PAPERLESS_OCR_USER_ARGS")
                .map_or_else(String::new, |OptionalJson(text)| text),
        };
        // The processor falls back to English for an empty language.
        if settings.language.trim().is_empty() && values.is_set("PAPERLESS_OCR_LANGUAGE") {
            values.without_effect.push("PAPERLESS_OCR_LANGUAGE".into());
        }
        settings
    }
}
