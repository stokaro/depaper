//! Searches, and lists of the found documents.

mod similar;

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

use depaper_database::sea_query::{Alias, Condition, Expr, ExprTrait, Query};
use depaper_database::{Connection, folded};
use depaper_search::{Context, Hit, LONGEST, Named, Names, Passages, Search, Within};
use depaper_texts::Text as Message;
use jiff::Timestamp;
use tokio::time::timeout_at;

use super::{SearchIndex, blocking, entries};
use crate::document::{Document, Text, parts};
use crate::object::{
    Filter, List, Object, Reading, Selection, TextMatch, filtered, ids, read, sort, visible,
};
use crate::{Action, Actor, Archive, Error, Found, Kind, Problems, Right};

/// After this time, a search ends with an error, and the documents that have no
/// passage yet get an empty one.
const LONGEST_WORK: Duration = Duration::from_secs(10);

/// Time allowed for the index lookup after checking visibility.
const LONGEST_COMPLETION: Duration = Duration::from_secs(3);

/// How much of a text the passage for a document can come from, in characters.
/// These are about 100 pages.
const LONGEST_TEXT: u32 = 300_000;

/// How many of these texts are in memory at once.
const TEXTS_AT_ONCE: usize = 16;

/// What a user looks for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchText {
    /// Parts of words, and where they must be.
    pub words: Option<(String, Within)>,
    /// A text in the query language. Together with `words`, it only makes the
    /// result smaller.
    pub query: Option<String>,
}

/// The documents that a search found for one user.
#[derive(Clone, Debug)]
pub struct SearchResult {
    /// Only a word search has passages and a public score.
    search: Option<Arc<Search>>,
    /// The best one first.
    hits: Vec<Hit>,
    /// Weaker documents are only in lists with another order.
    least_relation: Option<f64>,
    has_note_passages: bool,
    /// The end of the time for the passages.
    until: Instant,
    /// What the result can miss, in words for the user.
    pub warning: Option<Message>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchOrder {
    BestFirst,
    WorstFirst,
    /// The order of the selection.
    Usual,
}

/// Why a document is in a result.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchHit {
    /// Between 0 and 1. The best document of the search has 1.
    pub score: f64,
    /// The position in the whole list, from 1.
    pub rank: u64,
    /// A part of the text as HTML. It is empty if there is no complete word
    /// to show.
    pub content: String,
    /// The same for the notes. Nothing if no word of the search is in them, or
    /// if the user cannot see them.
    pub notes: Option<String>,
}

impl SearchResult {
    /// Lets only the documents through that a list in this order has.
    pub fn filter(&self, order: SearchOrder) -> Filter<Document> {
        Filter::ids(self.hits(order).iter().map(|hit| hit.id).collect())
    }

    pub(crate) fn best_ids(&self, count: usize) -> Vec<i64> {
        self.hits(SearchOrder::BestFirst)
            .iter()
            .take(count)
            .map(|hit| hit.id)
            .collect()
    }

    fn hits(&self, order: SearchOrder) -> &[Hit] {
        let least = self.least_relation;
        let Some(least) = least.filter(|_| order != SearchOrder::Usual) else {
            return &self.hits;
        };
        let end = self
            .hits
            .partition_point(|hit| f64::from(hit.relation) >= least);
        &self.hits[..end]
    }

    /// The score of each document, between 0 and 1.
    fn scores(&self) -> HashMap<i64, f32> {
        let best = self.hits.first().map_or(1.0, |hit| hit.score);
        let best = if best > 0.0 { best } else { 1.0 };
        self.hits
            .iter()
            .map(|hit| (hit.id, hit.score / best))
            .collect()
    }
}

