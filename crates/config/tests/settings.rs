//! What the settings mean, from the names in the environment to the types.

#[allow(dead_code)]
#[path = "../../database/tests/common/password.rs"]
mod password;

use std::cell::RefCell;
use std::ffi::OsString;
use std::num::NonZeroU32;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use depaper_config::{
    Accounts, ArchiveFileGeneration, Cleaning, ColorConversion, Confirmation, Environment,
    Files as SettingsFiles, HttpsHeader, Language, Loaded, LogSettings, MailLayout, MailSettings,
    OcrMode, OutputType, Password, Rate, Schedule, Settings, load,
};
use depaper_database::{DatabaseSettings, ServerSettings};
use depaper_mail::Encryption;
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

#[test]
fn import_scripts_require_a_local_choice_even_when_their_paths_are_set() {
    let enabled = "DEPAPER_ENABLE_CONSUME_SCRIPTS";
    let before = "PAPERLESS_PRE_CONSUME_SCRIPT";
    let after = "PAPERLESS_POST_CONSUME_SCRIPT";
    let paths = [(before, "/local/prepare file"), (after, "/local/after")];
    for choice in [None, Some("false"), Some("")] {
        let mut variables = paths.to_vec();
        variables.extend(choice.map(|value| (enabled, value)));
        let loaded = load_text(&variables);
        let scripts = loaded.settings.unwrap().scripts;
        assert!(!scripts.enabled);
        assert_eq!(scripts.before.as_deref(), Some(Path::new(paths[0].1)));
        assert_eq!(scripts.after.as_deref(), Some(Path::new(paths[1].1)));
        let messages = loaded.warnings.join(" ");
        assert!(messages.contains(enabled), "{messages}");
        assert!(messages.contains(before) && messages.contains(after));
        assert!(!messages.contains("/local/"));
    }
    let loaded = load_text(&[paths[0], paths[1], (enabled, "true")]);
    assert!(loaded.settings.unwrap().scripts.enabled);
    assert!(!loaded.warnings.join(" ").contains(enabled));
    assert!(problem(&[(enabled, "maybe")]).contains(enabled));
    let empty = load_text(&[(before, ""), (after, "")]);
    assert!(!empty.warnings.join(" ").contains(enabled));
}

#[test]
fn limits_on_webhooks_never_turn_an_invalid_port_into_an_open_list() {
    let defaults = settings(&[]);
    assert_eq!(defaults.webhook_schemes, ["http", "https"]);
    assert!(defaults.webhook_ports.is_empty());
    assert!(!defaults.webhook_internal);

    let trial = settings(&[("PAPERLESS_WEBHOOKS_ALLOWED_SCHEMES", "")]);
    assert!(trial.webhook_schemes.is_empty());

    let ports = "PAPERLESS_WEBHOOKS_ALLOWED_PORTS";
    let limits = settings(&[
        ("PAPERLESS_WEBHOOKS_ALLOWED_SCHEMES", "HTTPS"),
        (ports, "443, 8443"),
        ("PAPERLESS_WEBHOOKS_ALLOW_INTERNAL_REQUESTS", "true"),
    ]);
    assert_eq!(limits.webhook_schemes, ["https"]);
    assert_eq!(limits.webhook_ports, [443, 8443]);
    assert!(limits.webhook_internal);
    for wrong in ["443,site", "0", "99999", "443,,80", ","] {
        assert!(problem(&[(ports, wrong)]).contains(ports));
    }
    assert!(settings(&[(ports, "")]).webhook_ports.is_empty());
}

#[test]
fn remote_ocr_reads_only_the_requested_service_and_keeps_the_key_private() {
    let engine = "PAPERLESS_REMOTE_OCR_ENGINE";
    let endpoint = "PAPERLESS_REMOTE_OCR_ENDPOINT";
    let key = "PAPERLESS_REMOTE_OCR_API_KEY";
    let mode = "PAPERLESS_REMOTE_OCR_MODE";
    let allow = "PAPERLESS_REMOTE_OCR_ALLOW_INTERNAL_ENDPOINTS";
    let defaults = settings(&[]).remote_ocr;
    assert!(!defaults.azure);
    assert!(defaults.endpoint.is_none());
    assert!(defaults.api_key.is_none());
    assert!(!defaults.workflow_only);
    assert!(defaults.allow_internal);
    let address = "https://ocr.example.org/base/";
    let complete = settings(&[
        (engine, "azureai"),
        (endpoint, address),
        (key, "example-service-key"),
        (mode, "workflow_only"),
        (allow, "false"),
    ]);
    assert!(!format!("{complete:?}").contains("example-service-key"));
    let service = complete.remote_ocr;
    assert!(service.azure);
    assert!(service.workflow_only);
    assert!(!service.allow_internal);
    assert_eq!(service.endpoint.unwrap().as_str(), address);
    assert_eq!(service.api_key.unwrap().expose(), "example-service-key");
    assert!(problem(&[(mode, "sometimes")]).contains(mode));
    assert!(problem(&[(allow, "sometimes")]).contains(allow));
    assert!(
        !settings(&[(engine, ""), (key, ""), (endpoint, "")])
            .remote_ocr
            .azure
    );
    let partial = settings(&[(engine, "azureai"), (endpoint, address)]);
    assert!(partial.remote_ocr.api_key.is_none());
    for bad in [
        "ftp://host.example",
        "https://user:example-key@host.example",
        "https://host.example/?data=example-key",
        "https://host.example/#example-key",
    ] {
        let error = problem(&[(endpoint, bad)]);
        assert!(error.contains(endpoint));
        assert!(!error.contains("example-key"));
    }
}

#[test]
fn remote_ocr_requires_local_approval_for_the_actual_destination_and_mode() {
    let variable = "DEPAPER_REMOTE_OCR_APPROVAL";
    let url = "https://ocr.example.org/base/";
    let service = [
        ("PAPERLESS_REMOTE_OCR_ENGINE", "azureai"),
        ("PAPERLESS_REMOTE_OCR_ENDPOINT", url),
        ("PAPERLESS_REMOTE_OCR_API_KEY", "example-service-key"),
    ];
    let destination = url.parse().unwrap();
    let configured = settings(&service).remote_ocr;
    assert!(!configured.approves(&destination, false));
    assert!(!configured.approves(&destination, true));

    let approval = "workflow_only https://ocr.example.org/base/";
    let local = settings(&[(variable, approval)]).remote_ocr;
    assert!(local.approves(&destination, true));
    assert!(!local.approves(&destination, false));
    let all = settings(&[(variable, "always https://ocr.example.org/base/")]).remote_ocr;
    assert!(all.approves(&destination, false));
    assert!(!all.approves(&destination, true));
    for changed in [
        "http://ocr.example.org/base/",
        "https://ocr.example.org/other/",
        "https://elsewhere.example.org/base/",
        "https://ocr.example.org:8888/base/",
    ] {
        assert!(!local.approves(&changed.parse().unwrap(), true));
    }
    for invalid in [
        "true",
        "https://ocr.example.org/",
        "auto https://ocr.example.org/",
        "always https://user:example-key@ocr.example.org/",
        "always https://ocr.example.org/?info=example-key",
        "always https://ocr.example.org/ more",
        "always file:///tmp/",
    ] {
        let error = problem(&[(variable, invalid)]);
        assert!(error.contains(variable));
        assert!(!error.contains("example-key"));
    }
}

#[test]
fn two_sided_scans_require_recursive_watching_and_an_explicit_switch() {
    let enabled = "PAPERLESS_CONSUMER_ENABLE_COLLATE_DOUBLE_SIDED";
    let recursive = "PAPERLESS_CONSUMER_RECURSIVE";
    let folder = "PAPERLESS_CONSUMER_COLLATE_DOUBLE_SIDED_SUBDIR_NAME";
    let tiff = "PAPERLESS_CONSUMER_COLLATE_DOUBLE_SIDED_TIFF_SUPPORT";
    for vars in [&[][..], &[(recursive, "true")], &[(enabled, "true")]] {
        assert!(settings(vars).consumption.two_sided.is_none());
    }
    let default = settings(&[(enabled, "true"), (recursive, "true")]);
    assert_eq!(
        default.consumption.two_sided.as_deref(),
        Some("double-sided")
    );
    assert!(!default.consumption.two_sided_tiff);
    let custom = settings(&[
        (enabled, "true"),
        (recursive, "true"),
        (folder, "Pair"),
        (tiff, "true"),
    ]);
    assert_eq!(custom.consumption.two_sided.as_deref(), Some("Pair"));
    assert!(custom.consumption.two_sided_tiff);
}

