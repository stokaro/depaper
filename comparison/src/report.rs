//! Writes the report: how much of the API description has a case, and how much
//! of it Depaper passes.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use crate::Suite;
use crate::case::Step;
use crate::check::{Results, State};
use crate::operations::Operation;

/// The operation of a step, with the query parameters of the request.
pub struct Use {
    operation: Operation,
    parameters: BTreeSet<String>,
}

impl Use {
    pub fn new(step: &Step, operation: Operation) -> Self {
        Self::of(step.request.as_deref().unwrap_or_default(), operation)
    }

    pub fn of(address: &str, operation: Operation) -> Self {
        let query = address.split_once('?').map_or("", |(_, query)| query);
        let names = query.split('&').filter_map(|pair| pair.split('=').next());
        let parameters = names
            .filter(|name| !name.is_empty())
            .map(String::from)
            .collect();
        Self {
            operation,
            parameters,
        }
    }
}

#[derive(Default)]
struct Row {
    cases: usize,
    passed: usize,
    parameters: BTreeSet<String>,
    passed_parameters: BTreeSet<String>,
}

#[expect(clippy::cast_precision_loss, reason = "the numbers are small")]
fn share(part: usize, all: usize) -> String {
    format!(
        "{part} of {all} ({:.1}%)",
        100.0 * part as f64 / all.max(1) as f64
    )
}

/// The report as Markdown, for people and for the summary of a CI run.
pub fn write(suite: &Suite, results: &Results, server: &str) -> String {
    let mut rows: BTreeMap<Operation, Row> = BTreeMap::new();
    let mut other: BTreeMap<Operation, Row> = BTreeMap::new();
    let mut parameters = 0;
    for (operation, details) in suite.description.all() {
        parameters += details.query.len();
        rows.insert(operation, Row::default());
    }
    let mut deliberate: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    for (variant, checked) in &results.checked {
        let mut seen = BTreeSet::new();
        for used in &checked.used {
            let row = match rows.get_mut(&used.operation) {
                Some(row) => row,
                None => other.entry(used.operation.clone()).or_default(),
            };
            let first = usize::from(seen.insert(&used.operation));
            row.cases += first;
            row.parameters.extend(used.parameters.iter().cloned());
            if checked.passed() {
                row.passed += first;
                row.passed_parameters
                    .extend(used.parameters.iter().cloned());
            }
        }
        if let State::Passed(positions) = &checked.state {
            for position in positions {
                deliberate
                    .entry(*position)
                    .or_default()
                    .insert(variant.case.clone());
            }
        }
    }

    let known = |count: fn(&Row) -> &BTreeSet<String>| -> usize {
        let described = suite.description.all().map(|(operation, details)| {
            let used = count(&rows[&operation]);
            details
                .query
                .keys()
                .filter(|name| used.contains(*name))
                .count()
        });
        described.sum()
    };
    let passed = results
        .checked
        .values()
        .filter(|checked| checked.passed())
        .count();
    let mut text = format!("# {server} compared with paperless-ngx v3.6.3\n\n");
    let mut line =
        |text_of_line: String| writeln!(text, "{text_of_line}").expect("a text takes all writes");
    line("| Part of the API description | With a case | With a passing case |".into());
    line("| --- | --- | --- |".into());
    let with_case = rows.values().filter(|row| row.cases > 0).count();
    let with_pass = rows.values().filter(|row| row.passed > 0).count();
    line(format!(
        "| Operations | {} | {} |",
        share(with_case, rows.len()),
        share(with_pass, rows.len())
    ));
    line(format!(
        "| Query parameters | {} | {} |",
        share(known(|row| &row.parameters), parameters),
        share(known(|row| &row.passed_parameters), parameters)
    ));
    line(format!(
        "\nPassing cases, one for each user and version: {}.\n",
        share(passed, results.checked.len())
    ));

    line("## Deliberate differences\n".into());
    let entries: Vec<_> = suite.deliberate.entries().collect();
    if entries.is_empty() {
        line("None.".into());
    }
    for (position, entry) in entries.iter().enumerate() {
        let cases = deliberate.get(&position).map_or(0, BTreeSet::len);
        line(format!(
            "- `{}` in `{}`, #{}: {} Found in {cases} cases.",
            entry.field, entry.case, entry.issue, entry.reason
        ));
    }

    if !results.search.is_empty() {
        line("\n## Search\n".into());
        line("| Rule | Queries that follow it |\n| --- | --- |".into());
        for (rule, (right, all)) in &results.search {
            line(format!("| {rule} | {} |", share(*right, *all)));
        }
    }

    for (title, rows) in [
        ("Operations", &rows),
        ("Outside of the API description", &other),
    ] {
        line(format!("\n<details><summary>{title}</summary>\n"));
        line("| Operation | Cases | Passing |\n| --- | --- | --- |".into());
        for (operation, row) in rows {
            line(format!(
                "| `{operation}` | {} | {} |",
                row.cases, row.passed
            ));
        }
        line("\n</details>".into());
    }
    text
}
