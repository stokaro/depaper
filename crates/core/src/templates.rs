//! The templates of users for the names of files, tried in a process of their
//! own. The names of stored files need none of the places here.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use depaper_file_names::{self as file_names, Refusal, Runner, modern};
use depaper_texts::Text;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::import::{PlacesById, blocking};
use crate::{Actor, Archive, Error, Problems};

/// How many templates one user can test at the same time.
const OF_USER: usize = 1;

/// How many templates all users together can test at the same time. An import
/// never waits for them.
const OF_ALL: usize = 2;

/// What the clones of an archive share about this. Without `Imports`, nobody
/// knows the program.
#[derive(Clone, Default)]
pub(crate) struct Templates(Arc<OnceLock<Shared>>);

struct Shared {
    program: PathBuf,
    of_user: PlacesById,
    of_all: Arc<Semaphore>,
}

/// A user with more requests waits for their first one, because a bad template
/// takes time, and all of them together have a few places.
pub(crate) struct Place {
    program: PathBuf,
    _own: Option<OwnedSemaphorePermit>,
    _of_all: Option<OwnedSemaphorePermit>,
}

impl Templates {
    /// `program` starts itself as the child process.
    pub(crate) fn tell(&self, program: PathBuf) {
        // Each archive has one program.
        let _ = self.0.set(Shared {
            program,
            of_user: PlacesById::new(OF_USER),
            of_all: Arc::new(Semaphore::new(OF_ALL)),
        });
    }

    pub(crate) async fn place(&self, actor: &Actor) -> Result<Place, Error> {
        let shared = self.0.get().ok_or(Error::NoTemplates)?;
        let own = shared.of_user.enter_as(actor).await;
        // Nobody closes it.
        let of_all = Arc::clone(&shared.of_all).acquire_owned().await.ok();
        Ok(Place {
            program: shared.program.clone(),
            _own: own,
            _of_all: of_all,
        })
    }
}

impl std::fmt::Debug for Templates {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let program = self.0.get().map(|shared| &shared.program);
        formatter.debug_tuple("Templates").field(&program).finish()
    }
}

impl Place {
    /// The client can be gone before the end. The work still keeps its place.
    pub(crate) async fn run<T: Send + 'static>(
        self,
        work: impl FnOnce(&mut Runner) -> T + Send + 'static,
    ) -> T {
        blocking(move || {
            // A closure takes only the fields that it names.
            let place = self;
            work(&mut Runner::new(place.program.clone()))
        })
        .await
    }
}

impl Archive {
    /// The template in the current style. If it has a mistake or leads out of the
    /// folder, that is a problem of `path`. Like v3.6.3, this accepts a template
    /// that gives no name to some documents: they keep their default names.
    pub(crate) async fn tried_template(
        &self,
        actor: &Actor,
        template: &str,
    ) -> Result<String, Error> {
        let template = modern(template).into_owned();
        let place = self.templates().place(actor).await?;
        let (tried, template) = place
            .run(move |runner| (runner.try_out(&template), template))
            .await;
        let problem = match tried {
            Ok(()) | Err(file_names::Error::Name(Refusal::Empty | Refusal::Long)) => {
                return Ok(template);
            }
            // This says nothing about the template.
            Err(error @ file_names::Error::Process(_)) => {
                return Err(Error::TemplateProcess(error));
            }
            Err(file_names::Error::Name(Refusal::Outside)) => Text::TemplateOutside,
            Err(error) => Text::WrongTemplate {
                reason: error.to_string(),
            },
        };
        Err(Problems::one("path", problem).into())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use tokio::time::timeout;

    use super::*;

    #[tokio::test(flavor = "multi_thread")]
    async fn work_keeps_its_place_after_the_client_is_gone() {
        let templates = Templates::default();
        templates.tell("never started".into());
        let free = || templates.0.get().unwrap().of_all.available_permits();
        let place = templates.place(&Actor::system()).await.unwrap();
        assert_eq!(free(), OF_ALL - 1);

        let (started, has_started) = mpsc::channel();
        let (end, may_end) = mpsc::channel::<()>();
        let work = tokio::spawn(place.run(move |_| {
            started.send(()).unwrap();
            may_end.recv().unwrap();
        }));
        tokio::task::spawn_blocking(move || has_started.recv().unwrap())
            .await
            .unwrap();
        work.abort();
        assert!(work.await.unwrap_err().is_cancelled());
        assert_eq!(free(), OF_ALL - 1);

        end.send(()).unwrap();
        let all = timeout(Duration::from_secs(60), async {
            while free() < OF_ALL {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        });
        all.await.unwrap();
    }
}
