//! The process for templates has the text of a user, so none of its threads may keep a right
//! that the others have given up.

#![cfg(target_os = "linux")]

mod common;
#[path = "../../child/tests/common/threads.rs"]
mod threads;

#[test]
fn no_thread_keeps_more_rights_than_the_others() {
    let mut runner = common::runner();
    let name = runner.name("{{ created_year }}", &common::document(), false);
    name.unwrap();
    // The process waits for the next question, with the thread that has answered this one.
    assert_eq!(threads::check_threads_of_child_processes(), 2);
}
