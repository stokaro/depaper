//! Commands of paperless-ngx that scripts call and that Depaper does not have
//! yet.

/// The names, and the issues that bring them.
const COMMANDS: [(&str, u16); 15] = [
    ("changepassword", 71),
    ("convert_mariadb_uuid", 67),
    ("document_archiver", 118),
    ("document_consumer", 106),
    ("document_create_classifier", 104),
    ("document_exporter", 142),
    ("document_fuzzy_match", 214),
    ("document_importer", 144),
    ("document_llmindex", 211),
    ("document_renamer", 140),
    ("document_retagger", 192),
    ("document_sanity_checker", 146),
    ("document_thumbnails", 118),
    ("mail_fetcher", 125),
    ("prune_audit_logs", 89),
];

/// What the user of such a command has to know.
pub fn explain(command: &str) -> Option<String> {
    let (name, issue) = COMMANDS.iter().find(|(name, _)| *name == command)?;
    Some(format!(
        "Depaper has no command {name} yet, and nothing was done; \
         https://github.com/stokaro/depaper/issues/{issue} is about it"
    ))
}
