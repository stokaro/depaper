//! The process for expressions has the text of a user, so none of its threads may keep a
//! right that the others have given up.

#![cfg(target_os = "linux")]

#[path = "../../child/tests/common/threads.rs"]
mod threads;

use std::time::Duration;

use depaper_matching::{Algorithm, Answer, Limit, Rule, Rules, Runner, Stop};

#[test]
fn no_thread_keeps_more_rights_than_the_others() {
    let search = std::thread::spawn(|| {
        let slow = Rule {
            algorithm: Algorithm::Expression,
            pattern: r"((a+)+)\2$".into(),
            ignores_case: true,
        };
        let own = env!("CARGO_BIN_EXE_depaper-matching").into();
        let runner = Runner::new(own, Limit::new(Duration::from_secs(1)), Stop::new());
        Rules::new([slow]).search(&("a".repeat(60) + "!"), &runner)
    });
    let mut most = 0;
    while !search.is_finished() {
        most = most.max(threads::check_threads_of_child_processes());
        std::thread::sleep(Duration::from_millis(1));
    }
    let (answers, error) = search.join().unwrap();
    assert!(error.is_none(), "{error:?}");
    assert_eq!(answers, [Answer::TooLong]);
    assert!(most > 1, "the process never had a second thread");
}
