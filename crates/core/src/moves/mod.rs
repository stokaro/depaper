//! The files of a document follow its data: a new title or another label can
//! give them another name in the media folder.
//!
//! A change of a document only writes a mark into the database, in its own
//! transaction. Then a [`Moves`] of a server looks at the marked documents and
//! moves their files, in this order:
//!
//! 1. A note in the database has the old and the new names.
//! 2. Each file gets its new name as a second one.
//! 3. One transaction changes the paths in the database.
//! 4. The old names go, and then the note.
//!
//! So the path in the database leads to the right file at every moment. There is
//! one exception: a file that cannot have two names, for example on a disk that
//! has no links. It is renamed in step 2, and until step 3 the note leads to it.
//!
//! Everything works under the lock of the media folder. A note that somebody
//! finds under this lock belongs to nobody who still works, so everybody can end
//! what it says, see [`Moves::clean`]. `docs/file-names.md` has the rules for
//! the administrator.

mod clean;
mod files;
mod lock;
mod notes;
mod plan;
mod trouble;
mod turn;
mod worker;

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_file_names::{Error as NameError, Refusal, Runner};
use depaper_storage::MediaLock;
use tokio::sync::Mutex;

pub(crate) use files::open_moved;
pub(crate) use notes::{
    MoreName, all_names, give_up, hand_over, is_open, mark, mark_for_fields, noted_move,
    noted_places,
};
pub use worker::Renamed;
pub(crate) use worker::Signal;

use crate::document::holders::{Asker, OldNames, Question};
use crate::document::naming::{Naming, Taken};
use crate::import::blocking;
use crate::{Error, Imports, Kind, reasons};
use clean::Clean;
use lock::Use;
use notes::Row;
use plan::{Version, Which, versions};
use trouble::{GivenUp, Trouble};
use turn::Outcome;

/// How long one turn may have the lock of the media folder. An import can store
/// its files between two turns. The templates of a turn have as much time before
/// that.
const TURN: Duration = Duration::from_millis(500);

/// How many documents a turn has, until somebody knows how fast the disk is.
const FIRST_TURN: usize = 10;

const LARGEST_TURN: usize = 200;

/// A template without this word does not use the custom fields.
const FIELDS: &str = "custom_fields";

/// Moves files. Clones share one state.
#[derive(Clone)]
pub struct Moves(Arc<Inner>);

struct Inner {
    imports: Imports,
    /// Only one at a time works on the files, with one process for the
    /// templates.
    turn: Mutex<Turn>,
    given_up: std::sync::Mutex<GivenUp>,
    used: std::sync::Mutex<Use>,
}

#[derive(Default)]
struct Turn {
    runner: Option<Runner>,
    size: Option<usize>,
    /// For how many documents one after another the database did not take the end
    /// of the work.
    unwritten: usize,
    /// The documents that did not get a name because it was taken at the last
    /// moment.
    refused: HashSet<i64>,
    /// Whether the log has said that files wait for the end of the old data.
    has_told: bool,
}

/// What a look at the data of a document has found, before anybody has the
/// lock.
struct Plan {
    document: i64,
    /// The number of the mark that this look answers.
    mark: Option<i64>,
    versions: Vec<Version>,
    /// The names that the files of each version should have, without an
    /// extension. The error says why there are none.
    names: Result<Vec<String>, String>,
}

impl Plan {
    /// The highest number of a file in its series, if every one has a name of
    /// its series. If it is 0, nobody has to look into the folder.
    fn number(&self) -> Option<u32> {
        let named = self.versions.iter().zip(self.names.as_ref().ok()?);
        let files = named.flat_map(|(version, name)| version.named(name));
        let numbers: Option<Vec<_>> = files.map(|(_, file)| file.number()).collect();
        Some(numbers?.into_iter().max().unwrap_or(0))
    }
}

