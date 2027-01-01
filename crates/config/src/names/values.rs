//! The values that each setting accepts, for the settings index. The words come from the
//! messages of the program about a wrong value, so they change together with the check.
use std::collections::BTreeMap;

use crate::{Environment, Files};

/// Settings that take any text. The program refuses nothing here, so somebody has to say
/// what the text means.
const TEXTS: &[(&str, &[&str])] = &[
    (
        "path of a folder",
        &[
            "DEPAPER_WEB_DIR",
            "PAPERLESS_CONSUMPTION_DIR",
            "PAPERLESS_DATA_DIR",
            "PAPERLESS_EMAIL_GNUPG_HOME",
            "PAPERLESS_EMPTY_TRASH_DIR",
            "PAPERLESS_LOGGING_DIR",
            "PAPERLESS_MEDIA_ROOT",
            "PAPERLESS_SCRATCH_DIR",
            "PAPERLESS_TRASH_DIR",
        ],
    ),
    (
        "path of a file",
        &[
            "DEPAPER_PTAH",
            "PAPERLESS_CONFIGURATION_PATH",
            "PAPERLESS_MODEL_FILE",
            "PAPERLESS_POST_CONSUME_SCRIPT",
            "PAPERLESS_PRE_CONSUME_SCRIPT",
            "PAPERLESS_THUMBNAIL_FONT_NAME",
        ],
    ),
    (
        "list with commas",
        &[
            "DEPAPER_CONSUME_SCRIPT_ENV",
            "PAPERLESS_ACCOUNT_DEFAULT_GROUPS",
            "PAPERLESS_ALLOWED_HOSTS",
            "PAPERLESS_APPS",
            "PAPERLESS_CORS_ALLOWED_HOSTS",
            "PAPERLESS_CSRF_TRUSTED_ORIGINS",
            "PAPERLESS_IGNORE_DATES",
            "PAPERLESS_SOCIAL_ACCOUNT_DEFAULT_GROUPS",
            "PAPERLESS_TRUSTED_PROXIES",
            "PAPERLESS_WEBHOOKS_ALLOWED_SCHEMES",
        ],
    ),
    ("`name=value` with commas", &["PAPERLESS_DB_OPTIONS"]),
    ("language codes with `+`", &["PAPERLESS_OCR_LANGUAGE"]),
    ("language codes with spaces", &["PAPERLESS_OCR_LANGUAGES"]),
    ("a JSON object", &["PAPERLESS_OCR_USER_ARGS"]),
    ("`azureai`", &["PAPERLESS_REMOTE_OCR_ENGINE"]),
    (
        "the value that `depaper check --ai` shows",
        &[
            "DEPAPER_AI_CHAT_APPROVAL",
            "DEPAPER_AI_EMBEDDING_APPROVAL",
            "DEPAPER_AI_LLM_APPROVAL",
            "DEPAPER_AI_WORKFLOW_APPROVAL",
        ],
    ),
    (
        "HTTP or HTTPS address",
        &[
            "PAPERLESS_AI_LLM_EMBEDDING_ENDPOINT",
            "PAPERLESS_AI_LLM_ENDPOINT",
            "PAPERLESS_LOGOUT_REDIRECT_URL",
        ],
    ),
    (
        "text",
        &[
            "DJANGO_SUPERUSER_PASSWORD",
            "PAPERLESS_ADMIN_MAIL",
            "PAPERLESS_ADMIN_PASSWORD",
            "PAPERLESS_ADMIN_USER",
            "PAPERLESS_AI_LLM_API_KEY",
            "PAPERLESS_AI_LLM_EMBEDDING_API_KEY",
            "PAPERLESS_AI_LLM_EMBEDDING_MODEL",
            "PAPERLESS_AI_LLM_MODEL",
            "PAPERLESS_AI_LLM_OUTPUT_LANGUAGE",
            "PAPERLESS_ALLAUTH_TRUSTED_CLIENT_IP_HEADER",
            "PAPERLESS_APP_LOGO",
            "PAPERLESS_APP_TITLE",
            "PAPERLESS_AUTO_LOGIN_USERNAME",
            "PAPERLESS_CONSUMER_ASN_BARCODE_PREFIX",
            "PAPERLESS_CONSUMER_BARCODE_STRING",
            "PAPERLESS_CONSUMER_COLLATE_DOUBLE_SIDED_SUBDIR_NAME",
            "PAPERLESS_DBHOST",
            "PAPERLESS_DBNAME",
            "PAPERLESS_DBPASS",
            "PAPERLESS_DBUSER",
            "PAPERLESS_EMAIL_FROM",
            "PAPERLESS_EMAIL_HOST",
            "PAPERLESS_EMAIL_HOST_PASSWORD",
            "PAPERLESS_EMAIL_HOST_USER",
            "PAPERLESS_FILENAME_FORMAT",
            "PAPERLESS_GMAIL_OAUTH_CLIENT_ID",
            "PAPERLESS_GMAIL_OAUTH_CLIENT_SECRET",
            "PAPERLESS_OUTLOOK_OAUTH_CLIENT_ID",
            "PAPERLESS_OUTLOOK_OAUTH_CLIENT_SECRET",
            "PAPERLESS_REMOTE_OCR_API_KEY",
            "PAPERLESS_SECRET_KEY",
            "PAPERLESS_SOCIAL_ACCOUNT_MFA_TRUSTED_AMR",
            "PAPERLESS_SOCIAL_ACCOUNT_SYNC_GROUPS_CLAIM",
            "PAPERLESS_SOCIAL_ACCOUNT_SYNC_STAFF_GROUP",
            "PAPERLESS_SOCIAL_ACCOUNT_SYNC_SUPERUSER_GROUP",
            "PAPERLESS_STATIC_URL",
        ],
    ),
];

