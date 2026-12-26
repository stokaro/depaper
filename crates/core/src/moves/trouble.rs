//! Errors in the work on the files.
//!
//! A problem with one document must not stop the others. So an error has one of
//! two results. If nobody can move a file now, all marks stay, and the server
//! tries it again after a pause. Otherwise this document keeps its names, the
//! log says why, and the work goes on with the next one.

use std::collections::{HashMap, HashSet};
use std::sync::PoisonError;
use std::time::Duration;

use depaper_database::Meaning;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_storage::{Folder, MediaStore};
use tokio::time::{Instant, sleep};

use super::clean::Clean;
use super::notes;
use super::plan::{Which, versions};
use super::turn::{lock_documents, write_paths};
use super::{Inner, Progress, Turn, Wish};
use crate::document::naming::Taken;
use crate::object::repeated;
use crate::persistence::{concerns_all, is_lone_cut};
use crate::{Error, reasons};

/// If the database takes the end of the work for none of so many documents one
/// after another, they are not the reason.
const MOST_UNWRITTEN: usize = 3;

/// How often the work on one document can lose its connection while the database
/// answers others. The database can start again in this moment, or the document is
/// the reason.
const MOST_CUTS: usize = 3;

const PAUSE_AFTER_CUT: Duration = Duration::from_secs(1);

/// How long this process does not look for a file again that was missing. It has
/// to be shorter than the time between two looks for work.
const MISSING: Duration = Duration::from_mins(30);

/// The documents that this process leaves alone, until somebody changes them.
#[derive(Default)]
pub(super) struct GivenUp {
    /// Each with the mark that it had, and the end of this rest. Without an end,
    /// it lasts as long as the process.
    documents: HashMap<i64, (Option<i64>, Option<Instant>)>,
    /// What the log has said about a document last.
    said: HashMap<i64, String>,
    /// The disk gave an error for a file of these documents last time.
    shaken: HashSet<i64>,
    /// Nothing but probable copies is left of their old names. The log has said
    /// it.
    copies: HashSet<i64>,
}

/// Why a part of the work did not end.
pub(super) struct Trouble {
    pub error: Error,
    /// Whether nobody can move any file now.
    pub concerns_all: bool,
}

impl From<Error> for Trouble {
    fn from(error: Error) -> Self {
        let concerns_all = error.concerns_all();
        Self {
            error,
            concerns_all,
        }
    }
}

impl From<depaper_database::Error> for Trouble {
    fn from(error: depaper_database::Error) -> Self {
        Error::from(error).into()
    }
}

/// The place of a volume that is not mounted has nothing. Then a file that is
/// missing says nothing about its document. It can take long, so call it where a
/// thread may block.
pub(super) fn check_folder(media: &MediaStore) -> Result<(), Error> {
    match media.has_documents() {
        true => Ok(()),
        false => Err(Error::MediaMissing {
            path: media.folder(Folder::Originals),
        }),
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
            Err(trouble) if self.concerns_all(&trouble).await => return Err(trouble.error),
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
            let mut cuts = 0;
            let alone = loop {
                let alone = [*document];
                let alone = self.work(turn, &alone, wish, taken, &mut progress);
                match alone.await {
                    Err(Trouble { error, .. })
                        if error.meaning() == Meaning::Cut && cuts < MOST_CUTS =>
                    {
                        cuts += 1;
                        sleep(PAUSE_AFTER_CUT).await;
                    }
                    end => break end,
                }
            };
            match alone {
                Ok(()) => turn.unwritten = 0,
                Err(trouble) if self.concerns_all(&trouble).await => return Err(trouble.error),
                Err(trouble) => {
                    self.leave(turn, *document, mark, &trouble.error).await?;
                    progress.failed.push(*document);
                }
            }
        }
        taken.clear();
        Ok(progress)
    }

    async fn concerns_all(&self, trouble: &Trouble) -> bool {
        trouble.concerns_all && !is_lone_cut(self.imports.archive(), &trouble.error).await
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
            Err(error) if concerns_all(self.imports.archive(), &error).await => Err(error),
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
        self.given_up().documents.insert(document, (mark, None));
    }

    /// A file of this document is missing. It can come back, for example with the
    /// rest of a backup, so the mark stays.
    pub(super) fn rest(&self, document: i64, mark: Option<i64>) {
        let end = Some(Instant::now() + MISSING);
        self.given_up().documents.insert(document, (mark, end));
    }

    fn given_up(&self) -> std::sync::MutexGuard<'_, GivenUp> {
        self.given_up.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Those of these documents that this process does not leave alone.
    pub(super) fn not_given_up(&self, documents: Vec<(i64, Option<i64>)>) -> Vec<i64> {
        let (given_up, now) = (self.given_up(), Instant::now());
        let documents = documents.into_iter();
        let documents = documents.filter(|(id, mark)| {
            let rests = given_up.documents.get(id);
            !rests.is_some_and(|(known, end)| known == mark && end.is_none_or(|end| now < end))
        });
        documents.map(|(id, _)| id).collect()
    }

    /// A probable copy does not become a certain one, so one look at it is
    /// enough. `is_all` says whether nothing else is left for this document.
    pub(super) fn know_copy(&self, document: i64, is_all: bool) {
        let mut given_up = self.given_up();
        match is_all {
            true => given_up.copies.insert(document),
            false => given_up.copies.remove(&document),
        };
    }

    /// Those of the documents with old names that somebody has to look at.
    pub(super) fn without_known_copies(
        &self,
        mut documents: Vec<(i64, Option<i64>)>,
    ) -> Vec<(i64, Option<i64>)> {
        let given_up = self.given_up();
        documents.retain(|(id, mark)| mark.is_some() || !given_up.copies.contains(id));
        documents
    }

    /// Whether the log has to say this about a document. The server looks at the
    /// same problem again and again.
    pub(super) fn is_news(&self, document: i64, text: &str) -> bool {
        let last = self.given_up().said.insert(document, text.to_owned());
        last.is_none_or(|last| last != text)
    }

    /// Whether this process sees such an error for this document for the first
    /// time. `is_there` says whether there is one.
    pub(super) fn is_first_trouble(&self, document: i64, is_there: bool) -> bool {
        let mut given_up = self.given_up();
        match is_there {
            true => given_up.shaken.insert(document),
            false => {
                given_up.shaken.remove(&document);
                false
            }
        }
    }

    /// The problem of this document is over.
    pub(super) fn forget(&self, document: i64) {
        self.given_up().said.remove(&document);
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
            Err(trouble) if trouble.concerns_all => return Err(trouble),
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
            if concerns_all(self.imports.archive(), &error).await {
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
