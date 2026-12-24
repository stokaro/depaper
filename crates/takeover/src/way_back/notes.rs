//! What an interrupted import left to do. The crate `depaper-core` has the rules
//! for these notes.

use std::collections::HashSet;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{Connection, Database, Snapshot, System};
use futures_util::TryStreamExt;
use serde_json::Value;

use crate::Error;

const IMPORTS: &str = "depaper_unfinished_imports";

/// The names of the folders in a note, with the columns of the old database.
const FOLDERS: [(&str, &str); 2] = [("originals", "filename"), ("archive", "archive_filename")];

pub struct Note {
    task: i64,
    content: Value,
}

impl Note {
    pub async fn with_files(connection: &mut Connection) -> Result<Vec<Self>, Error> {
        let notes = Query::select()
            .columns(["task_id", "note"].map(Alias::new))
            .from(Alias::new(IMPORTS))
            .take();
        let notes: Vec<(i64, String)> = connection.fetch_all(&notes).await?;
        let notes = notes.into_iter().filter_map(|(task, note)| {
            let content: Value = serde_json::from_str(&note).ok()?;
            let has_files = !content["files"].as_array()?.is_empty();
            has_files.then_some(Self { task, content })
        });
        Ok(notes.collect())
    }
}

/// Takes the files that belong to a document of paperless-ngx out of the notes,
/// so that nobody deletes them. An import knows its own files too, but there
/// are file systems that give two files the same number.
pub async fn keep_files_of_old_documents(
    old: &mut Snapshot,
    database: &Database,
    notes: Vec<Note>,
) -> Result<(), Error> {
    let mut named = HashSet::new();
    let text = match old.system() {
        System::MariaDb => "CHAR",
        System::Sqlite | System::Postgres => "TEXT",
    };
    for (word, column) in FOLDERS {
        let sql = format!(
            "SELECT CAST({column} AS {text}) FROM documents_document WHERE {column} IS NOT NULL"
        );
        let mut paths = old.rows::<(String,)>(sql);
        while let Some((path,)) = paths.try_next().await? {
            let file = |file: &Value| file[0] == word && file[1] == *path;
            let mut files = notes
                .iter()
                .filter_map(|note| note.content["files"].as_array());
            if files.any(|files| files.iter().any(file)) {
                named.insert((word, path));
            }
        }
    }
    for Note { task, mut content } in notes {
        let Some(files) = content["files"].as_array_mut() else {
            continue;
        };
        let before = files.len();
        files.retain(|file| {
            let mut named = named.iter();
            !named.any(|(word, path)| file[0] == **word && file[1] == **path)
        });
        if files.len() < before {
            let change = Query::update()
                .table(Alias::new(IMPORTS))
                .value(Alias::new("note"), content.to_string())
                .and_where(Expr::col(Alias::new("task_id")).eq(task))
                .take();
            database.connection().await?.execute(&change).await?;
        }
    }
    Ok(())
}
