//! What the settings mean, from the names in the environment to the types.

#[allow(dead_code)]
#[path = "../../database/tests/common/password.rs"]
mod password;

use std::ffi::OsString;
use std::num::NonZeroU32;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use depaper_config::{
    ArchiveFileGeneration, Cleaning, ColorConversion, HttpsHeader, Language, Loaded, OcrMode,
    OutputType, Password, Rate, Settings, load,
};
use depaper_database::{DatabaseSettings, ServerSettings};
use password::random_password;
use tempfile::TempDir;

fn load_text(variables: &[(&str, &str)]) -> Loaded {
    load(
        variables
            .iter()
            .map(|(name, value)| (name.into(), value.into())),
    )
}

fn settings(variables: &[(&str, &str)]) -> Settings {
    load_text(variables).settings.unwrap()
}

fn problem(variables: &[(&str, &str)]) -> String {
    load_text(variables).settings.unwrap_err().to_string()
}

/// A directory for the files that a test names.
struct Files(TempDir);

impl Files {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn write(&self, name: &str, content: impl AsRef<[u8]>) -> String {
        let path = self.0.path().join(name);
        std::fs::write(&path, content).unwrap();
        path.to_str().unwrap().into()
    }
}

#[test]
fn defaults_are_the_ones_of_the_container() {
    let settings = settings(&[]);
    assert!(!settings.debug);
    assert_eq!(settings.time_zone.iana_name(), Some("UTC"));
    assert_eq!(settings.listen.address.to_string(), "::");
    assert_eq!(settings.listen.port, 8000);
    let expected = DatabaseSettings::sqlite("/usr/src/paperless/data/depaper.sqlite3");
    assert_eq!(settings.database, expected);
    assert_eq!(
        settings.directories.media,
        Path::new("/usr/src/paperless/media")
    );
    assert_eq!(
        settings.directories.consumption,
        Path::new("/usr/src/paperless/consume")
    );
    assert_eq!(settings.proxy.allowed_hosts, None);
    assert_eq!(
        settings.sign_in.token_rate,
        Rate {
            count: 5,
            period: Duration::from_secs(60)
        }
    );
    assert_eq!(
        settings.sign_in.session_age,
        Duration::from_secs(21 * 24 * 60 * 60)
    );
    assert!(settings.sign_in.remember);
    assert_eq!((settings.trash_delay, settings.audit_log), (30, true));
    assert_eq!(settings.ocr.mode, OcrMode::Auto);
    assert_eq!(settings.ocr.language, "eng");
    assert_eq!(settings.ocr.archive_files, ArchiveFileGeneration::Auto);
    assert_eq!(settings.ocr.output_type, OutputType::PdfA);
    assert_eq!(settings.ocr.colors, ColorConversion::Rgb);
    assert_eq!(settings.ocr.cleaning, Cleaning::Clean);
    assert!(settings.ocr.deskew && settings.ocr.rotate);
}

#[test]
fn an_old_mode_works_and_the_log_names_the_new_one() {
    for (old, advice) in [
        ("skip", "write auto"),
        ("skip_noarchive", "PAPERLESS_ARCHIVE_FILE_GENERATION=never"),
    ] {
        let loaded = depaper_config::load([("PAPERLESS_OCR_MODE".into(), old.into())]);
        assert_eq!(loaded.settings.unwrap().ocr.mode, OcrMode::Auto);
        let [warning] = &loaded.warnings[..] else {
            panic!("{:?}", loaded.warnings);
        };
        assert!(
            warning.starts_with(&format!("PAPERLESS_OCR_MODE={old} is"))
                && warning.contains(advice),
            "{warning}"
        );
    }
}

#[test]
fn a_command_that_signs_nothing_works_without_the_key() {
    let loaded = settings(&[]);
    let error = loaded.secret_key().unwrap_err().to_string();
    assert!(
        error.starts_with("PAPERLESS_SECRET_KEY is not set"),
        "{error}"
    );
    let key = random_password();
    let loaded = settings(&[("PAPERLESS_SECRET_KEY", &key)]);
    assert_eq!(loaded.secret_key().unwrap().expose(), key);
    assert!(!password::reveals(&format!("{loaded:?}"), &key));
}

