//! Runs the suite against the server that plays the recorded answers back.

use std::time::Duration;

use depaper_comparison::check::Results;
use depaper_comparison::replay::{Mistake, Replay};
use depaper_comparison::run::{Patience, Server};
use depaper_comparison::{Case, Suite};

/// The server that plays answers back has no tasks, so it is never slow.
pub const LONGEST_WAIT: Duration = Duration::from_secs(2);

/// Runs some cases. `mistake` changes the answers, as a mistake in Depaper
/// would.
pub fn run(
    suite: &Suite,
    mistake: impl Mistake + 'static,
    wanted: impl Fn(&Case) -> bool,
) -> Results {
    let address = Replay::start(Suite::read().unwrap(), 0, Box::new(mistake)).unwrap();
    let mut server = Server::of_recordings(suite, &address).unwrap();
    server.patience = Patience::new(LONGEST_WAIT);
    let mut results = Results::default();
    results.add_cases(suite, &mut server, true, wanted).unwrap();
    results
}
