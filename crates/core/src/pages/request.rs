//! The part of an operation that a client waits for.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use depaper_database::Meaning;
use depaper_processing::{Error as ProcessingError, Stop};
use depaper_tasks::{Kind as TaskKind, NewTask, Trigger, add};
use depaper_texts::Text;

use super::source::{self, Chosen, Rights, Selected};
use super::versions::{self, Joining};
use super::work::{Assignment, MakeError, Problem, Unlocked, Work};
use super::{FilePassword, PageEdit, PageRequest, VersionMerge};
use crate::access::not_allowed;
use crate::document::EndOfRequest;
use crate::document::version::checked_label;
use crate::import::{MOST_WAITING, MadeFile, check_waiting};
use crate::object::repeated;
use crate::{Action, Actor, DocumentSelection, Error, Imports, Kind, Problems, Right};

impl Imports {
    /// Adds the operation to the queue, and returns the number of its task. It
    /// refuses what cannot work.
    ///
    /// A password never leaves this function. qpdf takes it away from the files
    /// before the task is written, and the task gets the open files. So a
    /// restart, or another server with the same database, needs no password.
    pub async fn start_page_edit(
        &self,
        actor: &Actor,
        selection: &DocumentSelection,
        request: &PageRequest,
    ) -> Result<String, Error> {
        actor.require(Right::To(Action::Change, Kind::Document))?;
        let user = actor.user_id().ok_or_else(not_allowed)?;
        let PageRequest {
            edit,
            mode,
            trigger,
        } = request;
        let rights = Rights::for_edit(edit);
        let chosen = {
            let (actor, selection) = (actor.clone(), selection.clone());
            let (edit, mode, is_slow) = (edit.clone(), *mode, selection.is_slow());
            let read = move |mut connection| async move {
                let connection = &mut connection;
                let numbers = match &selection {
                    DocumentSelection::Ids(numbers) => numbers.clone(),
                    selection => selection.ids(connection, &actor).await?,
                };
                let chosen = source::choose(connection, &actor, &numbers, mode).await?;
                check(&edit, &chosen)?;
                let documents = documents(&chosen);
                source::require(connection, &actor, rights, &documents).await?;
                check_waiting(connection, Some(user), edit.new_files(chosen.len())).await?;
                Ok(chosen)
            };
            self.archive().read(is_slow, read).await?
        };
        // They keep the lock on their files until there is a task.
        let mut open_files = Vec::new();
        let work = match edit {
            PageEdit::Turn { degrees } => Work::Turn {
                degrees: degrees.rem_euclid(360),
                files: selected(&chosen, *mode),
            },
            PageEdit::Split {
                parts,
                deletes_originals,
            } => Work::Split {
                file: fixed(&chosen[0]),
                parts: parts.clone(),
                deletes_originals: *deletes_originals,
            },
            PageEdit::DeletePages { pages } => Work::DeletePages {
                file: fixed(&chosen[0]),
                pages: pages.clone(),
            },
            PageEdit::Choose { results, output } => {
                let results = results.iter().map(|pages| {
                    let pages = pages.iter();
                    pages.map(|choice| (choice.page, choice.turn)).collect()
                });
                Work::Choose {
                    // The numbers of the pages are the ones of this file.
                    file: fixed(&chosen[0]),
                    results: results.collect(),
                    output: *output,
                }
            }
            PageEdit::RemovePassword { password, output } => Work::Unlocked {
                files: self
                    .unlock_all(actor, &chosen, password, &mut open_files)
                    .await?,
                output: *output,
            },
            PageEdit::Merge(merge) => Work::Merge {
                files: selected(&chosen, *mode),
                merge: super::Merge {
                    metadata_from: merge.metadata_from.and_then(|number| {
                        let chosen = chosen.iter().find(|chosen| chosen.number == number);
                        chosen.map(|chosen| chosen.document)
                    }),
                    ..*merge
                },
            },
        };
        let assignment = Assignment {
            user,
            address: actor.address(),
            operation: edit.name().into(),
            rights,
            work,
        };
        self.add_assignment(*trigger, &assignment, open_files).await
    }

