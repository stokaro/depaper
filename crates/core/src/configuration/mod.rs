//! The application configuration: settings that an administrator saves in the
//! interface. A saved value wins over the environment. Without one, the
//! environment counts.
//!
//! There is one configuration, and it always exists. The table has a row for
//! each setting with a value.

mod effect;
mod fields;
mod logo;

use std::collections::BTreeMap;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, OnConflict, Query};
use depaper_processing::{Error as ProcessingError, FileError, Logo, Stop};
use depaper_storage::{Error as StorageError, Folder, LOCK_LIMIT, MediaLock};
use depaper_texts::Text;
use serde_json::Value;

use crate::import::blocking;
use crate::object::repeated;
use crate::{Action, Actor, Archive, Error, Imports, Kind, Problems, Right};
pub(crate) use effect::Saved;
pub use fields::{CONFIGURATION, Form};
use fields::{LOGO, New};

const TABLE: &str = "depaper_configuration";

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

fn right(action: Action) -> Right {
    Right::To(action, Kind::Configuration)
}

impl Archive {
    /// All settings with their values, in the order of the API. A secret is only
    /// a mask.
    pub async fn configuration(&self, actor: &Actor) -> Result<Vec<(&'static str, Value)>, Error> {
        actor.require(right(Action::View))?;
        let Saved(saved) = self.saved_configuration().await?;
        let shown = CONFIGURATION.map(|(name, form)| {
            let stored = saved.get(name);
            (name, stored.map_or(Value::Null, |text| form.shown(text)))
        });
        Ok(shown.into())
    }

    pub(crate) async fn saved_configuration(&self) -> Result<Saved, Error> {
        let mut connection = self.database().connection().await?;
        let stored = Query::select()
            .columns(["name", "value"].map(Alias::new))
            .from(Alias::new(TABLE))
            .take();
        let stored: Vec<(String, String)> = connection.fetch_all(&stored).await?;
        Ok(Saved(stored.into_iter().collect()))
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
        actor.require(right(Action::Change))?;
        let Saved(saved) = self.archive().saved_configuration().await?;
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
                Ok(New::Value(text)) => _ = changes.insert(name, Some(text)),
                Ok(New::Nothing) if saved.contains_key(name) => _ = changes.insert(name, None),
                Ok(New::Nothing | New::Unchanged) => {}
                Err(problem) => problems.add(name, problem),
            }
        }
        let new = match input.logo {
            Some(sent) => match self.check_logo(sent).await? {
                Ok(new) => Some(new),
                Err(problem) => {
                    problems.add(LOGO, problem);
                    None
                }
            },
            None => None,
        };
        if !problems.is_empty() {
            return Err(problems.into());
        }
        // Only the names. A value can be a secret.
        let mut names: Vec<_> = changes.keys().copied().collect();
        if new.is_some() || changes.contains_key(LOGO) {
            names.retain(|name| *name != LOGO);
            names.push(LOGO);
            self.finish_with_logo(changes, new).await?;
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
        self.finish_with_logo(all.into(), None).await?;
        tracing::info!(
            user = actor.user_id(),
            "removed all values of the configuration"
        );
        Ok(())
    }

    /// The name for the file and its safe content, or the problem.
    async fn check_logo(&self, sent: NewLogo) -> Result<Result<(String, Vec<u8>), Text>, Error> {
        let imports = self.clone();
        let NewLogo { name, content } = sent;
        let pixels = self.settings().thumbnails.pixels;
        let work = move || imports.processing().logo(&content, pixels, &Stop::new());
        match self.with_files(work).await {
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
    async fn finish_with_logo(
        &self,
        changes: Rows,
        new: Option<(String, Vec<u8>)>,
    ) -> Result<(), Error> {
        let imports = self.clone();
        let work = async move { imports.change_with_logo(changes, new).await };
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
    async fn change_with_logo(
        &self,
        mut changes: Rows,
        new: Option<(String, Vec<u8>)>,
    ) -> Result<(), Error> {
        // An empty mount point would hide the file later.
        if new.is_some() {
            self.archive().check_media(self.media()).await?;
        }
        let media = self.media().clone();
        let lock = blocking(move || media.lock(LOCK_LIMIT)).await?;
        let old = self.logo_path().await?;
        let (lock, new) = blocking(move || {
            let new = new.map(|(name, content)| logo::store(&lock, &name, &content));
            new.transpose().map(|new| (lock, new))
        })
        .await?;
        let text = new
            .as_ref()
            .map(|path| Value::from(path.as_str()).to_string());
        changes.insert(LOGO, text);
        let result = self.archive().write_configuration(&changes).await;
        // After a lost connection, nobody knows whether the change is there.
        let current = match &result {
            Ok(()) => Ok(new.clone()),
            Err(_) => self.logo_path().await,
        };
        match current {
            Ok(current) => {
                let unused = [old, new].into_iter().flatten();
                let unused: Vec<_> = unused
                    .filter(|path| Some(path) != current.as_ref())
                    .collect();
                blocking(move || remove(&lock, &unused)).await;
            }
            Err(_) => {
                let new = new.unwrap_or_default();
                tracing::warn!("perhaps nobody uses the file {new} in the media folder");
            }
        }
        result
    }

    async fn logo_path(&self) -> Result<Option<String>, Error> {
        Ok(self.archive().appearance().await?.logo)
    }
}

/// A file that stays is no reason to refuse a change that is saved.
fn remove(lock: &MediaLock, paths: &[String]) {
    for path in paths {
        let Some(name) = logo::name_of(path) else {
            continue;
        };
        match lock.delete(Folder::Logo, name) {
            Ok(()) | Err(StorageError::Missing { .. }) => {}
            Err(error) => tracing::warn!("cannot delete an old logo: {}", crate::escaped(error)),
        }
    }
}
