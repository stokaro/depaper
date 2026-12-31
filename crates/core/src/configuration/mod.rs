//! The application configuration: settings that an administrator saves in the
//! interface. A saved value wins over the environment. Without one, the
//! environment counts.
//!
//! There is one configuration, and it always exists. The table has a row for
//! each setting with a value.

mod effect;
mod fields;
mod in_use;
mod logo;
mod models;
pub(crate) use models::automation;
mod ocr;
mod remote;

use std::collections::BTreeMap;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, OnConflict, Query};
use depaper_processing::{Error as ProcessingError, FileError, Logo, Stop};
use depaper_storage::{Identity, LOCK_LIMIT};
use depaper_texts::Text;
use serde_json::Value;
use tokio::sync::OwnedSemaphorePermit;

use crate::import::blocking;
use crate::object::repeated;
use crate::secret::{Place, Secret, is_sealed};
use crate::{Action, Actor, Archive, Error, Imports, Kind, Problems, Right};
pub(crate) use effect::{Effect, Saved};
pub use fields::{CONFIGURATION, Form, has_effect, variable};
use fields::{LOGO, New};
pub use in_use::{ConfigurationSnapshot, InUse, ValueSource, rejects_all_options};
use logo::OwnLogo;
pub use models::{AiError, Chat, Embeddings, Models};
pub(crate) use ocr::OcrService;

const TABLE: &str = "depaper_configuration";

/// The row that says which file Depaper has stored as the logo. It is no setting,
/// and clients do not see it.
const LOGO_FILE: &str = "depaper_logo_file";

/// The changes of a client. A setting that is not here keeps its value.
#[derive(Default)]
pub struct ConfigurationInput {
    /// Names of [`CONFIGURATION`] with the values as the client sent them.
    pub values: BTreeMap<&'static str, Value>,
    pub logo: Option<NewLogo>,
}

/// A file that an administrator sent.
pub struct NewLogo {
    pub name: String,
    pub content: Vec<u8>,
}

/// The names with the texts for the database, or without one for a setting that
/// has no value anymore. The order is the same for everybody, so two changes at
/// the same time wait for each other and do not block each other.
type Rows = BTreeMap<&'static str, Option<String>>;

pub(crate) fn key_place(name: &str) -> Place {
    Place::new(TABLE, 1, name, &[])
}

fn right(action: Action) -> Right {
    Right::To(action, Kind::Configuration)
}

impl Archive {
    /// Protect keys from a takeover or an older installation. Keep a key
    /// that cannot be opened, so restoring the server key still works.
    pub async fn seal_configuration(&self) -> Result<(), Error> {
        let mut transaction = self.database().begin().await?;
        self.seal_configuration_in(&mut transaction).await?;
        transaction.commit().await?;
        Ok(())
    }

    pub(crate) async fn seal_configuration_in(
        &self,
        transaction: &mut Connection,
    ) -> Result<(), Error> {
        let keys = CONFIGURATION
            .iter()
            .filter_map(|(name, form)| (*form == Form::Secret).then_some(*name));
        let query = Query::select()
            .columns(["name", "value"].map(Alias::new))
            .from(Alias::new(TABLE))
            .and_where(Expr::col(Alias::new("name")).is_in(keys))
            .lock(depaper_database::sea_query::LockType::Update)
            .take();
        let stored: Vec<(String, String)> = transaction.fetch_all(&query).await?;
        for (name, value) in stored {
            let place = key_place(&name);
            if is_sealed(&value) {
                if self.seal()?.open(&value, &place).is_err() {
                    tracing::warn!(
                        "cannot read {name}. Restore PAPERLESS_SECRET_KEY or enter the API key again"
                    );
                }
            } else if Form::Secret.shown(&value) != Value::Null {
                let encrypted = self.seal()?.close(&Secret::new(value), &place)?;
                write(transaction, &name, Some(&encrypted)).await?;
            }
        }
        Ok(())
    }

    /// All settings with their values, in the order of the API. A secret is only
    /// a mask.
    pub async fn configuration(&self, actor: &Actor) -> Result<Vec<(&'static str, Value)>, Error> {
        actor.require(right(Action::View))?;
        Ok(self.saved_configuration().await?.shown())
    }

    pub(crate) async fn saved_configuration(&self) -> Result<Saved, Error> {
        let mut connection = self.database().connection().await?;
        saved_on(&mut connection).await
    }

    async fn write_configuration(&self, changes: &Rows) -> Result<(), Error> {
        repeated(|| async {
            let mut transaction = self.database().begin().await?;
            for (name, value) in changes {
                write(&mut transaction, name, value.as_deref()).await?;
            }
            Ok(transaction.commit().await?)
        })
        .await
    }
}