const PROVIDERS: &str = "PAPERLESS_SOCIALACCOUNT_PROVIDERS";
const APPS: &str = "PAPERLESS_APPS";
const OPENID: &str = "allauth.socialaccount.providers.openid_connect";
const PROVIDER: &str = r#"{"provider_id":"mill","name":"The mill","client_id":"archive",
    "secret":"invented-key","settings":{"server_url":"https://identity.example.org/accounts"}}"#;

#[test]
fn a_python_worker_monitor_and_an_unknown_module_have_replacements() {
    let loaded = load_text(&[("PAPERLESS_ENABLE_FLOWER", "1"), (APPS, "my_own_module")]);
    assert!(loaded.settings.unwrap().sign_in.providers.is_empty());
    let warnings = loaded.warnings.join(" ");
    assert!(warnings.contains("PAPERLESS_APPS") && warnings.contains("OpenID Connect"));
    assert!(warnings.contains("PAPERLESS_ENABLE_FLOWER") && warnings.contains("/api/tasks/"));
}

#[test]
fn a_proxy_identity_requires_an_explicit_switch_and_an_unambiguous_header() {
    let variable = "PAPERLESS_HTTP_REMOTE_USER_HEADER_NAME";
    let web = ("PAPERLESS_ENABLE_HTTP_REMOTE_USER", "true");
    for bad in [
        "",
        "Remote-User",
        "HTTP_",
        "HTTP_X-Auth-User",
        "HTTP_X USER",
        "HTTP_X_AUTH_USER\n",
    ] {
        assert!(
            problem(&[web, (variable, bad)]).contains(variable),
            "{bad:?}"
        );
    }
    let own = settings(&[web, (variable, "HTTP_X_AUTH_USER")]);
    assert!(own.sign_in.remote_user);
    assert!(!own.sign_in.remote_user_api);
    assert_eq!(own.sign_in.remote_header, "x-auth-user");
    let defaults = settings(&[]).sign_in;
    assert!(!defaults.remote_user && !defaults.remote_user_api);
    assert_eq!(defaults.remote_header, "remote-user");
    assert!(defaults.auto_login.is_none());
}

#[test]
fn the_provider_rules_are_independent() {
    let defaults = settings(&[]).sign_in;
    assert!(!defaults.sync_groups);
    assert_eq!(defaults.group_claim, "groups");
    assert_eq!(defaults.trusted_methods, ["mfa"]);
    assert!(defaults.staff_group.is_none() && defaults.superuser_group.is_none());
    let custom = settings(&[
        ("PAPERLESS_SOCIAL_ACCOUNT_SYNC_GROUPS", "true"),
        ("PAPERLESS_SOCIAL_ACCOUNT_SYNC_GROUPS_CLAIM", "teams"),
        ("PAPERLESS_SOCIAL_ACCOUNT_SYNC_STAFF_GROUP", "site"),
        ("PAPERLESS_SOCIAL_ACCOUNT_SYNC_SUPERUSER_GROUP", "admins"),
        ("PAPERLESS_SOCIAL_ACCOUNT_MFA_TRUSTED_AMR", "mfa, otp"),
    ])
    .sign_in;
    assert!(custom.sync_groups);
    assert_eq!(custom.group_claim, "teams");
    assert_eq!(custom.staff_group.as_deref(), Some("site"));
    assert_eq!(custom.superuser_group.as_deref(), Some("admins"));
    assert_eq!(custom.trusted_methods, ["mfa", "otp"]);
    let app = "allauth.socialaccount.providers.unknown";
    let config = r#"{"unknown":{"APPS":[{"secret":"never-printed"}]}}"#;
    let bad = load_text(&[(APPS, app), (PROVIDERS, config)]);
    assert!(bad.settings.is_err());
    assert!(!format!("{bad:?}").contains("never-printed"));
}