#[test]
fn a_secret_file_replaces_the_variable() {
    let files = Files::new();
    let path = files.write("zone", "Europe/Prague");
    let variables = [
        ("PAPERLESS_TIME_ZONE", "UTC"),
        ("PAPERLESS_TIME_ZONE_FILE", &path),
    ];
    let loaded = load_text(&variables);
    let zone = loaded.settings.unwrap().time_zone;
    assert_eq!(zone.iana_name(), Some("Europe/Prague"));
    let both = "PAPERLESS_TIME_ZONE and PAPERLESS_TIME_ZONE_FILE are both set";
    assert!(loaded.warnings[0].contains(both), "{:?}", loaded.warnings);
}

#[test]
fn one_newline_at_the_end_of_a_secret_file_does_not_count() {
    let files = Files::new();
    for (content, expected) in [
        ("a\n", "a"),
        ("a\r\n", "a"),
        ("a\n\n", "a\n"),
        (" a ", " a "),
    ] {
        let path = files.write("title", content);
        let title = settings(&[("PAPERLESS_APP_TITLE_FILE", &path)]).app_title;
        assert_eq!(title.as_deref(), Some(expected));
    }
}

/// A container runtime creates a directory for a file that is not there.
#[test]
fn a_secret_file_that_cannot_be_read_has_no_effect() {
    let files = Files::new();
    let directory = files.0.path().to_str().unwrap();
    for path in ["/nonexistent", directory, ""] {
        let loaded = load_text(&[("PAPERLESS_PORT", "1"), ("PAPERLESS_PORT_FILE", path)]);
        assert_eq!(loaded.settings.unwrap().listen.port, 1);
        let warning = &loaded.warnings[0];
        assert!(
            warning.starts_with("PAPERLESS_PORT_FILE has no effect"),
            "{warning}"
        );
        assert!(path.is_empty() || !warning.contains(path), "{warning}");
    }
}

#[test]
fn two_settings_end_in_file_and_name_no_secret_file() {
    let files = Files::new();
    let path = files.write("model", "content");
    let loaded = load_text(&[
        ("PAPERLESS_MODEL_FILE", &path),
        ("PAPERLESS_OCR_SKIP_ARCHIVE_FILE", "always"),
    ]);
    loaded.settings.unwrap();
    let [replaced, planned] = &loaded.warnings[..] else {
        panic!("{:?}", loaded.warnings)
    };
    assert!(
        replaced.contains("PAPERLESS_ARCHIVE_FILE_GENERATION"),
        "{replaced}"
    );
    assert!(planned.ends_with(": PAPERLESS_MODEL_FILE"), "{planned}");
}

/// The program brings its web interface. The folder belongs to the old
/// installation, and nothing reads or changes it.
#[test]
fn the_folder_for_the_files_of_the_old_interface_is_not_needed() {
    let loaded = load_text(&[("PAPERLESS_STATICDIR", "/does/not/exist")]);
    loaded.settings.unwrap();
    assert_eq!(loaded.warnings, [""; 0]);
    let [note] = &loaded.notes[..] else {
        panic!("{:?}", loaded.notes)
    };
    assert!(
        note.starts_with("Depaper does not need") && note.ends_with(": PAPERLESS_STATICDIR"),
        "{note}"
    );
}

#[test]
fn values_that_are_not_text_are_refused() {
    let bytes = || OsString::from_vec(vec![b'a', 0xff]);
    let files = Files::new();
    let secret = files.write("title", [0xff]);
    let conf = files.write("conf", b"# \xff\nPAPERLESS_APP_TITLE=\xff\n");
    for variable in [
        ("PAPERLESS_APP_TITLE".into(), bytes()),
        ("PAPERLESS_APP_TITLE_FILE".into(), secret.into()),
        ("PAPERLESS_CONFIGURATION_PATH".into(), conf.into()),
    ] {
        // Other programs can have such variables.
        let other = ("OTHER".into(), bytes());
        let error = load([variable, other]).settings.unwrap_err().to_string();
        assert_eq!(
            error,
            "PAPERLESS_APP_TITLE contains bytes that are not valid UTF-8"
        );
    }
}

