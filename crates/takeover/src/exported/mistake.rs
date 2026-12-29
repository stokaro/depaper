/// Why an export cannot be read. The texts name the record, and never a value of it: the export of
/// a stranger has no right to write into the log.
#[derive(Debug, thiserror::Error)]
pub enum Mistake {
    #[error("the passphrase is wrong or a protected field is damaged, and nothing was imported")]
    Protected,

    #[error("cannot protect the imported mail account with this installation's secret key")]
    Seal,

    #[error("the archive now has documents, so the import stopped")]
    NotEmpty,

    #[error(
        "the export has records of a type that this version of Depaper does not know: {record}"
    )]
    Type { record: String },

    #[error("the export has the record {record} twice")]
    Twice { record: String },

    #[error("{record} has the field {field}, which this version of Depaper does not know")]
    Field { record: String, field: String },

    #[error("{record} has no field {field}")]
    Missing { record: String, field: String },

    #[error("the field {field} of {record} is not {wanted}")]
    Value {
        record: String,
        field: String,
        wanted: &'static str,
    },

    #[error("the export has the format {found}, and this version of Depaper reads formats 1 and 2")]
    Format { found: i64 },

    #[error("the export names the first file of a public link but lacks depaper.installation")]
    MissingInstallation,

    #[error("Depaper cannot read {record}, a record that only it writes")]
    Own { record: String },

    #[error(
        "{name} {}", if *is_cut { "ends too early, so the export is not complete".to_owned() }
        else { format!("is no list of records, see line {line}") }
    )]
    Json {
        name: String,
        line: usize,
        is_cut: bool,
    },

    #[error("{name} is not the file that the main manifest names, so it is from another export")]
    Part { name: String },

    #[error(
        "in the {kind}, number {id} of the export has the {column} that number {here} has here. \
         Change the one here, and import again"
    )]
    Taken {
        kind: String,
        column: &'static str,
        id: i64,
        here: i64,
    },

    #[error(
        "the file of document {id}, which is here already, is a version of another document in the \
         export"
    )]
    Version { id: i64 },

    #[error("the field {field} of {record} names a {wanted} that is not in the export")]
    Reference {
        record: String,
        field: String,
        wanted: &'static str,
    },
}
