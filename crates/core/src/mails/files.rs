//! Makes imports of the files of a mail.

use depaper_database::escaped;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use depaper_processing::{Error as ProcessingError, MailParts, Stop, is_accepted};
use serde_json::json;

use super::Mailroom;
use super::choice::{Patterns, is_wanted};
use super::row::{self, Letter, MailPart, Origin, Place, hold_origin};
use crate::import::{Incoming, MAIL, OfMail, blocking, clean_name};
use crate::object::{Found, repeated};
use crate::{
    Actor, Correspondent, Error, ImportValues, Kind, LabelInput, MailRule, MatchAlgorithm,
    SharingInput,
};

/// The longest name of a correspondent.
const LONGEST_NAME: usize = 128;

/// What a rule makes of a mail.
pub(super) struct Letters<'a> {
    pub rule: &'a Found<MailRule>,
    pub place: Place,
    pub letter: Letter,
    pub decrypted: bool,
    pub parts: &'a MailParts,
}

/// A file that becomes a document.
pub(super) struct Chosen {
    pub file: Box<Incoming>,
    pub name: String,
    pub media_type: String,
    pub values: ImportValues,
    /// The layout of the pages, for a whole mail.
    pub layout: Option<i32>,
    /// It is the mail itself.
    pub is_whole: bool,
}

/// In the place of a name, for files that nobody has found.
const BEHIND_THE_LIMIT: &str = "parts behind too many or too long lines of the mail";

/// The name of a stored mail.
fn name_of_mail(subject: &str) -> String {
    // `clean_name` would take these for folders.
    let subject = subject.replace(['/', '\\'], "");
    match subject.trim() {
        "" => "mail.eml".into(),
        subject => clean_name(&format!("{subject}.eml")),
    }
}

impl Mailroom {
    /// The files of the mail that the rule wants, and the names of those that Depaper
    /// cannot import.
    pub(super) async fn choose(
        &self,
        letters: &Letters<'_>,
    ) -> Result<(Vec<Chosen>, Vec<String>), Error> {
        let rule = &letters.rule.object;
        let (mut chosen, mut lost) = (Vec::new(), Vec::new());
        if rule.consumption_scope == MailRule::ONLY_MAIL {
            return Ok((chosen, lost));
        }
        if letters.parts.envelope.is_cut {
            lost.push(BEHIND_THE_LIMIT.into());
        }
        let patterns = Patterns::of(rule);
        let files = letters.parts.envelope.files.iter().enumerate();
        for (number, file) in files.filter(|(_, file)| is_wanted(rule, &patterns, file)) {
            let path = letters.parts.path(number);
            let name = clean_name(&file.name);
            let takes_office_files = self.imports.settings().takes_office_files;
            let media_type = match self.imports.media_type(&path, &name).await {
                Ok(media_type) if is_accepted(&media_type, &name, takes_office_files) => media_type,
                Ok(_) | Err(ProcessingError::File(_)) => {
                    let name = if letters.decrypted {
                        "attachment of an encrypted mail".into()
                    } else {
                        name
                    };
                    tracing::info!(
                        rule = rule.id,
                        "Depaper cannot import a file of a mail: {}",
                        escaped(&name)
                    );
                    lost.push(name);
                    continue;
                }
                Err(error) => return Err(Error::Processing(error)),
            };
            let source = blocking(move || std::fs::File::open(path)).await;
            let source = source.map_err(|error| Error::Processing(error.into()))?;
            let copy = self.imports.private_copy(source, &Stop::new()).await?;
            let copy = Box::new(copy.expect("nobody stops it"));
            let mut values = self.values(letters).await?;
            if rule.assign_title_from == 1 {
                values.title = Some(letters.parts.envelope.subject.clone());
            }
            if !rule.assign_owner_from_rule {
                values.owner_id = None;
            }
            chosen.push(Chosen {
                file: self.imports.finish_file(copy).await?,
                name,
                media_type,
                values,
                layout: None,
                is_whole: false,
            });
        }
        Ok((chosen, lost))
    }

    /// The mail itself as a document. Its title is always the subject, and its owner
    /// the one of the rule.
    pub(super) async fn whole_mail(
        &self,
        letters: &Letters<'_>,
        mail: Box<Incoming>,
    ) -> Result<Chosen, Error> {
        let mut values = self.values(letters).await?;
        values.title = Some(letters.parts.envelope.subject.clone());
        let layout = letters.rule.object.pdf_layout;
        Ok(Chosen {
            file: self.imports.finish_file(mail).await?,
            name: name_of_mail(&letters.parts.envelope.subject),
            media_type: MAIL.into(),
            values,
            layout: (layout != 0).then_some(layout),
            is_whole: true,
        })
    }

