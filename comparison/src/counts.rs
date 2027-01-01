//! Whether a takeover keeps the number of objects of each kind.

use std::collections::BTreeMap;
use std::fmt;

use anyhow::{Context, Result, ensure};
use serde_json::Value;

use crate::Suite;
use crate::run::Server;

/// Only mails of a real mailbox fill these lists, and the suite has none. The test
/// data in `crates/takeover` has such objects.
const EMPTY: [&str; 1] = ["/api/processed_mail/"];

/// How many objects a list has before and after the takeover.
#[derive(Debug, PartialEq, Eq)]
pub struct Count {
    pub list: String,
    pub reference: u64,
    pub depaper: Option<u64>,
}

impl Count {
    /// Nothing can get lost in an empty list, so it proves nothing.
    pub fn is_good(&self) -> bool {
        let can_prove = self.reference > 0 || EMPTY.contains(&self.list.as_str());
        can_prove && self.depaper == Some(self.reference)
    }
}

impl fmt::Display for Count {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            list, reference, ..
        } = self;
        write!(formatter, "{list} has {reference} in the reference and ")?;
        match self.depaper {
            Some(count) => write!(formatter, "{count} in Depaper"),
            None => write!(formatter, "no number in Depaper"),
        }
    }
}

/// The number of objects in each list of the reference that has one.
pub fn of_reference(suite: &Suite, server: &Server) -> Result<BTreeMap<String, u64>> {
    let operations = &suite.description.operations;
    let mut counts = BTreeMap::new();
    for list in lists(|path| operations.contains_key(path), operations.keys()) {
        if let Some(count) = count(server, list)? {
            counts.insert(list.clone(), count);
        }
    }
    Ok(counts)
}

/// Compares every list that Depaper has. A new one is here without any work.
pub fn compare(reference: &BTreeMap<String, u64>, depaper: &Server) -> Result<Vec<Count>> {
    let description = ask(depaper, "/api/schema/")?.context("Depaper has no API description")?;
    let paths = description["paths"].as_object();
    let paths = paths.context("the description of Depaper has no paths")?;
    let mut counts = Vec::new();
    for list in lists(|path| paths.contains_key(path), paths.keys()) {
        if let Some(reference) = reference.get(list) {
            counts.push(Count {
                list: list.clone(),
                reference: *reference,
                depaper: count(depaper, list)?,
            });
        }
    }
    ensure!(!counts.is_empty(), "Depaper has no list to compare");
    Ok(counts)
}

/// The number of objects in each list of an earlier Depaper.
pub fn of_earlier(server: &Server) -> Result<BTreeMap<String, u64>> {
    let description = ask(server, "/api/schema/")?;
    let description = description.context("the earlier version has no API description")?;
    let paths = description["paths"].as_object();
    let paths = paths.context("the description of the earlier version has no paths")?;
    let mut counts = BTreeMap::new();
    for list in lists(|path| paths.contains_key(path), paths.keys()) {
        if let Some(count) = count(server, list)? {
            counts.insert(list.clone(), count);
        }
    }
    ensure!(
        counts.values().any(|count| *count > 0),
        "the earlier version has no object"
    );
    Ok(counts)
}

/// Names each list that lost or got an object in an update, or that is not there anymore.
pub fn changes(earlier: &BTreeMap<String, u64>, server: &Server) -> Result<Vec<String>> {
    let mut changes = Vec::new();
    for (list, before) in earlier {
        let now = count(server, list)?;
        if now != Some(*before) {
            let now = now.map_or("no number".to_owned(), |now| now.to_string());
            changes.push(format!(
                "{list} had {before} before the update, and has {now}"
            ));
        }
    }
    Ok(changes)
}

/// The paths that also have a path for one object.
fn lists<'a>(
    exists: impl Fn(&str) -> bool,
    paths: impl Iterator<Item = &'a String>,
) -> impl Iterator<Item = &'a String> {
    paths.filter(move |path| exists(&format!("{path}{{id}}/")))
}

fn count(server: &Server, list: &str) -> Result<Option<u64>> {
    let answer = ask(server, list)?;
    Ok(answer.and_then(|answer| answer["count"].as_u64()))
}

/// What the server calls the system of its database.
pub fn database_type(server: &Server) -> Result<String> {
    let status = ask(server, "/api/status/")?;
    let name = status.and_then(|status| Some(status["database"]["type"].as_str()?.to_owned()));
    name.context("the status has no type of the database")
}

/// The JSON of an answer with success. The administrator can see every object.
fn ask(server: &Server, path: &str) -> Result<Option<Value>> {
    let headers = BTreeMap::from([
        ("Accept".into(), "application/json; version=10".into()),
        (
            "Authorization".into(),
            server.names.fill("Basic {basic.admin}")?,
        ),
    ]);
    let answer = server.client.send("GET", path, &headers, None)?;
    Ok(answer.json().filter(|_| answer.status == 200))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lost_object_is_a_failure() {
        let count = |reference, depaper| Count {
            list: "/api/tags/".into(),
            reference,
            depaper,
        };
        assert!(count(3, Some(3)).is_good());
        for (reference, depaper) in [(3, Some(2)), (3, Some(4)), (3, None), (0, Some(0))] {
            assert!(!count(reference, depaper).is_good());
        }
        for (depaper, is_good) in [(Some(0), true), (Some(1), false), (None, false)] {
            let list = EMPTY[0].into();
            let count = Count {
                list,
                reference: 0,
                depaper,
            };
            assert_eq!(count.is_good(), is_good);
        }
        assert_eq!(
            count(3, Some(2)).to_string(),
            "/api/tags/ has 3 in the reference and 2 in Depaper"
        );
    }

    #[test]
    fn a_list_has_a_path_for_one_object() {
        let paths = ["/api/tags/", "/api/tags/{id}/", "/api/token/"].map(String::from);
        let exists = |path: &str| paths.iter().any(|known| known == path);
        let found: Vec<_> = lists(exists, paths.iter()).collect();
        assert_eq!(found, ["/api/tags/"]);
    }
}
