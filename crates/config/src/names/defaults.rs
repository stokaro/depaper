//! Check the default column before adding it to the generated settings index.
use super::State;
use crate::{Environment, Files, Settings};
use std::collections::BTreeMap;

pub(super) fn checked(guide: &str) -> Result<BTreeMap<&str, &str>, String> {
    let defaults = Environment::new([]).load(Files::None).settings.unwrap();
    let mut result = BTreeMap::new();
    let mut column = None;
    for (i, line) in guide.lines().enumerate() {
        let Some(row) = line.strip_prefix('|') else {
            column = None;
            continue;
        };
        let cells = row.split('|').map(str::trim).collect::<Vec<_>>();
        let Some(index) = column else {
            column = cells.iter().position(|&cell| cell == "Default");
            continue;
        };
        if cells[0].starts_with("---") {
            continue;
        }
        // Both table formats put the environment variable before the default.
        let name = index
            .checked_sub(1)
            .and_then(|n| cells.get(n))
            .and_then(|cell| literal(cell))
            .ok_or_else(|| format!("Missing variable on line {}", i + 1))?;
        let value = cells.get(index).copied().unwrap_or_default();
        if result
            .insert(name, value)
            .is_some_and(|previous| previous != value)
        {
            return Err(format!("Different defaults for {name}"));
        }
        if !super::find(name).is_some_and(|setting| setting.state == State::Used)
            || !matches_default(name, value, &defaults)
        {
            return Err(format!(
                "Check the default of {name} in docs/settings.md on line {}",
                i + 1
            ));
        }
    }
    Ok(result)
}

fn literal(cell: &str) -> Option<&str> {
    cell.strip_prefix('`')?
        .strip_suffix('`')
        .filter(|value| !value.trim().is_empty())
}

// For a description such as 'every ten minutes', check that the server
// leaves the choice of a minute to the scheduler. The same applies to the
// pixel limit in the image processor.
fn matches_default(name: &str, cell: &str, base: &Settings) -> bool {
    let Some(name) = name.strip_prefix("PAPERLESS_") else {
        return false;
    };
    let sign = &base.sign_in;
    let mail = &base.mail;
    let ocr = &base.ocr;
    match name {
        "OCR_PAGES" => cell == "all" && ocr.pages == 0,
        "OCR_IMAGE_DPI" => cell == "none" && ocr.image_dpi.is_none(),
        "OCR_MAX_IMAGE_PIXELS" => cell == "100 million" && ocr.max_image_pixels.is_none(),
        "OCR_USER_ARGS" => cell == "none" && ocr.user_arguments.is_empty(),
        "REMOTE_OCR_ENGINE" => cell == "none" && !base.remote_ocr.azure,
        "REMOTE_OCR_API_KEY" => cell == "empty" && base.remote_ocr.api_key.is_none(),
        "REMOTE_OCR_ENDPOINT" => cell == "empty" && base.remote_ocr.endpoint.is_none(),
        "EMAIL_GNUPG_HOME" => cell == "empty" && base.gnupg_home.is_none(),
        "FILENAME_FORMAT" => cell == "empty" && base.file_name_format.is_none(),
        "LOGOUT_REDIRECT_URL" => cell == "empty" && sign.logout_redirect_url.is_none(),
        "AUTO_LOGIN_USERNAME" => cell == "empty" && sign.auto_login.is_none(),
        "SOCIAL_ACCOUNT_DEFAULT_GROUPS" => cell == "empty" && sign.provider_groups.is_empty(),
        "SOCIAL_ACCOUNT_SYNC_SUPERUSER_GROUP" => cell == "empty" && sign.superuser_group.is_none(),
        "SOCIAL_ACCOUNT_SYNC_STAFF_GROUP" => cell == "empty" && sign.staff_group.is_none(),
        "ACCOUNT_DEFAULT_GROUPS" => cell == "empty" && base.accounts.default_groups.is_empty(),
        "EMAIL_TASK_CRON" => cell == "every ten minutes" && base.mail_schedule.is_none(),
        "EMAIL_HOST_USER" => cell == "empty" && mail.user.is_empty(),
        "EMAIL_HOST_PASSWORD" => cell == "empty" && mail.password == Default::default(),
        "EMAIL_FROM" => cell == "the user name" && mail.sender.is_none(),
        "OAUTH_CALLBACK_BASE_URL" => {
            cell == "public address" && base.mail_providers.callback.is_none()
        }
        "GMAIL_OAUTH_CLIENT_ID" | "GMAIL_OAUTH_CLIENT_SECRET" => {
            cell == "empty" && base.mail_providers.gmail.is_none()
        }
        "OUTLOOK_OAUTH_CLIENT_ID" | "OUTLOOK_OAUTH_CLIENT_SECRET" => {
            cell == "empty" && base.mail_providers.outlook.is_none()
        }
        "EMAIL_CERTIFICATE_LOCATION" => cell == "empty" && mail.certificates.is_none(),
        "WEBHOOKS_ALLOWED_PORTS" => cell == "Empty" && base.webhook_ports.is_empty(),
        _ => literal(cell).is_some_and(|value| reads_as_default(name, value, base)),
    }
}