impl Archive {
    /// Finds documents that the actor can see, with all changes that ended
    /// before this call. If the index does not have them in time, the result
    /// has a warning.
    pub async fn search(&self, actor: &Actor, text: &SearchText) -> Result<SearchResult, Error> {
        actor.require(Right::To(Action::View, Kind::Document))?;
        let search_index = self.search_index().ok_or(Error::NoSearch)?;
        let sees_notes = actor.may(Right::To(Action::View, Kind::Note));
        let search = Arc::new(search_index.read(actor, text)?);
        let (index, mut warning) = search_index.settle(self).await?;
        // The work before the search needs memory for each document too.
        let turn = search_index.0.turns.take(actor.user_id()).await?;

        // The database decides who sees what, at this moment.
        let (reader, asked) = (actor.clone(), Arc::clone(&search));
        let work = |mut connection| async move {
            let among = entries::visible_ids(&mut connection, &reader).await?;
            Ok((among, names(&mut connection, &reader, asked.names()).await?))
        };
        let (mut among, names) = self.read(false, work).await?;
        among.sort_unstable();
        let mut hits = Vec::new();
        let until = Instant::now() + LONGEST_WORK;
        if let Some(index) = index {
            let search = Arc::clone(&search);
            let find = move || {
                let _turn = turn;
                index.find(&search, &among, &names, until)
            };
            match search_index.result_of(find).await? {
                Ok(found) => hits = found,
                Err(problem) => warning = Some(problem),
            }
        }
        Ok(SearchResult {
            search: Some(search),
            hits,
            least_relation: search_index.0.least_relation,
            has_note_passages: text.query.is_some() && sees_notes,
            until,
            warning,
        })
    }

    /// The best title and content matches for a short result list. There are no passages.
    pub async fn quick_documents(
        &self,
        actor: &Actor,
        text: &str,
        mut selection: Selection<Document>,
    ) -> Result<Vec<Found<Document>>, Error> {
        let text = SearchText {
            words: Some((text.into(), Within::TitleAndContent)),
            query: None,
        };
        let found = self.search(actor, &text).await?;
        selection.filters.push(found.filter(SearchOrder::BestFirst));
        let scores = found.scores();
        let actor = actor.clone();
        self.read(false, move |mut connection| async move {
            let list = by_score(&mut connection, &actor, &scores, false, selection).await?;
            Ok(list.objects)
        })
        .await
    }

    /// Completes a word in the current documents and the names of their visible labels.
    /// There is no word if the term is not the beginning of a single one, and if they need
    /// too long.
    pub async fn complete_words(
        &self,
        actor: &Actor,
        term: &str,
        limit: usize,
    ) -> Result<Vec<String>, Error> {
        actor.require(Right::To(Action::View, Kind::Document))?;
        let term = term.trim();
        if limit == 0
            || term.is_empty()
            || term.chars().count() > LONGEST
            || term.contains([' ', '-'])
        {
            return Ok(Vec::new());
        }
        let search = self.search_index().ok_or(Error::NoSearch)?;
        let (index, _) = search.settle(self).await?;
        let Some(index) = index else {
            return Ok(Vec::new());
        };
        let turn = search.0.turns.take(actor.user_id()).await?;
        let kinds = [Named::Correspondent, Named::DocumentType, Named::Tag];
        // A different response time for one word and two could reveal
        // a competing word in a private document. Only try this for a
        // reader who can see all the documents.
        let (turn, labels, budget) = if actor.is_superuser() {
            let reader = actor.clone();
            let labels = self
                .read(false, move |mut connection| async move {
                    names(&mut connection, &reader, kinds).await
                })
                .await?;
            let typed = term.to_owned();
            let lookup = index.clone();
            let attempt = blocking(move || {
                let start = Instant::now();
                let candidate =
                    lookup.single_completion(&typed, &labels, start + LONGEST_COMPLETION)?;
                let left = LONGEST_COMPLETION.saturating_sub(start.elapsed());
                Ok((turn, labels, left, candidate))
            })
            .await;
            let (turn, labels, left, candidate) = match attempt {
                Ok(result) => result,
                Err(Error::SearchIndex(depaper_search::Error::TooExpensive)) => {
                    return Ok(Vec::new());
                }
                Err(error) => return search.suspect(error).map(|_| Vec::new()),
            };
            if let Some(word) = candidate {
                let reader = actor.clone();
                let valid = self
                    .read(false, move |mut connection| async move {
                        entries::current(&mut connection, &reader, word.document, word.state).await
                    })
                    .await?;
                if valid {
                    return Ok(vec![word.word]);
                }
            }
            (turn, Some(labels), left)
        } else {
            (turn, None, LONGEST_COMPLETION)
        };
        let reader = actor.clone();
        let (states, names) = self
            .read(false, move |mut connection| async move {
                let states = entries::visible_states(&mut connection, &reader).await?;
                let names = match labels {
                    Some(labels) => labels,
                    None => names(&mut connection, &reader, kinds).await?,
                };
                Ok((states, names))
            })
            .await?;
        let term = term.to_owned();
        let completed = blocking(move || {
            let _turn = turn;
            let among = states
                .into_iter()
                .filter_map(|(id, stamp)| stamp.map(|stamp| (id, stamp)))
                .collect();
            let until = Instant::now() + budget;
            index.complete(&term, &among, &names, limit, until)
        })
        .await;
        match completed {
            Ok(words) => Ok(words),
            Err(Error::SearchIndex(depaper_search::Error::TooExpensive)) => Ok(Vec::new()),
            Err(error) => search.suspect(error).map(|_| Vec::new()),
        }
    }