#[test]
fn the_configuration_file_fills_in_what_is_not_set() {
    let files = Files::new();
    let port = files.write("port", "9000\n");
    let conf = files.write(
        "paperless.conf",
        format!(
            "# comment\nexport PAPERLESS_TIME_ZONE='Europe/Berlin'\nPAPERLESS_PORT_FILE={port}\n\
             PAPERLESS_APP_TITLE=file\nPAPERLESS_OCR_LANGUGE=deu\nnonsense\n"
        ),
    );
    let loaded = load_text(&[
        ("PAPERLESS_CONFIGURATION_PATH", &conf),
        ("PAPERLESS_APP_TITLE", ""),
    ]);
    let settings = loaded.settings.unwrap();
    assert_eq!(settings.time_zone.iana_name(), Some("Europe/Berlin"));
    assert_eq!(settings.listen.port, 9000);
    assert_eq!(settings.app_title, None);
    assert!(loaded.notes[0].contains(&conf), "{:?}", loaded.notes);
    assert!(
        loaded.warnings[0].ends_with("not used: 6"),
        "{:?}",
        loaded.warnings
    );
    assert!(
        loaded.warnings[1].ends_with("PAPERLESS_OCR_LANGUGE"),
        "{:?}",
        loaded.warnings
    );
}

#[test]
fn a_configuration_file_that_is_missing_or_a_directory_does_not_stop_the_start() {
    let files = Files::new();
    for path in [
        "/nonexistent/paperless.conf",
        files.0.path().to_str().unwrap(),
    ] {
        let loaded = load_text(&[("PAPERLESS_CONFIGURATION_PATH", path)]);
        loaded.settings.unwrap();
        assert_eq!(loaded.warnings.len(), 1);
    }
}

#[test]
fn truth_values_have_five_spellings_each() {
    for (texts, expected) in [
        (["true", "1", "t", " Y ", "YES"], true),
        (["false", "0", "F", "n", "No\n"], false),
    ] {
        for text in texts {
            assert_eq!(
                settings(&[("PAPERLESS_COOKIE_SECURE", text)])
                    .proxy
                    .cookie_secure,
                expected
            );
        }
    }
    for text in ["", "on", "2"] {
        let error = problem(&[("PAPERLESS_COOKIE_SECURE", text)]);
        assert!(error.starts_with("PAPERLESS_COOKIE_SECURE is "), "{error}");
    }
}

#[test]
fn numbers_lists_and_json_have_their_types() {
    let settings = settings(&[
        ("PAPERLESS_OCR_IMAGE_DPI", " 300 "),
        ("PAPERLESS_OCR_MAX_IMAGE_PIXELS", "1.5e6"),
        ("PAPERLESS_ALLOWED_HOSTS", " a.test, ,b.test,"),
        (
            "PAPERLESS_PROXY_SSL_HEADER",
            r#"["HTTP_X_FORWARDED_PROTO", "https"]"#,
        ),
        ("PAPERLESS_TOKEN_THROTTLE_RATE", "100/day"),
    ]);
    assert_eq!(settings.ocr.image_dpi, NonZeroU32::new(300));
    assert_eq!(settings.ocr.max_image_pixels, Some(1_500_000.0));
    assert_eq!(settings.proxy.allowed_hosts.unwrap(), ["a.test", "b.test"]);
    let header = HttpsHeader {
        name: "HTTP_X_FORWARDED_PROTO".into(),
        value: "https".into(),
    };
    assert_eq!(settings.proxy.https_header, Some(header));
    let rate = Rate {
        count: 100,
        period: Duration::from_secs(24 * 60 * 60),
    };
    assert_eq!(settings.sign_in.token_rate, rate);
}

#[test]
fn the_search_uses_the_language_of_the_texts_without_its_own() {
    let language = |variables: &[(&str, &str)]| settings(variables).search_language;
    let (ocr, search) = ("PAPERLESS_OCR_LANGUAGE", "PAPERLESS_SEARCH_LANGUAGE");
    assert_eq!(language(&[]), Some(Language::English));
    assert_eq!(language(&[(ocr, "deu+eng")]), Some(Language::German));
    // There are no rules for the forms of Czech words.
    assert_eq!(language(&[(ocr, "ces+eng")]), None);
    assert_eq!(
        language(&[(ocr, "deu"), (search, "nl")]),
        Some(Language::Dutch)
    );
    assert_eq!(
        language(&[(ocr, "deu"), (search, "")]),
        Some(Language::German)
    );
}

