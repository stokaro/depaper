//! One index in one folder: the entries, and the ways to read and write them.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::task::{Context, Poll, Waker};
use std::time::{Instant, SystemTime};

use serde::{Deserialize, Serialize};
use tantivy::index::{SegmentId, SegmentMeta};
use tantivy::indexer::{LogMergePolicy, MergePolicy, NoMergePolicy};
use tantivy::schema::{Document, Field, Term};
use tantivy::{FutureResult, IndexBuilder, IndexReader, IndexSettings, IndexWriter, ReloadPolicy};

use crate::matching::{Around, Space};
use crate::query::{NumberField, Search};
use crate::schema::{Entry, Fields, ID, Indexed, STAMP, VERSION, tokenizers};
use crate::{Error, Language, Names};

/// The file that says who can read the index.
const DESCRIPTION: &str = "depaper.json";

/// The file with the value of the last `Writer::clean` that came to its end.
const CLEANED: &str = "cleaned";

/// The least memory for each thread that writes. The engine refuses less.
const LEAST_MEMORY: usize = 16 << 20;

/// How many bytes of the title and content fields can wait for the writers.
const MOST_WAITING: usize = 32 << 20;

/// How many parts of an index become one at a time. A search looks into each
/// part, so many small ones must soon be fewer.
const MOST_JOINED: usize = 32;

/// The engine rewrites a part of the index if more of its entries are gone.
const MOST_DELETED: f32 = 0.2;

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Description {
    version: u32,
    language: Option<Language>,
    archive: String,
}

/// An open index. Clones share it.
#[derive(Clone)]
pub struct Index {
    engine: tantivy::Index,
    reader: IndexReader,
    fields: Arc<Fields>,
    language: Option<Language>,
    path: Arc<Path>,
}

/// What tells one state of a document from another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Stamp {
    /// See `Entry::stamp`.
    pub stamp: i64,
    /// See `Entry::modified`.
    pub modified: i64,
}

/// A document that a search found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub id: i64,
    /// Higher is better, and never negative.
    pub score: f32,
    /// How near this document is to the best one, between 0 and 1. A weak match
    /// is worth more here than in the relation of the scores.
    pub relation: f32,
}

impl Index {
    /// Makes an empty index in an empty folder. `archive` says whose documents
    /// it will have.
    pub fn create(folder: &Path, language: Option<Language>, archive: &str) -> Result<Self, Error> {
        let fields = Fields::new();
        let engine = IndexBuilder::new()
            .schema(fields.schema.clone())
            .settings(IndexSettings {
                docstore_compression: tantivy::store::Compressor::None,
                ..IndexSettings::default()
            })
            .tokenizers(tokenizers(language))
            .create_in_dir(folder)?;
        let description = Description {
            version: VERSION,
            language,
            archive: archive.into(),
        };
        let description = serde_json::to_vec(&description).unwrap_or_default();
        fs::write(folder.join(DESCRIPTION), description)?;
        Self::new(engine, fields, language, folder)
    }

    pub fn open(folder: &Path, language: Option<Language>, archive: &str) -> Result<Self, Error> {
        let description = fs::read(folder.join(DESCRIPTION))?;
        let description: Description = serde_json::from_slice(&description)
            .map_err(|_| Error::Outdated("not readable".into()))?;
        if description.version != VERSION {
            return Err(Error::Outdated("from another version of Depaper".into()));
        }
        if description.language != language {
            let name = |language: Option<Language>| language.map_or("no language", Language::name);
            let (old, new) = (name(description.language), name(language));
            return Err(Error::Outdated(format!("for {old} and not for {new}")));
        }
        if description.archive != archive {
            return Err(Error::Outdated("of another archive".into()));
        }
        let mut engine = tantivy::Index::open_in_dir(folder)?;
        engine.set_tokenizers(tokenizers(language));
        let fields = Fields::new();
        if engine.schema() != fields.schema {
            return Err(Error::Outdated("from another version of Depaper".into()));
        }
        Self::new(engine, fields, language, folder)
    }