// Read one value at a time so that another setting cannot hide its effect.
fn reads_as_default(name: &str, value: &str, base: &Settings) -> bool {
    let loaded =
        Environment::new([(format!("PAPERLESS_{name}").into(), value.into())]).load(Files::None);
    let Ok(s) = loaded.settings else {
        return false;
    };
    if !loaded.warnings.is_empty() || !s.without_effect.is_empty() {
        return false;
    }
    match name {
        "FILENAME_FORMAT_REMOVE_NONE" => {
            s.file_names_remove_missing == base.file_names_remove_missing
        }
        "EMPTY_TRASH_TASK_CRON" => s.trash_schedule == base.trash_schedule,
        "SANITY_TASK_CRON" => s.sanity_schedule == base.sanity_schedule,
        "LLM_INDEX_TASK_CRON" => s.embedding_schedule == base.embedding_schedule,
        "TRAIN_TASK_CRON" => s.automatic.schedule == base.automatic.schedule,
        "WORKFLOW_SCHEDULED_TASK_CRON" => s.workflow_schedule == base.workflow_schedule,
        "SHARE_LINK_BUNDLE_CLEANUP_CRON" => s.bundle_schedule == base.bundle_schedule,
        "EMAIL_HOST" | "EMAIL_PORT" | "EMAIL_USE_SSL" | "EMAIL_USE_TLS" => s.mail == base.mail,
        "REMOTE_OCR_MODE" | "REMOTE_OCR_ALLOW_INTERNAL_ENDPOINTS" => {
            s.remote_ocr == base.remote_ocr
        }
        "AI_LLM_ALLOW_INTERNAL_ENDPOINTS" => {
            s.allows_internal_model_servers == base.allows_internal_model_servers
        }
        "ENABLE_GPG_DECRYPTOR" => s.decrypt_mail == base.decrypt_mail,
        "EMAIL_ALLOW_INTERNAL_HOSTS" => {
            s.allows_internal_mail_servers == base.allows_internal_mail_servers
        }
        "WEBHOOKS_ALLOWED_SCHEMES" => s.webhook_schemes == base.webhook_schemes,
        "WEBHOOKS_ALLOW_INTERNAL_REQUESTS" => s.webhook_internal == base.webhook_internal,
        "SESSION_CLEANUP_TASK_CRON"
        | "SESSION_COOKIE_AGE"
        | "ACCOUNT_SESSION_REMEMBER"
        | "ENABLE_HTTP_REMOTE_USER"
        | "ENABLE_HTTP_REMOTE_USER_API"
        | "HTTP_REMOTE_USER_HEADER_NAME"
        | "DISABLE_REGULAR_LOGIN"
        | "TOKEN_THROTTLE_RATE"
        | "REDIRECT_LOGIN_TO_SSO"
        | "SOCIALACCOUNT_ALLOW_SIGNUPS"
        | "SOCIAL_AUTO_SIGNUP"
        | "SOCIAL_ACCOUNT_MFA_TRUSTED_AMR"
        | "SOCIAL_ACCOUNT_SYNC_GROUPS_CLAIM"
        | "SOCIAL_ACCOUNT_SYNC_GROUPS" => s.sign_in == base.sign_in,
        "ACCOUNT_ALLOW_SIGNUPS"
        | "ACCOUNT_EMAIL_VERIFICATION"
        | "ACCOUNT_EMAIL_UNKNOWN_ACCOUNTS"
        | "ACCOUNT_DEFAULT_HTTP_PROTOCOL" => s.accounts == base.accounts,
        "ARCHIVE_FILE_GENERATION"
        | "OCR_MODE"
        | "OCR_LANGUAGE"
        | "OCR_OUTPUT_TYPE"
        | "OCR_COLOR_CONVERSION_STRATEGY"
        | "OCR_DESKEW"
        | "OCR_ROTATE_PAGES"
        | "OCR_ROTATE_PAGES_THRESHOLD"
        | "OCR_CLEAN"
        | "CONSUMER_STORE_BARCODE_VALUES"
        | "CONSUMER_ENABLE_BARCODES"
        | "CONSUMER_ENABLE_ASN_BARCODE"
        | "CONSUMER_ASN_BARCODE_PREFIX"
        | "CONSUMER_ENABLE_TAG_BARCODE"
        | "CONSUMER_TAG_BARCODE_MAPPING"
        | "CONSUMER_TAG_BARCODE_SPLIT"
        | "CONSUMER_BARCODE_TIFF_SUPPORT"
        | "CONSUMER_BARCODE_UPSCALE"
        | "CONSUMER_BARCODE_DPI"
        | "CONSUMER_BARCODE_MAX_PAGES"
        | "CONSUMER_BARCODE_STRING"
        | "CONSUMER_BARCODE_RETAIN_SPLIT_PAGES" => s.ocr == base.ocr,
        _ => false,
    }
}

