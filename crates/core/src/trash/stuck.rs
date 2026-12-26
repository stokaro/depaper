//! Notes that a server cannot end for now, for example because nobody may delete a file.
//!
//! The server looks for notes every half minute, and each try writes the reason into the
//! log. So the tries for the same note become rare.

use std::collections::HashMap;
use std::time::Duration;

use tokio::time::Instant;

/// The pause after the first try. Each one after it is twice as long.
const FIRST_PAUSE: Duration = Duration::from_mins(1);
const LONGEST_PAUSE: Duration = Duration::from_hours(1);

/// What a server remembers between two looks.
#[derive(Debug, Default)]
pub(crate) struct Stuck {
    notes: HashMap<i64, Try>,
    /// What was wrong at the last look, apart from the single notes.
    trouble: Option<String>,
}

#[derive(Debug)]
struct Try {
    /// Another note about the same version begins from the start.
    note: String,
    pause: Duration,
    again: Instant,
}

impl Stuck {
    /// The versions whose turn it is. `open` has the notes that are there, and everything
    /// about others is forgotten.
    pub fn ready(&mut self, open: &[(i64, String)]) -> Vec<i64> {
        self.notes.retain(|version, last| {
            let is_same = |(other, note): &(i64, String)| other == version && *note == last.note;
            open.iter().any(is_same)
        });
        let versions = open.iter().map(|(version, _)| *version);
        let now = Instant::now();
        let is_ready = |version: &i64| self.notes.get(version).is_none_or(|last| last.again <= now);
        versions.filter(is_ready).collect()
    }

    /// Remembers the notes that are still there after a try.
    pub fn remember(&mut self, tried: &[i64], left: Vec<(i64, String)>) {
        for (version, note) in left {
            if !tried.contains(&version) {
                continue;
            }
            let last = self.notes.get(&version).filter(|last| last.note == note);
            let pause = last.map_or(FIRST_PAUSE, |last| LONGEST_PAUSE.min(2 * last.pause));
            let again = Instant::now() + pause;
            self.notes.insert(version, Try { note, pause, again });
        }
    }

    /// Whether the log has to say this about the look as a whole.
    pub fn is_news(&mut self, trouble: Option<String>) -> bool {
        let is_news = trouble.is_some() && trouble != self.trouble;
        self.trouble = trouble;
        is_news
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn the_tries_for_one_note_become_rare() {
        let mut stuck = Stuck::default();
        let mut tries = 0;
        let open = || vec![(7, "a file".to_owned())];
        // A day with a look every half minute.
        for _ in 0..2880 {
            let ready = stuck.ready(&open());
            tries += ready.len();
            stuck.remember(&ready, open());
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
        assert!((24..35).contains(&tries), "{tries}");

        // Another note about the same version is new, and so is another version.
        assert_eq!(stuck.ready(&open()), [0; 0]);
        let others = [(7, "another file".to_owned()), (8, "a file".to_owned())];
        assert_eq!(stuck.ready(&others), [7, 8]);
        // The first one has come to its end meanwhile.
        assert_eq!(stuck.ready(&open()), [7]);
    }

    #[test]
    fn the_same_trouble_is_said_once() {
        let mut stuck = Stuck::default();
        let said = [
            "the disk is gone",
            "the disk is gone",
            "",
            "the disk is gone",
            "no lock",
        ];
        let said = said.map(|text| Some(text.to_owned()).filter(|text| !text.is_empty()));
        assert_eq!(
            said.map(|text| stuck.is_news(text)),
            [true, false, false, true, true]
        );
    }
}