    fn new(
        engine: tantivy::Index,
        fields: Fields,
        language: Option<Language>,
        path: &Path,
    ) -> Result<Self, Error> {
        let reader = engine
            .reader_builder()
            .reload_policy(ReloadPolicy::Manual)
            .try_into()?;
        Ok(Self {
            engine,
            reader,
            fields: Arc::new(fields),
            language,
            path: path.into(),
        })
    }

    /// The name of its folder.
    pub fn name(&self) -> &str {
        let name = self.path.file_name().and_then(OsStr::to_str);
        name.unwrap_or_default()
    }

    /// The value of the last `Writer::clean`, or 0. A file that nobody can read
    /// only means that somebody does the work again.
    pub fn cleaned_until(&self) -> i64 {
        let value = fs::read_to_string(self.path.join(CLEANED)).ok();
        value.and_then(|value| value.parse().ok()).unwrap_or(0)
    }

    /// The time of the last change on the disk.
    pub fn last_change(&self) -> Option<SystemTime> {
        let file = fs::metadata(self.path.join("meta.json"));
        file.ok()?.modified().ok()
    }

    /// Reads all files, and returns the names of the ones that are not as the
    /// index wrote them.
    pub fn damaged_files(&self) -> Result<Vec<String>, Error> {
        let damaged = self.engine.validate_checksum()?;
        let names = damaged.iter().map(|path| path.display().to_string());
        Ok(names.collect())
    }

    /// Makes the last changes visible for searches, also those of another
    /// process.
    pub fn refresh(&self) -> Result<(), Error> {
        Ok(self.reader.reload()?)
    }

    /// The ID and the stamp of each entry, sorted. An ID can be there twice
    /// only after a mistake.
    pub fn stamps(&self) -> Result<Vec<(i64, Stamp)>, Error> {
        let mut stamps = Vec::new();
        for reader in self.reader.searcher().segment_readers() {
            let [ids, all, times] = [ID, STAMP, NumberField::Modified.name()]
                .map(|name| reader.fast_fields().i64(name));
            let (ids, all, times) = (ids?, all?, times?);
            for document in reader.doc_ids_alive() {
                let stamp = all.first(document).zip(times.first(document));
                let stamp = stamp.map(|(stamp, modified)| Stamp { stamp, modified });
                stamps.extend(ids.first(document).zip(stamp));
            }
        }
        stamps.sort_unstable();
        Ok(stamps)
    }

