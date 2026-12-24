use std::net::{IpAddr, Ipv6Addr};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::time::Duration;

use depaper_database::{DatabaseSettings, Password};
use depaper_search::Language;
use jiff::tz::TimeZone;
use url::Url;

use crate::database;
use crate::sources::Values;
use crate::value::{
    AbsolutePath, AnyNumber, CookiePrefix, ExistingFile, Id, OptionalJson, OwnPort,
};
use crate::value::{Port, Value};
use crate::{
    ArchiveFileGeneration, BasePath, Cleaning, ColorConversion, HttpsHeader, INSTALLATION, OcrMode,
    OutputType, Problems, Rate, Schedule, SecretKey,
};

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
    pub proxy: Proxy,
    pub sign_in: SignIn,
    pub administrator: Administrator,
    pub app_title: Option<String>,
    pub app_logo: Option<String>,
    /// Whether the history gets the changes of documents.
    pub keeps_history: bool,
    /// Whether to look for new versions. Without it, each user decides.
    pub update_check: Option<bool>,
    /// How many days a deleted document stays in the trash.
    pub trash_delay: i64,
    /// Whether the archive keeps the history of documents.
    pub audit_log: bool,
    pub ocr: Ocr,
    pub import: Import,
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
    /// How many pages of one document are read at the same time. Without it,
    /// the number depends on the processor.
    pub threads_per_worker: Option<u32>,
    /// Additional certificates for connections to mail servers.
    pub email_certificates: Option<PathBuf>,
    /// The names of all variables `PAPERLESS_…` in the environment and in the
    /// configuration file, in their order.
    pub variables: Vec<String>,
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
    /// The folders that must exist before a start, with their settings: those
    /// that every installation has, and those that a setting names.
    pub needed: Vec<(&'static str, PathBuf)>,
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
    pub token_rate: Rate,
    /// Whether the session survives the end of the browser.
    pub remember: bool,
    pub session_age: Duration,
    pub session_cleanup: Schedule,
    pub logout_redirect_url: Option<String>,
    pub disable_passwords: bool,
    pub redirect_to_provider: bool,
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
}

/// How the text of a document is read and how archive files are made.
#[derive(Clone, Debug, PartialEq)]
pub struct Ocr {
    pub mode: OcrMode,
    /// Tesseract codes, joined with `+`.
    pub language: String,
    pub archive_files: ArchiveFileGeneration,
    pub output_type: OutputType,
    pub colors: ColorConversion,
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
                "PAPERLESS_DEBUG is on, so the log has much more lines; turn it off when you do \
                 not look for a problem"
                    .into(),
            );
        }
        Self {
            secret_key: values.secret_key(),
            debug,
            ptah: values.get_filled("DEPAPER_PTAH"),
            web: values.get_filled("DEPAPER_WEB_DIR"),
            time_zone: values.get("PAPERLESS_TIME_ZONE").unwrap_or(TimeZone::UTC),
            listen: Listen::read(values),
            container_folders: ContainerFolder::read_all(values),
            database: database::read(values, &directories.data),
            directories,
            proxy: Proxy::read(values),
            sign_in: SignIn::read(values),
            administrator: Administrator::read(values),
            app_title: values.get_filled("PAPERLESS_APP_TITLE"),
            app_logo: values.get_filled("PAPERLESS_APP_LOGO"),
            keeps_history: values.get("PAPERLESS_AUDIT_LOG_ENABLED").unwrap_or(true),
            update_check: values.get("PAPERLESS_ENABLE_UPDATE_CHECK"),
            trash_delay: values
                .get("PAPERLESS_EMPTY_TRASH_DELAY")
                .map_or(30, |days: i64| days.max(1)),
            audit_log: values.get("PAPERLESS_AUDIT_LOG_ENABLED").unwrap_or(true),
            search_language: values
                .get_filled("PAPERLESS_SEARCH_LANGUAGE")
                .or_else(|| Language::of_text_recognition(&ocr.language)),
            search_threshold: values.get("PAPERLESS_ADVANCED_FUZZY_SEARCH_THRESHOLD"),
            ocr,
            import: Import::read(values),
            thumbnail_font: values.get_filled("PAPERLESS_THUMBNAIL_FONT_NAME"),
            max_image_pixels: values.get("PAPERLESS_MAX_IMAGE_PIXELS"),
            threads_per_worker: values.get("PAPERLESS_THREADS_PER_WORKER"),
            email_certificates: values
                .get("PAPERLESS_EMAIL_CERTIFICATE_LOCATION")
                .map(|ExistingFile(path)| path),
            variables: values.variables(),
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
        needed.extend(trash);
        Self {
            data,
            media,
            consumption: consumption.unwrap_or_else(|| home.join("consume")),
            scratch: values
                .get_filled("PAPERLESS_SCRATCH_DIR")
                .unwrap_or_else(scratch),
            needed,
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
        // For exports, and for the keys of encrypted mail.
        let fixed = [("export", false), (".gnupg", true)].map(|(name, is_private)| Self {
            path: home.join(name),
            setting: None,
            keeps_documents: false,
            is_private,
        });
        of_settings.into_iter().chain(fixed).collect()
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
        Self {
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
        }
    }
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
        // Some messages name only the languages that are missing.
        let languages: Option<String> = values.get("PAPERLESS_OCR_LANGUAGE");
        for language in languages.iter().flat_map(|languages| languages.split('+')) {
            values.hide("PAPERLESS_OCR_LANGUAGE", language);
        }
        Self {
            mode: values.get("PAPERLESS_OCR_MODE").unwrap_or(OcrMode::Auto),
            language: languages.unwrap_or_else(|| "eng".into()),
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
                "a whole number from 1",
                |number: i64| NonZeroU32::new(u32::try_from(number).ok()?),
            ),
            max_image_pixels: values
                .get("PAPERLESS_OCR_MAX_IMAGE_PIXELS")
                .filter(|pixels: &f64| *pixels >= 0.0),
            pages: values.get("PAPERLESS_OCR_PAGES").unwrap_or(0),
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
        }
    }
}