    /// Lists found documents, each one with its hit. The filters of the selection
    /// apply too.
    pub async fn list_found(
        &self,
        actor: &Actor,
        result: &SearchResult,
        order: SearchOrder,
        mut selection: Selection<Document>,
    ) -> Result<List<Document>, Error> {
        let page_size = selection.page_size;
        let text = selection.details.text;
        selection.filters.push(result.filter(order));
        let mut list = match order {
            SearchOrder::Usual => self.list(actor, selection).await?,
            _ => {
                actor.require(Right::To(Action::View, Kind::Document))?;
                let (actor, scores) = (actor.clone(), result.scores());
                let is_worst_first = order == SearchOrder::WorstFirst;
                self.read(selection.is_slow(), move |mut connection| async move {
                    by_score(&mut connection, &actor, &scores, is_worst_first, selection).await
                })
                .await?
            }
        };
        let mut rank = (list.page - 1) * page_size;
        let Some(search) = &result.search else {
            for found in &mut list.objects {
                rank += 1;
                found.object.hit = Some(SearchHit {
                    score: 0.0,
                    rank,
                    content: String::new(),
                    notes: None,
                });
            }
            return Ok(list);
        };
        let scores = result.scores();
        let passages = Arc::new(search.passages(result.until)?);
        // A full-content request also gets passages after LONGEST_TEXT.
        // Keep only one oversized text in the passage worker at a time.
        let deferred = list
            .objects
            .iter()
            .any(|found| found.object.deferred_text.is_some());
        let batch = if deferred { 1 } else { TEXTS_AT_ONCE };
        for part in list.objects.chunks_mut(batch) {
            let passages = self.passages(actor, result, &passages, text, part).await?;
            for (found, (content, notes)) in part.iter_mut().zip(passages) {
                let score = scores.get(&found.object.id).copied().unwrap_or(0.0);
                rank += 1;
                found.object.hit = Some(SearchHit {
                    score: f64::from(score),
                    rank,
                    content,
                    notes,
                });
            }
        }
        Ok(list)
    }

