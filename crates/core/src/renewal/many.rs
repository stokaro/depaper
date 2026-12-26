//! Reads many documents again, for the commands. No record of a task is written.

use depaper_database::sea_query::{Alias, Condition, ExprTrait, Order, Query};
use depaper_processing::Stop;
use depaper_storage::Folder;
use tokio::task::JoinSet;

use super::{ReadAgain, Renewals, WhatAgain};
use crate::access::column;
use crate::document::parts::FILES;
use crate::document::stored::is_lost;
use crate::{Error, Kind};

/// The documents that a command reads.
#[derive(Clone, Copy, Debug, Default)]
pub struct Unread {
    /// Only this one. One that does not exist is no error, as in the reference.
    pub document: Option<i64>,
    /// Only documents whose newest version has no archive file, or a lost one.
    pub without_archive: bool,
}

/// What a command has done.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReadCounts {
    pub done: usize,
    /// They stay as they were. The log has the reasons.
    pub failed: usize,
    /// Somebody ended the work before all documents had their turn.
    pub is_stopped: bool,
}

impl Renewals {
    /// The numbers of the documents. None of them is in the trash.
    pub async fn unread(&self, wanted: Unread) -> Result<Vec<i64>, Error> {
        let id = || Kind::Document.column("id");
        let mut documents = Query::select()
            .expr(id())
            .exprs(["archive_path", "lost_files"].map(|name| column(FILES, name)))
            .from(Alias::new(Kind::Document.place().table))
            .inner_join(
                Alias::new(FILES),
                column(FILES, "id").eq(Kind::Document.column("current_file_id")),
            )
            .cond_where(Kind::Document.exists())
            .order_by_expr(id(), Order::Asc)
            .take();
        if let Some(document) = wanted.document {
            documents.and_where(id().eq(document));
        }
        if wanted.without_archive {
            let none = column(FILES, "archive_path").is_null();
            let lost = column(FILES, "lost_files").is_not_null();
            documents.cond_where(Condition::any().add(none).add(lost));
        }
        let mut connection = self.imports.archive().database().connection().await?;
        let documents: Vec<(i64, Option<String>, Option<String>)> =
            connection.fetch_all(&documents).await?;
        let has_none = |archive: &Option<String>, lost: &Option<String>| {
            let lost = lost.as_deref().unwrap_or_default();
            archive.is_none() || is_lost(lost, Folder::ArchiveFiles)
        };
        let documents = documents
            .into_iter()
            .filter(|(_, archive, lost)| !wanted.without_archive || has_none(archive, lost));
        Ok(documents.map(|(id, ..)| id).collect())
    }

    /// Reads these documents, `at_once` at the same time. `show` gets the number of
    /// documents that had their turn.
    ///
    /// # Errors
    ///
    /// The error concerns all documents. The ones before it have their new files.
    pub async fn read_all(
        &self,
        documents: Vec<i64>,
        what: WhatAgain,
        at_once: usize,
        stop: &Stop,
        show: impl Fn(usize),
    ) -> Result<ReadCounts, Error> {
        let (mut waiting, mut readers) = (documents.into_iter(), JoinSet::new());
        let read = |document| {
            let (renewals, stop) = (self.clone(), stop.clone());
            async move { renewals.read_again(document, what, &stop).await }
        };
        for document in waiting.by_ref().take(at_once.max(1)) {
            readers.spawn(read(document));
        }
        let (mut counts, mut result) = (ReadCounts::default(), Ok(()));
        while let Some(end) = readers.join_next().await {
            match end.unwrap_or_else(|panic| std::panic::resume_unwind(panic.into_panic())) {
                Ok(ReadAgain::Done) => counts.done += 1,
                Ok(ReadAgain::Failed) => counts.failed += 1,
                // Somebody has just deleted it.
                Ok(ReadAgain::NotThere) => {}
                Ok(ReadAgain::Stopped) => counts.is_stopped = true,
                Err(error) => {
                    // The others end their documents, and nobody begins a new one.
                    stop.stop();
                    result = result.and(Err(error));
                }
            }
            show(counts.done + counts.failed);
            if stop.is_stopped() {
                counts.is_stopped |= waiting.len() > 0;
            } else if let Some(document) = waiting.next() {
                readers.spawn(read(document));
            }
        }
        result.map(|()| counts)
    }
}
