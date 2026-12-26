//! Limits for the time of a part of the run.
//!
//! A request and the wait for an import have limits of their own. These are for
//! everything else, so that a job in CI says where it hangs, and not only that its
//! time is over.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

/// What the program began last.
static STEP: Mutex<String> = Mutex::new(String::new());

/// Notes what begins now, for the message about a part that hangs.
pub(crate) fn step(name: &str) {
    name.clone_into(&mut STEP.lock().unwrap_or_else(PoisonError::into_inner));
}

/// How many requests in a row may wait in vain. One can be the fault of its case. After
/// more of them the server hangs, and each other request would wait as long.
const MOST_SILENT: u32 = 3;

/// The last requests that got no answer in time.
static SILENT: AtomicU32 = AtomicU32::new(0);

/// Notes how a request ended.
pub(crate) fn answered(is_in_time: bool) {
    if is_too_silent(&SILENT, is_in_time) {
        end(&format!(
            "{MOST_SILENT} requests in a row got no answer, so the run ends here"
        ));
    }
}

fn is_too_silent(silent: &AtomicU32, is_in_time: bool) -> bool {
    if is_in_time {
        silent.store(0, Ordering::Relaxed);
        return false;
    }
    silent.fetch_add(1, Ordering::Relaxed) + 1 >= MOST_SILENT
}

/// Does the work, and ends the program if it takes longer than this.
pub(crate) fn within<T>(longest: Duration, what: &str, work: impl FnOnce() -> T) -> T {
    within_or(longest, what, work, |message| end(message))
}

fn end(message: &str) -> ! {
    let step = STEP.lock().unwrap_or_else(PoisonError::into_inner);
    let step = Some(&**step).filter(|step| !step.is_empty());
    eprintln!("{message}; the last step was {}", step.unwrap_or("none"));
    crate::depaper::end_servers();
    std::process::exit(1);
}

/// Nobody can stop a thread, so `give_up` has to end the program.
fn within_or<T>(
    longest: Duration,
    what: &str,
    work: impl FnOnce() -> T,
    give_up: impl FnOnce(&str) + Send + 'static,
) -> T {
    let (is_working, end) = channel::<()>();
    let message = format!(
        "{what} needs more than {} seconds, so the run ends here",
        longest.as_secs()
    );
    thread::spawn(move || {
        if end.recv_timeout(longest) == Err(RecvTimeoutError::Timeout) {
            give_up(&message);
        }
    });
    let result = work();
    drop(is_working);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_that_hangs_ends_the_run_with_its_name() {
        let (told, ends) = channel();
        let tell = told.clone();
        // It hangs until somebody gives it up.
        let work = || ends.recv().unwrap();
        let longest = Duration::from_millis(20);
        let message = within_or(longest, "the case tags/list", work, move |message| {
            tell.send(message.to_owned()).unwrap();
        });
        assert_eq!(
            message,
            "the case tags/list needs more than 0 seconds, so the run ends here"
        );

        let (told, never) = channel();
        let quick = within_or(
            Duration::from_millis(50),
            "",
            || 5,
            move |_| {
                told.send(()).unwrap();
            },
        );
        assert_eq!(quick, 5);
        assert!(never.recv().is_err());
    }

    #[test]
    fn a_server_that_gives_no_answer_ends_the_run() {
        let silent = AtomicU32::new(0);
        let ends = [false, false, true, false, false, false]
            .map(|is_in_time| is_too_silent(&silent, is_in_time));
        assert_eq!(ends, [false, false, false, false, false, true]);
    }
}