#[test]
fn the_guide_cannot_move_a_job_or_supply_an_invalid_default() {
    let table = "| Setting | Default | Job |\n| --- | --- | --- |\n";
    let name = "PAPERLESS_EMPTY_TRASH_TASK_CRON";
    let trial = |value: &str| {
        checked(&format!(
            "{table}| `{name}` | `{value}` | Delete old documents |"
        ))
        .is_ok()
    };
    assert!(trial("0 1 * * *"));
    assert!(!trial("0 5 * * *"));
    assert!(!trial("five"));
    // The configuration reader can warn and fall back to the right value.
    let bad = "| `PAPERLESS_CONSUMER_BARCODE_DPI` | `-1` | Resolution |";
    assert!(checked(&format!("{table}{bad}")).is_err());
    // An empty string silently selects the first protocol.
    let blank = "| `PAPERLESS_ACCOUNT_DEFAULT_HTTP_PROTOCOL` | `` | Links |";
    assert!(checked(&format!("{table}{blank}")).is_err());
}

#[test]
fn two_rows_describing_the_same_job_must_agree() {
    let table = "| Setting | Default | Job |\n| --- | --- | --- |\n";
    let row = "| `PAPERLESS_SESSION_CLEANUP_TASK_CRON` | `0 3 * * *` | Clean up |";
    let guide = format!("{table}{row}\n\n{table}{row}");
    assert_eq!(checked(&guide).unwrap().len(), 1);
    let different = guide.replacen("0 3", "0 03", 1);
    assert_eq!(
        checked(&different).unwrap_err(),
        "Different defaults for PAPERLESS_SESSION_CLEANUP_TASK_CRON"
    );
}
