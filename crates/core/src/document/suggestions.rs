//! What a user could fill in for a document: the labels whose rules fit its text, those that
//! similar documents have, and the dates that are printed on it.

use std::time::{Duration, SystemTime};

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_matching::{Limit, Stop};

use super::facts::EndOfRequest;
use super::version::require_for_this;
use super::{Document, Text, parts};
use crate::automatic::{AutomaticLabels, Reader};
use crate::import::{blocking, day_of};
use crate::matching::LabelRules;
use crate::{Access, Action, Actor, Date, Error, Imports, Kind, Right};

/// How long the rules of one request may take, by the clock. Each user can have slow ones, and a
/// request keeps its place all the time. So this is much shorter than the wait for a place.
const LONGEST_SEARCH: Duration = Duration::from_secs(5);

/// The labels are the ones that the asking user may see, and not the owner of the document.
/// Some of them can be on the document already.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Suggestions {
    /// First those with a rule, in the order of their names, and then those of the automatic
    /// matching, the most probable one first.
    pub correspondents: Vec<i64>,
    pub document_types: Vec<i64>,
    pub storage_paths: Vec<i64>,
    pub tags: Vec<i64>,
    /// In the order of the calendar.
    pub dates: Vec<Date>,
    /// The last change of the document. It is no suggestion, only for the header of the answer.
    pub modified_at: i64,
}

/// The program that searches for expressions belongs to the imports, so this is here and not
/// at the archive.
impl Imports {
    /// Looks at the current text of a document, for a user who may change it. Nothing is
    /// stored, so each answer is a new one.
    pub async fn suggestions(&self, actor: &Actor, id: i64) -> Result<Suggestions, Error> {
        let archive = self.archive();
        // Who has no right waits for nothing. After the wait, the right can be gone.
        self.to_suggest(actor, id).await?;
        let _place = self.place_for_search(actor).await?;
        let document = self.to_suggest(actor, id).await?;
        let (file, modified_at) = (document.current_file_id, document.modified_at);

        let mut connection = archive.database().connection().await?;
        let mut texts = parts::texts(&mut connection, Text::All, &[file]).await?;
        let text = texts.remove(&file).unwrap_or_default();
        let rules = LabelRules::read(&mut connection, actor).await?;
        let automatic =
            AutomaticLabels::read(archive, &mut connection, Reader::User(actor)).await?;
        let name = Query::select()
            .column(Alias::new("original_name"))
            .from(Alias::new(parts::FILES))
            .and_where(Expr::col(Alias::new("id")).eq(document.id))
            .take();
        let name: Option<(Option<String>,)> = connection.fetch_optional(&name).await?;
        let name = name.and_then(|(name,)| name).unwrap_or_default();
        drop(connection);

        let end = EndOfRequest(Stop::new());
        let stop = end.0.clone();
        let own = self.processing().own_program().to_owned();
        let time = self.settings().expression_time;
        let printed = self.settings().printed_dates.clone();
        let today = day_of(SystemTime::now(), &self.settings().time_zone);
        let limit = Limit::new(time).within(LONGEST_SEARCH);
        let work = move || {
            // Slow rules take nothing away from these two.
            let automatic = automatic.map(|automatic| (automatic.search(&text), automatic));
            let dates = printed.suggested(&name, &text, today, &stop);
            let answers = rules.search(&text, &own, limit, &stop);
            (rules, answers, automatic, dates)
        };
        let (rules, answers, automatic, dates) = blocking(work).await;
        // The log has the reason for a rule that gave no answer.
        let span = tracing::info_span!("suggestions", document = id);
        let mut fitting = span.in_scope(|| {
            let mut fitting = rules.fitting(answers);
            if let Some((findings, automatic)) = automatic {
                automatic.add_to(&mut fitting, findings);
            }
            fitting
        });
        // Whoever may not look at any tag learns nothing about the own ones either.
        let mut of = |kind| match actor.may(Right::To(Action::View, kind)) {
            true => std::mem::take(fitting.of(kind)),
            false => Vec::new(),
        };
        Ok(Suggestions {
            correspondents: of(Kind::Correspondent),
            document_types: of(Kind::DocumentType),
            storage_paths: of(Kind::StoragePath),
            tags: of(Kind::Tag),
            dates: dates.into_iter().collect(),
            modified_at,
        })
    }

    /// The document, if the actor sees it and has the right to change this one. The permission
    /// to change documents at all is not needed, as in the reference: nothing is changed here.
    async fn to_suggest(&self, actor: &Actor, id: i64) -> Result<Document, Error> {
        let archive = self.archive();
        let found = archive.get::<Document>(actor, id, false).await?;
        let mut connection = archive.database().connection().await?;
        require_for_this(&mut connection, actor, Access::Change, id).await?;
        Ok(found.object)
    }
}
