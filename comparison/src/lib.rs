//! Compares the external behavior of Depaper with paperless-ngx v3.6.3.
//!
//! The suite sends the same requests to both and compares the answers. It uses
//! nothing from inside either program. `docs/comparison.md` explains how to
//! add a case.

mod case;
pub mod check;
mod client;
mod clock;
pub mod compare;
pub mod corpus;
pub mod counts;
pub mod depaper;
mod documents;
mod exported;
mod leftovers;
mod limit;
mod names;
pub mod operations;
mod path;
mod post;
mod recording;
pub mod reference;
pub mod replay;
pub mod report;
mod rules;
pub mod run;
pub mod search;
mod totp;
mod traces;
pub mod update;
pub mod zip;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde_json::{Value, json};
use uuid::Uuid;

pub use crate::case::Case;
use crate::compare::DeliberateList;
use crate::corpus::Corpus;
use crate::documents::{Document, Documents};
use crate::names::Names;
use crate::operations::Description;
pub use crate::recording::{Recording, write_json};
pub use crate::rules::Answer;
use crate::rules::Rules;
use crate::run::Variant;

/// What an answer calls the database, except after a takeover from a database server.
pub(crate) const DATABASE: &str = "sqlite";

/// Everything that the files of the suite say.
pub struct Suite {
    pub directory: PathBuf,
    /// The steps that create the synthetic data. They run first, and they are
    /// cases too.
    pub data: Vec<Case>,
    pub cases: Vec<(String, Vec<Case>)>,
    /// The files that cases upload, by their name in `data/documents.yaml` or by
    /// the description in the case.
    documents: Documents,
    /// The program that a server runs before and after each import.
    script: String,
    rules: Rules,
    pub deliberate: DeliberateList,
    pub corpus: Corpus,
    /// What only `check-update` uses.
    pub extra: update::Extra,
    pub description: Description,
}

/// The name of the file with the synthetic data and of its recording.
const DATA: &str = "data";

impl Suite {
    /// Reads the files of this repository.
    pub fn read() -> Result<Self> {
        // A shared target directory can reuse a binary built in another checkout.
        // Keep the build path only for callers outside this Cargo package.
        let directory = std::env::var_os("CARGO_MANIFEST_DIR")
            .filter(|_| std::env::var("CARGO_PKG_NAME").as_deref() == Ok(env!("CARGO_PKG_NAME")))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")));
        let text = |name: &str| {
            let file = directory.join(name);
            std::fs::read_to_string(&file).with_context(|| file.display().to_string())
        };
        let mut suite = Self {
            data: case::read(DATA, &text("data/objects.yaml")?)?,
            cases: case::read_all(&directory.join("cases"))?,
            documents: documents::read(&text("data/documents.yaml")?)?,
            script: text("data/script.sh")?,
            rules: Rules::read(&text("rules.yaml")?)?,
            corpus: Corpus::read(&text("data/corpus.yaml")?)?,
            extra: update::Extra::read(text)?,
            deliberate: DeliberateList::read(&text("differences.yaml")?)?,
            description: serde_json::from_str(&text("operations.json")?)
                .context("operations.json")?,
            directory,
        };
        let mut described = Documents::new();
        let cases = suite.all().flat_map(|(_, cases)| cases);
        for case in cases.chain(suite.extra.all()) {
            for file in case.files() {
                if file.is_object() {
                    let document =
                        documents::one(file).with_context(|| format!("the case {}", case.id))?;
                    described.insert(file.to_string(), document);
                }
            }
        }
        suite.documents.extend(described);
        Ok(suite)
    }

    fn all(&self) -> impl Iterator<Item = (&str, &[Case])> {
        let data = [(DATA, self.data.as_slice())];
        data.into_iter().chain(
            self.cases
                .iter()
                .map(|(file, cases)| (file.as_str(), cases.as_slice())),
        )
    }