    /// What the rule gives to each document of this mail. A subject is only a text here,
    /// also if it looks like a template.
    async fn values(&self, letters: &Letters<'_>) -> Result<ImportValues, Error> {
        let rule = &letters.rule.object;
        let envelope = &letters.parts.envelope;
        let owner = owner_of(letters.rule);
        let address = &envelope.sender_address;
        let correspondent_id = match rule.assign_correspondent_from {
            2 => self.correspondent(owner, address).await?,
            3 if envelope.sender_name.is_empty() => self.correspondent(owner, address).await?,
            3 => self.correspondent(owner, &envelope.sender_name).await?,
            4 => rule.assign_correspondent_id,
            _ => None,
        };
        Ok(ImportValues {
            correspondent_id,
            document_type_id: rule.assign_document_type_id,
            tags: rule.assign_tags.clone(),
            owner_id: owner,
            ..ImportValues::default()
        })
    }

    /// Writes the row of the mail and all its imports in one transaction. The result is
    /// `false` if another fetch was faster.
    pub(super) async fn queue(
        &self,
        origin: &Origin,
        letters: &Letters<'_>,
        mut chosen: Vec<Chosen>,
        lost: &[String],
    ) -> Result<bool, Error> {
        let size = chosen.iter().map(|chosen| chosen.file.size()).sum();
        let lost = (!lost.is_empty()).then(|| json!(lost).to_string());
        // From here on, the tasks can be there: after an error, and also when nobody
        // waits for this function anymore. The next start removes files without a task.
        for chosen in &mut chosen {
            chosen.file.leave();
        }
        let rule = &letters.rule.object;
        let chosen = chosen;
        let is_new = repeated(async || {
            let mut transaction = self.archive().database().begin().await?;
            hold_origin(&mut transaction, rule.id, origin).await?;
            let row = row::add(
                &mut transaction,
                rule,
                &letters.place,
                &letters.letter,
                chosen.len(),
                size,
                lost.as_deref(),
            );
            let Some(mail) = row.await? else {
                return Ok(false);
            };
            for (part, chosen) in chosen.iter().enumerate() {
                let import = OfMail {
                    stored: chosen.file.name(),
                    name: &chosen.name,
                    media_type: &chosen.media_type,
                    rule: rule.id,
                    part: MailPart { mail, part },
                    layout: chosen.layout,
                    is_whole: chosen.is_whole,
                    decrypted: letters.decrypted,
                };
                import.add(&mut transaction, &chosen.values).await?;
            }
            transaction.commit().await?;
            Ok(true)
        })
        .await;
        let (is_new, end) = match is_new {
            Ok(is_new) => (is_new, Ok(is_new)),
            // This is said before anything is written.
            Err(error @ Error::ChangedMeanwhile) => (false, Err(error)),
            Err(error) => return Err(error),
        };
        for Chosen { file, .. } in chosen {
            match is_new {
                true => {
                    if let Err(error) = blocking(move || file.keep()).await {
                        // The import finds the file also under its first name.
                        tracing::warn!("cannot rename a file that waits for its import: {error}");
                    }
                }
                false => file.take_back(),
            }
        }
        self.archive().task_bell().ring();
        end
    }

    /// The correspondent with this name. A new one belongs to nobody, and finds later
    /// documents by its name.
    async fn correspondent(&self, owner: Option<i64>, name: &str) -> Result<Option<i64>, Error> {
        let name: String = name.trim().chars().take(LONGEST_NAME).collect();
        if name.is_empty() {
            return Ok(None);
        }
        if let Some(id) = self.known_correspondent(owner, &name).await? {
            return Ok(Some(id));
        }
        let input = LabelInput {
            name: Some(name.clone()),
            match_text: Some(name.clone()),
            match_algorithm: Some(MatchAlgorithm::ExactText),
            match_ignores_case: Some(true),
        };
        let sharing = SharingInput {
            owner: Some(None),
            ..SharingInput::default()
        };
        let system = Actor::system();
        let created = self
            .archive()
            .create::<Correspondent>(&system, input, sharing);
        match created.await {
            Ok(created) => Ok(created.shown().map(|created| created.object.label.id)),
            // Somebody else was faster.
            Err(Error::Invalid(_)) => self.known_correspondent(owner, &name).await,
            Err(error) => Err(error),
        }
    }

    /// One that belongs to nobody or to the owner of the rule. The name of another
    /// one could tell this owner something.
    async fn known_correspondent(
        &self,
        owner: Option<i64>,
        name: &str,
    ) -> Result<Option<i64>, Error> {
        let known = Query::select()
            .columns(["id", "owner_id"].map(Alias::new))
            .from(Alias::new(Kind::Correspondent.place().table))
            .and_where(Expr::col(Alias::new("name")).eq(name))
            .order_by(Alias::new("id"), Order::Asc)
            .take();
        let mut connection = self.archive().database().connection().await?;
        let known: Vec<(i64, Option<i64>)> = connection.fetch_all(&known).await?;
        let of = |wanted: Option<i64>| known.iter().find(|(_, owner)| *owner == wanted);
        let found = of(None).or_else(|| owner.and_then(|owner| of(Some(owner))));
        Ok(found.map(|(id, _)| *id))
    }
}

pub(super) fn owner_of(rule: &Found<MailRule>) -> Option<i64> {
    rule.sharing.as_ref().and_then(|sharing| sharing.owner)
}