/// Some settings only count together with these.
const SITUATIONS: &[&[(&str, &str)]] = &[
    &[("PAPERLESS_ENABLE_HTTP_REMOTE_USER", "true")],
    &[("PAPERLESS_DBHOST", "db.example")],
    &[
        ("PAPERLESS_DBHOST", "db.example"),
        ("PAPERLESS_DBENGINE", "mariadb"),
    ],
];

/// What a reader can enter for one setting, as the cell of a table.
pub(super) fn of(name: &str) -> Result<String, String> {
    let expected = expected(name);
    let texts: Vec<_> = TEXTS
        .iter()
        .filter(|(_, names)| names.contains(&name))
        .map(|(kind, _)| *kind)
        .collect();
    match (expected.as_slice(), texts.as_slice()) {
        ([], [kind]) => Ok((*kind).into()),
        (phrases, []) if !phrases.is_empty() => {
            if phrases.iter().any(|phrase| phrase.starts_with("true, 1")) {
                return Ok("`true` or `false`".into());
            }
            if phrases.iter().all(|phrase| is_choice(phrase)) {
                return Ok("[fixed choices](#fixed-choices)".into());
            }
            let [phrase] = phrases else {
                return Err(format!("{name} has several meanings: {phrases:?}"));
            };
            Ok(with_example(phrase))
        }
        ([], _) => Err(format!("say in TEXTS what {name} takes: {texts:?}")),
        _ => Err(format!("{name} is not any text: {expected:?}")),
    }
}

/// What the messages about wrong values say. A later probe gives a narrower answer.
fn expected(name: &str) -> Vec<String> {
    let mut all = Vec::new();
    for situation in SITUATIONS {
        let mut last = None;
        for probe in ["?", "-5"] {
            last = refusal(name, probe, situation).or(last);
        }
        all.extend(last);
    }
    all.sort();
    all.dedup();
    all
}

fn refusal(name: &str, probe: &str, situation: &[(&str, &str)]) -> Option<String> {
    let others = situation.iter().filter(|(other, _)| *other != name);
    let values = others.copied().chain([(name, probe)]);
    let values = values.map(|(name, value)| (name.into(), value.into()));
    let environment = Environment::new(values.collect::<Vec<_>>());
    let container = environment.container().err();
    let loaded = environment.load(Files::None);
    let problems = loaded.settings.err();
    let mut messages: Vec<_> = [container, problems]
        .into_iter()
        .flatten()
        .flat_map(|problems| problems.0)
        .chain(loaded.warnings)
        .filter(|message| message.starts_with(name))
        .collect();
    messages.sort();
    messages.iter().find_map(|message| {
        let phrase = ["must be ", "must have ", " needs "]
            .iter()
            .find_map(|start| Some(message.split_once(start)?.1))?;
        let phrase = phrase.split(';').next()?;
        Some(phrase.trim_start_matches("one of ").into())
    })
}

fn is_choice(phrase: &str) -> bool {
    let words = phrase.split(", ").flat_map(|part| part.split(" or "));
    words.clone().count() > 1 && words.into_iter().all(|word| !word.contains(' '))
}

/// Puts the example at the end of a phrase into code.
fn with_example(phrase: &str) -> String {
    let phrase = phrase.replace("disable or ", "`disable` or ");
    for start in ["such as ", "for example "] {
        if let Some((before, example)) = phrase.split_once(start)
            && !example.contains(", with ")
        {
            let examples: Vec<_> = example.split(" or ").map(|e| format!("`{e}`")).collect();
            return format!("{before}{start}{}", examples.join(" or "));
        }
    }
    phrase
}

#[test]
fn each_text_is_a_setting_that_has_an_effect_and_is_here_once() {
    let mut seen = BTreeMap::new();
    for (kind, names) in TEXTS {
        for name in *names {
            let state = super::find(name).map(|setting| setting.state);
            assert_eq!(state, Some(super::State::Used), "{name}");
            assert_eq!(seen.insert(name, kind), None, "{name}");
        }
    }
}

#[test]
fn the_words_come_from_the_check_of_the_value() {
    assert_eq!(
        of("PAPERLESS_OCR_IMAGE_DPI").unwrap(),
        "a whole number from 1 to 9600"
    );
    assert_eq!(of("PAPERLESS_COOKIE_SECURE").unwrap(), "`true` or `false`");
    assert_eq!(
        of("PAPERLESS_DBSSLMODE").unwrap(),
        "[fixed choices](#fixed-choices)"
    );
    assert_eq!(
        of("PAPERLESS_TOKEN_THROTTLE_RATE").unwrap(),
        "a number and sec, min, hour or day, such as `5/min`"
    );
    // A new setting without a check needs an entry in TEXTS.
    assert!(of("PAPERLESS_REDIS").is_err());
}
