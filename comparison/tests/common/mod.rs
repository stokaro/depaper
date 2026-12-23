//! Runs the suite against the server that plays the recorded answers back.

use depaper_comparison::check::Results;
use depaper_comparison::replay::{Mistake, Replay};
use depaper_comparison::run::Server;
use depaper_comparison::{Case, Suite};

/// Runs some cases. `mistake` changes the answers, as a mistake in Depaper
/// would.
pub fn run(
    suite: &Suite,
    mistake: impl Mistake + 'static,
    wanted: impl Fn(&Case) -> bool,
) -> Results {
    let address = Replay::start(Suite::read().unwrap(), 0, Box::new(mistake)).unwrap();
    let mut server = Server::of_recordings(suite, &address).unwrap();
    let mut results = Results::default();
    results.add_cases(suite, &mut server, true, wanted).unwrap();
    results
}
