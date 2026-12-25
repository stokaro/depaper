//! Errors in the work on the files.
//!
//! A problem with one document must not stop the others. So an error has one of
//! two results. If nobody can move a file now, all marks stay, and the server
//! tries it again after a pause. Otherwise this document keeps its names, the
//! log says why, and the work goes on with the next one.

use std::collections::HashMap;
use std::sync::PoisonError;

use depaper_database::Meaning;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_storage::Error as StorageError;

use super::clean::Clean;
use super::notes;
use super::plan::{Which, versions};
use super::turn::{lock_documents, write_paths};
use super::{Inner, Progress, Turn, Wish};
use crate::document::naming::Taken;
use crate::object::repeated;
use crate::{Error, reasons};

/// If the database takes the end of the work for none of so many documents one
/// after another, they are not the reason.
const MOST_UNWRITTEN: usize = 3;

/// The documents that nobody could give up in the database, with the marks that
/// they had. This process leaves them alone, until somebody changes them.
pub(super) type GivenUp = HashMap<i64, Option<i64>>;

/// Why a part of the work did not end.
pub(super) struct Trouble {
    pub error: Error,
    /// Whether nobody can move any file now.
    pub stops_all: bool,
}

impl From<Error> for Trouble {
    fn from(error: Error) -> Self {
        let stops_all = stops_all(&error);
        Self { error, stops_all }
    }
}

impl From<depaper_database::Error> for Trouble {
    fn from(error: depaper_database::Error) -> Self {
        Error::from(error).into()
    }
}

/// Whether the same error would come for every document. Only what is known to
/// be of this kind is in the list.
fn stops_all(error: &Error) -> bool {
    match error {
        // A conflict has run again until now. If it is still there, it is about
        // this document, except for a database with too much to do. With a full
        // disk, it takes no change of anybody.
        Error::Database(error) => {
            let is_away = matches!(error.meaning(), Meaning::Away | Meaning::Cut);
            is_away || error.trouble().is_some() || error.is_disk_full()
        }
        Error::Storage(
            StorageError::LockTimeout { .. }
            | StorageError::Lock { .. }
            | StorageError::MediaRootMissing { .. },
        ) => true,
        // As long as nobody knows what paperless-ngx still needs, all files stay.
        Error::OldFilesUnknown(_) | Error::NoRandomNumbers => true,
        _ => false,
    }
}

impl Inner {
    /// Does the work for these documents, and goes on after a problem with one of
    /// them. An error says that nobody can move a file now.
    pub(super) async fn work_on(
        &self,
        turn: &mut Turn,
        documents: &[i64],
        wish: Wish,
        taken: &mut Taken,
    ) -> Result<Progress, Error> {
        let mut progress = Progress::default();
        let together = self.work(turn, documents, wish, taken, &mut progress);
        match together.await {
            Ok(()) => return Ok(progress),
            Err(trouble) if self.stops_all_now(&trouble).await => return Err(trouble.error),
            Err(trouble) => tracing::debug!(
                "looks at {} documents one by one: {}",
                documents.len(),
                reasons(&trouble.error)
            ),
        }
        for document in documents {
            // It can have numbers of files that did not get them.
            taken.clear();
            let mark = self.mark(*document).await?;
            let alone = [*document];
            let alone = self.work(turn, &alone, wish, taken, &mut progress);
            match alone.await {
                Ok(()) => turn.unwritten = 0,
                Err(trouble) if self.stops_all_now(&trouble).await => return Err(trouble.error),
                Err(trouble) => {
                    self.leave(turn, *document, mark, &trouble.error).await?;
                    progress.failed.push(*document);
                }
            }
        }
        taken.clear();
        Ok(progress)
    }

    /// Something about a document can cut the connection each time. The database
    /// is there then, and only this document has the problem.
    async fn stops_all_now(&self, trouble: &Trouble) -> bool {
        let is_cut = trouble.error.meaning() == Meaning::Cut;
        trouble.stops_all && !(is_cut && self.imports.archive().ping().await.is_ok())
    }

    async fn mark(&self, document: i64) -> Result<Option<i64>, Error> {
        let mark = Query::select()
            .column(Alias::new("mark"))
            .from(Alias::new(notes::TABLE))
            .and_where(Expr::col(Alias::new("document_id")).eq(document))
            .take();
        let mark = self.connection().await?.fetch_optional(&mark).await?;
        Ok(mark.and_then(|(mark,): (Option<i64>,)| mark))
    }