/// The documents of one turn, and how each of them ended.
#[derive(Debug, Default)]
struct Progress {
    moved: Vec<i64>,
    failed: Vec<i64>,
    waiting: Vec<i64>,
    /// Something has changed while somebody looked. So look again.
    again: Vec<i64>,
    /// These had no mark anymore, so somebody else has looked at them.
    known: Vec<i64>,
    /// The time of the turn was over before anybody looked at these.
    left: Vec<i64>,
    /// The files of these documents have names with a number, because others
    /// have the lower ones. That can change. The highest number comes with each.
    numbered: Vec<(u32, i64)>,
}

/// Which documents [`Inner::work`] looks at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wish {
    /// Those with a mark that does not wait.
    Marked,
    /// Also without a mark. If only a lower number would be better, the document
    /// has to wait until all others have their names.
    Names,
    /// Also without a mark, and also for a lower number.
    Numbers,
}

impl Moves {
    /// The rules for the names are those of the imports.
    pub fn new(imports: Imports) -> Self {
        let template = imports.settings().names.template.as_deref();
        let has_fields = template.is_some_and(|template| template.contains(FIELDS));
        imports.archive().moves().tell(has_fields);
        Self(Arc::new(Inner {
            imports,
            turn: Mutex::default(),
            given_up: std::sync::Mutex::default(),
            used: std::sync::Mutex::default(),
        }))
    }
}

impl Inner {
    async fn connection(&self) -> Result<Connection, Error> {
        Ok(self.imports.archive().database().connection().await?)
    }

    fn question<'a>(&'a self, lock: &'a Arc<MediaLock>) -> Question<'a> {
        Question {
            lock,
            asker: Asker::Nobody,
            old: OldNames::Ask(self.imports.settings().old_files.as_ref()),
        }
    }

