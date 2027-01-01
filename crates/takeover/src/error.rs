use std::path::PathBuf;

use depaper_database::counted;

use crate::versions::ACCEPTED;

const STEPS: &str = "All steps: https://github.com/stokaro/depaper/blob/main/docs/migration.md";

/// Why a start stops, or why a command does nothing. Each text says what the
/// user can do. No text contains a value from the old database.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "cannot preserve the private copy of share link bundle {id}. Check the data directory and free space, then start Depaper again"
    )]
    Quarantine {
        id: i64,
        #[source]
        source: std::io::Error,
    },

    #[error(transparent)]
    Database(#[from] depaper_database::Error),

    #[error(transparent)]
    Storage(#[from] depaper_storage::Error),

    /// The export of somebody has something that does not fit.
    #[error(transparent)]
    Export(#[from] crate::exported::Mistake),

    #[error("cannot read {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error(
        "{place} is from {version}: its last change is \"{found}\". Depaper can take over \
         databases of {ACCEPTED}, and it has changed nothing. Start paperless-ngx v2.20.15 once \
         with this database if it is from an older version, then paperless-ngx v3.6.3 once, and \
         then Depaper again. {STEPS}"
    )]
    Version2 {
        place: String,
        found: String,
        version: &'static str,
    },

    #[error(
        "{place} is from {version}: its last change is \"{found}\". Depaper can take over \
         databases of {ACCEPTED}, and it has changed nothing. Start paperless-ngx v3.6.3 once \
         with this database, so that it brings the database up to date, and then start Depaper \
         again. {STEPS}"
    )]
    EarlierVersion3 {
        place: String,
        found: String,
        version: &'static str,
    },

    #[error(
        "{place} is from a version of paperless-ngx that this version of Depaper does not know: \
         it has the change \"{found}\". Depaper can take over databases of {ACCEPTED}, and it has \
         changed nothing. Continue with your version of paperless-ngx until a new version of \
         Depaper knows it, or restore the backup from before the update. If your version is not \
         newer, write the name of the change to https://github.com/stokaro/depaper/issues. \
         {STEPS}"
    )]
    NewVersion { place: String, found: String },

    #[error(
        "{place} is incomplete: {missing} is missing. Depaper has changed \
         nothing. If an update of paperless-ngx was interrupted, start paperless-ngx v3.6.3 once \
         and then Depaper again. Otherwise restore a backup"
    )]
    Incomplete { place: String, missing: String },

    #[error(
        "{place} has objects whose owner does not exist: {objects}. Without an owner, everyone \
         could see them, so Depaper has changed nothing. Start paperless-ngx v3.6.3 again, sign \
         in as a superuser and give these objects another owner, in the web interface or with a \
         PATCH request to the API that has the field \"owner\".{trash} Then start Depaper again"
    )]
    MissingOwner {
        place: String,
        objects: String,
        /// How to restore those in the trash, or an empty text.
        trash: String,
    },

    #[error(
        "{place} has {count} share links, mail settings and records whose owner does not exist. \
         Depaper gives them to a superuser, but there is no active one. Depaper has changed \
         nothing. Start paperless-ngx v3.6.3 again, make a user a superuser, and start Depaper \
         again"
    )]
    NoSuperuser { place: String, count: i64 },

    #[error(
        "the text of {objects} in {place} is too large for the server. Depaper stores each such \
         text twice, the second time for searches, and the largest one needs {needed} bytes at once. The server takes less than {limit}, which is its \
         setting max_allowed_packet. Depaper has changed nothing, and the old data is as it was. \
         Set max_allowed_packet of MariaDB to {}M or more, start the server again and then \
         Depaper. In a compose file, this is the line \"command: --max-allowed-packet={}M\" of \
         the MariaDB service",
        megabytes(*needed),
        megabytes(*needed)
    )]
    LargeTexts {
        place: String,
        objects: String,
        needed: usize,
        limit: usize,
    },

    #[error(
        "{place} has a time without a day, such as 0000-00-00, in the column {column} of the \
         table {table}, where {row} is. No calendar has it, so Depaper has changed nothing. Write \
         a real time there, and start Depaper again"
    )]
    WrongTime {
        place: String,
        table: &'static str,
        column: String,
        /// The column with the number of the row, and the number.
        row: String,
    },

    #[error(
        "{place} has documents, but none of their {count} originals is in {}. \
         Probably the volume with the documents is missing, or PAPERLESS_MEDIA_ROOT names another \
         folder. Depaper has changed nothing. Correct the volumes or the setting and start Depaper \
         again. If the files are lost, restore them from a backup before. To begin an empty archive \
         instead, give Depaper an empty data folder or an empty database",
        media.display()
    )]
    FilesMissing {
        place: String,
        count: usize,
        media: PathBuf,
    },

    #[error(
        "another program has {} open. Depaper has changed nothing. Stop paperless-ngx, its \
         container or all of its services, and start Depaper again",
        path.display()
    )]
    InUse { path: PathBuf },

    #[error(
        "the new database needs about {needed} MB, but {} has only {free} MB of free space. \
         Depaper has changed nothing. Free some space and start Depaper again",
        directory.display()
    )]
    NoSpace {
        directory: PathBuf,
        needed: u64,
        free: u64,
    },

    #[error(
        "{} has documents, but Depaper finds no data about them in {place}. Probably the volume \
         with the database is missing, or a setting names another database. Depaper has changed \
         nothing. Correct the volumes and the settings. For a new and empty archive, use an empty \
         media directory",
        media.display()
    )]
    DatabaseMissing { place: String, media: PathBuf },

    #[error(
        "{} has the files of documents, but the archive of Depaper never had a document, and \
         there is no data about these files in {place}. Probably the volume with the old database \
         is missing, or a setting names another database. Depaper has changed nothing. Correct \
         the volumes and the settings. For an empty archive, use an empty media directory, or run \
         \"{IGNORE}\" to leave these files where they are. {IN_CONTAINER}",
        media.display()
    )]
    EmptyArchive { place: String, media: PathBuf },

    #[error(
        "the takeover of the old data has begun but not ended, and Depaper does not find the old \
         data in {place} anymore. Make it reachable again and start Depaper again"
    )]
    OldDatabaseGone { place: String },

    #[error(
        "{place} has the data of a paperless-ngx installation, but Depaper has begun with an empty \
         archive before. Depaper has changed nothing. To use the old data, run \"{TAKE_OVER}\" \
         and start Depaper again. To keep the empty archive, run \"{IGNORE}\". {IN_CONTAINER}"
    )]
    TwoArchives { place: String },

    #[error("there is no data of a paperless-ngx installation in {place}")]
    NoOldDatabase { place: String },

    #[error(
        "Depaper has no data yet, so there is nothing to decide. The next start takes the old \
         database over if there is one"
    )]
    NothingToDecide,

    #[error("the takeover of the old database has begun but not ended. Start Depaper to finish it")]
    Unfinished,

    #[error(
        "the tables of Depaper in {place} do not have the form that this version needs. Perhaps \
         the server has not started since the last update, or somebody interrupted its start. \
         Nothing has changed. Start the server once, or run \"depaper migrate\", and then this \
         command again"
    )]
    NotReady { place: String },

    #[error(
        "Depaper cannot read its own tables in {place}. Depaper has changed nothing, and the data of \
         paperless-ngx is as it was. Start Depaper again. If this message comes again, somebody \
         probably interrupted an earlier start in the middle of a change of the tables. {advice}. \
         The database says: {reason}"
    )]
    OwnTables {
        place: String,
        advice: &'static str,
        /// With its own reasons, see [`reasons`].
        reason: String,
    },

    #[error(
        "Depaper could not prepare its own tables in {place}. The data of paperless-ngx is as it \
         was. The reason is at the end. If a right or space is missing, or if the connection \
         ended, correct that and start Depaper again. If it is something else: {advice}. The \
         reason: {reason}"
    )]
    Migration {
        place: String,
        advice: &'static str,
        /// With its own reasons, see [`reasons`].
        reason: String,
    },

    #[error("Depaper has never seen an old database, so there is nothing to compare")]
    NoTakeover,

    #[error(
        "this would remove {} from the archive of Depaper. The files stay in the media directory. \
         Nothing has changed. To do it, add the option --delete-depaper-data",
        counted(documents, "document")
    )]
    NotConfirmed { documents: i64 },

    #[error(
        "Depaper has taken this database over before. To do it again would remove everything that \
         has changed in Depaper since then, also {} that came later. The files stay in the media \
         directory, but files that Depaper has renamed or deleted since then are missing for the \
         old data. Nothing has changed. To do it all the same, add the \
         options --delete-depaper-data and --delete-changes-since-takeover",
        counted(added, "document")
    )]
    TakenOverBefore { added: i64 },

    #[error(
        "the old database has a value that Depaper cannot read: {what} in {place}. The old \
         database has not changed. Correct the value with paperless-ngx v3.6.3 and start Depaper \
         again"
    )]
    Value { what: String, place: String },

    #[error(
        "the table depaper_installation has an {0}. Use the version of Depaper that wrote it, or a \
         later one"
    )]
    Mark(String),
}

