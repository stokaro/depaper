//! Tries new titles of actions before they are saved. The process for templates says what is
//! wrong with one of them.

use depaper_file_names as file_names;
use depaper_texts::Text;

use crate::{Actor, Archive, Error};

/// The field of the API.
pub(super) const FIELD: &str = "assign_title";

/// The titles with a mistake, by the number that the caller gave them.
pub(super) async fn wrong(
    archive: &Archive,
    actor: &Actor,
    titles: Vec<(usize, String)>,
) -> Result<Vec<(usize, Text)>, Error> {
    if titles.is_empty() {
        return Ok(Vec::new());
    }
    let place = archive.templates().place(actor).await?;
    let checked = place.run(move |runner| {
        let titles = titles.into_iter();
        let checked = titles.map(|(number, title)| (number, runner.check_text(&title)));
        checked.collect::<Vec<_>>()
    });
    let mut wrong = Vec::new();
    for (number, checked) in checked.await {
        match checked {
            Ok(()) => {}
            // This says nothing about the title.
            Err(error @ file_names::Error::Process(_)) => {
                return Err(Error::TemplateProcess(error));
            }
            Err(error) => {
                let reason = error.to_string();
                wrong.push((number, Text::WrongTemplate { reason }));
            }
        }
    }
    Ok(wrong)
}