    /// Where the words of the search are in the text and in the notes of each
    /// document. Nobody has to know that to work with the documents, so there is
    /// no error if the time is over.
    async fn passages(
        &self,
        actor: &Actor,
        result: &SearchResult,
        passages: &Arc<Passages>,
        text: Text,
        documents: &[Found<Document>],
    ) -> Result<Vec<(String, Option<String>)>, Error> {
        let index = self.search_index().ok_or(Error::NoSearch)?;
        let without = vec![Default::default(); documents.len()];
        if Instant::now() >= result.until {
            return Ok(without);
        }
        let documents = documents.iter().map(|found| &found.object);
        let mut texts = match text {
            // They are already here.
            Text::All | Text::Page => BTreeMap::new(),
            Text::None | Text::Beginning(_) => {
                let files: Vec<_> = documents.clone().map(|one| one.current_file_id).collect();
                let part = Text::Beginning(LONGEST_TEXT);
                let work = move |mut connection| async move {
                    parts::texts(&mut connection, part, &files).await
                };
                self.read(false, work).await?
            }
        };
        let mut inputs = Vec::new();
        for document in documents {
            let content = match text {
                Text::All | Text::Page => match document.deferred_text {
                    Some(file) => self.page_text(actor, file).await?,
                    None => document.content.clone(),
                },
                _ => texts.remove(&document.current_file_id).unwrap_or_default(),
            };
            let notes: Vec<_> = document.notes.iter().map(|note| &*note.content).collect();
            inputs.push((content, result.has_note_passages.then(|| notes.join("\n"))));
        }
        let passages = Arc::clone(passages);
        let turn = index.0.turns.take(actor.user_id());
        let Ok(turn) = timeout_at(result.until.into(), turn).await else {
            return Ok(without);
        };
        let turn = turn?;
        let work = blocking(move || {
            let _turn = turn;
            let of_documents = inputs.iter().map(|(content, notes)| {
                let notes = notes.as_ref().map(|notes| passages.of_notes(notes));
                (
                    passages.of_content(content),
                    notes.filter(|notes| !notes.is_empty()),
                )
            });
            Ok(of_documents.collect())
        });
        work.await
    }
}

impl SearchIndex {
    fn read(&self, reader: &Actor, text: &SearchText) -> Result<Search, Error> {
        let words = text.words.as_ref();
        let texts = words.map(|(words, _)| words).into_iter().chain(&text.query);
        for text in texts {
            if text.trim().chars().count() > LONGEST {
                let characters = LONGEST;
                let problem = Message::SearchTooLong { characters };
                return Err(Problems::one("query", problem).into());
            }
        }
        let query = text.query.as_ref().map(|query| {
            let now = Timestamp::now().to_zoned_datetime(self.0.time_zone.clone());
            let context = Context {
                language: self.0.language,
                now,
                sees_notes: reader.may(Right::To(Action::View, Kind::Note)),
                sees_custom_fields: reader.may(Right::To(Action::View, Kind::CustomField)),
                is_tolerant: self.0.least_relation.is_some(),
            };
            Search::of_query(query, &context).map_err(|texts| {
                let mut problems = Problems::default();
                texts
                    .into_iter()
                    .for_each(|text| problems.add("query", text));
                Error::Invalid(problems)
            })
        });
        let query = query.transpose()?;
        let words = words.map(|(words, within)| Search::of_words(words, *within));
        Ok(match (words, query) {
            (Some(words), Some(query)) => words.among(query),
            (Some(search), None) | (None, Some(search)) => search,
            (None, None) => Search::of_words("", Within::Title),
        })
    }

    /// Asks the index, or returns a warning if it has a problem.
    async fn result_of(
        &self,
        find: impl FnOnce() -> Result<Vec<Hit>, depaper_search::Error> + Send + 'static,
    ) -> Result<Result<Vec<Hit>, Message>, Error> {
        match blocking(find).await {
            Ok(hits) => Ok(Ok(hits)),
            Err(Error::SearchIndex(depaper_search::Error::TooExpensive)) => {
                Err(Problems::one("query", Message::SearchTooSlow).into())
            }
            Err(error) => self.suspect(error).map(Err),
        }
    }
}