#[test]
fn a_wrong_value_names_the_variable() {
    for (name, value) in [
        ("PAPERLESS_AI_LLM_EXTRA_PARAMS", "[1]"),
        ("PAPERLESS_ALLAUTH_TRUSTED_PROXY_COUNT", "-1"),
        ("PAPERLESS_ARCHIVE_FILE_GENERATION", "Auto"),
        ("PAPERLESS_BIND_ADDR", "localhost"),
        ("PAPERLESS_CLASSIFIER_MATCH_THRESHOLD", "nan"),
        ("PAPERLESS_CONSUMER_IGNORE_DIRS", "[1]"),
        ("PAPERLESS_COOKIE_PREFIX", "a;b"),
        ("PAPERLESS_DBENGINE", "oracle"),
        ("PAPERLESS_EMAIL_CERTIFICATE_LOCATION", "/nonexistent"),
        ("PAPERLESS_FORCE_SCRIPT_NAME", "https://docs.example.com/a"),
        ("PAPERLESS_FORCE_SCRIPT_NAME", "/a//b"),
        ("PAPERLESS_FORCE_SCRIPT_NAME", "/a/../b"),
        ("PAPERLESS_FORCE_SCRIPT_NAME", "/a\"b"),
        ("PAPERLESS_FORCE_SCRIPT_NAME", "/documents"),
        ("PAPERLESS_OCR_CLEAN", "yes"),
        ("PAPERLESS_OCR_DESKEW", "maybe"),
        ("PAPERLESS_OCR_IMAGE_DPI", ""),
        ("PAPERLESS_OCR_IMAGE_DPI", "abc"),
        ("PAPERLESS_OCR_MAX_IMAGE_PIXELS", "nan"),
        ("PAPERLESS_OCR_PAGES", "1.5"),
        ("PAPERLESS_OCR_ROTATE_PAGES_THRESHOLD", "high"),
        ("PAPERLESS_OCR_USER_ARGS", "{bad"),
        ("PAPERLESS_SANITY_TASK_CRON", "nonsense"),
        ("PAPERLESS_SEARCH_LANGUAGE", "German"),
        ("PAPERLESS_TIME_ZONE", "Europe/Atlantis"),
        ("PAPERLESS_TOKEN_THROTTLE_RATE", "5/year"),
        ("PAPERLESS_URL", "docs.example.com"),
        ("PAPERLESS_URL", "docs.example.com:8000"),
    ] {
        let error = problem(&[(name, value)]);
        assert!(
            error.starts_with(&format!("{name} ")) && !error.contains('\n'),
            "{error}"
        );
    }
}

/// The reference starts with these values, so an installation that has them
/// must start with Depaper too.
#[test]
fn a_value_that_cannot_be_used_is_only_a_warning_if_the_reference_starts_with_it() {
    let defaults = settings(&[]).ocr;
    for (name, value) in [
        ("PAPERLESS_OCR_COLOR_CONVERSION_STRATEGY", ""),
        ("PAPERLESS_OCR_COLOR_CONVERSION_STRATEGY", "gray"),
        ("PAPERLESS_OCR_IMAGE_DPI", "0"),
        ("PAPERLESS_OCR_IMAGE_DPI", "-5"),
        ("PAPERLESS_OCR_IMAGE_DPI", "5000000000"),
        ("PAPERLESS_OCR_ROTATE_PAGES_THRESHOLD", "-1"),
        ("PAPERLESS_OCR_ROTATE_PAGES_THRESHOLD", "nan"),
    ] {
        let loaded = load_text(&[(name, value)]);
        let [warning] = &loaded.warnings[..] else {
            panic!("{name}={value}: {:?}", loaded.warnings);
        };
        let start = format!("{name} has no effect, because it must be ");
        assert!(warning.starts_with(&start), "{warning}");
        assert_eq!(loaded.settings.unwrap().ocr, defaults, "{name}={value}");
    }
}

