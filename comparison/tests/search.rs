//! The rules of `docs/decisions/search-engine.md`, tried on the recorded
//! answers. Two servers with the same documents give two sets of answers, so
//! a changed copy of the recording takes the place of the second server.

use depaper_comparison::check::Results;
use depaper_comparison::corpus::Answers;
use depaper_comparison::{Suite, report};

const QUERY: &str = "query=payment";

/// Compares the recorded answers with a copy that `change` changed.
fn compare(change: impl Fn(&mut Answers)) -> (Results, Vec<String>) {
    let suite = Suite::read().unwrap();
    let mut answers = suite.corpus.recorded(&suite.corpus_file()).unwrap();
    change(&mut answers);
    let mut results = Results::default();
    results.add_search(&suite, Ok(answers)).unwrap();
    let failures = results.failures().flat_map(|(variant, problems)| {
        problems
            .iter()
            .map(|problem| format!("{}: {problem}", variant.case))
    });
    let failures = failures.collect();
    (results, failures)
}

/// Changes the answer to one query.
fn edit(ask: &str, change: impl Fn(&str) -> String) -> impl Fn(&mut Answers) {
    move |answers| {
        let answer = answers.get_mut(ask).unwrap();
        *answer = change(answer);
    }
}

/// Puts the first two documents in the other order.
fn swap(answer: &str, between: char) -> String {
    let (one, rest) = answer.split_once(between).unwrap();
    let (two, rest) = rest.split_once(' ').unwrap();
    format!("{two}{between}{one} {rest}")
}

#[test]
fn equal_answers_have_no_difference() {
    let (results, failures) = compare(|_| {});
    assert_eq!(failures, [""; 0]);
    let suite = Suite::read().unwrap();
    let report = report::write(&suite, &results, "The test server");
    for rule in ["same documents", "same order of a field", "the first ten"] {
        assert!(report.contains(&format!("| {rule} | ")), "{report}");
    }
}

#[test]
fn a_missing_document_fails() {
    let (_, failures) = compare(edit(QUERY, |answer| {
        answer.rsplit_once(' ').unwrap().0.into()
    }));
    assert_eq!(failures.len(), 1, "{failures:#?}");
    assert!(failures[0].starts_with("corpus/same documents: query=payment: "));
}

#[test]
fn two_documents_with_an_equal_score_can_change_places() {
    // The files of these two documents have the same text.
    let twins = |answers: &mut Answers| {
        let answer = answers.get_mut("query=narwhal").unwrap();
        assert_eq!(answer, "twin-1=twin-2");
        *answer = "twin-2=twin-1".into();
    };
    assert_eq!(compare(twins).1, [""; 0]);
    // The other server can also give them two scores that are nearly equal.
    let nearly = edit("query=narwhal", |_| "twin-2 twin-1".into());
    assert_eq!(compare(nearly).1, [""; 0]);
}

#[test]
fn the_order_of_a_field_is_strict_except_among_equal_values() {
    let by_date = "query=payment&ordering=created";
    let (_, failures) = compare(edit(by_date, |answer| swap(answer, ' ')));
    assert_eq!(failures.len(), 1, "{failures:#?}");
    assert!(
        failures[0].starts_with("corpus/same order of a field: query=payment&ordering=created")
    );

    // The first two documents have no note.
    let by_notes = "query=house&ordering=num_notes";
    assert_eq!(
        compare(edit(by_notes, |answer| swap(answer, ' '))).1,
        [""; 0]
    );
}

#[test]
fn most_queries_must_agree_on_the_first_documents() {
    let reverse = |answer: &str| answer.split(' ').rev().collect::<Vec<_>>().join(" ");
    let (_, failures) = compare(edit(QUERY, reverse));
    assert_eq!(failures, [""; 0], "one query of a hundred can be different");

    let suite = Suite::read().unwrap();
    let (_, failures) = compare(|answers| {
        for ask in suite.corpus.queries().order.iter().take(20) {
            let answer = answers.get_mut(ask).unwrap();
            *answer = reverse(answer);
        }
    });
    let names: Vec<_> = failures
        .iter()
        .map(|failure| failure.split(':').next().unwrap())
        .collect();
    assert_eq!(names, ["corpus/the first result", "corpus/the first ten"]);
    assert!(failures[1].contains(QUERY), "{}", failures[1]);
}

#[test]
fn a_clear_case_has_only_one_right_order() {
    let (_, failures) = compare(edit("query=zebra", |answer| {
        swap(&format!("{answer} "), ' ')
    }));
    assert_eq!(failures.len(), 1, "{failures:#?}");
    assert!(failures[0].starts_with("corpus/clear order: query=zebra"));
    let (_, failures) = compare(edit("query=zebra", |_| "zebra-text=zebra-title".into()));
    assert_eq!(failures.len(), 1, "an equal score is not clear");
}

#[test]
fn the_dates_of_the_documents_decide() {
    let (_, failures) = compare(edit("query=created:2005-03", |_| String::new()));
    assert!(failures[0].starts_with("corpus/right dates: query=created:2005-03"));
}

#[test]
fn a_server_without_a_search_fails_with_the_reason() {
    let suite = Suite::read().unwrap();
    let mut results = Results::default();
    results
        .add_search(&suite, Err("it has no search".into()))
        .unwrap();
    let passed = results.checked.values().filter(|checked| checked.passed());
    assert_eq!(passed.count(), 0);
    let mut failures = results.failures();
    assert!(failures.all(|(_, problems)| problems[0].to_string().contains("no search")));
}