    /// The number of entries that searches see.
    pub fn len(&self) -> u64 {
        self.reader.searcher().num_docs()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Find a single possible word before counting documents. This is
    /// only for readers allowed to know the vocabulary of the whole index.
    /// The caller still has to verify that the entry is current and visible.
    pub fn single_completion(
        &self,
        term: &str,
        names: &Names,
        until: Instant,
    ) -> Result<Option<crate::SingleCompletion>, Error> {
        crate::complete::single(
            self.reader.searcher().segment_readers(),
            &self.fields,
            term,
            names,
            until,
        )
    }

    /// Completes a whole word using only the allowed, current document entries.
    pub fn complete(
        &self,
        term: &str,
        among: &HashMap<i64, Stamp>,
        names: &Names,
        limit: usize,
        until: Instant,
    ) -> Result<Vec<String>, Error> {
        let searcher = self.reader.searcher();
        crate::complete::complete(
            searcher.segment_readers(),
            &self.fields,
            term,
            among,
            names,
            limit,
            until,
        )
    }

    /// Finds documents, the best ones first. Only the ones with the IDs in
    /// `among` count, for the scores too. The IDs must be sorted. `names` has
    /// the ones of `Search::names`. After `until`, the search is too expensive.
    pub fn find(
        &self,
        search: &Search,
        among: &[i64],
        names: &Names,
        until: Instant,
    ) -> Result<Vec<Hit>, Error> {
        let searcher = self.reader.searcher();
        let is_allowed = |id: i64| among.binary_search(&id).is_ok();
        let around = Around {
            fields: &self.fields,
            language: self.language,
            names,
            until,
        };
        let space = Space::new(searcher.segment_readers(), around, is_allowed)?;
        let (found, scores) = space.find(search)?;
        let best = found.iter().map(|position| scores[position]);
        let best = best.fold(0.0, f32::max);
        let hits = space.ids(&found)?.into_iter();
        let mut hits: Vec<_> = hits
            .map(|(id, position)| Hit {
                id,
                score: scores[position],
                relation: space.relation(scores[position], best),
            })
            .collect();
        hits.sort_unstable_by(|one, other| {
            let order = other.score.total_cmp(&one.score);
            order.then(Reverse(one.id).cmp(&Reverse(other.id)))
        });
        hits.dedup_by_key(|hit| hit.id);
        Ok(hits)
    }

    /// Opens the index for changes. Only one process can do that at a time.
    /// `memory` is for the entries that are not on the disk yet.
    pub fn writer(&self, memory: usize, threads: usize) -> Result<Writer, Error> {
        let threads = threads.clamp(1, Ord::max(memory / LEAST_MEMORY, 1));
        let memory = Ord::max(memory, LEAST_MEMORY);
        let writer = self.engine.writer_with_num_threads(threads, memory)?;
        // `Writer::tidy` starts them, so that nobody waits for them.
        writer.set_merge_policy(Box::new(NoMergePolicy));
        Ok(Writer {
            index: self.clone(),
            writer,
            waiting: Arc::default(),
            merges: Vec::new(),
            cleaning: None,
        })
    }
}

/// The smallest value for the memory of `Index::writer`.
pub const SMALLEST_MEMORY: usize = LEAST_MEMORY;

/// Changes of an index. Nothing is visible or safe before `commit`.
pub struct Writer {
    index: Index,
    writer: IndexWriter<Waiting>,
    waiting: Arc<Amount>,
    merges: Vec<FutureResult<Option<SegmentMeta>>>,
    cleaning: Option<Cleaning>,
}

/// How far `Writer::clean` is.
enum Cleaning {
    /// Other work has to end first.
    Wanted(i64),
    Begun(i64),
}

impl Writer {
    /// Adds the entry of a document in place of its old one. It waits if the
    /// threads have too much to do.
    pub fn put(&mut self, entry: Entry) -> Result<(), Error> {
        let fields = &self.index.fields;
        self.remove(entry.id);
        // A single book can be larger than the queue. Reserve space
        // before filling the other fields and sending it to the worker.
        let size = entry.content.len() + entry.title.len();
        let space = Amount::take(&self.waiting, size);
        let document = Waiting {
            document: fields.document(entry),
            _size: space,
        };
        if let Err(error) = self.writer.add_document(document) {
            // A thread stopped, and only the end of its work has the reason.
            let reason = self.writer.prepare_commit().err();
            return Err(reason.unwrap_or(error).into());
        }
        Ok(())
    }

    pub fn remove(&self, id: i64) {
        let field: Field = self.index.fields.id;
        self.writer.delete_term(Term::from_field_i64(field, id));
    }

    /// Writes all changes to the disk and shows them to searches.
    pub fn commit(&mut self) -> Result<(), Error> {
        self.writer.commit()?;
        self.index.refresh()
    }

    /// Writes every part of the index again that has entries that are gone. A
    /// removed entry only gets a mark at first, and its text stays in the files.
    /// `tidy` does the work. At its end, `Index::cleaned_until` has this value.
    pub fn clean(&mut self, until: i64) {
        self.cleaning = Some(Cleaning::Wanted(until));
    }