async fn saved_on(connection: &mut Connection) -> Result<Saved, Error> {
    let stored = Query::select()
        .columns(["name", "value"].map(Alias::new))
        .from(Alias::new(TABLE))
        .take();
    let stored: Vec<(String, String)> = connection.fetch_all(&stored).await?;
    Ok(Saved(stored.into_iter().collect()))
}

async fn write(connection: &mut Connection, name: &str, value: Option<&str>) -> Result<(), Error> {
    let Some(value) = value else {
        let delete = Query::delete()
            .from_table(Alias::new(TABLE))
            .and_where(Expr::col(Alias::new("name")).eq(name))
            .take();
        connection.execute(&delete).await?;
        return Ok(());
    };
    let save = Query::insert()
        .into_table(Alias::new(TABLE))
        .columns(["name", "value"].map(Alias::new))
        .values_panic([name.into(), value.into()])
        .on_conflict(
            OnConflict::column(Alias::new("name"))
                .update_column(Alias::new("value"))
                .to_owned(),
        )
        .take();
    connection.execute(&save).await?;
    Ok(())
}

/// The change of the logo needs the media folder, and the check of the file
/// needs the programs that read files. So these functions are here and not at
/// the archive.
impl Imports {
    /// Changes the settings of the input, all or none.
    pub async fn change_configuration(
        &self,
        actor: &Actor,
        input: ConfigurationInput,
    ) -> Result<(), Error> {
        self.change_configuration_with_models(actor, input, &Models::new(Default::default()))
            .await
    }

    /// Include local model defaults when associating a newly entered key with a service.
    pub async fn change_configuration_with_models(
        &self,
        actor: &Actor,
        input: ConfigurationInput,
        models: &Models,
    ) -> Result<(), Error> {
        actor.require(right(Action::Change))?;
        let current = self.archive().saved_configuration().await?;
        let saved = &current.0;
        let mut problems = Problems::default();
        let mut changes = Rows::new();
        for (name, form) in CONFIGURATION {
            let Some(value) = input.values.get(name) else {
                continue;
            };
            // A client sends the complete object back. An old installation can
            // have a value there that Depaper does not accept from a client.
            let is_the_same = !value.is_null()
                && saved
                    .get(name)
                    .is_some_and(|text| form.shown(text) == *value);
            if is_the_same {
                continue;
            }
            match form.read(name, value) {
                Ok(New::Value(text)) if form == Form::Secret => {
                    let stored = self
                        .archive()
                        .seal()?
                        .close(&Secret::new(text), &key_place(name))?;
                    changes.insert(name, Some(stored));
                }
                Ok(New::Value(text)) => _ = changes.insert(name, Some(text)),
                Ok(New::Nothing) if saved.contains_key(name) => _ = changes.insert(name, None),
                Ok(New::Nothing | New::Unchanged) => {}
                Err(problem) => problems.add(name, problem),
            }
        }
        if !self.settings().allows_internal_model_servers {
            remote::check_model_addresses(&changes, &mut problems).await;
        }
        let service = remote::validate(
            &current,
            &mut changes,
            &self.settings().remote_ocr,
            &mut problems,
        )
        .await;
        let (new, place) = if let Some(sent) = input.logo {
            let place = self.logo_place().await;
            let imports = self.clone();
            let (checked, place) = blocking(move || (imports.check_logo(sent), place)).await;
            let new = match checked? {
                Ok(new) => Some(new),
                Err(problem) => {
                    problems.add(LOGO, problem);
                    None
                }
            };
            (new, Some(place))
        } else {
            (None, None)
        };
        if !problems.is_empty() {
            return Err(problems.into());
        }
        // Only the names. A value can be a secret.
        let mut names: Vec<_> = changes.keys().copied().collect();
        models.bind_key(&current, &mut changes);
        let logo_change = new.is_some() || changes.contains_key(LOGO);
        if logo_change {
            names.retain(|name| *name != LOGO);
            names.push(LOGO);
        }
        if logo_change || service.is_some() {
            self.finish_with_lock(changes, new, place, service).await?;
        } else if !changes.is_empty() {
            self.archive().write_configuration(&changes).await?;
        }
        if !names.is_empty() {
            let names = names.join(", ");
            tracing::info!(user = actor.user_id(), "changed the configuration: {names}");
        }
        Ok(())
    }

