//! An archive file that gets the name of the one before it.
//!
//! A document that is read again has two archive files for a moment, so the new one
//! begins with a number behind its name. When the old one is gone, its name is free.
//! The same holder of the lock gives it to the new one, so no other document with the
//! same title can take it. For everybody else, the name has never changed.

use std::collections::{BTreeMap, HashSet};
use std::slice;
use std::sync::Arc;

use depaper_storage::{Folder, MediaLock};

use super::clean::Clean;
use super::files::{self, Given};
use super::plan::{Which, versions};
use super::turn::{Outcome, Ready};
use super::{Moves, notes};
use crate::import::blocking;
use crate::trash::ReturnedName;
use crate::{Error, reasons};

impl Moves {
    /// Gives the archive file of a version its old name back. The caller has the lock of
    /// the media folder. If the file does not get the name, the result is false: somebody
    /// else has it, the file cannot move, or it has got another name since.
    ///
    /// The mark that the caller has made because of the name goes with the success, and
    /// any other mark stays.
    pub(crate) async fn return_name(
        &self,
        lock: &Arc<MediaLock>,
        (document, version): (i64, i64),
        ReturnedName { name, from, mark }: &ReturnedName,
    ) -> Result<bool, Error> {
        let inner = &self.0;
        let database = inner.imports.archive().database();
        let mut connection = inner.connection().await?;
        let mut rows = notes::read(&mut connection, &[document]).await?;
        let versions = versions(&mut connection, &[document], Which::All).await?;
        drop(connection);
        let row = rows.remove(&document).unwrap_or_default();
        let mut found = versions.values().flatten();
        let found = found.find(|found| found.id == version);
        let Some(file) = found.and_then(|found| found.move_of_archive(name)) else {
            return Ok(false);
        };
        if file.from == *name {
            // An earlier program was killed just after it.
            return Ok(true);
        }
        if file.from != *from {
            return Ok(false);
        }
        let places = [(Folder::ArchiveFiles, name.clone())];
        let question = inner.question(lock);
        let holders = question.holders_by_name(database, &places).await?;
        if row.stops_moves() || !holders.is_empty() {
            return Ok(false);
        }

        let ready = Ready {
            document,
            version,
            files: vec![file],
            identities: Vec::new(),
            needs_both: false,
        };
        let mut outcome = Outcome {
            mark: row.mark,
            can_pass: row.mark.is_none() || row.mark != *mark,
            is_return: true,
            ..Default::default()
        };
        let outcomes = BTreeMap::from([(document, outcome)]);
        let noted = inner.note(slice::from_ref(&ready), &outcomes).await?;
        if !noted.contains(&document) {
            return Ok(false);
        }
        let folder = Arc::clone(lock);
        let (ready, given) = blocking(move || {
            let given = files::give_names(&folder, &ready.files, ready.needs_both);
            (ready, given)
        })
        .await;
        let has_name = matches!(given, Given::Names(_));
        outcome = outcomes.into_values().next().unwrap_or_default();
        outcome.add(ready, given);
        if !has_name {
            // The mark stays, so somebody looks for another name.
            outcome.failed.clear();
            outcome.can_pass = true;
        }
        let written = inner.commit(Some(lock), &[(document, outcome)]).await;
        let clean = Clean {
            known: Some(HashSet::new()),
            old_names: false,
        };
        if let Err(error) = inner.clean(lock, &[document], clean).await {
            tracing::warn!(
                "an archive file has two names for now, and the server looks at it again: {}",
                reasons(&error)
            );
        }
        written.map(|()| has_name)
    }
}
