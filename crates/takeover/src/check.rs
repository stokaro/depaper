//! Finds the old database and makes sure that the takeover understands it.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;
use std::time::Duration;

use depaper_database::{DatabaseSettings, Snapshot, System, escaped, folded};
use depaper_storage::{default_name, extension};
use futures_util::TryStreamExt;
use tokio::time::Instant;

use crate::old::{
    self, ACTION_OBJECTS, CONFIGURATION, Kind, OTHER_TABLES, TABLES, TRIGGER_OBJECTS, expression,
    quoted,
};
use crate::{Error, Places, files, versions};

/// How long a start waits for the end of the old container.
const WAIT: Duration = Duration::from_secs(10);

/// Files in the data directory that a running paperless-ngx locks: the first one
/// while it applies its migrations, and the second one all the time. We saw this
/// from outside, on v3.6.3 with SQLite.
const OPEN_WHILE_RUNNING: [&str; 2] = ["migration_lock", "celerybeat-schedule.db"];

/// This one is locked while a request or a task uses it. Another start of
/// Depaper can read it too, and a backup.
const OLD_DATABASE: &str = "db.sqlite3";

/// The objects that an administrator can give another owner in v3.6.3. Without
/// an owner, everyone could see them, so the takeover does not decide.
const REPAIRABLE: [(&str, &str); 7] = [
    ("documents", "documents_document"),
    ("tags", "documents_tag"),
    ("correspondents", "documents_correspondent"),
    ("document types", "documents_documenttype"),
    ("storage paths", "documents_storagepath"),
    ("saved views", "documents_savedview"),
    ("OCR templates", "documents_ocrtemplate"),
];

/// v3.6.3 answers 500 to requests about these when their owner is missing.
/// They get the first superuser as their owner, so nobody sees more than
/// before.
const NOT_REPAIRABLE: [&str; 6] = [
    "documents_sharelink",
    "documents_sharelinkbundle",
    "documents_paperlesstask",
    "paperless_mail_mailaccount",
    "paperless_mail_mailrule",
    "paperless_mail_processedmail",
];

/// More than a statement with one text has beside this text.
const LARGEST_REST: i64 = 1000;

/// How many numbers of each kind a message has.
pub const NAMED: usize = 10;

/// A database of paperless-ngx.
pub struct OldDatabase {
    pub snapshot: Snapshot,
    /// Whether these are the records of an export of Depaper.
    pub is_own: bool,
    columns: HashSet<(String, String)>,
}

/// The old database. On a server, it has the tables of Depaper too.
fn old_settings(places: &Places) -> DatabaseSettings {
    match &places.database {
        DatabaseSettings::Sqlite { timeout, .. } => DatabaseSettings::Sqlite {
            file: places.data_directory.join(OLD_DATABASE),
            timeout: *timeout,
        },
        server => server.clone(),
    }
}

/// Where the old data is, for messages.
pub fn place(places: &Places) -> String {
    old_settings(places).to_string()
}

/// Waits a short time for the old container if it is still running. The caller
/// must not have the old database open.
///
/// A container on another computer is not noticed.
pub async fn wait_until_unused(places: &Places) -> Result<(), Error> {
    wait_until_stopped(places).await?;
    wait_for(places, &[OLD_DATABASE]).await
}

/// The same for a start that does not read the old database. The two programs
/// would still change the same files.
pub async fn wait_until_stopped(places: &Places) -> Result<(), Error> {
    wait_for(places, &OPEN_WHILE_RUNNING).await
}