#[test]
fn the_limits_of_an_import_can_be_turned_off() {
    let import = settings(&[]).import;
    assert_eq!(import.time, Some(Duration::from_secs(1800)));
    assert_eq!(import.largest_upload, None);

    let limit = |value| {
        let variables = [
            ("PAPERLESS_WORKER_TIMEOUT", value),
            ("DEPAPER_MAX_UPLOAD_SIZE", value),
        ];
        let import = settings(&variables).import;
        (import.time, import.largest_upload)
    };
    assert_eq!(limit("0"), (None, None));
    assert_eq!(
        limit("60"),
        (Some(Duration::from_secs(60)), Some(60 * 1024 * 1024))
    );
}

#[test]
fn a_number_can_have_underscores_between_its_digits() {
    let settings = settings(&[
        ("PAPERLESS_OCR_IMAGE_DPI", "1_50"),
        ("PAPERLESS_OCR_MAX_IMAGE_PIXELS", "1_000_000"),
    ]);
    assert_eq!(settings.ocr.image_dpi, NonZeroU32::new(150));
    assert_eq!(settings.ocr.max_image_pixels, Some(1e6));
    problem(&[("PAPERLESS_OCR_IMAGE_DPI", "1__50")]);
    problem(&[("PAPERLESS_OCR_IMAGE_DPI", "_150")]);
}

/// Compose files pass on variables that the user did not fill in. The
/// reference starts with these empty values.
#[test]
fn an_empty_value_of_these_settings_counts_as_not_set() {
    let settings = settings(&[
        ("PAPERLESS_BIND_ADDR", ""),
        ("PAPERLESS_PORT", ""),
        ("PAPERLESS_URL", ""),
        ("PAPERLESS_TOKEN_THROTTLE_RATE", ""),
        ("PAPERLESS_SCRATCH_DIR", ""),
        ("PAPERLESS_FORCE_SCRIPT_NAME", ""),
        ("PAPERLESS_REMOTE_OCR_ENGINE", ""),
        ("PAPERLESS_OCR_USER_ARGS", ""),
    ]);
    assert_eq!(settings.listen.port, 8000);
    assert_eq!(settings.proxy.url, None);
    assert_eq!(settings.proxy.base_path.as_str(), "");
    assert_eq!(settings.sign_in.token_rate.count, 5);
    assert_eq!(
        settings.directories.scratch,
        std::env::temp_dir().join("paperless")
    );
}

#[test]
fn the_base_path_has_one_form() {
    for path in ["/paperless", "/paperless/", "paperless", " /paperless "] {
        let settings = settings(&[("PAPERLESS_FORCE_SCRIPT_NAME", path)]);
        assert_eq!(settings.proxy.base_path.as_str(), "/paperless", "{path}");
    }
    for (path, expected) in [
        ("/", ""),
        ("/a/b_1.~/", "/a/b_1.~"),
        ("/docs/documents", "/docs/documents"),
        ("/documents2", "/documents2"),
    ] {
        let settings = settings(&[("PAPERLESS_FORCE_SCRIPT_NAME", path)]);
        assert_eq!(settings.proxy.base_path.as_str(), expected, "{path}");
    }
}

/// Some proxies remove the base path. Then nobody knows what `/documents/5`
/// means.
#[test]
fn the_base_path_is_no_address_of_depaper() {
    let addresses = concat!(
        include_str!("../../../web/src/pages/router.tsx"),
        include_str!("../../../web/src/pages/table.ts"),
    );
    let pages: Vec<_> = addresses
        .split("path: '")
        .skip(1)
        .map(|rest| rest.split(['/', '\'']).next().unwrap())
        // A pattern is no address, and a release does not have the page "parts".
        .filter(|page| !["", "*", "parts"].contains(page))
        .collect();
    assert!(
        pages.contains(&"documents") && pages.contains(&"signed-in"),
        "{pages:?}"
    );
    let others = ["/documents", "api/", "/accounts/a", "/static"];
    for path in others.into_iter().chain(pages) {
        let error = problem(&[("PAPERLESS_FORCE_SCRIPT_NAME", path)]);
        assert!(error.contains("already the address"), "{path}: {error}");
    }
}