#[test]
fn an_openid_callback_identifies_exactly_one_provider() {
    for entries in [
        format!("{PROVIDER},{PROVIDER}"),
        PROVIDER.replace("mill", "../other"),
        PROVIDER.replace("https://", "ftp://"),
        PROVIDER.replace("https://", "https://invented-key@"),
        PROVIDER.replace("/accounts", "/accounts#fragment"),
        PROVIDER.replace("client_id", "no_client_id"),
        PROVIDER.replace("server_url", "other_address"),
    ] {
        let json = format!(r#"{{"openid_connect":{{"APPS":[{entries}]}}}}"#);
        let loaded = load_text(&[(APPS, OPENID), (PROVIDERS, &json)]);
        assert!(!format!("{loaded:?}").contains("invented-key"));
        assert!(loaded.settings.unwrap_err().to_string().contains(PROVIDERS));
    }
}

#[test]
fn openid_needs_both_the_module_and_the_provider_settings() {
    let second = PROVIDER
        .replace("mill", "yard")
        .replace("/accounts", "/accounts/.well-known/openid-configuration")
        .replace(
            r#""settings":{"#,
            r#""settings":{"token_auth_method":"client_secret_post","fetch_userinfo":false,"#,
        );
    let json = format!(
        r#"{{"openid_connect":{{"APPS":[{PROVIDER},{second}],"OAUTH_PKCE_ENABLED":true,"SCOPE":["openid","email"]}}}}"#
    );
    for entry in [(APPS, OPENID), (PROVIDERS, json.as_str())] {
        assert!(settings(&[entry]).sign_in.providers.is_empty());
    }
    let modules = format!("other.module, {OPENID}");
    let from = Files::new();
    let file = from.write("client.json", &json);
    let loaded = load_text(&[
        (APPS, &modules),
        ("PAPERLESS_SOCIALACCOUNT_PROVIDERS_FILE", &file),
    ]);
    assert!(!format!("{loaded:?}").contains("invented-key"));
    assert!(loaded.warnings.iter().any(|message| message.contains(APPS)));
    let providers = loaded.settings.unwrap().sign_in.providers;
    assert_eq!(providers.len(), 2);
    let first = &providers[0];
    assert_eq!(first.id, "mill");
    assert_eq!(first.name, "The mill");
    assert_eq!(first.client_id, "archive");
    assert_eq!(first.secret.as_ref().unwrap().expose(), "invented-key");
    assert_eq!(first.issuer, "https://identity.example.org/accounts");
    assert_eq!(first.scopes, ["openid", "email"]);
    assert!(first.pkce && first.fetch_userinfo);
    assert_eq!(first.authentication, None);
    assert_eq!(providers[1].id, "yard");
    assert_eq!(providers[1].issuer, first.issuer);
    assert_eq!(
        providers[1].authentication,
        Some(depaper_config::TokenAuth::Post)
    );
    assert!(!providers[1].fetch_userinfo);

    let one = format!(r#"{{"openid_connect":{{"APPS":[{PROVIDER}]}}}}"#);
    let loaded = load_text(&[(APPS, OPENID), (PROVIDERS, &one)]);
    assert!(!format!("{loaded:?}").contains("invented-key"));
    let first = &loaded.settings.unwrap().sign_in.providers[0];
    assert!(!first.pkce);
    assert_eq!(first.scopes, ["openid", "profile", "email"]);
    let without_secret = one.replace("invented-key", "");
    assert!(
        load_text(&[(APPS, OPENID), (PROVIDERS, &without_secret)])
            .settings
            .is_err()
    );
    let public = without_secret.replace(r#""APPS""#, r#""OAUTH_PKCE_ENABLED":true,"APPS""#);
    let public = settings(&[(APPS, OPENID), (PROVIDERS, &public)]);
    assert!(public.sign_in.providers[0].secret.is_none());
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
    assert_eq!((settings.trash_delay, settings.keeps_history), (30, true));
    assert_eq!(settings.ocr.mode, OcrMode::Auto);
    assert_eq!(settings.ocr.language, "eng");
    assert_eq!(settings.ocr.archive_files, ArchiveFileGeneration::Auto);
    assert_eq!(settings.ocr.output_type, OutputType::PdfA);
    assert_eq!(settings.ocr.colors, ColorConversion::Rgb);
    assert_eq!(settings.ocr.cleaning, Cleaning::Clean);
    assert!(settings.ocr.deskew && settings.ocr.rotate);
}

/// The Linux package: the program is in the folder `program` of an installation.
fn in_a_package(installation: &Path, variables: &[(&str, &str)]) -> Loaded {
    environment(variables)
        .installed_as(&installation.join("program/depaper"))
        .load(SettingsFiles::All)
}

fn folders(loaded: &Loaded) -> [&Path; 3] {
    let folders = &loaded.usable.directories;
    [&folders.data, &folders.media, &folders.consumption]
}

#[test]
fn a_linux_package_has_its_folders_beside_the_program() {
    let loaded = in_a_package(Path::new("/opt/paperless"), &[]);
    let expected = ["data", "media", "consume"].map(|name| Path::new("/opt/paperless").join(name));
    assert_eq!(folders(&loaded), expected.each_ref().map(|path| &**path));
    let expected = DatabaseSettings::sqlite("/opt/paperless/data/depaper.sqlite3");
    assert_eq!(loaded.usable.database, expected);

    // A program in another folder is no package, for example the one of the image.
    let other = environment(&[])
        .installed_as(Path::new("/usr/local/lib/depaper/depaper"))
        .load(SettingsFiles::None);
    assert_eq!(folders(&other)[0], Path::new("/usr/src/paperless/data"));
}

#[test]
fn a_linux_package_reads_the_configuration_file_beside_the_program() {
    let files = Files::new();
    let home = files.0.path().canonicalize().unwrap();
    let media = home.join("elsewhere");
    let media = media.to_str().unwrap();
    files.write("paperless.conf", format!("PAPERLESS_MEDIA_ROOT={media}\n"));
    let loaded = in_a_package(&home, &[]);
    let expected = [&*home.join("data"), Path::new(media), &home.join("consume")];
    assert_eq!(folders(&loaded), expected);

    // The environment can name another file, as everywhere.
    let other = files.write("other.conf", "PAPERLESS_TIME_ZONE=Europe/Berlin");
    let loaded = in_a_package(&home, &[("PAPERLESS_CONFIGURATION_PATH", &other)]);
    assert_eq!(folders(&loaded)[1], home.join("media"));
    assert_eq!(loaded.usable.time_zone.iana_name(), Some("Europe/Berlin"));
}

#[test]
fn a_relative_path_does_not_depend_on_the_folder_of_the_shell() {
    // An installation without containers can have such paths. They begin in the
    // folder of the program, which is beside `data` as the old one was.
    let files = Files::new();
    let home = files.0.path().canonicalize().unwrap();
    std::fs::create_dir(home.join("program")).unwrap();
    std::fs::create_dir(home.join("data")).unwrap();
    files.write("authority.pem", "invented");
    files.write("title", "From a file");
    files.write("logo", "From the configuration");
    files.write("paperless.conf", "PAPERLESS_APP_LOGO_FILE=../logo\n");
    let variables = [
        ("PAPERLESS_APP_TITLE_FILE", "../title"),
        ("PAPERLESS_DATA_DIR", "../data"),
        ("PAPERLESS_MEDIA_ROOT", "../media"),
        ("PAPERLESS_CONSUMPTION_DIR", "inbox"),
        ("PAPERLESS_DBHOST", "db"),
        ("PAPERLESS_DBENGINE", "postgresql"),
        ("PAPERLESS_DBSSLMODE", "verify-ca"),
        ("PAPERLESS_DBSSLROOTCERT", "../authority.pem"),
    ];
    let loaded = in_a_package(&home, &variables);
    let expected = [
        &*home.join("data"),
        &home.join("media"),
        &home.join("program/inbox"),
    ];
    assert_eq!(folders(&loaded), expected);
    let settings = loaded.settings.unwrap();
    assert_eq!(settings.app_title.as_deref(), Some("From a file"));
    assert_eq!(settings.app_logo.as_deref(), Some("From the configuration"));
    let DatabaseSettings::Postgres(server) = settings.database else {
        panic!("expected PostgreSQL");
    };
    let expected = depaper_database::Encryption::KnownAuthority(home.join("authority.pem"));
    assert_eq!(server.encryption, expected);

    // The same as a part of the newer setting.
    let variables = [
        ("PAPERLESS_DBHOST", "db"),
        (
            "PAPERLESS_DB_OPTIONS",
            "sslmode=verify-ca,sslrootcert=../authority.pem",
        ),
    ];
    let loaded = in_a_package(&home, &variables);
    let DatabaseSettings::Postgres(server) = loaded.settings.unwrap().database else {
        panic!("expected PostgreSQL");
    };
    assert_eq!(server.encryption, expected);
}

#[test]
fn the_log_files_have_a_place_and_limits() {
    let files = |variables: &[(&str, &str)]| {
        let LogSettings {
            folder,
            size,
            older_files,
        } = settings(variables).log_files;
        (folder.display().to_string(), size, older_files)
    };
    let expected = ("/usr/src/paperless/data/log".into(), 1_048_576, 20);
    assert_eq!(files(&[]), expected);
    let data = [
        ("PAPERLESS_DATA_DIR", "/of-data"),
        ("PAPERLESS_LOGGING_DIR", ""),
    ];
    assert_eq!(files(&data).0, "/of-data/log");
    let all = [
        ("PAPERLESS_LOGGING_DIR", "/of-log"),
        ("PAPERLESS_LOGROTATE_MAX_SIZE", "3000"),
        ("PAPERLESS_LOGROTATE_MAX_BACKUPS", "0"),
    ];
    assert_eq!(files(&all), ("/of-log".into(), 3000, 0));
    for name in [
        "PAPERLESS_LOGROTATE_MAX_SIZE",
        "PAPERLESS_LOGROTATE_MAX_BACKUPS",
    ] {
        for value in ["-1", "", "1 MB"] {
            let problem = problem(&[(name, value)]);
            assert!(problem.contains(name), "{problem}");
        }
    }
    // Root creates only a folder that a setting names.
    let folders = |variables: &[(&str, &str)]| {
        let folders = settings(variables).container_folders;
        let names = folders.iter().filter_map(|folder| folder.setting);
        names
            .filter(|name| *name == "PAPERLESS_LOGGING_DIR")
            .count()
    };
    assert_eq!((folders(&[]), folders(&all)), (0, 1));
}

/// Outside of the container, an installation does not have all usual folders.
#[test]
fn only_some_folders_must_exist() {
    let needed = |variables: &[_]| -> Vec<(&str, String)> {
        let needed = settings(variables).directories.needed.into_iter();
        let needed = needed.map(|(name, path)| (name, path.to_str().unwrap().to_owned()));
        // Every installation has the first two.
        needed.skip(2).collect()
    };
    assert_eq!(needed(&[]), []);
    let (consumption, trash) = ("PAPERLESS_CONSUMPTION_DIR", "PAPERLESS_TRASH_DIR");
    let old_trash = "PAPERLESS_EMPTY_TRASH_DIR";
    assert_eq!(needed(&[(consumption, ""), (trash, "")]), []);
    let folders = [
        (consumption, "/new"),
        (trash, "/old"),
        (old_trash, "/older"),
    ];
    let expected = [(consumption, "/new".into()), (trash, "/old".into())];
    assert_eq!(needed(&folders), expected);
    assert_eq!(needed(&folders[2..]), [(old_trash, "/older".into())]);
}

/// So that the program can look for more problems.
#[test]
fn a_wrong_value_leaves_the_others_usable() {
    let loaded = load_text(&[
        ("PAPERLESS_TIME_ZONE", "Mars/Olympus"),
        ("PAPERLESS_OCR_LANGUAGE", "deu"),
    ]);
    loaded.settings.unwrap_err();
    assert_eq!(loaded.usable.ocr.language, "deu");
    assert_eq!(loaded.usable.time_zone.iana_name(), Some("UTC"));
}

#[test]
fn an_old_mode_works_and_the_log_names_the_new_one() {
    for (old, advice) in [
        ("skip", "write auto"),
        ("skip_noarchive", "PAPERLESS_ARCHIVE_FILE_GENERATION=never"),
    ] {
        let loaded = depaper_config::load([("PAPERLESS_OCR_MODE".into(), old.into())]);
        let ocr = loaded.settings.unwrap().ocr;
        assert_eq!(ocr.mode, OcrMode::Auto);
        assert_eq!(ocr.archive_files, ArchiveFileGeneration::Auto);
        let explicit = settings(&[
            ("PAPERLESS_OCR_MODE", old),
            ("PAPERLESS_ARCHIVE_FILE_GENERATION", "never"),
        ]);
        assert_eq!(explicit.ocr.archive_files, ArchiveFileGeneration::Never);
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
fn mail_providers_keep_the_callback_prefix_and_require_both_credentials() {
    let google = [
        ("PAPERLESS_GMAIL_OAUTH_CLIENT_ID", "test-google"),
        ("PAPERLESS_GMAIL_OAUTH_CLIENT_SECRET", "test-private"),
    ];
    let mut vars = google.to_vec();
    let no_base = settings(&vars);
    assert!(no_base.mail_providers.callback.is_none());
    vars.extend([
        ("PAPERLESS_URL", "https://archive.example.org:8443"),
        ("PAPERLESS_FORCE_SCRIPT_NAME", "/files"),
        ("PAPERLESS_OUTLOOK_OAUTH_CLIENT_ID", "test-outlook"),
        ("PAPERLESS_OAUTH_CALLBACK_BASE_URL", ""),
    ]);
    let first = settings(&vars);
    let providers = &first.mail_providers;
    assert_eq!(
        providers.callback.as_deref(),
        Some("https://archive.example.org:8443/files/api/oauth/callback/")
    );
    let gmail = providers.gmail.as_ref().unwrap();
    assert_eq!(gmail.client_id, "test-google");
    assert_eq!(gmail.secret.expose(), "test-private");
    assert!(providers.outlook.is_none());
    assert!(!format!("{first:?}").contains("test-private"));

    vars.pop();
    vars.extend([
        (
            "PAPERLESS_OAUTH_CALLBACK_BASE_URL",
            "https://mail.example.org/",
        ),
        ("PAPERLESS_OUTLOOK_OAUTH_CLIENT_SECRET", "test-outlook-key"),
    ]);
    let second = settings(&vars);
    assert_eq!(
        second.mail_providers.callback.as_deref(),
        Some("https://mail.example.org/files/api/oauth/callback/")
    );
    assert_eq!(
        second.mail_providers.outlook.as_ref().unwrap().client_id,
        "test-outlook"
    );
    assert!(!format!("{second:?}").contains("test-outlook-key"));
}

#[test]
fn a_mail_callback_never_contains_login_details_or_a_query() {
    let setting = "PAPERLESS_OAUTH_CALLBACK_BASE_URL";
    for address in [
        "https://user:test-private@example.org",
        "https://example.org/?test-private",
        "https://example.org/#test-private",
        "ftp://example.org",
    ] {
        let why = problem(&[(setting, address)]);
        assert!(
            why.contains(setting) && !why.contains("test-private"),
            "{why}"
        );
    }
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

    // The settings that only Depaper has can come from a file too.
    let path = files.write("most", "300\n");
    let settings = settings(&[("DEPAPER_MAX_CONNECTIONS_FILE", &path)]);
    assert_eq!(settings.connections.most.unwrap().get(), 300);
}

/// The interface shows administrators which settings come from outside.
#[test]
fn the_names_of_all_variables_are_known() {
    let files = Files::new();
    let zone = files.write("zone", "Europe/Prague");
    let text = format!(
        "PAPERLESS_OCR_PAGES=1\nPAPERLESS_OCR_IMAGE_DPI_FILE={}\nOTHER=1\n",
        files.write("density", "300")
    );
    let conf = files.write("conf", text);
    let loaded = settings(&[
        ("PAPERLESS_TIME_ZONE_FILE", &zone),
        ("PAPERLESS_APP_TITLE", ""),
        ("PAPERLESS_NO_SUCH_SETTING", "a"),
        ("PAPERLESS_DBPASS_FILE", ""),
        ("PAPERLESS_ADMIN_PASSWORD_FILE", "/nonexistent"),
        ("PAPERLESS_CONFIGURATION_PATH", &conf),
        ("DEPAPER_WEB_DIR", "/nonexistent"),
        ("HOME", "/"),
    ]);
    let expected = [
        "PAPERLESS_ADMIN_PASSWORD_FILE",
        "PAPERLESS_APP_TITLE",
        "PAPERLESS_CONFIGURATION_PATH",
        "PAPERLESS_NO_SUCH_SETTING",
        "PAPERLESS_OCR_IMAGE_DPI",
        "PAPERLESS_OCR_IMAGE_DPI_FILE",
        "PAPERLESS_OCR_PAGES",
        "PAPERLESS_TIME_ZONE",
        "PAPERLESS_TIME_ZONE_FILE",
    ];
    assert_eq!(loaded.variables, expected);
}

#[test]
fn a_variable_with_a_wrong_value_that_does_not_stop_the_start_is_known() {
    let loaded = settings(&[
        ("PAPERLESS_OCR_IMAGE_DPI", "0"),
        ("PAPERLESS_OCR_PAGES", "2"),
    ]);
    assert_eq!(loaded.without_effect, ["PAPERLESS_OCR_IMAGE_DPI"]);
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

/// The health check says why it may ask at the wrong address.
#[test]
fn the_address_comes_with_the_files_that_cannot_be_read() {
    let names = ["PAPERLESS_PORT_FILE", "PAPERLESS_BIND_ADDR_FILE"];
    let variables = [names[0], names[1], "PAPERLESS_SECRET_KEY_FILE"];
    let variables = variables.map(|name| (name.into(), "/nonexistent".into()));
    let (listen, unread) = Environment::new(variables).listen(SettingsFiles::All);
    assert_eq!(listen.port, 8000);
    assert_eq!(unread.len(), 2, "{unread:?}");
    for name in names {
        assert!(unread.iter().any(|text| text.starts_with(name)), "{name}");
    }
}

/// A container runtime creates a directory for a file that is not there.
#[test]
fn a_secret_file_that_cannot_be_read_does_not_change_the_value() {
    let files = Files::new();
    let directory = files.0.path().to_str().unwrap();
    for path in ["/nonexistent", directory] {
        let loaded = load_text(&[("PAPERLESS_PORT", "1"), ("PAPERLESS_PORT_FILE", path)]);
        assert_eq!(loaded.settings.unwrap().listen.port, 1);
        let warning = &loaded.warnings[0];
        assert!(
            warning.starts_with("PAPERLESS_PORT_FILE has no effect"),
            "{warning}"
        );
        assert!(!warning.contains(path), "{warning}");
    }
}

/// Compose files pass an empty variable for a missing value.
#[test]
fn an_empty_name_of_a_secret_file_counts_as_not_set() {
    let files = Files::new();
    let names = [
        "PAPERLESS_DBHOST_FILE",
        "PAPERLESS_DBPASS_FILE",
        "PAPERLESS_APP_TITLE_FILE",
        "PAPERLESS_DATA_DIR_FILE",
        "PAPERLESS_SECRET_KEY_FILE",
    ];
    for name in names {
        let conf = files.write("conf", format!("{name}=\n"));
        for variable in [(name, ""), ("PAPERLESS_CONFIGURATION_PATH", conf.as_str())] {
            let loaded = load_text(&[variable]);
            let expected = format!("{name} is empty, so it counts as not set");
            assert_eq!(loaded.warnings, [expected]);
            let settings = loaded.settings.unwrap();
            assert!(matches!(settings.database, DatabaseSettings::Sqlite { .. }));
            let error = settings.secret_key().unwrap_err().to_string();
            assert!(
                error.starts_with("PAPERLESS_SECRET_KEY is not set"),
                "{error}"
            );
        }
    }
}

/// A command that signs nothing can run as a user who cannot read the key.
#[test]
fn a_key_that_cannot_be_read_stops_only_who_needs_it() {
    let settings = settings(&[("PAPERLESS_SECRET_KEY_FILE", "/nonexistent")]);
    let error = settings.secret_key().unwrap_err().to_string();
    let expected = "PAPERLESS_SECRET_KEY_FILE names no file ";
    assert!(error.starts_with(expected), "{error}");
    let advice = "; correct the path, or set PAPERLESS_SECRET_KEY to the key itself";
    assert!(error.ends_with(advice), "{error}");
}

/// Depaper would use SQLite without the name of the server, and would show each
/// host name without the list of the allowed ones.
#[test]
fn a_secret_file_that_cannot_be_read_does_not_become_the_default() {
    let files = Files::new();
    let directory = files.0.path().to_str().unwrap();
    let conf = |text: &str| files.write("conf", text);
    let configuration = "PAPERLESS_CONFIGURATION_PATH";
    for name in [
        "PAPERLESS_DBHOST",
        "PAPERLESS_ALLOWED_HOSTS",
        "PAPERLESS_APP_TITLE",
        "PAPERLESS_EMAIL_HOST_PASSWORD",
        "PAPERLESS_REMOTE_OCR_API_KEY",
    ] {
        let variable = format!("{name}_FILE");
        for path in ["/nonexistent", directory] {
            let text = problem(&[(&variable, path)]);
            assert!(
                text.starts_with(&format!("{variable} names no file ")),
                "{text}"
            );
            assert!(!text.contains(path), "{text}");
        }
        let text = problem(&[(configuration, &conf(&format!("{variable}=/nonexistent\n")))]);
        assert!(text.starts_with(&variable), "{text}");
    }
    // The configuration file has the value.
    let loaded = load_text(&[
        ("PAPERLESS_APP_TITLE_FILE", "/nonexistent"),
        (configuration, &conf("PAPERLESS_APP_TITLE=a\n")),
    ]);
    assert_eq!(loaded.settings.unwrap().app_title.as_deref(), Some("a"));
    assert!(loaded.warnings[0].starts_with("PAPERLESS_APP_TITLE_FILE has no effect"));
}

/// Without a password, nobody is created. People remove the file after the
/// first start. The other setting does nothing yet.
#[test]
fn some_secret_files_can_be_missing() {
    for name in [
        "PAPERLESS_ADMIN_PASSWORD_FILE",
        "PAPERLESS_AI_LLM_API_KEY_FILE",
        "PAPERLESS_AI_LLM_EMBEDDING_API_KEY_FILE",
        "PAPERLESS_AI_LLM_EMBEDDING_ENDPOINT_FILE",
    ] {
        let loaded = load_text(&[(name, "/nonexistent")]);
        assert!(loaded.settings.is_ok());
        let expected = format!("{name} has no effect, because the file cannot be read: ");
        assert!(loaded.warnings[0].starts_with(&expected), "{name}");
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
    let folder = Path::new(&path).with_extension("depaper");
    assert_eq!(loaded.settings.unwrap().automatic.folder, folder);
    let [replaced] = &loaded.warnings[..] else {
        panic!("{:?}", loaded.warnings)
    };
    assert!(
        replaced.contains("PAPERLESS_ARCHIVE_FILE_GENERATION"),
        "{replaced}"
    );
}

/// All forms of an address that an installation can have. None is an error, and
/// none is in the log.
#[test]
fn a_message_broker_is_not_needed() {
    let password = random_password();
    for address in [
        "redis://localhost:6379".to_owned(),
        format!("redis://user:{password}@broker:6379/1"),
        format!("rediss://:{password}@broker:6380"),
        "unix:///run/broker.sock?db=2".into(),
        "redis+socket:///run/broker.sock?virtual_host=2".into(),
        password.clone(),
        String::new(),
    ] {
        let loaded = load_text(&[
            ("PAPERLESS_REDIS", &address),
            ("PAPERLESS_REDIS_PREFIX", &password),
            ("PAPERLESS_CHANNELS_BACKEND", "some.module"),
            ("PAPERLESS_CACHE_BACKEND", "some.module"),
        ]);
        loaded.settings.unwrap();
        assert_eq!(loaded.warnings, [""; 0]);
        let [note] = &loaded.notes[..] else {
            panic!("{:?}", loaded.notes)
        };
        assert!(
            note.starts_with("Depaper works without a message broker"),
            "{note}"
        );
        assert!(note.contains(": PAPERLESS_CACHE_BACKEND, PAPERLESS_CHANNELS_BACKEND, PAPERLESS_REDIS, PAPERLESS_REDIS_PREFIX;"), "{note}");
        assert!(!note.contains(&password), "{note}");
    }
    assert_eq!(load_text(&[]).notes, [""; 0]);
}

#[test]
fn read_cache_settings_have_one_note_without_the_address() {
    let address = format!("redis://user:{}@unused.invalid/1", random_password());
    for ttl in ["1", "3600", "31536000"] {
        let loaded = load_text(&[
            ("PAPERLESS_DB_READ_CACHE_ENABLED", "true"),
            ("PAPERLESS_READ_CACHE_TTL", ttl),
            ("PAPERLESS_READ_CACHE_REDIS_URL", &address),
        ]);
        loaded.settings.unwrap();
        assert!(loaded.warnings.is_empty());
        assert_eq!(loaded.notes.len(), 1);
        let note = &loaded.notes[0];
        assert!(note.contains("database read cache"));
        assert!(note.contains("PAPERLESS_DB_READ_CACHE_ENABLED"));
        assert!(note.contains("PAPERLESS_READ_CACHE_REDIS_URL"));
        assert!(note.contains("PAPERLESS_READ_CACHE_TTL"));
        assert!(!note.contains(&address));
    }
}

#[test]
fn read_cache_ttl_must_be_between_one_second_and_one_year() {
    const TTL: &str = "PAPERLESS_READ_CACHE_TTL";
    for ttl in ["0", "-1", "31536001", "abc", "360000000000000000000000"] {
        assert!(problem(&[(TTL, ttl)]).contains(TTL));
    }
    let flag = "PAPERLESS_DB_READ_CACHE_ENABLED";
    assert!(problem(&[(flag, "maybe")]).contains(flag));
}

/// The two services of an old compose file can be there or not.
#[test]
fn office_files_need_no_other_service() {
    let password = random_password();
    let address = format!("http://user:{password}@tika:9998");
    let loaded = load_text(&[
        ("PAPERLESS_TIKA_ENABLED", "1"),
        ("PAPERLESS_TIKA_ENDPOINT", &address),
        ("PAPERLESS_TIKA_GOTENBERG_ENDPOINT", &address),
    ]);
    assert!(loaded.settings.unwrap().import.takes_office_files);
    assert_eq!(loaded.warnings, [""; 0]);
    let [note] = &loaded.notes[..] else {
        panic!("{:?}", loaded.notes)
    };
    assert!(
        note.starts_with("Depaper reads office files itself"),
        "{note}"
    );
    assert!(
        note.contains(": PAPERLESS_TIKA_ENDPOINT, PAPERLESS_TIKA_GOTENBERG_ENDPOINT;"),
        "{note}"
    );
    assert!(!note.contains(&password), "{note}");

    assert!(settings(&[]).import.takes_office_files);
    let off = settings(&[("PAPERLESS_TIKA_ENABLED", "false")]);
    assert!(!off.import.takes_office_files);
}

#[test]
fn the_pages_of_a_mail_have_one_of_four_layouts() {
    const NAME: &str = "PAPERLESS_EMAIL_PARSE_DEFAULT_LAYOUT";
    let layout = |variables: &[_]| settings(variables).import.mail_layout;
    assert_eq!(layout(&[]), MailLayout::HeaderFirst);
    for (number, wanted) in [
        ("1", MailLayout::HeaderFirst),
        ("2", MailLayout::HtmlFirst),
        ("3", MailLayout::OnlyHtml),
        ("4", MailLayout::OnlyHeader),
    ] {
        assert_eq!(layout(&[(NAME, number)]), wanted);
    }
    for number in ["0", "5", "", "one"] {
        let problems = load_text(&[(NAME, number)])
            .settings
            .unwrap_err()
            .to_string();
        assert!(
            problems.contains(NAME) && problems.contains("1, 2, 3 or 4"),
            "{problems}"
        );
    }
}

#[test]
fn the_server_learns_in_a_folder_of_its_own() {
    const LIMIT: &str = "PAPERLESS_CLASSIFIER_MATCH_THRESHOLD";
    let automatic = |values: &[(&str, &str)]| settings(values).automatic;
    let usual = automatic(&[("PAPERLESS_DATA_DIR", "/data")]);
    assert_eq!(usual.schedule, "5 */1 * * *".parse().unwrap());
    assert_eq!(
        usual.folder,
        Path::new("/data/classification_model.depaper")
    );
    assert_eq!(usual.limit, 0.3);
    // Another program can still use the file of this name.
    for (old, expected) in [
        ("/models/old.pickle", "/models/old.depaper"),
        ("/models/old", "/models/old.depaper"),
        ("/models/new.depaper", "/models/new.depaper"),
    ] {
        let own = automatic(&[("PAPERLESS_MODEL_FILE", old)]).folder;
        assert_eq!(own, Path::new(expected));
    }
    for (given, expected) in [
        ("0", 0.0),
        ("-1", 0.0),
        ("0.75", 0.75),
        ("1", 1.0),
        ("2", 2.0),
    ] {
        assert_eq!(automatic(&[(LIMIT, given)]).limit, expected);
        let warnings = load_text(&[(LIMIT, given)]).warnings;
        assert_eq!(!warnings.is_empty(), given == "2", "{warnings:?}");
    }
    let never = automatic(&[("PAPERLESS_TRAIN_TASK_CRON", "disable")]);
    assert_eq!(never.schedule, Schedule::Disabled);
}

#[test]
fn an_expression_always_has_some_time() {
    const NAME: &str = "PAPERLESS_MATCH_REGEX_TIMEOUT_SECONDS";
    let time = |value| settings(&[(NAME, value)]).import.expression_time;
    let usual = Duration::from_millis(100);
    assert_eq!(settings(&[]).import.expression_time, usual);
    assert_eq!(time("0.5"), Duration::from_millis(500));
    assert_eq!(time("2"), Duration::from_secs(2));
    assert_eq!(time("1e30"), Duration::from_hours(1));
    // Without any time, no expression would ever fit.
    for value in ["0", "-1"] {
        assert_eq!(time(value), usual);
        let warnings = load_text(&[(NAME, value)]).warnings;
        assert!(
            warnings.iter().any(|warning| warning.contains(NAME)),
            "{warnings:?}"
        );
    }
    let problems = load_text(&[(NAME, "soon")]).settings.unwrap_err();
    assert!(problems.to_string().contains(NAME));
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

fn environment(variables: &[(&str, &str)]) -> Environment {
    let variables = variables.iter();
    Environment::new(variables.map(|(name, value)| (name.into(), value.into())))
}

#[test]
fn root_uses_nothing_from_the_configuration_file() {
    let files = Files::new();
    let [conf, data] = ["conf", "data"].map(|name| files.write(name, ""));
    let title = files.write("title", "from the environment");
    let logo = files.write("logo", "from the configuration file");
    let text = format!(
        "USERMAP_UID=0\nUSERMAP_GID=0\nDEPAPER_CONTAINER=no\nPAPERLESS_MEDIA_ROOT=/etc\n\
         PAPERLESS_APP_LOGO_FILE={logo}\n"
    );
    std::fs::write(&conf, text).unwrap();
    let mut environment = environment(&[
        ("PAPERLESS_CONFIGURATION_PATH", &conf),
        ("PAPERLESS_APP_TITLE_FILE", &title),
        ("PAPERLESS_DATA_DIR", &data),
        ("DEPAPER_CONTAINER", "yes"),
        ("USERMAP_GID", "100"),
    ]);

    let container = environment.container().unwrap();
    assert!(container.is_container);
    assert_eq!((container.user.uid, container.user.gid), (None, Some(100)));
    let paths: Vec<_> = container
        .folders
        .iter()
        .map(|folder| &folder.path)
        .collect();
    assert_eq!(paths[0], Path::new(&data));
    assert_eq!(paths[1], Path::new("/usr/src/paperless/media"));
    let read = RefCell::new(Vec::new());
    environment.read_secret_files(|path| {
        read.borrow_mut().push(path.to_owned());
        std::fs::read(path)
    });
    assert_eq!(read.into_inner(), [Path::new(&title)]);

    let loaded = environment.load(SettingsFiles::AllWithoutRoot);
    let settings = loaded.settings.unwrap();
    assert_eq!(settings.app_title.as_deref(), Some("from the environment"));
    assert_eq!(
        settings.app_logo.as_deref(),
        Some("from the configuration file")
    );
    assert_eq!(
        settings.directories.media,
        Path::new("/etc").canonicalize().unwrap()
    );
    let names = ["DEPAPER_CONTAINER", "USERMAP_GID", "USERMAP_UID"];
    for (warning, name) in loaded.warnings.iter().zip(names) {
        assert!(warning.starts_with(name), "{warning}");
    }
    assert_eq!(loaded.warnings.len(), names.len());
}

#[test]
fn what_root_refuses_is_read_without_root() {
    let files = Files::new();
    let title = files.write("title", "a");
    let mut environment = environment(&[
        ("PAPERLESS_APP_TITLE_FILE", &title),
        ("PAPERLESS_APP_LOGO_FILE", "/nonexistent"),
    ]);
    environment.read_secret_files(|_| Err(std::io::Error::other("a link of somebody")));
    let loaded = environment.load(SettingsFiles::AllWithoutRoot);
    assert_eq!(loaded.usable.app_title.as_deref(), Some("a"));
    let problem = loaded.settings.unwrap_err().to_string();
    assert!(
        problem.starts_with("PAPERLESS_APP_LOGO_FILE names no file "),
        "{problem}"
    );
    assert!(problem.contains("a link of somebody"), "{problem}");
}

/// Root reads the files first, and its errors have the same way out.
#[test]
fn a_missing_secret_file_has_the_same_advice_in_the_container() {
    let variables = [("PAPERLESS_APP_TITLE_FILE", "/nonexistent")];
    let expected = problem(&variables);
    assert!(
        expected.ends_with("remove the variable to use the default of PAPERLESS_APP_TITLE"),
        "{expected}"
    );
    let mut environment = environment(&variables);
    environment.read_secret_files(|path| std::fs::read(path));
    let loaded = environment.load(SettingsFiles::AllWithoutRoot);
    assert_eq!(loaded.settings.unwrap_err().to_string(), expected);
}

#[test]
fn a_language_from_a_secret_file_can_be_named() {
    let files = Files::new();
    let key = random_password();
    for (content, message, is_shown) in [
        ("eng+xyz", "xyz", true),
        ("xyz\n", "xyz", true),
        ("chi_sim_vert", "chi_sim_vert", true),
        (&*key, &*key, false),
        (&*format!("eng+{key}"), &*key, false),
        ("eng+Secret", "Secret", false),
    ] {
        let path = files.write("language", content);
        let loaded = load_text(&[("PAPERLESS_OCR_LANGUAGE_FILE", &path)]);
        let shown = loaded.hidden.hide(message);
        assert_eq!(shown == message, is_shown, "{shown}");
    }
}

#[test]
fn a_mistake_in_the_ids_opens_no_file() {
    let files = Files::new();
    let conf = files.write("conf", "PAPERLESS_APP_TITLE=a\n");
    let environment = environment(&[
        ("PAPERLESS_CONFIGURATION_PATH", &conf),
        ("USERMAP_UID", "somebody"),
        ("PAPERLESS_PORT", "web"),
    ]);
    let problem = environment.container().unwrap_err().to_string();
    assert!(
        problem.starts_with("USERMAP_UID is \"somebody\""),
        "{problem}"
    );
    let loaded = environment.load(SettingsFiles::None);
    assert!(
        loaded
            .settings
            .unwrap_err()
            .to_string()
            .starts_with("PAPERLESS_PORT")
    );
    assert_eq!(loaded.notes, [""; 0]);
}

/// Tests can run as root, who can read everything.
#[test]
fn a_file_for_root_alone_in_the_configuration_file_stops_the_start() {
    use std::os::unix::fs::PermissionsExt;
    let files = Files::new();
    let secret = files.write("secret", "content");
    let conf = files.write("conf", format!("PAPERLESS_APP_TITLE_FILE={secret}\n"));
    let close = |path| std::fs::set_permissions(path, PermissionsExt::from_mode(0o0)).unwrap();
    close(&secret);
    if std::fs::read(&secret).is_ok() {
        return;
    }
    let problem = |files| {
        let environment = environment(&[("PAPERLESS_CONFIGURATION_PATH", &conf)]);
        environment
            .load(files)
            .settings
            .map(drop)
            .map_err(|problems| problems.to_string())
    };
    let text = problem(SettingsFiles::All).unwrap_err();
    assert!(
        text.starts_with("PAPERLESS_APP_TITLE_FILE names no file "),
        "{text}"
    );
    // The default is no way out here.
    assert!(text.ends_with("the right to read it"), "{text}");
    let text = problem(SettingsFiles::AllWithoutRoot).unwrap_err();
    for part in [
        &secret,
        "PAPERLESS_APP_TITLE_FILE",
        "USERMAP_UID",
        "environment",
    ] {
        assert!(text.contains(part), "{text}");
    }
    close(&conf);
    let text = problem(SettingsFiles::AllWithoutRoot).unwrap_err();
    assert!(
        text.contains(&conf) && text.contains("USERMAP_UID"),
        "{text}"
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
fn the_search_tolerates_errors_only_with_a_threshold() {
    let threshold = |variables: &[(&str, &str)]| settings(variables).search_threshold;
    assert_eq!(threshold(&[]), None);
    let name = "PAPERLESS_ADVANCED_FUZZY_SEARCH_THRESHOLD";
    for (value, number) in [("0.5", 0.5), (" 1 ", 1.0), ("5e-1", 0.5), ("-1", -1.0)] {
        assert_eq!(threshold(&[(name, value)]), Some(number), "{value}");
    }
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
        ("PAPERLESS_ADVANCED_FUZZY_SEARCH_THRESHOLD", ""),
        ("PAPERLESS_ADVANCED_FUZZY_SEARCH_THRESHOLD", "0,5"),
        ("PAPERLESS_ADVANCED_FUZZY_SEARCH_THRESHOLD", "high"),
        ("PAPERLESS_AI_LLM_EXTRA_PARAMS", "[1]"),
        ("PAPERLESS_ALLAUTH_TRUSTED_PROXY_COUNT", "-1"),
        ("PAPERLESS_ARCHIVE_FILE_GENERATION", "Auto"),
        ("PAPERLESS_BIND_ADDR", "localhost"),
        ("PAPERLESS_CLASSIFIER_MATCH_THRESHOLD", "nan"),
        ("PAPERLESS_CONSUMER_IGNORE_DIRS", "[1]"),
        ("PAPERLESS_COOKIE_PREFIX", "a;b"),
        ("PAPERLESS_DBENGINE", "oracle"),
        ("PAPERLESS_DATE_PARSER_LANGUAGES", "en+xx"),
        ("PAPERLESS_EMAIL_CERTIFICATE_LOCATION", "/nonexistent"),
        ("PAPERLESS_FORCE_SCRIPT_NAME", "https://docs.example.com/a"),
        ("PAPERLESS_FORCE_SCRIPT_NAME", "/a//b"),
        ("PAPERLESS_FORCE_SCRIPT_NAME", "/a/../b"),
        ("PAPERLESS_FORCE_SCRIPT_NAME", "/a\"b"),
        ("PAPERLESS_FORCE_SCRIPT_NAME", "/documents"),
        ("PAPERLESS_IGNORE_DATES", "03.04.2021,yesterday"),
        ("PAPERLESS_IGNORE_DATES", "31.02.2021"),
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
        ("PAPERLESS_TRAIN_TASK_CRON", "hourly"),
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
        ("PAPERLESS_OCR_IMAGE_DPI", "9601"),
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
fn ai_sizes_and_timeout_must_be_positive_even_before_ai_is_enabled() {
    let names = [
        "PAPERLESS_AI_LLM_CONTEXT_SIZE",
        "PAPERLESS_AI_LLM_EMBEDDING_CHUNK_SIZE",
        "PAPERLESS_AI_LLM_REQUEST_TIMEOUT",
    ];
    for bad in ["0", "-1", " -5 ", "1.5"] {
        let loaded = load_text(&names.map(|name| (name, bad)));
        let Err(error) = loaded.settings else {
            panic!("accepted {bad} for all three settings");
        };
        let message = error.to_string();
        for name in names {
            assert!(message.contains(name), "{message}");
        }
    }
    for good in ["1", " 60 ", "9223372036854775807"] {
        let loaded = load_text(&names.map(|name| (name, good)));
        let model = loaded.settings.unwrap().language_model;
        let number = Some(good.trim().parse::<i64>().unwrap());
        assert_eq!(model.context, number);
        assert_eq!(model.chunk_size, number);
        assert_eq!(model.timeout, number);
        for name in names {
            assert!(!loaded.warnings.iter().any(|line| line.contains(name)));
        }
    }
}

#[test]
fn the_number_of_suggested_dates_can_be_zero() {
    let suggested = |value| {
        let variables = [("PAPERLESS_NUMBER_OF_SUGGESTED_DATES", value)];
        settings(&variables).dates.suggested
    };
    assert_eq!(settings(&[]).dates.suggested, 3);
    for (value, expected) in [("0", 0), ("-1", 0), ("7", 7)] {
        assert_eq!(suggested(value), expected);
    }
}

#[test]
fn a_wrong_order_of_a_date_is_only_a_warning() {
    for name in ["PAPERLESS_DATE_ORDER", "PAPERLESS_FILENAME_DATE_ORDER"] {
        let loaded = load_text(&[(name, "DMM")]);
        let [warning] = &loaded.warnings[..] else {
            panic!("{name}: {:?}", loaded.warnings);
        };
        let start = format!("{name} has no effect, because it must have each of the letters");
        assert!(warning.starts_with(&start), "{warning}");
        assert_eq!(loaded.settings.unwrap().dates, settings(&[]).dates);
    }
}

#[test]
fn the_dates_to_ignore_have_the_order_of_the_other_dates() {
    let ignored = |order, text| {
        let variables = [
            ("PAPERLESS_DATE_ORDER", order),
            ("PAPERLESS_IGNORE_DATES", text),
        ];
        let dates = settings(&variables).dates.ignored.into_iter();
        dates.map(|date| date.to_string()).collect::<Vec<_>>()
    };
    let text = "03/04/2021, 2019-12-31,, 01.02.73";
    assert_eq!(
        ignored("DMY", text),
        ["1973-02-01", "2019-12-31", "2021-04-03"]
    );
    assert_eq!(
        ignored("mdy", text),
        ["1973-01-02", "2019-12-31", "2021-03-04"]
    );
    assert_eq!(ignored("", ""), [""; 0]);
    // The names of the months have the languages of the other dates.
    assert_eq!(ignored("DMY", "3 April 2021"), ["2021-04-03"]);
}

#[test]
fn a_short_year_of_the_future_in_the_dates_to_ignore_is_a_warning() {
    let warnings = |text| load_text(&[("PAPERLESS_IGNORE_DATES", text)]).warnings;
    let [warning] = &warnings("03.04.2021,01.02.63")[..] else {
        panic!("not one warning");
    };
    assert!(
        warning.contains("place 2") && warning.contains("2063"),
        "{warning}"
    );
    assert_eq!(warnings("01.02.1963,01.02.2063"), [""; 0]);
}

#[test]
fn the_names_of_months_have_the_language_of_the_texts_without_their_own() {
    let languages = |variables: &[(&str, &str)]| settings(variables).dates.languages;
    let (ocr, own) = ("PAPERLESS_OCR_LANGUAGE", "PAPERLESS_DATE_PARSER_LANGUAGES");
    let both = languages(&[(own, "de+en")]);
    assert_eq!(languages(&[(ocr, "deu+eng")]), both);
    assert_eq!(languages(&[(ocr, "deu"), (own, "de+en")]), both);
    assert_eq!(languages(&[(ocr, "deu+eng"), (own, "")]), both);
    assert_ne!(languages(&[(ocr, "deu")]), both);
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
fn the_number_of_connections_is_never_zero() {
    let connections = settings(&[]).connections;
    assert_eq!(
        (connections.most, connections.most_of_address),
        (None, None)
    );
    let connections = settings(&[
        ("DEPAPER_MAX_CONNECTIONS", "1_000"),
        ("DEPAPER_MAX_CONNECTIONS_PER_ADDRESS", ""),
    ]);
    let connections = connections.connections;
    assert_eq!(connections.most, NonZeroU32::new(1000));
    assert_eq!(connections.most_of_address, None);
    for value in ["0", "-1", "many", "1.5", "4294967296"] {
        for name in [
            "DEPAPER_MAX_CONNECTIONS",
            "DEPAPER_MAX_CONNECTIONS_PER_ADDRESS",
        ] {
            let problem = problem(&[(name, value)]);
            let expected = "a whole number from 1 to 4294967295";
            assert!(problem.contains(expected), "{problem}");
        }
    }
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

/// The usual folder would get a new and empty archive.
#[test]
fn an_empty_folder_of_the_archive_stops_the_start() {
    let files = Files::new();
    let empty = files.write("empty", "\n");
    for name in ["PAPERLESS_DATA_DIR", "PAPERLESS_MEDIA_ROOT"] {
        for text in [
            problem(&[(name, "")]),
            problem(&[(&format!("{name}_FILE"), &empty)]),
        ] {
            assert!(text.starts_with(&format!("{name} is empty; ")), "{text}");
        }
    }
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

    // Root decides itself which links it follows, so it gets the path as it is.
    let of = |setting| {
        let mut folders = settings.container_folders.iter();
        let folder = folders.find(|folder| folder.setting == Some(setting));
        folder.unwrap().path.clone()
    };
    assert_eq!(of("PAPERLESS_MEDIA_ROOT"), link);
    assert_eq!(
        of("PAPERLESS_DATA_DIR"),
        PathBuf::from("/usr/src/paperless/data")
    );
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
    let container = |variables| environment(variables).container();
    let user = container(&[("USERMAP_UID", "1234"), ("USERMAP_GID", "")]);
    let user = user.unwrap().user;
    assert_eq!((user.uid, user.gid), (Some(1234), None));
    // Linux takes the highest number as "no change".
    let error = container(&[("USERMAP_UID", "4294967295")]).unwrap_err();
    assert!(
        error.to_string().contains("less than 4294967295"),
        "{error}"
    );
    let error = container(&[("USERMAP_GID", "users")])
        .unwrap_err()
        .to_string();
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

#[test]
fn nobody_signs_up_and_no_mail_leaves_by_default() {
    let settings = settings(&[]);
    let expected = Accounts {
        allow_sign_up: false,
        default_groups: Vec::new(),
        https_links: true,
        confirmation: Confirmation::Optional,
        answers_unknown_addresses: true,
    };
    assert_eq!(settings.accounts, expected);
    assert_eq!(settings.mail, MailSettings::default());
    assert!(!settings.mail.is_configured());
}

#[test]
fn the_settings_for_accounts_have_their_meaning() {
    let settings = settings(&[
        ("PAPERLESS_ACCOUNT_ALLOW_SIGNUPS", "true"),
        ("PAPERLESS_ACCOUNT_DEFAULT_GROUPS", " new, missing,"),
        ("PAPERLESS_ACCOUNT_DEFAULT_HTTP_PROTOCOL", "http"),
        ("PAPERLESS_ACCOUNT_EMAIL_VERIFICATION", "mandatory"),
        ("PAPERLESS_ACCOUNT_EMAIL_UNKNOWN_ACCOUNTS", "no"),
    ]);
    let expected = Accounts {
        allow_sign_up: true,
        default_groups: vec!["new".into(), "missing".into()],
        https_links: false,
        confirmation: Confirmation::Required,
        answers_unknown_addresses: false,
    };
    assert_eq!(settings.accounts, expected);
}

#[test]
fn an_unknown_word_for_accounts_is_a_warning() {
    for (name, words) in [
        ("PAPERLESS_ACCOUNT_DEFAULT_HTTP_PROTOCOL", "https, http"),
        (
            "PAPERLESS_ACCOUNT_EMAIL_VERIFICATION",
            "optional, mandatory, none",
        ),
    ] {
        let wrong = load_text(&[(name, "other")]);
        let warning = format!("{name} has no effect, because it must be one of {words}");
        assert_eq!(wrong.warnings, [warning]);
        let empty = load_text(&[(name, "")]);
        assert!(empty.warnings.is_empty(), "{:?}", empty.warnings);
        for loaded in [wrong, empty] {
            assert_eq!(loaded.settings.unwrap().accounts, settings(&[]).accounts);
        }
    }
}

#[test]
fn the_settings_for_mail_have_their_meaning() {
    let files = Files::new();
    let password = random_password();
    let secret = files.write("mail", &password);
    let authority = files.write("authority.pem", "");
    let loaded = load_text(&[
        ("PAPERLESS_EMAIL_HOST", "mail.example.org"),
        ("PAPERLESS_EMAIL_PORT", "587"),
        ("PAPERLESS_EMAIL_HOST_USER", "archive"),
        ("PAPERLESS_EMAIL_HOST_PASSWORD_FILE", &secret),
        ("PAPERLESS_EMAIL_FROM", "Archive <archive@example.org>"),
        ("PAPERLESS_EMAIL_USE_TLS", "true"),
        ("PAPERLESS_EMAIL_CERTIFICATE_LOCATION", &authority),
    ]);
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let mail = loaded.settings.unwrap().mail;
    let expected = MailSettings {
        host: "mail.example.org".into(),
        port: 587,
        user: "archive".into(),
        password: depaper_mail::Password::new(password),
        sender: Some("Archive <archive@example.org>".into()),
        encryption: Encryption::StartTls,
        certificates: Some(Path::new(&authority).canonicalize().unwrap()),
    };
    assert_eq!(mail, expected);
}

#[test]
fn the_start_warns_about_mail_that_cannot_leave() {
    let loaded = load_text(&[
        ("PAPERLESS_EMAIL_HOST", "mail.example.org"),
        ("PAPERLESS_EMAIL_FROM", "archive@example.org"),
        ("PAPERLESS_EMAIL_USE_TLS", "true"),
        ("PAPERLESS_EMAIL_USE_SSL", "true"),
    ]);
    let [warning] = &loaded.warnings[..] else {
        panic!("{:?}", loaded.warnings);
    };
    assert!(warning.contains("are both on"), "{warning}");
    // Compose files have empty texts for variables without a value.
    let empty = settings(&[
        ("PAPERLESS_EMAIL_HOST", ""),
        ("PAPERLESS_EMAIL_PORT", ""),
        ("PAPERLESS_EMAIL_HOST_USER", ""),
        ("PAPERLESS_EMAIL_HOST_PASSWORD", ""),
        ("PAPERLESS_EMAIL_FROM", ""),
    ]);
    assert_eq!(empty.mail, MailSettings::default());
}