    pub fn recordings(&self) -> Result<BTreeMap<String, Recording>> {
        let read = |(file, _)| {
            Ok((
                String::from(file),
                Recording::read(&self.recording_file(file))?,
            ))
        };
        self.all().map(read).collect()
    }

    /// The recorded answers to the steps of each variant, for the synthetic
    /// data and the cases.
    pub fn recorded_answers(&self) -> Result<Vec<(Variant, &Case, Vec<Answer>)>> {
        let recordings = self.recordings()?;
        let data = self.checksum()?;
        let mut all = Vec::new();
        for (file, cases) in self.all() {
            for case in cases {
                let checksum = self.checksum_of(case, &data)?;
                for variant in case.variants() {
                    let answers = recordings[file].answers(case, &checksum, &variant);
                    all.push((variant, case, answers.unwrap_or_default().to_vec()));
                }
            }
        }
        Ok(all)
    }

    /// The cases that need the reference: the new ones, and the ones that
    /// changed since their recording.
    pub fn without_recording(&self) -> Result<BTreeSet<String>> {
        let recordings = self.recordings()?;
        let data = self.checksum()?;
        let mut stale = BTreeSet::new();
        for (file, cases) in self.all() {
            for case in cases {
                if !recordings[file].is_current(case, &self.checksum_of(case, &data)?) {
                    stale.insert(case.id.clone());
                }
            }
        }
        Ok(stale)
    }

    fn recording_file(&self, file: &str) -> PathBuf {
        self.directory
            .join("recorded")
            .join(file)
            .with_extension("json")
    }

    /// The answers of the reference in the search part.
    pub fn corpus_file(&self) -> PathBuf {
        self.recording_file("corpus")
    }

    /// The file that a case names or describes.
    fn document(&self, file: &Value) -> Result<&Document> {
        let name = match file {
            Value::String(name) => name.trim_start_matches('@').to_owned(),
            description => description.to_string(),
        };
        self.documents
            .get(&name)
            .with_context(|| format!("there is no document {name}"))
    }

    /// The steps of some cases and the files that they upload.
    fn essence<'a>(&self, cases: impl Iterator<Item = &'a Case>) -> Result<Value> {
        let parts = cases.map(|case| {
            let files = case.files().map(|file| {
                let document = self.document(file)?;
                Ok(json!([document.file, rules::describe(&document.content)]))
            });
            let files: Vec<_> = files.collect::<Result<_>>()?;
            Ok(json!([case.essence(), files]))
        });
        parts.collect()
    }

    /// The checksum of the synthetic data of the cases.
    pub fn checksum(&self) -> Result<String> {
        Ok(recording::checksum(&self.essence(self.data.iter())?))
    }

    /// The checksum of everything that the answers to a case depend on: its
    /// steps, the files that it uploads, and the synthetic data. `data` is the
    /// checksum of the data.
    pub fn checksum_of(&self, case: &Case, data: &str) -> Result<String> {
        let essence = self.essence(std::iter::once(case))?;
        Ok(recording::checksum(&(data, essence)))
    }

    /// New passwords for all users of the cases. The user `admin` is
    /// the one that the server creates at its first start, and `mailbox` stands for the
    /// user of the mail server.
    pub fn passwords(&self) -> Result<Names> {
        let steps: Vec<_> = self
            .all()
            .flat_map(|(_, cases)| cases)
            .chain(self.extra.all())
            .map(|case| &case.steps)
            .collect();
        let steps = serde_json::to_string(&steps)?;
        let users: BTreeSet<_> = steps
            .split("{password.")
            .skip(1)
            .filter_map(|text| text.split('}').next())
            .chain(["admin", "mailbox"])
            .collect();
        let mut names = Names::default();
        for user in users {
            names.insert(
                &format!("password.{user}"),
                Uuid::new_v4().simple().to_string(),
            )?;
        }
        // Each server has its own mail server and replaces these.
        names.insert("mail.host", "mail.invalid")?;
        names.insert("mail.port", "143")?;
        // A takeover from a database server replaces this.
        names.insert("database.used", DATABASE)?;
        Ok(names)
    }
}