#[test]
fn a_document_stays_in_the_trash_for_a_day_or_longer() {
    for (days, expected) in [("7", 7), ("0", 1), ("-3", 1)] {
        let settings = settings(&[("PAPERLESS_EMPTY_TRASH_DELAY", days)]);
        assert_eq!(settings.trash_delay, expected, "{days}");
    }
}

#[test]
fn paths_are_absolute_and_follow_links() {
    let files = Files::new();
    let root = files.0.path().canonicalize().unwrap();
    std::fs::create_dir(root.join("real")).unwrap();
    std::os::unix::fs::symlink("real", root.join("link")).unwrap();
    let link = root.join("link/new/data");
    let settings = settings(&[
        ("PAPERLESS_MEDIA_ROOT", link.to_str().unwrap()),
        ("PAPERLESS_CONSUMPTION_DIR", "consume"),
    ]);
    assert_eq!(settings.directories.media, root.join("real/new/data"));
    let current: PathBuf = std::env::current_dir().unwrap().canonicalize().unwrap();
    assert_eq!(settings.directories.consumption, current.join("consume"));
}

#[test]
fn the_names_of_the_web_server_win() {
    let settings = settings(&[
        ("PAPERLESS_BIND_ADDR", "0.0.0.0"),
        ("GRANIAN_HOST", "127.0.0.1"),
        ("PAPERLESS_PORT", "1"),
        ("GRANIAN_PORT", "2"),
    ]);
    assert_eq!(settings.listen.address.to_string(), "127.0.0.1");
    assert_eq!(settings.listen.port, 2);
}

/// A service with the name `paperless` fills these variables in each container
/// of its namespace.
#[test]
fn the_variables_of_a_kubernetes_service_have_no_effect() {
    let service = [
        ("PAPERLESS_PORT", "tcp://10.0.0.5:8000"),
        ("PAPERLESS_SERVICE_HOST", "10.0.0.5"),
        ("PAPERLESS_SERVICE_PORT", "8000"),
        ("PAPERLESS_SERVICE_PORT_HTTP", "8000"),
        ("PAPERLESS_PORT_8000_TCP", "tcp://10.0.0.5:8000"),
        ("PAPERLESS_PORT_8000_TCP_ADDR", "10.0.0.5"),
    ];
    let loaded = load_text(&service);
    assert_eq!(loaded.settings.unwrap().listen.port, 8000);
    let [warning] = loaded.warnings.as_slice() else {
        panic!("{:?}", loaded.warnings);
    };
    assert!(warning.contains("GRANIAN_PORT"), "{warning}");
    let settings = settings(&[service[0], ("GRANIAN_PORT", "9000")]);
    assert_eq!(settings.listen.port, 9000);
}

#[test]
fn the_ids_of_the_user_of_the_container_are_numbers() {
    let user = settings(&[("USERMAP_UID", "1234"), ("USERMAP_GID", "")]).container_user;
    assert_eq!((user.uid, user.gid), (Some(1234), None));
    let error = problem(&[("USERMAP_GID", "users")]);
    assert!(error.starts_with("USERMAP_GID is \"users\""), "{error}");
}

#[test]
fn a_host_without_an_engine_selects_postgresql() {
    let password = random_password();
    let settings = settings(&[("PAPERLESS_DBHOST", "db"), ("PAPERLESS_DBPASS", &password)]);
    let password = Password::new(password);
    let expected = ServerSettings::new("db", 5432, "paperless", "paperless", password);
    assert_eq!(settings.database, DatabaseSettings::Postgres(expected));
}

#[test]
fn mariadb_has_its_own_default_port_and_needs_a_host() {
    let engine = ("PAPERLESS_DBENGINE", "mariadb");
    let settings = settings(&[engine, ("PAPERLESS_DBHOST", "db")]);
    assert!(matches!(settings.database, DatabaseSettings::MariaDb(server) if server.port == 3306));
    assert!(problem(&[engine]).starts_with("PAPERLESS_DBHOST is not set"));
}
