//! The closed lists of words in the settings index. Both the common
//! spelling and each alias come from the same declaration as the parser.

use std::fmt::Write as _;

use crate::settings::{CONFIRMATIONS, PROTOCOLS};
use crate::value::{Choices, Engine};
use crate::{ArchiveFileGeneration, Cleaning, ColorConversion, MailLayout, OcrMode, OutputType};

fn spellings(choices: Choices) -> String {
    let mut names = Vec::new();
    for (name, aliases) in choices {
        names.push(format!("`{name}`"));
        for alias in *aliases {
            names.push(format!("`{alias}` (same as `{name}`)"));
        }
    }
    names.join(", ")
}

fn words<T>(choices: &[(&str, T)]) -> String {
    choices
        .iter()
        .map(|(name, _)| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

pub(super) fn append(index: &mut String) {
    index.push_str("\n## Fixed choices\n\n\
        Use the first spelling of a mode in a new configuration. See [text recognition](settings.md#text-recognition) before changing an old OCR mode. For the connection options, see [database settings](settings.md#database).\n\n\
        | Variable | Option or system | Values |\n\
        | --- | --- | --- |\n");
    let mut row = |name: &str, option: &str, values: String| {
        let variable = format!("PAPERLESS_{name}");
        assert_eq!(
            super::find(&variable).map(|s| s.state),
            Some(super::State::Used),
            "{variable}"
        );
        assert!(!values.is_empty());
        writeln!(index, "| `{variable}` | {option} | {values} |").unwrap();
    };
    row("ACCOUNT_DEFAULT_HTTP_PROTOCOL", "—", words(PROTOCOLS));
    row("ACCOUNT_EMAIL_VERIFICATION", "—", words(CONFIRMATIONS));
    for name in ["AI_LLM_BACKEND", "AI_LLM_EMBEDDING_BACKEND"] {
        let setting = super::find(&format!("PAPERLESS_{name}")).unwrap();
        let super::Check::OneOf(backends) = setting.check else {
            panic!("{name} has no list of values")
        };
        let backends: Vec<_> = backends.iter().map(|backend| (*backend, ())).collect();
        row(name, "—", words(&backends));
    }
    row(
        "ARCHIVE_FILE_GENERATION",
        "—",
        spellings(ArchiveFileGeneration::CHOICES),
    );
    row("DBENGINE", "—", spellings(Engine::CHOICES));
    for (option, modes) in crate::database::connection_choices() {
        row("DB_OPTIONS", &format!("`{option}`"), spellings(modes));
    }
    for (system, (_, modes)) in ["PostgreSQL", "MariaDB"]
        .into_iter()
        .zip(crate::database::connection_choices())
    {
        row("DBSSLMODE", system, spellings(modes));
    }
    row(
        "EMAIL_PARSE_DEFAULT_LAYOUT",
        "—",
        spellings(MailLayout::CHOICES),
    );
    row("OCR_CLEAN", "—", spellings(Cleaning::CHOICES));
    row(
        "OCR_COLOR_CONVERSION_STRATEGY",
        "—",
        spellings(ColorConversion::CHOICES),
    );
    row("OCR_MODE", "—", spellings(OcrMode::CHOICES));
    row("OCR_OUTPUT_TYPE", "—", spellings(OutputType::CHOICES));
    row(
        "REMOTE_OCR_MODE",
        "—",
        spellings(crate::value::RemoteMode::CHOICES),
    );
    let languages: Vec<_> = crate::Language::names().map(|name| (name, ())).collect();
    row("SEARCH_LANGUAGE", "—", words(&languages));
}

#[test]
fn each_alias_keeps_the_mode_it_selects() {
    assert_eq!(
        spellings(&[("auto", &["skip"]), ("force", &["all-pages"])]),
        "`auto`, `skip` (same as `auto`), `force`, `all-pages` (same as `force`)"
    );
}
