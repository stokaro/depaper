//! The cases in `cases/*.yaml`. `docs/comparison.md` explains the format.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The longest name of a step in `each`, in characters.
const LONGEST_TITLE: usize = 160;

/// A sequence of steps that one user takes with one version of the API.
/// It passes when the answers of all steps are right.
#[derive(Clone, Debug)]
pub struct Case {
    /// The file and the name, for example `tags/create`.
    pub id: String,
    pub users: Vec<String>,
    pub versions: Vec<u8>,
    pub steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CaseText {
    case: String,
    #[serde(default, rename = "as")]
    users: Option<OneOrMany<String>>,
    #[serde(default)]
    version: Option<OneOrMany<u8>>,
    #[serde(default)]
    only: Vec<String>,
    /// One case with all these steps.
    #[serde(default)]
    steps: Vec<Value>,
    /// One case for each of these steps.
    #[serde(default)]
    each: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum OneOrMany<T> {
    One(T),
    Many(Vec<T>),
}

impl<T> From<OneOrMany<T>> for Vec<T> {
    fn from(value: OneOrMany<T>) -> Self {
        match value {
            OneOrMany::One(value) => vec![value],
            OneOrMany::Many(values) => values,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct Step {
    /// A method and an address, for example `GET /api/tags/`.
    pub request: Option<String>,
    /// Signs a user in on the web page. Later steps can use the names
    /// `{cookie.<user>}` and `{csrf.<user>}`.
    pub sign_in: Option<String>,
    /// Opens the live connection of a user who signed in before, or tries it as
    /// `nobody`.
    pub listen: Option<String>,
    /// The messages that this user got since `listen`.
    pub heard: Option<String>,
    /// The files below a folder of `media` or `export`, in `consume`, or in a ZIP backup.
    pub files: Option<String>,
    /// The form of the records in an export below this folder: their types, their fields and
    /// the kinds of the values, and never a value.
    pub records: Option<String>,
    /// Puts a file into the consumption folder, as a scanner does it: a text
    /// such as `@upload` or a description.
    pub put: Option<Value>,
    /// Takes a file with this name out of the consumption folder.
    pub take: Option<String>,
    /// Runs a maintenance command in the container.
    pub run: Option<String>,
    /// Settings that only this command has.
    pub settings: BTreeMap<String, String>,
    /// The variables that a script of the administrator got:
    /// `before-import/{task.new}` or `after-import/{task.new}`.
    pub variables: Option<String>,

    /// Another user than the one of the case, or `nobody`.
    #[serde(rename = "as")]
    pub user: Option<String>,
    pub headers: BTreeMap<String, String>,
    pub json: Option<Value>,
    pub form: Option<BTreeMap<String, String>>,
    /// Parts of a form. `@name` is a file of `data/documents.yaml`, and an
    /// object describes a file that only this case needs. A list sends the part
    /// more than once.
    pub multipart: Option<BTreeMap<String, Value>>,
    /// A body in another format, with its type in `headers`.
    pub text: Option<String>,

    /// Compares only these fields of an answer without an error.
    pub only: Vec<String>,
    /// Gives names to values of the answer: the name and the path. A single
    /// text is the name of the field `id`.
    pub name: Option<Value>,
    /// Repeats the request until a field has one of these values. They can have
    /// names of objects.
    pub until: Option<BTreeMap<String, Vec<Value>>>,
    /// Compares the words of messages too.
    pub exact_text: bool,
}

/// The requests that change nothing.
const READING: [&str; 4] = [
    "GET ",
    "HEAD ",
    "OPTIONS ",
    "POST /api/documents/selection_data/",
];

impl Step {
    fn read(value: Value) -> Result<Self> {
        let step = match value {
            Value::String(request) => Self {
                request: Some(request),
                ..Self::default()
            },
            value => serde_json::from_value(value)?,
        };
        let kinds = [
            &step.request,
            &step.sign_in,
            &step.listen,
            &step.heard,
            &step.files,
            &step.records,
            &step.take,
            &step.run,
            &step.variables,
        ];
        let kinds = kinds.iter().filter(|kind| kind.is_some()).count();
        ensure!(
            kinds + usize::from(step.put.is_some()) == 1,
            "a step has exactly one of request, sign_in, listen, heard, files, records, put, take, \
             run and variables"
        );
        if let Some(request) = &step.request {
            ensure!(
                request.contains(" /"),
                "\"{request}\" is not a method and an address"
            );
        }
        ensure!(
            step.settings.is_empty() || step.run.is_some(),
            "only a command can have settings"
        );
        if let Some(folder) = &step.records {
            ensure!(folder.starts_with("export"), "only export has records");
        }
        if let Some(folder) = &step.files {
            let start = folder.split('/').next().unwrap_or_default();
            ensure!(
                ["media", "export", "consume"].contains(&start)
                    || (start == "export-zip" && folder.ends_with(".zip")),
                "files can only be in media, export, export-zip and consume, because data has the logs of the \
                 reference"
            );
        }
        Ok(step)
    }

    /// A short text for the names of cases and for reports.
    pub fn title(&self) -> String {
        let kinds = [
            ("", &self.request),
            ("sign_in ", &self.sign_in),
            ("listen ", &self.listen),
            ("heard ", &self.heard),
            ("files ", &self.files),
            ("records ", &self.records),
            ("put ", &self.put.as_ref().map(file_name)),
            ("take ", &self.take),
            ("run ", &self.run),
            ("variables ", &self.variables),
        ];
        let mut kinds = kinds.into_iter();
        let found = kinds.find_map(|(kind, value)| Some(format!("{kind}{}", value.as_ref()?)));
        found.expect("read checks that there is a kind")
    }

    /// A text that tells the steps of one `each` apart. It does not count
    /// them, so a new step does not rename the others.
    fn long_title(&self) -> Result<String> {
        let mut title = self.title();
        if !self.headers.is_empty() {
            title += &format!(" {}", serde_json::to_string(&self.headers)?);
        }
        for body in [
            &self.json,
            &self.multipart.as_ref().map(|form| serde_json::json!(form)),
            &self.form.as_ref().map(|form| serde_json::json!(form)),
            &self.text.as_ref().map(|text| serde_json::json!(text)),
        ]
        .into_iter()
        .flatten()
        {
            title += &format!(" {body}");
        }
        if let Some((end, _)) = title.char_indices().nth(LONGEST_TITLE) {
            title.truncate(end);
            title.push('…');
        }
        if let Some(user) = &self.user {
            title += &format!(" as {user}");
        }
        Ok(title)
    }

    /// Whether the step cannot change the data of the server.
    fn only_reads(&self) -> bool {
        match &self.request {
            Some(request) => READING.iter().any(|start| request.starts_with(start)),
            // An export changes nothing in the archive.
            None => match &self.run {
                Some(command) => command.starts_with("document_exporter"),
                None => self.files.is_some() || self.records.is_some() || self.variables.is_some(),
            },
        }
    }

    /// Whether the step needs more than HTTP requests.
    pub fn needs_host(&self) -> bool {
        self.request.is_none() && self.sign_in.is_none()
    }

    /// The names that the step gives, with the paths of their values.
    pub fn names(&self) -> Result<BTreeMap<String, String>> {
        Ok(match &self.name {
            None => BTreeMap::new(),
            Some(Value::String(name)) => BTreeMap::from([(name.clone(), "id".into())]),
            Some(names) => serde_json::from_value(names.clone()).context("name")?,
        })
    }
}

/// What a report calls a file: `@upload`, or the name in a description.
fn file_name(file: &Value) -> String {
    let name = file.as_str().or(file["file"].as_str());
    name.unwrap_or_default().into()
}

impl Case {
    /// What the answers depend on. A new key in `Step` does not change it for
    /// the cases that do not use the key.
    pub fn essence(&self) -> Vec<Value> {
        let steps = self.steps.iter().map(|step| {
            let mut step = serde_json::to_value(step).expect("a step is JSON");
            if let Value::Object(keys) = &mut step {
                keys.retain(|_, value| match value {
                    Value::Null => false,
                    Value::Bool(is_set) => *is_set,
                    Value::Array(items) => !items.is_empty(),
                    Value::Object(fields) => !fields.is_empty(),
                    _ => true,
                });
            }
            step
        });
        steps.collect()
    }

    /// The files that the case uploads: a text such as `@upload` or a
    /// description.
    pub fn files(&self) -> impl Iterator<Item = &Value> {
        let steps = self.steps.iter();
        let values = steps.flat_map(|step| {
            let parts = step.multipart.iter().flat_map(|parts| parts.values());
            parts.chain(&step.put)
        });
        let single = values.flat_map(|value| match value {
            Value::Array(values) => values.as_slice(),
            value => std::slice::from_ref(value),
        });
        single.filter(|value| match value {
            Value::String(text) => text.starts_with('@'),
            value => value.is_object(),
        })
    }

    /// Whether the case cannot change the data of the server.
    pub fn only_reads(&self) -> bool {
        self.steps.iter().all(Step::only_reads)
    }
}

/// Reads one file with cases. `file` becomes the first part of their names.
pub fn read(file: &str, text: &str) -> Result<Vec<Case>> {
    let texts: Vec<CaseText> =
        serde_saphyr::from_str(text).with_context(|| format!("{file}.yaml"))?;
    let mut cases = Vec::new();
    for text in texts {
        let id = format!("{file}/{}", text.case);
        let users = text.users.map_or_else(|| vec!["admin".into()], Vec::from);
        let versions = text.version.map_or_else(|| vec![9, 10], Vec::from);
        let steps = |values: Vec<Value>| -> Result<Vec<Step>> {
            let steps = values.into_iter().map(|value| {
                let mut step = Step::read(value).with_context(|| format!("the case {id}"))?;
                if step.only.is_empty() {
                    step.only.clone_from(&text.only);
                }
                Ok(step)
            });
            steps.collect()
        };
        let make = |id, steps| Case {
            id,
            users: users.clone(),
            versions: versions.clone(),
            steps,
        };
        match (text.steps, text.each) {
            (all, each) if !all.is_empty() && each.is_empty() => {
                cases.push(make(id.clone(), steps(all)?))
            }
            (all, each) if all.is_empty() && !each.is_empty() => {
                for step in steps(each)? {
                    cases.push(make(format!("{id}: {}", step.long_title()?), vec![step]));
                }
            }
            _ => bail!("the case {id} needs either steps or each"),
        }
    }
    let mut ids = BTreeSet::new();
    for case in &cases {
        ensure!(ids.insert(&case.id), "there are two cases {}", case.id);
    }
    Ok(cases)
}

/// Reads the cases of all files in a directory, in the order of their names.
pub fn read_all(directory: &Path) -> Result<Vec<(String, Vec<Case>)>> {
    let mut files: Vec<_> = std::fs::read_dir(directory)?
        .map(|entry| Ok(entry?.path()))
        .collect::<Result<_>>()?;
    files.retain(|file| {
        file.extension()
            .is_some_and(|extension| extension == "yaml")
    });
    files.sort();
    let read = |file: &std::path::PathBuf| {
        let name = file
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let cases = read(&name, &std::fs::read_to_string(file)?)?;
        Ok((name, cases))
    };
    files.iter().map(read).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_case_gets_all_defaults() {
        let cases = read("tags", "- {case: list, steps: [GET /api/tags/]}").unwrap();
        assert_eq!(cases[0].id, "tags/list");
        assert_eq!(cases[0].users, ["admin"]);
        assert_eq!(cases[0].versions, [9, 10]);
        assert!(cases[0].only_reads());
    }

    #[test]
    fn each_makes_one_case_for_each_step() {
        let text = "- {case: filter, as: [admin, viewer], only: [count], each: [GET /a, {request: GET /b, as: nobody}]}";
        let cases = read("tags", text).unwrap();
        let ids: Vec<_> = cases.iter().map(|case| &case.id).collect();
        assert_eq!(
            ids,
            ["tags/filter: GET /a", "tags/filter: GET /b as nobody"]
        );
        assert_eq!(cases[1].steps[0].only, ["count"]);
    }

    #[test]
    fn a_mistake_in_a_case_is_named() {
        for (text, expected) in [
            ("- {case: a, steps: [{request: GET /a, jsn: {}}]}", "jsn"),
            ("- {case: a, steps: [{as: admin}]}", "exactly one"),
            ("- {case: a, steps: [/api/tags/]}", "not a method"),
            ("- {case: a}", "steps or each"),
            ("- {case: a, steps: [{files: data/log}]}", "logs"),
            (
                "- {case: a, steps: [GET /a]}\n- {case: a, steps: [GET /a]}",
                "two cases",
            ),
        ] {
            let error = format!("{:#}", read("tags", text).unwrap_err());
            assert!(error.contains(expected), "{error}");
        }
    }
}