    /// Removes the values of all settings, and the file of the logo.
    pub async fn reset_configuration(&self, actor: &Actor) -> Result<(), Error> {
        actor.require(right(Action::Delete))?;
        let all = CONFIGURATION.map(|(name, _)| (name, None));
        let mut changes = Rows::from(all);
        changes.insert(remote::ORIGIN, None);
        changes.insert(models::KEY_SERVICE, None);
        changes.insert(models::EMBEDDING_KEY_SERVICE, None);
        self.finish_with_lock(changes, None, None, None).await?;
        tracing::info!(
            user = actor.user_id(),
            "removed all values of the configuration"
        );
        Ok(())
    }

    /// The name for the file and its safe content, or the problem.
    fn check_logo(&self, sent: NewLogo) -> Result<Result<(String, Vec<u8>), Text>, Error> {
        let NewLogo { name, content } = sent;
        let pixels = self.settings().thumbnails.pixels;
        match self.processing().logo(&content, pixels, &Stop::new()) {
            Ok(Logo { kind, content }) => {
                Ok(logo::file_name(&name, kind).map(|name| (name, content)))
            }
            Err(ProcessingError::File(error)) => Ok(Err(match error {
                FileError::NoLogo => Text::NoLogo,
                FileError::LogoTooLarge { limit, .. } => Text::LogoTooLarge { pixels: limit },
                error => Text::UnusableLogo {
                    reason: error.to_string(),
                },
            })),
            Err(error) => Err(Error::Processing(error)),
        }
    }

    /// Comes to its end also when the client goes away.
    async fn finish_with_lock(
        &self,
        changes: Rows,
        new: Option<(String, Vec<u8>)>,
        place: Option<OwnedSemaphorePermit>,
        service: Option<remote::Pair>,
    ) -> Result<(), Error> {
        let imports = self.clone();
        let work = async move {
            let _place = place;
            imports.change_with_lock(changes, new, service).await
        };
        match tokio::spawn(work).await {
            Ok(result) => result,
            Err(error) => match error.try_into_panic() {
                Ok(panic) => std::panic::resume_unwind(panic),
                // The program ends, and this task with it.
                Err(_) => std::future::pending().await,
            },
        }
    }

    /// The files and the database cannot change in one step. The new file comes
    /// first, then the database names it, and then the old file goes. So the
    /// database never names a file that is not there, and a stop in between
    /// leaves at most one file that nobody uses. The lock of the media folder
    /// keeps a second change away until the end.
    async fn change_with_lock(
        &self,
        mut changes: Rows,
        new: Option<(String, Vec<u8>)>,
        service: Option<remote::Pair>,
    ) -> Result<(), Error> {
        // An empty mount point would hide the file later.
        if new.is_some() {
            self.archive().check_media(self.media()).await?;
        }
        let media = self.media().clone();
        let lock = blocking(move || media.lock(LOCK_LIMIT)).await?;
        let saved = self.archive().saved_configuration().await?;
        if let Some(pair) = service {
            pair.check(&saved)?;
        }
        if new.is_none() && !changes.contains_key(LOGO) {
            return self.archive().write_configuration(&changes).await;
        }
        let old = saved.text(LOGO).zip(saved.text(LOGO_FILE));
        let old = old.map(|(path, identity)| OwnLogo {
            path,
            identity: Identity::from_text(&identity),
        });
        let (lock, new) = blocking(move || {
            let new = new.map(|(name, content)| logo::store(&lock, &name, &content));
            new.transpose().map(|new| (lock, new))
        })
        .await?;
        let texts = new.as_ref().map(|new| (&*new.path, new.identity.as_str()));
        let (path, identity) = texts.unzip();
        for (name, text) in [(LOGO, path), (LOGO_FILE, identity)] {
            changes.insert(name, text.map(|text| Value::from(text).to_string()));
        }
        let result = self.archive().write_configuration(&changes).await;
        // After a lost connection, nobody knows whether the change is there.
        let current = match &result {
            Ok(()) => Ok(new.as_ref().map(|new| new.path.clone())),
            Err(_) => self.archive().appearance().await.map(|one| one.logo),
        };
        match current {
            Ok(current) => {
                let unused = [old, new].into_iter().flatten();
                let unused: Vec<_> = unused
                    .filter(|logo| Some(&logo.path) != current.as_ref())
                    .collect();
                let media = self.media().clone();
                blocking(move || {
                    for logo in &unused {
                        logo.delete(&media, &lock);
                    }
                })
                .await;
            }
            Err(_) => {
                let new = new.map(|new| new.path).unwrap_or_default();
                tracing::warn!("perhaps nobody uses the file {new} in the media folder");
            }
        }
        result
    }
}