    /// Joins small parts of the index to larger ones, in the background. It
    /// returns whether there is still work.
    pub fn tidy(&mut self) -> Result<bool, Error> {
        let count = self.merges.len();
        let mut context = Context::from_waker(Waker::noop());
        let mut result: Result<(), Error> = Ok(());
        self.merges
            .retain_mut(|merge| match Pin::new(merge).poll(&mut context) {
                Poll::Pending => true,
                Poll::Ready(Ok(_)) => false,
                Poll::Ready(Err(error)) => {
                    result = Err(error.into());
                    false
                }
            });
        if let (Err(_), Some(Cleaning::Begun(until))) = (&result, &self.cleaning) {
            // A part of the index can still have old entries.
            self.cleaning = Some(Cleaning::Wanted(*until));
        }
        result?;
        if self.merges.len() < count {
            self.index.refresh()?;
        }
        if self.merges.is_empty() {
            self.go_on_cleaning()?;
        }
        if self.merges.is_empty() {
            let mut policy = LogMergePolicy::default();
            policy.set_del_docs_ratio_before_merge(MOST_DELETED);
            let segments = self.index.engine.searchable_segment_metas()?;
            for candidate in policy.compute_merge_candidates(&segments) {
                let groups = candidate.0.chunks(MOST_JOINED);
                // To write one part again only removes its old entries.
                let is_useful = |group: &&[SegmentId]| group.len() > 1 || candidate.0.len() == 1;
                let groups = groups.filter(is_useful);
                self.merges
                    .extend(groups.map(|group| self.writer.merge(group)));
            }
        }
        Ok(!self.merges.is_empty())
    }

    /// The next step of `clean`. No other work is under way.
    fn go_on_cleaning(&mut self) -> Result<(), Error> {
        let until = match self.cleaning.take() {
            None => return Ok(()),
            Some(Cleaning::Begun(until)) => until,
            Some(Cleaning::Wanted(until)) => {
                let segments = self.index.engine.searchable_segment_metas()?;
                let old = segments.iter().filter(|segment| segment.has_deletes());
                let merges = old.map(|segment| self.writer.merge(&[segment.id()]));
                self.merges = merges.collect();
                if !self.merges.is_empty() {
                    self.cleaning = Some(Cleaning::Begun(until));
                    return Ok(());
                }
                until
            }
        };
        // The end of a merge deletes the old files too, but nobody hears of a
        // problem with it.
        self.writer.garbage_collect_files().wait()?;
        fs::write(self.index.path.join(CLEANED), until.to_string())?;
        Ok(())
    }
}

/// A document on its way to a thread of the engine. The engine can have
/// thousands of them, so somebody has to look at their size.
struct Waiting {
    document: Indexed,
    _size: Taken,
}

impl Document for Waiting {
    type Value<'a> = <Indexed as Document>::Value<'a>;
    type FieldsValuesIter<'a> = <Indexed as Document>::FieldsValuesIter<'a>;

    fn iter_fields_and_values(&self) -> Self::FieldsValuesIter<'_> {
        self.document.iter_fields_and_values()
    }
}

#[derive(Default)]
struct Amount {
    used: Mutex<usize>,
    is_less: Condvar,
}

struct Taken {
    amount: Arc<Amount>,
    size: usize,
}

impl Amount {
    fn take(amount: &Arc<Self>, size: usize) -> Taken {
        let used = amount.used.lock().unwrap_or_else(PoisonError::into_inner);
        // A single document can be larger than the limit.
        let has_no_place = |used: &mut usize| *used > 0 && *used + size > MOST_WAITING;
        let waited = amount.is_less.wait_while(used, has_no_place);
        *waited.unwrap_or_else(PoisonError::into_inner) += size;
        Taken {
            amount: Arc::clone(amount),
            size,
        }
    }
}

impl Drop for Taken {
    fn drop(&mut self) {
        let used = self.amount.used.lock();
        *used.unwrap_or_else(PoisonError::into_inner) -= self.size;
        self.amount.is_less.notify_all();
    }
}
