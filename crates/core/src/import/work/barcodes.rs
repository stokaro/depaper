//! Apply barcode rules to scans as they enter the archive.

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::time::Instant;

use depaper_matching::{Limit, Runner};
use depaper_processing::{BarcodeRules, PageCode, Stop};
use depaper_tasks::Running;
use serde::de::{Deserializer, MapAccess, Visitor};

use super::{
    Actor, End, ImportStep, Imports, NumberProblem, blocking, failed, made, number_refused,
    problem_of_number,
};
use crate::ImportValues;

/// Only the first matching prefix counts, even when there is no number after it.
fn number(labels: &[PageCode], prefix: &str) -> Option<Result<i64, String>> {
    let tail = labels
        .iter()
        .find_map(|code| code.value.strip_prefix(prefix))?;
    let digits: String = tail.chars().filter(char::is_ascii_digit).collect();
    Some(digits.parse::<u32>().map(i64::from).map_err(|_| digits))
}

/// Return inclusive page ranges. No split and an empty result are different:
/// the latter leaves the original for a retry and fails the parent task.
fn parts(
    pages: u32,
    rules: &BarcodeRules,
    labels: &[PageCode],
    tags: &[(i32, String)],
) -> Option<Vec<(u32, u32)>> {
    if !rules.split {
        return None;
    }
    let mut breaks = BTreeMap::new();
    for code in labels {
        if code.value == rules.separator {
            breaks.entry(code.page).or_insert(rules.retain);
        }
        if rules.asn && code.value.starts_with(&rules.prefix) {
            breaks.insert(code.page, true);
        }
    }
    if rules.tags && rules.split_tags {
        for (page, _) in tags {
            breaks.insert(*page, true);
        }
    }
    let mut ranges = Vec::new();
    let mut first = 1;
    for (page, keep) in breaks {
        let Ok(page) = u32::try_from(page) else {
            continue;
        };
        if page < first || page > pages {
            continue;
        }
        if first < page {
            ranges.push((first, page - 1));
        }
        first = if keep { page } else { page + 1 };
    }
    if first <= pages {
        ranges.push((first, pages));
    }
    (ranges != [(1, pages)]).then_some(ranges)
}

/// Reading an object into a sorted map changes the priority of the rules.
struct Mapping;

impl<'de> Visitor<'de> for Mapping {
    type Value = Vec<(String, String)>;

    fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("a mapping of expressions to tag names")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Self::Value, A::Error> {
        let mut pairs = Vec::new();
        while let Some(pair) = entries.next_entry()? {
            pairs.push(pair);
        }
        Ok(pairs)
    }
}

fn tag_names(
    labels: &[PageCode],
    mapping: &str,
    runner: &Runner,
    stop: &Stop,
    limit: Limit,
) -> (Vec<(i32, String)>, bool) {
    let mut input = serde_json::Deserializer::from_str(mapping);
    let Ok(pairs) = input.deserialize_map(Mapping) else {
        tracing::warn!("cannot read the barcode tag mapping");
        return (Vec::new(), false);
    };
    let mut found = Vec::new();
    let mut complete = true;
    let start = Instant::now();
    for code in labels {
        for value in code.value.split(',').filter(|v| !v.is_empty()) {
            if stop.is_stopped() {
                return (found, false);
            }
            if start.elapsed() >= limit.for_all {
                tracing::warn!("the barcode tag rules took too long");
                return (found, false);
            }
            match runner.map_first(value, &pairs) {
                Ok(Some(name)) if !name.trim().is_empty() => found.push((code.page, name)),
                Ok(_) => {}
                Err(_) => {
                    complete = false;
                    tracing::warn!(page = code.page, "cannot apply the barcode tag mapping");
                }
            }
        }
    }
    (found, complete)
}

pub(super) struct Labels {
    pub incomplete: bool,
    pub tags: Vec<(i32, String)>,
    pub ranges: Option<Vec<(u32, u32)>>,
}

impl Imports {
    pub(super) async fn scan_labels(
        &self,
        labels: &[PageCode],
        rules: &BarcodeRules,
        pages: Option<u32>,
        stop: &Stop,
    ) -> Result<Labels, End> {
        let (tags, complete) = if rules.tags && !labels.is_empty() {
            let program = self.0.processing.own_program().to_owned();
            let limit = Limit::new(self.0.settings.expression_time);
            let stop = stop.clone();
            let labels = labels.to_vec();
            let mapping = rules.mapping.clone();
            blocking(move || {
                let runner = Runner::new(program, limit, stop.clone());
                tag_names(&labels, &mapping, &runner, &stop, limit)
            })
            .await
        } else {
            (Vec::new(), true)
        };
        if stop.is_stopped() {
            return Err(End::Stopped);
        }
        let incomplete = !complete && rules.split && rules.split_tags;
        let ranges = if incomplete {
            Some(Vec::new())
        } else {
            pages.and_then(|n| parts(n, rules, labels, &tags))
        };
        Ok(Labels {
            tags,
            ranges,
            incomplete,
        })
    }

