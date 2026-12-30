//! The suite must find each difference and must not find one that is not
//! there. A server that plays the recorded answers back takes the place of
//! Depaper here, so these tests need neither Docker nor a database.

mod common;

use depaper_comparison::check::{Changes, List, PassedBefore, Results};
use depaper_comparison::compare::DeliberateList;
use depaper_comparison::replay::{NoMistake, Rename};
use depaper_comparison::{Case, Suite, report};

#[test]
fn the_suite_reads_the_checkout_under_test() {
    let directory = Suite::read().unwrap().directory;
    assert_eq!(
        directory.canonicalize().unwrap(),
        std::env::current_dir().unwrap().canonicalize().unwrap()
    );
}

/// Runs the cases of a file. `rename` changes the name of a field.
fn run(suite: &Suite, start: &str, rename: Option<(&str, &str)>) -> Results {
    let wanted = |case: &Case| case.id.starts_with(start);
    match rename {
        Some((from, to)) => {
            let (from, to) = (from.into(), to.into());
            common::run(suite, Rename { from, to }, wanted)
        }
        None => common::run(suite, NoMistake, wanted),
    }
}

fn problems(results: &Results) -> Vec<String> {
    let problems = results.failures().flat_map(|(variant, problems)| {
        problems
            .iter()
            .map(move |problem| format!("{variant}: {problem}"))
    });
    problems.collect()
}

#[test]
fn equal_answers_have_no_difference_and_the_report_counts_all_operations() {
    let suite = Suite::read().unwrap();
    let results = run(&suite, "", None);
    assert_eq!(problems(&results), [""; 0]);

    let report = report::write(&suite, &results, "The test server");
    let operations = suite.description.all().count();
    assert!(operations > 170);
    let rows = report
        .split("<details>")
        .find(|part| part.contains("<summary>Operations</summary>"));
    let rows = rows.unwrap().lines().filter(|line| line.starts_with("| `"));
    assert_eq!(rows.count(), operations);
    // An operation without a case is in the report, and it counts.
    assert!(report.contains("| `GET /api/remote_version/` | 0 | 0 |"));
    assert!(report.contains(&format!("of {operations} (")));
}

#[test]
fn a_wrong_field_name_is_reported_with_its_operation() {
    let suite = Suite::read().unwrap();
    let results = run(&suite, "tags/list", Some(("text_color", "textColor")));
    let problems = problems(&results);
    let expected = "GET /api/tags/: the field body.results[0].text_color is \"#000000\" in the reference and nothing here";
    assert!(
        problems.iter().any(|problem| problem.contains(expected)),
        "{problems:#?}"
    );
    let expected =
        "GET /api/tags/: the field body.results[0].textColor is nothing in the reference";
    assert!(problems.iter().any(|problem| problem.contains(expected)));
}

#[test]
fn a_deliberate_difference_passes_and_is_in_the_report() {
    let list = "
        - {case: tags/tree, field: body.is_inbox_tag, reference: false, issue: 17, reason: The test needs one.}
        - {case: tags/tree, field: body.**.is_inbox_tag, reference: false, issue: 17, reason: The test needs one.}
        - {case: tags/tree, field: body.**.inbox, depaper: false, issue: 17, reason: The test needs one.}
        - {case: tags/tree, field: body.**.inbox, depaper: true, issue: 17, reason: No answer has this.}";
    let mut suite = Suite::read().unwrap();
    let rename = Some(("is_inbox_tag", "inbox"));
    let failing = |results: &Results| {
        let mut failures = results.failures();
        failures.any(|(variant, _)| variant.case == "tags/tree")
    };
    assert!(failing(&run(&suite, "tags/tree", rename)));

    suite.deliberate = DeliberateList::read(list).unwrap();
    let results = run(&suite, "tags/tree", rename);
    assert!(!failing(&results));
    let report = report::write(&suite, &results, "The test server");
    let entry = "- `body.is_inbox_tag` in `tags/tree`, #17: The test needs one. Found in 1 cases.";
    assert!(report.contains(entry), "{report}");

    let unused = |ran: bool| {
        let entries = results.unused(&suite, |_| ran);
        entries.iter().map(ToString::to_string).collect::<Vec<_>>()
    };
    let last = "tags/tree: the field body.**.inbox is nothing in the reference and true here (#17)";
    assert_eq!(unused(true), [last]);
    assert_eq!(unused(false), [""; 0]);
}

/// An entry can be right in a case that fails for another reason.
#[test]
fn a_failing_case_needs_its_entries_too() {
    let list = "
        - {case: tags/tree, field: body.is_inbox_tag, reference: false, issue: 17, reason: The test needs one.}";
    let mut suite = Suite::read().unwrap();
    suite.deliberate = DeliberateList::read(list).unwrap();
    let results = run(&suite, "tags/tree", Some(("is_inbox_tag", "inbox")));
    assert!(results.failures().count() > 0);
    assert!(results.unused(&suite, |_| true).is_empty());
}

#[test]
fn a_case_that_passed_before_must_still_pass() {
    let suite = Suite::read().unwrap();
    let list = "# a comment\ntags/list (admin, v10)\nusers/other file (admin, v10)\n";
    let before = PassedBefore::parse(List::New, list);
    let ran = |line: &str| line.starts_with("tags/list");

    let changes = before.compare(&run(&suite, "tags/list", None), ran);
    assert_eq!(changes.lost, [""; 0]);
    // The others are new. Somebody must add them to the list, or a later
    // mistake would not be seen.
    assert!(changes.won.contains(&"tags/list (viewer, v10)".into()));

    let wrong = run(&suite, "tags/list", Some(("text_color", "textColor")));
    let changes = before.compare(&wrong, ran);
    assert_eq!(changes.lost, ["tags/list (admin, v10)"]);
}

#[test]
fn a_case_that_passes_must_also_pass_after_a_takeover() {
    let suite = Suite::read().unwrap();
    let new = PassedBefore::parse(List::New, "tags/list (admin, v10)\n");
    let taken_over = PassedBefore::parse(List::TakenOver, "tags/list (viewer, v10)\n");
    let wrong = run(&suite, "tags/list", Some(("text_color", "textColor")));
    let changes = taken_over.and(&new).compare(&wrong, |_| true);
    assert_eq!(
        changes.lost,
        ["tags/list (admin, v10)", "tags/list (viewer, v10)"]
    );
}

#[test]
fn accepting_the_new_cases_does_not_remove_the_ones_that_fail() {
    let mut list =
        PassedBefore::parse(List::New, "tags/list (admin, v10)\ntags/tree (admin, v9)\n");
    let changes = Changes {
        lost: vec!["tags/list (admin, v10)".into()],
        won: vec!["tags/list (viewer, v10)".into()],
    };
    list.accept(&changes);
    let lines = |list: &PassedBefore| -> Vec<String> {
        let text = list.text();
        let lines = text.lines().filter(|line| !line.starts_with('#'));
        lines.map(String::from).collect()
    };
    let three = [
        "tags/list (admin, v10)",
        "tags/list (viewer, v10)",
        "tags/tree (admin, v9)",
    ];
    assert_eq!(lines(&list), three);

    // Only a complete name removes something.
    for wrong in ["tags/", "tags/li", "tags/list (admin"] {
        let error = list.remove(wrong).unwrap_err().to_string();
        assert!(error.contains(wrong), "{error}");
    }
    assert_eq!(lines(&list), three);
    list.remove("tags/tree (admin, v9)").unwrap();
    assert_eq!(lines(&list), three[..2]);
    list.remove("tags/list").unwrap();
    assert_eq!(lines(&list), [""; 0]);
}