/// A usual value of a setting in megabytes that is large enough for so many bytes.
fn megabytes(bytes: usize) -> usize {
    (bytes / (1 << 20) + 1).next_power_of_two()
}

/// An error with everything that led to it.
pub fn reasons(error: &depaper_database::Error) -> String {
    let mut text = error.to_string();
    let mut next = std::error::Error::source(error);
    while let Some(reason) = next {
        // Some errors have the text of their reason already.
        let more = reason.to_string();
        if !text.ends_with(&more) {
            text = format!("{text}: {more}");
        }
        next = reason.source();
    }
    text
}

/// The advice if Depaper has users or documents.
pub const HAS_DATA: &str = "Restore the backup from before the last update of Depaper, and write \
     this message to https://github.com/stokaro/depaper/issues";
/// The advice after a first start that did not end.
pub const EMPTY_TABLES: &str = "Depaper has no users and no documents there, so you can remove \
     its tables, and the next start makes them again. Their names begin with \"depaper_\". Do \
     not remove other tables: they have the data of paperless-ngx";
pub const EMPTY_FILE: &str = "Depaper has no users and no documents there, so you can remove this \
     file, and the next start makes it again. Do not remove db.sqlite3: it has the data of \
     paperless-ngx";

/// The commands for the case that both archives exist.
pub const IGNORE: &str = "depaper old-database ignore";
/// The complete lists that a message of the log shortens.
pub const REPORT: &str = "depaper old-database report";
pub const TAKE_OVER: &str = "depaper old-database take-over --delete-depaper-data";
/// The same after a takeover.
pub const TAKE_OVER_AGAIN: &str =
    "depaper old-database take-over --delete-depaper-data --delete-changes-since-takeover";
/// A container that does not start cannot run a command with `docker exec`.
pub const IN_CONTAINER: &str = "In a container that does not start, put \"docker compose run --rm <service>\" before the command";