    pub(super) async fn assign_number(
        &self,
        task: &Running,
        name: &str,
        labels: &[PageCode],
        prefix: &str,
        values: &mut ImportValues,
    ) -> Result<(), End> {
        let Some(result) = number(labels, prefix) else {
            return Ok(());
        };
        let number = match result {
            Ok(number) => number,
            Err(digits) if digits.is_empty() => {
                tracing::warn!("the archive serial number label has no digits");
                values.archive_serial_number = None;
                return Ok(());
            }
            Err(digits) => {
                return Err(failed(
                    name,
                    ImportStep::AsnValueOutOfRange,
                    format!("The archive serial number {digits} must be between 0 and 4294967295."),
                ));
            }
        };
        let problem = self
            .persist(task, name, || async {
                let mut connection = self.0.archive.database().connection().await?;
                let reader = Actor::for_messages(&mut connection, task.owner_id).await?;
                problem_of_number(&mut connection, &reader, number).await
            })
            .await?;
        values.archive_serial_number = match problem {
            Some(NumberProblem::Taken | NumberProblem::TakenInTrash) if made::from_pages(task) => {
                None
            }
            Some(reason) => return Err(number_refused(name, number, reason)),
            None => Some(number),
        };
        Ok(())
    }

    pub(super) async fn assign_tags(
        &self,
        task: &Running,
        name: &str,
        tags: Vec<(i32, String)>,
        values: &mut ImportValues,
    ) -> Result<(), End> {
        if tags.is_empty() {
            return Ok(());
        }
        let archive = &self.0.archive;
        let reader = self
            .persist(task, name, || async {
                let mut connection = archive.database().connection().await?;
                Actor::for_messages(&mut connection, task.owner_id).await
            })
            .await?;
        let mut seen = HashSet::new();
        for (page, tag) in tags {
            if !seen.insert(tag.clone()) {
                continue;
            }
            match archive.tag_from_scan(&reader, &tag).await {
                Ok(id) if !values.tags.contains(&id) => values.tags.push(id),
                Ok(_) => {}
                Err(_) => tracing::warn!(page, "cannot assign the tag from the barcode"),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(page: i32, text: &str) -> PageCode {
        PageCode {
            page,
            value: text.into(),
            format: "QRCode".into(),
        }
    }

    #[test]
    fn only_the_first_matching_number_counts() {
        let labels = [code(1, "asn12"), code(1, "ASN 30-1 a"), code(2, "ASN77")];
        assert_eq!(number(&labels, "ASN"), Some(Ok(301)));
        assert_eq!(number(&labels, "asn"), Some(Ok(12)));
        assert_eq!(number(&labels, "No."), None);
        let invalid = [code(1, "ASNxyz"), code(1, "ASN77")];
        assert_eq!(number(&invalid, "ASN"), Some(Err(String::new())));
        for digits in ["4294967296", "99000000000000000000000000000"] {
            let item = code(1, &format!("ASN{digits}"));
            assert_eq!(number(&[item], "ASN"), Some(Err(digits.into())));
        }
    }

    #[test]
    fn dropping_or_retaining_separators_never_emits_an_empty_range() {
        let mut rules = BarcodeRules {
            split: true,
            ..Default::default()
        };
        let single = [code(1, "PATCHT")];
        assert_eq!(parts(1, &rules, &single, &[]), Some(vec![]));
        let labels: Vec<_> = [2, 4, 5].into_iter().map(|p| code(p, "PATCHT")).collect();
        assert_eq!(
            parts(6, &rules, &labels, &[]),
            Some(vec![(1, 1), (3, 3), (6, 6)])
        );
        assert_eq!(parts(3, &rules, &[code(2, "patcht")], &[]), None);
        rules.retain = true;
        assert_eq!(parts(1, &rules, &single, &[]), None);
        let labels = [code(1, "PATCHT"), code(3, "PATCHT")];
        assert_eq!(parts(4, &rules, &labels, &[]), Some(vec![(1, 2), (3, 4)]));
    }

    #[test]
    fn serial_and_tag_labels_are_kept_at_the_start_of_their_part() {
        let mut rules = BarcodeRules {
            split: true,
            asn: true,
            tags: true,
            ..Default::default()
        };
        let labels = [
            code(1, "ASN201"),
            code(3, "ASN202"),
            code(5, "PATCHT"),
            code(5, "ASN203"),
        ];
        let tags = [(4, "April".to_owned())];
        assert_eq!(
            parts(6, &rules, &labels, &tags),
            Some(vec![(1, 2), (3, 4), (5, 6)])
        );
        rules.split_tags = true;
        assert_eq!(
            parts(6, &rules, &labels, &tags),
            Some(vec![(1, 2), (3, 3), (4, 4), (5, 6)])
        );
        rules.split = false;
        assert_eq!(parts(6, &rules, &labels, &tags), None);
    }
}