async fn wait_for(places: &Places, names: &[&str]) -> Result<(), Error> {
    let end = Instant::now() + WAIT;
    for name in names {
        let path = places.data_directory.join(name);
        while files::is_in_use(&path).await? {
            if Instant::now() > end {
                return Err(Error::InUse { path });
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }
    Ok(())
}

/// What shows that paperless-ngx has worked. Each run of v3.6.3 changes the
/// second file, also with a database on a server. We saw this from outside, for
/// a start without any work and for a process that was killed.
///
/// An administrator can remove both files, use v3.6.3 again with a backup of
/// them, and remove them again. Only paperless-ngx writes into the folder of
/// its thumbnails, so that one has another time after each new document.
pub async fn traces(places: &Places) -> Result<String, Error> {
    let mut traces = Vec::new();
    for path in [
        places.data_directory.join(OLD_DATABASE),
        places.data_directory.join("celerybeat-schedule.db"),
        places.media_directory.join("documents/thumbnails"),
    ] {
        let identity = files::identity(&path).await?;
        let trace = identity
            .as_ref()
            .and_then(|identity| identity.size_and_time());
        traces.push(trace.unwrap_or("-").to_owned());
    }
    Ok(traces.join(" "))
}

impl OldDatabase {
    /// Opens the old database, if there is one. Nothing is known about its
    /// version yet.
    pub async fn find(places: &Places) -> Result<Option<Self>, Error> {
        let settings = old_settings(places);
        if let DatabaseSettings::Sqlite { file, .. } = &settings
            && files::size(file).await? == 0
        {
            return Ok(None);
        }
        let mut snapshot = Snapshot::open(&settings).await?;
        let columns = snapshot.columns().await?.into_iter().collect();
        let old = Self {
            snapshot,
            is_own: false,
            columns,
        };
        let found = old.has("documents_document", "id") && old.has("django_migrations", "name");
        Ok(found.then_some(old))
    }

    /// The records of an export. They have been checked one by one.
    pub fn of_export(snapshot: Snapshot, is_own: bool) -> Self {
        Self {
            snapshot,
            is_own,
            columns: HashSet::new(),
        }
    }

    fn has(&self, table: &str, column: &str) -> bool {
        self.columns.contains(&(table.into(), column.into()))
    }

    /// Fails if the takeover cannot work. It only reads.
    pub async fn check(mut self, places: &Places) -> Result<Self, Error> {
        let sql = "SELECT app, name FROM django_migrations ORDER BY id";
        let migrations: Vec<(String, String)> = self.snapshot.all(sql.into()).await?;
        versions::check(&migrations, || place(places))?;
        if let Some((table, column)) = self.missing_column() {
            return Err(Error::Incomplete {
                place: place(places),
                missing: format!("the column {column} of the table {table}"),
            });
        }
        self.check_owners(places).await?;
        self.check_times(places).await?;
        self.check_texts(places).await?;
        self.check_files(places).await?;
        self.check_space(places).await?;
        Ok(self)
    }

    fn missing_column(&self) -> Option<(String, String)> {
        let typed = TABLES.iter().chain([&CONFIGURATION]).flat_map(|table| {
            let columns = table.columns.iter();
            columns.map(|column| (table.name.to_owned(), column.name))
        });
        let others = OTHER_TABLES.iter().flat_map(|(table, columns)| {
            let columns = columns.iter();
            columns.map(|column| ((*table).to_owned(), *column))
        });
        let links = |links: &'static [old::Link]| {
            links
                .iter()
                .flat_map(|link| [link.own_column, link.object_column].map(|c| (link.table(), c)))
        };
        typed
            .chain(others)
            .chain(links(TRIGGER_OBJECTS))
            .chain(links(ACTION_OBJECTS))
            .map(|(table, column)| (table, column.to_owned()))
            .find(|column| !self.columns.contains(column))
    }

    async fn check_owners(&mut self, places: &Places) -> Result<(), Error> {
        const MISSING: &str = "owner_id NOT IN (SELECT id FROM auth_user)";
        let mut objects = Vec::new();
        for (kind, table) in REPAIRABLE {
            // The owner of a version has no effect.
            let of_documents = match table {
                "documents_document" => "AND root_document_id IS NULL",
                _ => "",
            };
            let sql = format!(
                "SELECT CAST(id AS BIGINT) FROM {table} WHERE {MISSING} {of_documents} ORDER BY id"
            );
            let ids: Vec<(i64,)> = self.snapshot.all(sql).await?;
            if !ids.is_empty() {
                objects.push(format!("{kind} with the {}", numbers(&ids)));
            }
        }
        if !objects.is_empty() {
            let sql = format!(
                "SELECT CAST(id AS BIGINT) FROM documents_document WHERE {MISSING} \
                 AND root_document_id IS NULL AND deleted_at IS NOT NULL ORDER BY id"
            );
            let in_trash: Vec<(i64,)> = self.snapshot.all(sql).await?;
            return Err(Error::MissingOwner {
                place: place(places),
                objects: objects.join("; "),
                trash: how_to_restore(&in_trash),
            });
        }

        let mut count = 0;
        for table in NOT_REPAIRABLE {
            let sql = format!("SELECT count(*) FROM {table} WHERE {MISSING}");
            count += self.snapshot.all::<(i64,)>(sql).await?[0].0;
        }
        // Nobody can sign in as one of the two internal accounts. The copy uses
        // the same rule.
        let sql = "SELECT count(*) FROM auth_user WHERE is_superuser AND is_active \
                   AND CAST(username AS TEXT) <> 'AnonymousUser' \
                   AND NOT (CAST(username AS TEXT) = 'consumer' \
                   AND (password = '' OR password LIKE '!%'))";
        if count > 0 && self.snapshot.all::<(i64,)>(sql.into()).await?[0].0 == 0 {
            return Err(Error::NoSuperuser {
                place: place(places),
                count,
            });
        }
        Ok(())
    }

    /// MariaDB has a limit for one statement, and Depaper needs more for a text than
    /// paperless-ngx, because it stores some texts twice.
    async fn check_texts(&mut self, places: &Places) -> Result<(), Error> {
        if self.snapshot.system() != System::MariaDb {
            return Ok(());
        }
        let sql = "SELECT CAST(@@max_allowed_packet AS BIGINT)".to_owned();
        let limit = self.snapshot.all::<(i64,)>(sql).await?[0].0;
        // The folded text can be three times as long as the other one.
        let least = limit / 4 - LARGEST_REST;
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        let mut largest = 0;
        let mut is_too_large = |text: &str| {
            let needed = text.len() + folded(text).len() + LARGEST_REST as usize;
            largest = largest.max(needed);
            needed >= limit
        };

        let sql = format!(
            "SELECT CAST(id AS BIGINT), content FROM documents_document \
             WHERE OCTET_LENGTH(content) > {least} ORDER BY id"
        );
        let mut ids = Vec::new();
        let mut texts = self.snapshot.rows::<(i64, String)>(sql);
        while let Some((id, text)) = texts.try_next().await? {
            if is_too_large(&text) {
                ids.push((id,));
            }
        }
        drop(texts);

        // The other kinds of fields have at most 200 characters.
        let sql = format!(
            "SELECT CAST(document_id AS BIGINT), CAST(field.name AS TEXT), value_long_text \
             FROM documents_customfieldinstance AS value \
             JOIN documents_customfield AS field ON field.id = value.field_id \
             WHERE OCTET_LENGTH(value_long_text) > {least} ORDER BY document_id, field.id"
        );
        let mut fields = Vec::new();
        let mut texts = self.snapshot.rows::<(i64, String, String)>(sql);
        while let Some((document, field, text)) = texts.try_next().await? {
            if is_too_large(&text) {
                let field = escaped(&field);
                fields.push(format!(
                    "the custom field {field} of the document {document}"
                ));
            }
        }
        drop(texts);

        let mut objects = Vec::new();
        if !ids.is_empty() {
            objects.push(format!(
                "the documents and versions with the {}",
                numbers(&ids)
            ));
        }
        if !fields.is_empty() {
            objects.push(first(&fields));
        }
        match objects.is_empty() {
            true => Ok(()),
            false => Err(Error::LargeTexts {
                place: place(places),
                objects: objects.join(", and of "),
                needed: largest,
                limit,
            }),
        }
    }

    /// MariaDB can have a time such as 0000-00-00. It gives no value for it, so nobody
    /// could say later which row it is.
    async fn check_times(&mut self, places: &Places) -> Result<(), Error> {
        let system = self.snapshot.system();
        if system != System::MariaDb {
            return Ok(());
        }
        let mut times: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for table in TABLES {
            let columns = table.columns.iter();
            let columns = columns.filter(|it| matches!(it.kind, Kind::Time | Kind::Date));
            let columns = columns.map(|column| column.name);
            times.entry(table.name).or_default().extend(columns);
        }
        // A query of its own reads this table.
        times.insert("auditlog_logentry", BTreeSet::from(["timestamp"]));
        for (table, columns) in times {
            if columns.is_empty() {
                continue;
            }
            // This table has no other number, and its key is a secret.
            let row = match table {
                "authtoken_token" => "user_id",
                _ => "id",
            };
            let is_wrong = |column: &str| {
                let time = expression(system, column, Kind::Time);
                let column = quoted(system, column);
                format!("({time} IS NULL AND NOT ({column} <=> NULL))")
            };
            let which: Vec<_> = columns.iter().map(|column| is_wrong(column)).collect();
            let names = columns.iter().zip(&which);
            let names = names.map(|(column, which)| format!("WHEN {which} THEN '{column}'"));
            let names = names.collect::<Vec<_>>().join(" ");
            let sql = format!(
                "SELECT CAST({row} AS BIGINT), CAST(CASE {names} END AS TEXT) FROM {table} \
                 WHERE {} ORDER BY {row} LIMIT 1",
                which.join(" OR ")
            );
            let found: Vec<(i64, String)> = self.snapshot.all(sql).await?;
            if let Some((id, column)) = found.into_iter().next() {
                return Err(Error::WrongTime {
                    place: place(places),
                    table,
                    column,
                    row: format!("{row} {id}"),
                });
            }
        }
        Ok(())
    }

    /// If the database and the media folder do not belong together, the archive
    /// would show documents without files.
    async fn check_files(&mut self, places: &Places) -> Result<(), Error> {
        let media = &places.media_directory;
        let sql = "SELECT CAST(id AS BIGINT), CAST(filename AS TEXT), CAST(mime_type AS TEXT) \
                   FROM documents_document ORDER BY id";
        let rows: Vec<(i64, Option<String>, String)> = self.snapshot.all(sql.into()).await?;
        let count = rows.len();
        if count == 0 {
            if files::has_documents(media).await? {
                tracing::warn!(
                    "{} has no documents, but {} has the files of documents. If they belong to \
                     another database, stop Depaper and correct the volumes and the settings",
                    place(places),
                    media.display()
                );
            }
            return Ok(());
        }
        let names = rows.into_iter().map(|(id, name, mime_type)| {
            let name = name.unwrap_or_else(|| default_name(id, &extension(&mime_type, false)));
            (id, name)
        });
        let missing = files::missing_originals(media, names.collect()).await?;
        if missing.len() == count {
            return Err(Error::FilesMissing {
                place: place(places),
                count,
                media: media.clone(),
            });
        }
        if !missing.is_empty() {
            tracing::warn!(
                "{} of {count} originals are missing in {}: those of the documents and versions \
                 with the {}. Depaper takes their data over, but it cannot show these files. \
                 Restore them from a backup",
                missing.len(),
                media.display(),
                numbers(&missing)
            );
        }
        Ok(())
    }

    async fn check_space(&mut self, places: &Places) -> Result<(), Error> {
        let (DatabaseSettings::Sqlite { file, .. }, DatabaseSettings::Sqlite { file: old, .. }) =
            (&places.database, old_settings(places))
        else {
            // A server does not tell its free space.
            let sql = match self.snapshot.system() {
                System::MariaDb => {
                    "SELECT CAST(COALESCE(SUM(data_length + index_length), 0) AS BIGINT) \
                     FROM information_schema.tables WHERE table_schema = DATABASE()"
                }
                System::Sqlite | System::Postgres => "SELECT pg_database_size(current_database())",
            };
            let size = self.snapshot.all::<(i64,)>(sql.into()).await?[0].0;
            tracing::info!(
                "the database has {} MB, and the new tables can need twice as much",
                size >> 20
            );
            return Ok(());
        };
        let mut needed = size_with_log(&old).await?;
        // The new tables have the text of a document a second time, for searches.
        let sql = "SELECT COALESCE(SUM(octet_length(content)), 0) FROM documents_document";
        needed += self.snapshot.all::<(i64,)>(sql.into()).await?[0]
            .0
            .cast_unsigned();
        // A measured file was 3 percent larger than this sum.
        needed += needed / 10;
        // An earlier attempt can have left its files, and the next one fills
        // them again.
        needed = needed.saturating_sub(size_with_log(file).await?);
        let directory = file.parent().unwrap_or(file);
        let free = depaper_storage::free_space(directory)?;
        if free < needed {
            return Err(Error::NoSpace {
                directory: directory.into(),
                needed: needed.div_ceil(1 << 20),
                free: free >> 20,
            });
        }
        Ok(())
    }
}

/// The size of a database of SQLite. New rows are in a second file at first.
async fn size_with_log(file: &Path) -> Result<u64, Error> {
    let mut log = file.as_os_str().to_owned();
    log.push("-wal");
    Ok(files::size(file).await? + files::size(log.as_ref()).await?)
}

/// The trash of v3.6.3 does not open when a document in it has a missing owner.
fn how_to_restore(ids: &[(i64,)]) -> String {
    if ids.is_empty() {
        return String::new();
    }
    let all: Vec<_> = ids.iter().map(|(id,)| id.to_string()).collect();
    format!(
        " The documents with the {} are in the trash, which the web interface cannot show now. \
         Before you give them an owner, restore them with a POST request to /api/trash/ that has \
         the body {{\"action\": \"restore\", \"documents\": [{}]}}.",
        numbers(ids),
        all.join(", ")
    )
}

/// For example "IDs 3, 5".
pub fn numbers(ids: &[(i64,)]) -> String {
    let word = if ids.len() == 1 { "ID" } else { "IDs" };
    let ids: Vec<_> = ids.iter().map(|(id,)| id.to_string()).collect();
    format!("{word} {}", first(&ids))
}

/// The first ones of a list, and how many more there are.
pub fn first(all: &[String]) -> String {
    let more = match all.len().saturating_sub(NAMED) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    let named = &all[..all.len().min(NAMED)];
    format!("{}{more}", named.join(", "))
}