    /// The files of this document keep their names until somebody changes it
    /// again. A note stays, because a file can have only the name in it.
    async fn leave(
        &self,
        turn: &mut Turn,
        document: i64,
        mark: Option<i64>,
        error: &Error,
    ) -> Result<(), Error> {
        tracing::error!(
            "the files of the document {document} keep their names, and the server goes on with \
             the others: {}",
            reasons(error)
        );
        let left = repeated(|| async {
            let mut transaction = self.imports.archive().database().begin().await?;
            if lock_documents(&mut transaction, &[document])
                .await?
                .is_empty()
            {
                return Ok(false);
            }
            let versions = versions(&mut transaction, &[document], Which::All).await?;
            for version in versions.values().flatten() {
                if !version.has_followed_path {
                    write_paths(&mut transaction, version.id, &[], true).await?;
                }
            }
            let rows = notes::read(&mut transaction, &[document]).await?;
            let Some(mut row) = rows.into_values().next() else {
                transaction.commit().await?;
                return Ok(false);
            };
            // Otherwise somebody has changed the document, and looks at it.
            if row.mark == mark {
                (row.mark, row.waits) = (None, false);
                notes::write(&mut transaction, document, &row).await?;
            }
            transaction.commit().await?;
            Ok::<_, Error>(row.note.is_some())
        });
        match left.await {
            Ok(has_note) => {
                turn.unwritten = 0;
                if has_note {
                    self.give_up(document, None);
                }
                Ok(())
            }
            Err(error) if stops_all(&error) => Err(error),
            Err(error) => {
                self.give_up(document, mark);
                turn.unwritten += 1;
                if turn.unwritten < MOST_UNWRITTEN {
                    return Ok(());
                }
                turn.unwritten = 0;
                Err(error)
            }
        }
    }

    fn give_up(&self, document: i64, mark: Option<i64>) {
        let mut given_up = self.given_up.lock().unwrap_or_else(PoisonError::into_inner);
        given_up.insert(document, mark);
    }

    /// Those of these documents that this process does not leave alone.
    pub(super) fn not_given_up(&self, documents: Vec<(i64, Option<i64>)>) -> Vec<i64> {
        let given_up = self.given_up.lock().unwrap_or_else(PoisonError::into_inner);
        let documents = documents.into_iter();
        let documents = documents.filter(|(id, mark)| given_up.get(id) != Some(mark));
        documents.map(|(id, _)| id).collect()
    }

    /// Ends what the notes of these documents say, and goes on after a problem
    /// with one of them. The result has the documents whose notes stay.
    pub(super) async fn clean_each(
        &self,
        documents: &[i64],
        clean: &Clean,
    ) -> Result<Vec<i64>, Trouble> {
        let lock = self.lock().await?;
        let together = self.clean(&lock, documents, clean.clone()).await;
        drop(lock);
        match together.map_err(Trouble::from) {
            Ok(()) => return Ok(Vec::new()),
            Err(trouble) if trouble.stops_all => return Err(trouble),
            Err(_) => {}
        }
        let mut left = Vec::new();
        for document in documents {
            let mark = self.mark(*document).await?;
            let lock = self.lock().await?;
            let alone = self.clean(&lock, &[*document], clean.clone()).await;
            drop(lock);
            let Err(error) = alone else {
                continue;
            };
            if stops_all(&error) {
                return Err(error.into());
            }
            tracing::error!(
                "cannot end the last move of the files of the document {document}, so they stay as \
                 they are, and the server goes on with the others: {}",
                reasons(&error)
            );
            self.give_up(*document, mark);
            left.push(*document);
        }
        Ok(left)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn only_what_every_document_would_meet_stops_all() {
        let path = || "media".into();
        let everybody = [
            Error::Database(depaper_database::Error::NoTurn {
                needed: "the connection",
                waited: Duration::from_secs(1),
                others: 3,
            }),
            Error::Storage(StorageError::LockTimeout {
                path: path(),
                limit: Duration::from_secs(1),
            }),
            Error::OldFilesUnknown("it is away".into()),
        ];
        for error in everybody {
            assert!(stops_all(&error), "{error}");
        }
        let one = [
            Error::Database(depaper_database::Error::StatementTooLarge { bytes: 9, limit: 8 }),
            Error::Storage(StorageError::DiskFull { path: path() }),
            Error::Storage(StorageError::PermissionDenied { path: path() }),
            Error::Storage(StorageError::NameTooLong { path: path() }),
        ];
        for error in one {
            assert!(!stops_all(&error), "{error}");
        }
    }
}