    /// Adds a task that makes several documents one, and returns its number.
    pub async fn start_version_merge(
        &self,
        actor: &Actor,
        merge: &VersionMerge,
    ) -> Result<String, Error> {
        actor.require(Right::To(Action::Change, Kind::Document))?;
        let user = actor.user_id().ok_or_else(not_allowed)?;
        let VersionMerge {
            documents,
            root,
            label,
            trigger,
        } = merge;
        let label = checked_label(label.as_deref())?;
        let whole = |problem| Err(Problems::one(Problems::WHOLE, problem).into());
        // A missing or hidden file is a problem with the selection, even
        // when there are too few files for a merge. A valid pair or larger
        // selection gets this check in versions::check below.
        if documents.len() == 1 {
            let mut connection = self.archive().database().connection().await?;
            source::choose(
                &mut connection,
                actor,
                documents,
                super::SourceMode::ExplicitSelection,
            )
            .await?;
        }
        if documents.len() < 2 {
            return whole(Text::TwoDocumentsNeeded);
        }
        if !documents.contains(root) {
            return whole(Text::RootNotSelected);
        }
        if label.is_some() && documents.len() > 2 {
            return whole(Text::LabelForOneVersion);
        }
        // A second root stays in the list, and the check finds it.
        let mut others = documents.clone();
        if let Some(place) = others.iter().position(|document| document == root) {
            others.remove(place);
        }
        let joining = Joining {
            root: *root,
            others,
            label,
        };
        let rights = Rights::for_versions();
        {
            let mut connection = self.archive().database().connection().await?;
            versions::check(&mut connection, actor, rights, &joining).await?;
        }
        let assignment = Assignment {
            user,
            address: actor.address(),
            operation: "merge_as_versions".into(),
            rights,
            work: Work::Versions(joining),
        };
        self.add_assignment(*trigger, &assignment, Vec::new()).await
    }

    /// The task has the names of the open files. They get their final names with
    /// their imports.
    async fn add_assignment(
        &self,
        trigger: Trigger,
        assignment: &Assignment,
        open_files: Vec<MadeFile>,
    ) -> Result<String, Error> {
        let task = NewTask {
            kind: TaskKind::BulkUpdate,
            trigger,
            owner: Some(assignment.user),
            input: assignment.public_values(),
            private_input: Some(assignment.to_text()),
        };
        let open_files = Mutex::new(open_files);
        let is_committing = AtomicBool::new(false);
        let added = repeated(|| async {
            // The commit of an earlier attempt was refused.
            is_committing.store(false, Ordering::Relaxed);
            let mut transaction = self.archive().database().begin().await?;
            let added = add(&mut transaction, &task).await?;
            // From here on, the task can be there: after an error, and also when
            // nobody waits for this function anymore. A start removes the files if
            // there is no task, so no open copy stays.
            for file in &mut *open_files.lock().unwrap_or_else(PoisonError::into_inner) {
                file.leave();
            }
            is_committing.store(true, Ordering::Relaxed);
            transaction.commit().await?;
            Ok::<_, Error>(added)
        });
        match added.await {
            Ok(added) => {
                self.archive().task_bell().ring();
                Ok(added.task_id)
            }
            Err(error) => {
                let has_no_answer = matches!(error.meaning(), Meaning::Cut | Meaning::Away);
                if !(has_no_answer && is_committing.into_inner()) {
                    let files = open_files.into_inner();
                    for file in files.unwrap_or_else(PoisonError::into_inner) {
                        file.take_back();
                    }
                }
                Err(error)
            }
        }
    }

    /// Takes the password away from each file. One that has none, and one with
    /// another password, are results too.
    async fn unlock_all(
        &self,
        actor: &Actor,
        chosen: &[Chosen],
        password: &FilePassword,
        open_files: &mut Vec<MadeFile>,
    ) -> Result<Vec<Unlocked>, Error> {
        let _place = self.place_for_properties(actor).await;
        let end = EndOfRequest(Stop::new());
        let mut unlocked = Vec::with_capacity(chosen.len());
        for chosen in chosen {
            let (stored, problem) = match self.unlock(chosen, password, &end.0).await? {
                Ok(open) => {
                    let name = open.name().to_owned();
                    open_files.push(open);
                    (Some(name), None)
                }
                Err(problem) => (None, Some(problem)),
            };
            unlocked.push(Unlocked {
                file: fixed(chosen),
                stored,
                problem,
            });
        }
        Ok(unlocked)
    }

