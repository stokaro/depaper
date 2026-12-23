//! Finds the old database and makes sure that the takeover understands it.

use std::collections::HashSet;
use std::time::Duration;

use depaper_database::{DatabaseSettings, Snapshot, System};
use depaper_storage::{default_name, extension};
use tokio::time::Instant;

use crate::old::{self, ACTION_OBJECTS, CONFIGURATION, OTHER_TABLES, TABLES, TRIGGER_OBJECTS};
use crate::{Error, Places, files};

/// How long a start waits for the end of the old container.
const WAIT: Duration = Duration::from_secs(10);

/// Files in the data directory that a running paperless-ngx locks: the first one
/// while it applies its migrations, the second one all the time, and the third
/// one while a request or a task uses the database. We saw this from outside, on
/// v3.6.3 with SQLite.
const OPEN_WHILE_RUNNING: [&str; 3] = ["migration_lock", "celerybeat-schedule.db", "db.sqlite3"];

/// The last migration of each part of paperless-ngx v3.6.3 and of its
/// libraries. The table `django_migrations` of a running instance shows them.
const LAST_MIGRATIONS: [(&str, &str); 13] = [
    ("documents", "0031_ocrtemplate_ocrtemplatezone"),
    (
        "paperless",
        "0018_applicationconfiguration_barcode_store_values",
    ),
    ("paperless_mail", "0004_processedmail_uid_validity"),
    ("account", "0009_emailaddress_unique_primary_email"),
    ("admin", "0003_logentry_add_action_flag_choices"),
    ("auditlog", "0017_add_actor_email"),
    ("auth", "0012_alter_user_first_name_max_length"),
    ("authtoken", "0004_alter_tokenproxy_options"),
    ("contenttypes", "0002_remove_content_type_name"),
    (
        "guardian",
        "0003_remove_groupobjectpermission_guardian_gr_content_ae6aec_idx_and_more",
    ),
    ("mfa", "0003_authenticator_type_uniq"),
    ("sessions", "0001_initial"),
    ("socialaccount", "0006_alter_socialaccount_extra_data"),
];

/// Every database of version 3 has this migration, and none of version 2.
const FIRST_OF_VERSION_3: &str = "0003_remove_document_storage_type";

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

/// How many numbers of each kind a message has.
pub const NAMED: usize = 10;

/// A database of paperless-ngx.
pub struct OldDatabase {
    pub snapshot: Snapshot,
    columns: HashSet<(String, String)>,
}

/// The old database. On a server, it has the tables of Depaper too.
fn old_settings(places: &Places) -> DatabaseSettings {
    match &places.database {
        DatabaseSettings::Sqlite { timeout, .. } => DatabaseSettings::Sqlite {
            file: places.data_directory.join("db.sqlite3"),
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
    let end = Instant::now() + WAIT;
    for name in OPEN_WHILE_RUNNING {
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
        let old = Self { snapshot, columns };
        let found = old.has("documents_document", "id") && old.has("django_migrations", "name");
        Ok(found.then_some(old))
    }

    fn has(&self, table: &str, column: &str) -> bool {
        self.columns.contains(&(table.into(), column.into()))
    }

    /// Fails if the takeover cannot work. It only reads.
    pub async fn check(mut self, places: &Places) -> Result<Self, Error> {
        if self.snapshot.system() == System::MariaDb {
            return Err(Error::MariaDb {
                place: place(places),
            });
        }
        let sql = "SELECT app, name FROM django_migrations ORDER BY id";
        let migrations: Vec<(String, String)> = self.snapshot.all(sql.into()).await?;
        check_version(&migrations, || place(places))?;
        if let Some((table, column)) = self.missing_column() {
            return Err(Error::Incomplete {
                place: place(places),
                missing: format!("the column {column} of the table {table}"),
            });
        }
        self.check_owners(places).await?;
        self.check_files(places).await?;
        self.check_space(places).await?;
        Ok(self)
    }

    fn missing_column(&self) -> Option<(String, String)> {
        let typed = TABLES.iter().chain([&CONFIGURATION]).flat_map(|table| {
            let columns = table.columns.iter();
            columns.map(|(column, _)| (table.name.to_owned(), *column))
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
                   AND username <> 'AnonymousUser' \
                   AND NOT (username = 'consumer' AND (password = '' OR password LIKE '!%'))";
        if count > 0 && self.snapshot.all::<(i64,)>(sql.into()).await?[0].0 == 0 {
            return Err(Error::NoSuperuser {
                place: place(places),
                count,
            });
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
            let sql = "SELECT pg_database_size(current_database())";
            let size = self.snapshot.all::<(i64,)>(sql.into()).await?[0].0;
            tracing::info!(
                "the database has {} MB, and the new tables can need twice as much",
                size >> 20
            );
            return Ok(());
        };
        let mut needed = files::size(&old).await?;
        let mut log = old.into_os_string();
        log.push("-wal");
        needed += files::size(log.as_ref()).await?;
        // The new tables have the text of a document a second time, for searches.
        let sql = "SELECT COALESCE(SUM(octet_length(content)), 0) FROM documents_document";
        needed += self.snapshot.all::<(i64,)>(sql.into()).await?[0]
            .0
            .cast_unsigned();
        // A measured file was 3 percent larger than this sum.
        needed += needed / 10;
        // An earlier attempt can have left a file, and the next one fills it
        // again.
        needed = needed.saturating_sub(files::size(file).await?);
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
fn numbers(ids: &[(i64,)]) -> String {
    let named: Vec<_> = ids.iter().take(NAMED).map(|(id,)| id.to_string()).collect();
    let word = if ids.len() == 1 { "ID" } else { "IDs" };
    let more = match ids.len().saturating_sub(NAMED) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    format!("{word} {}{more}", named.join(", "))
}

/// `migrations` has the part and the name of every migration in the order in
/// which they ran.
fn check_version(migrations: &[(String, String)], place: impl Fn() -> String) -> Result<(), Error> {
    let position = |app: &str, name: &str| {
        let mut migrations = migrations.iter();
        migrations.position(|(a, n)| a == app && n == name)
    };
    let (_, last) = LAST_MIGRATIONS[0];
    if position("documents", last).is_none() {
        let mut names = migrations
            .iter()
            .filter(|(app, name)| app == "documents" && !is_short_form(name))
            .map(|(_, name)| name);
        let (found, version) = match position("documents", FIRST_OF_VERSION_3) {
            Some(_) => (names.next_back(), "a version before v3.6.3"),
            // Version 2 records short forms of old changes after newer ones, but
            // its numbers never begin again.
            None => (names.max(), "version 2 or earlier"),
        };
        return Err(Error::OldVersion {
            place: place(),
            found: found.map_or_else(|| "nothing".into(), Clone::clone),
            version,
        });
    }
    for (app, last) in LAST_MIGRATIONS {
        let Some(last) = position(app, last) else {
            return Err(Error::Incomplete {
                place: place(),
                missing: format!("the change \"{last}\" of the part {app}"),
            });
        };
        let later = migrations[last + 1..]
            .iter()
            .find(|(a, name)| a == app && !is_short_form(name));
        if let Some((_, name)) = later {
            return Err(Error::NewVersion {
                place: place(),
                found: format!("{app}.{name}"),
            });
        }
    }
    Ok(())
}

/// An update from version 2 records the short forms of old migrations after all
/// others.
fn is_short_form(name: &str) -> bool {
    name.ends_with("_squashed")
}