/// A page of the documents in the order of their scores.
async fn by_score(
    connection: &mut Connection,
    actor: &Actor,
    scores: &HashMap<i64, f32>,
    is_worst_first: bool,
    selection: Selection<Document>,
) -> Result<List<Document>, Error> {
    let mut rows = filtered(connection, actor, &selection.filters).await?;
    // Documents with the same score follow the usual order of the list.
    let newest_first = [
        Document::BY_CREATED.descending(),
        Document::BY_ID.descending(),
    ];
    sort::<Document>(connection, &mut rows, actor, &newest_first).await?;
    let mut found = ids::<Document>(connection, rows).await?;
    let score = |id: &i64| scores.get(id).copied().unwrap_or(0.0);
    found.sort_by(|one, other| match is_worst_first {
        true => score(one).total_cmp(&score(other)),
        false => score(other).total_cmp(&score(one)),
    });

    let count = found.len() as u64;
    let (page, last_page) = selection.page.of(count, selection.page_size)?;
    let skipped = usize::try_from((page - 1) * selection.page_size).unwrap_or(usize::MAX);
    let size = usize::try_from(selection.page_size).unwrap_or(usize::MAX);
    let on_page: Vec<_> = found.iter().skip(skipped).take(size).copied().collect();
    let system = connection.system();
    let rows = visible::<Document>(actor)
        .and_where(system.id_in_set(Kind::Document.column("id"), &on_page))
        .take();
    let reading = Reading {
        actor,
        order: &selection.order,
        sharing: selection.sharing,
        details: selection.details,
    };
    let objects = read(connection, &reading, rows).await?;
    let mut objects: HashMap<_, _> = objects
        .into_iter()
        .map(|found| (found.object.id, found))
        .collect();
    Ok(List {
        count,
        page,
        last_page,
        objects: on_page.iter().filter_map(|id| objects.remove(id)).collect(),
        all_ids: selection.with_all_ids.then_some(found),
        count_with_descendants: None,
    })
}

/// The names that the search needs, as far as the reader can see them.
async fn names(
    connection: &mut Connection,
    reader: &Actor,
    kinds: impl IntoIterator<Item = Named>,
) -> Result<Names, Error> {
    let mut names = Names::default();
    for named in kinds {
        let labels = |kind: Kind| {
            let names = [kind.column("id"), kind.column("name")];
            reader.visible(kind).exprs(names).take()
        };
        let objects = match named {
            Named::Correspondent => labels(Kind::Correspondent),
            Named::DocumentType => labels(Kind::DocumentType),
            Named::Tag => labels(Kind::Tag),
            Named::StoragePath => labels(Kind::StoragePath),
            Named::CustomField => {
                let is_visible = reader.may(Right::To(Action::View, Kind::CustomField));
                Query::select()
                    .columns(["id", "name"].map(Alias::new))
                    .from(Alias::new(parts::FIELDS))
                    .and_where(Expr::val(is_visible).eq(true))
                    .take()
            }
            // Everybody knows his own name.
            Named::NoteAuthor => {
                let id = Expr::col(Alias::new("id"));
                let is_visible = match reader.may(Right::To(Action::View, Kind::User)) {
                    true => Expr::val(1_i64).eq(1_i64),
                    false => id.eq(reader.user_id()),
                };
                Query::select()
                    .columns(["id", "username"].map(Alias::new))
                    .from(Alias::new("depaper_users"))
                    .and_where(is_visible)
                    .take()
            }
        };
        names.add(
            named,
            connection.fetch_all::<(i64, String)>(&objects).await?,
        );
    }
    Ok(names)
}

/// Matches the public name of an object that can appear in the global search.
pub fn name_for_search<T: Object>(text: &str) -> Filter<T> {
    match T::KIND {
        Kind::User => Filter::text("username_fold", TextMatch::Contains(text.into())),
        Kind::MailAccount | Kind::MailRule | Kind::Workflow => {
            // These resources do not store a folded name. Fold the visible names here
            // so that search follows the same Unicode rules on every database.
            let text = Arc::<str>::from(folded(text));
            Filter::reading(move |actor, connection| {
                let text = Arc::clone(&text);
                Box::pin(async move {
                    let kind = T::KIND;
                    let rows = visible::<T>(actor)
                        .exprs([kind.column("id"), kind.column("name")])
                        .take();
                    let names: Vec<(i64, String)> = connection.fetch_all(&rows).await?;
                    let matches: Vec<_> = names
                        .into_iter()
                        .filter_map(|(id, name)| folded(&name).contains(&*text).then_some(id))
                        .collect();
                    Ok(Condition::all()
                        .add(connection.system().id_in_set(kind.column("id"), &matches)))
                })
            })
        }
        _ => Filter::text("name_fold", TextMatch::Contains(text.into())),
    }
}