    async fn unlock(
        &self,
        chosen: &Chosen,
        password: &FilePassword,
        stop: &Stop,
    ) -> Result<Result<MadeFile, Problem>, Error> {
        let (imports, password, stop) = (self.clone(), password.clone(), stop.clone());
        let unlocked = self.with_pdf((chosen.document, chosen.file), move |path| {
            let processing = imports.processing();
            processing.without_password(path, &password.0, &stop)
        });
        let unlocked = unlocked.await.map_err(|error| match error {
            MakeError::Stopped => Error::Processing(ProcessingError::Canceled),
            // Somebody has just deleted it.
            MakeError::Failed(Error::NotFound) => source::not_unique(),
            MakeError::Failed(error) => error,
        });
        match unlocked? {
            Ok(Some(file)) => Ok(Ok(MadeFile::New(self.take_in(file).await?))),
            Ok(None) => Ok(Err(Problem::NoPassword)),
            Err(problem) => Ok(Err(problem)),
        }
    }
}

/// The documents of these files, each once.
fn documents(chosen: &[Chosen]) -> Vec<i64> {
    let mut documents: Vec<_> = chosen.iter().map(|chosen| chosen.document).collect();
    documents.sort_unstable();
    documents.dedup();
    documents
}

fn selected(chosen: &[Chosen], mode: super::SourceMode) -> Vec<Selected> {
    let selected = chosen.iter().map(|chosen| match mode {
        super::SourceMode::ExplicitSelection | super::SourceMode::Displayed { .. } => fixed(chosen),
        super::SourceMode::LatestVersion => Selected {
            file: None,
            newest: None,
            ..fixed(chosen)
        },
    });
    selected.collect()
}

/// The file of this moment, also if there is a newer one when the work begins.
fn fixed(chosen: &Chosen) -> Selected {
    Selected {
        number: chosen.number,
        document: chosen.document,
        file: Some(chosen.file),
        newest: Some(chosen.newest),
    }
}

/// What the rules for one kind of operation say about the selection.
fn check(edit: &PageEdit, chosen: &[Chosen]) -> Result<(), Problems> {
    let whole = |problem| Err(Problems::one(Problems::WHOLE, problem));
    let (count, most) = (edit.new_files(chosen.len()), MOST_WAITING as usize);
    if count > most {
        // It would not help to wait, so this is not the answer about the queue.
        return whole(Text::TooManyNewFiles { count, most });
    }
    match edit {
        PageEdit::Turn { .. } | PageEdit::RemovePassword { .. } => Ok(()),
        // The old method for removing pages checks their numbers in the task.
        PageEdit::Split { .. } | PageEdit::DeletePages { .. } if chosen.len() != 1 => {
            whole(Text::PagesOfOneDocument)
        }
        PageEdit::DeletePages { .. } => Ok(()),
        PageEdit::Split { parts, .. } => {
            let Some(page) = parts.iter().map(|&(_, last)| u64::from(last)).max() else {
                return whole(Text::PagesMissing);
            };
            match chosen[0]
                .page_count
                .and_then(|count| u64::try_from(count).ok())
            {
                Some(pages) if page > pages => whole(Text::NoSuchPage { page, pages }),
                _ => Ok(()),
            }
        }
        PageEdit::Choose { results, output } => {
            let [file] = chosen else {
                return whole(Text::PagesOfOneDocument);
            };
            if output.is_version && results.len() > 1 {
                return whole(Text::VersionOfOneFile);
            }
            let pages = results.iter().flatten().map(|choice| choice.page);
            let pages = pages.max().map(u64::from);
            let count = file.page_count.and_then(|count| u64::try_from(count).ok());
            match (pages, count) {
                (Some(page), Some(pages)) if page > pages => {
                    whole(Text::NoSuchPage { page, pages })
                }
                _ => Ok(()),
            }
        }
        PageEdit::Merge(merge) => {
            let is_selected = |number| chosen.iter().any(|chosen| chosen.number == number);
            match merge.metadata_from {
                Some(number) if !is_selected(number) => Err(Problems::one(
                    "metadata_document_id",
                    Text::MetadataNotSelected,
                )),
                _ => Ok(()),
            }
        }
    }
}
