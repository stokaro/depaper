//! Builds the index by a command.

use std::time::Duration;

use tokio::time::sleep;

use super::keeper::{Keeper, Next, fill, folder, remove_others};
use super::{Progress, SearchIndex, blocking, entries};
use crate::{Archive, Error};

/// How often a new index gets the changes of the time that it took to fill it.
/// The server finds the rest.
const ROUNDS: usize = 5;

const PAUSE: Duration = Duration::from_millis(200);

/// What a command did with the search index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rebuild {
    /// The number of documents in the index.
    pub documents: u64,
    /// The number of entries that the command wrote.
    pub written: usize,
}

impl Archive {
    /// Builds a new index beside the old one, and then replaces the old one. A
    /// server that uses the folder answers with the old one until then.
    /// `progress` gets the number of documents that are left, and of all.
    pub async fn rebuild_search_index(
        &self,
        memory: usize,
        mut progress: impl FnMut(usize, usize),
    ) -> Result<Rebuild, Error> {
        let search = self.search_index().ok_or(Error::NoSearch)?;
        let folder = folder(self, search).await?;
        let to_begin = folder.clone();
        let new = blocking(move || to_begin.begin()).await?;
        let index = new.index.clone();
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        let mut writer = blocking(move || index.writer(memory, threads)).await?;
        let mut written = 0;
        for _ in 0..ROUNDS {
            let mut connection = self.database().connection().await?;
            let states = entries::all(&mut connection).await?;
            drop(connection);
            let all = states.len();
            let work = entries::differences(new.index.clone(), states, true).await?;
            if work.is_empty() {
                break;
            }
            written += work.len();
            writer = fill(self, writer, &work, |left| progress(left, all)).await?;
        }
        while {
            let is_busy;
            (writer, is_busy) = blocking(move || {
                let is_busy = writer.tidy()?;
                Ok((writer, is_busy))
            })
            .await?;
            is_busy
        } {
            sleep(PAUSE).await;
        }
        let documents = blocking(move || {
            drop(writer);
            let index = new.publish()?;
            remove_others(&folder);
            Ok(index.len())
        })
        .await?;
        Ok(Rebuild { documents, written })
    }

    /// Does what the server does at its start: it repairs the index if there is
    /// anything to repair.
    pub async fn repair_search_index(
        &self,
        mut progress: impl FnMut(usize, usize),
    ) -> Result<Rebuild, Error> {
        let search: &SearchIndex = self.search_index().ok_or(Error::NoSearch)?;
        let mut keeper = Keeper::new(self, search);
        while keeper.step().await? != Next::Wait {
            if let Progress::Behind { left, all } = search.progress() {
                progress(left, all);
            }
            sleep(PAUSE).await;
        }
        Ok(Rebuild {
            documents: search.index().map_or(0, |index| index.len()),
            written: keeper.written,
        })
    }
}