    /// Looks at these documents, and gives their files better names if there are
    /// any. After an error, `progress` has what was done before it.
    async fn work(
        &self,
        turn: &mut Turn,
        documents: &[i64],
        wish: Wish,
        taken: &mut Taken,
        progress: &mut Progress,
    ) -> Result<(), Trouble> {
        let mut rows = notes::read(&mut self.connection().await?, documents).await?;
        if rows.values().any(|row| row.note.is_some()) {
            let lock = self.lock().await?;
            self.clean(&lock, documents, Clean::default()).await?;
            rows = notes::read(&mut self.connection().await?, documents).await?;
        }
        let (mut done, mut open) = (Vec::new(), Vec::new());
        let start = Instant::now();
        for (index, document) in documents.iter().enumerate() {
            // A template can need seconds for each document. A small change of
            // another user must not wait for all of them. A command has no other
            // changes.
            if wish == Wish::Marked && index > 0 && start.elapsed() > TURN {
                progress.left.extend(&documents[index..]);
                break;
            }
            let row = rows.get(document);
            let mark = row.and_then(|row| row.mark);
            let is_wanted = match wish {
                Wish::Marked => mark.is_some() && !row.is_some_and(|row| row.waits),
                Wish::Names | Wish::Numbers => true,
            };
            if !is_wanted || row.is_some_and(Row::stops_moves) {
                if mark.is_none() {
                    progress.known.push(*document);
                }
                continue;
            }
            let Some(plan) = self.plan(turn, *document, mark).await? else {
                if mark.is_some() {
                    done.push((
                        *document,
                        Outcome {
                            mark,
                            is_in_trash: true,
                            ..Default::default()
                        },
                    ));
                }
                continue;
            };
            match (&plan.names, plan.number()) {
                (Err(reason), _) => done.push((*document, plan.failure(reason.clone()))),
                (_, Some(number)) if number > 0 && wish == Wish::Names => {
                    progress.numbered.push((number, *document));
                }
                (_, Some(0)) => {
                    let is_new = plan
                        .versions
                        .iter()
                        .any(|version| version.has_followed_path);
                    if mark.is_some() || is_new {
                        done.push((
                            *document,
                            Outcome {
                                mark,
                                ..Default::default()
                            },
                        ));
                    }
                }
                _ => open.push(plan),
            }
        }
        if !done.is_empty() {
            self.commit(&done).await?;
            self.report(turn, &done, wish, progress).await?;
        }
        let mut open = open.into_iter().peekable();
        while open.peek().is_some() {
            let size = turn.size.unwrap_or(FIRST_TURN);
            let plans: Vec<_> = open.by_ref().take(size).collect();
            let lock = self.lock().await?;
            let start = Instant::now();
            let outcomes = self.move_files(&lock, plans, taken, progress).await?;
            let took = start.elapsed().as_secs_f64().max(0.001);
            drop(lock);
            // Perhaps each of them waits for the name of another one. Alone, the
            // next one gets its name.
            let nobody_is_done = outcomes.is_empty();
            self.report(turn, &outcomes, wish, progress).await?;
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_precision_loss,
                clippy::cast_sign_loss,
                reason = "the size is small, and it need not be exact"
            )]
            let next = (size as f64 * TURN.as_secs_f64() / took) as usize;
            turn.size = Some(match nobody_is_done {
                true => 1,
                false => next.clamp(1, (size * 2).min(LARGEST_TURN)),
            });
        }
        Ok(())
    }

    /// Reads the data of a document, and asks the template for its name. Without
    /// a result, the document is gone or in the trash.
    async fn plan(
        &self,
        turn: &mut Turn,
        document: i64,
        mark: Option<i64>,
    ) -> Result<Option<Plan>, Error> {
        let archive = self.imports.archive();
        let settings = self.imports.settings();
        let naming =
            Naming::of_stored(archive, &settings.names, &settings.time_zone, document).await;
        let naming = match naming {
            Err(Error::NotFound | Error::Forbidden(_)) => return Ok(None),
            naming => naming?,
        };
        let which = Which::OutsideTheTrash;
        let versions = versions(&mut self.connection().await?, &[document], which).await?;
        let Some(versions) = versions.into_values().next() else {
            return Ok(None);
        };
        let mut runner = turn.runner.take().unwrap_or_else(|| {
            let program = self.imports.processing().own_program();
            Runner::new(program.into())
        });
        let numbers: Vec<_> = versions.iter().map(|one| one.version_number).collect();
        let (runner, names, mistake) = blocking(move || {
            let (name, mistake) = match naming.wanted(&mut runner) {
                Ok(name) => (Ok(name), None),
                // A stored file keeps its name then, as for the limit of the file
                // system. The template of a process that did not run can be a
                // good one.
                Err(error @ (NameError::Name(Refusal::Long) | NameError::Process(_))) => {
                    (Err(reasons(&error)), None)
                }
                Err(error) => (Ok(None), Some(reasons(&error))),
            };
            let names = name.map(|name| {
                let names = numbers.iter();
                let names = names.map(|number| naming.of_number(name.as_deref(), *number));
                names.collect()
            });
            (runner, names, mistake)
        })
        .await;
        turn.runner = Some(runner);
        if let Some(mistake) = mistake {
            tracing::warn!(
                "the template gives no name for the files of the document {document}, so they get \
                 their default names: {mistake}"
            );
        }
        Ok(Some(Plan {
            document,
            mark,
            versions,
            names,
        }))
    }
}

impl Plan {
    fn failure(&self, reason: String) -> Outcome {
        Outcome {
            mark: self.mark,
            failed: self.versions.iter().map(|version| version.id).collect(),
            reasons: [reason].into(),
            ..Default::default()
        }
    }
}

/// Whether nothing but the names of its files has changed in a document since
/// this time. So a client that has read it before the move can save it.
pub(crate) async fn is_only_moved(
    connection: &mut Connection,
    document: i64,
    since: i64,
) -> Result<bool, Error> {
    let column = |name| Expr::col(Alias::new(name));
    let moved = Query::select()
        .expr(Expr::val(1))
        .from(Alias::new(Kind::Document.place().table))
        .and_where(column("id").eq(document))
        .and_where(column("moved_at").eq(column("modified_at")))
        .and_where(column("modified_before_move").lte(since))
        .and_where(column("modified_at").gte(since))
        .take();
    Ok(connection.fetch_optional::<(i32,)>(&moved).await?.is_some())
}
