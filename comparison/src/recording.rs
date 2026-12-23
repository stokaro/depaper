//! The recorded answers of the reference in `recorded/`.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::case::Case;
use crate::rules::Answer;
use crate::run::Variant;
use crate::traces;

/// The answers to the cases of one file.
#[derive(Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Recording {
    cases: BTreeMap<String, RecordedCase>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RecordedCase {
    /// The checksum of everything that the answers depend on, see
    /// `Suite::checksum_of`. A changed case needs new answers.
    checksum: String,
    results: Vec<Answers>,
}

/// The answers to all steps. Users and versions with equal answers share them.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Answers {
    #[serde(rename = "for")]
    variants: Vec<String>,
    answers: Vec<Answer>,
}

fn label(variant: &Variant) -> String {
    format!("{} v{}", variant.user, variant.version)
}

/// # Panics
///
/// If the value cannot be written as JSON.
pub fn checksum(value: &impl Serialize) -> String {
    let text = serde_json::to_vec(value).expect("the parts of a case are JSON");
    let digest = Sha256::digest(text);
    let bytes = digest.iter().take(8);
    bytes.map(|byte| format!("{byte:02x}")).collect()
}

impl Recording {
    pub fn read(file: &Path) -> Result<Self> {
        if !file.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read(file)?;
        serde_json::from_slice(&text).with_context(|| file.display().to_string())
    }

    pub fn write(&self, file: &Path) -> Result<()> {
        write_json(file, self)
    }

    /// The answers to a case with this checksum, or why there are none.
    pub fn answers(
        &self,
        case: &Case,
        checksum: &str,
        variant: &Variant,
    ) -> Result<&[Answer], &'static str> {
        const RECORD: &str =
            "it has no recorded answers, run `cargo xtask compare record --changed`";
        let recorded = self.cases.get(&case.id).ok_or(RECORD)?;
        if checksum != recorded.checksum {
            return Err(
                "the case, a file of it or the synthetic data changed since the recording, run \
                 `cargo xtask compare record --changed`",
            );
        }
        let label = label(variant);
        let result = recorded
            .results
            .iter()
            .find(|result| result.variants.contains(&label));
        Ok(&result.ok_or(RECORD)?.answers)
    }

    /// Whether nothing is missing for this case.
    pub fn is_current(&self, case: &Case, checksum: &str) -> bool {
        let mut variants = case.variants();
        variants.all(|variant| self.answers(case, checksum, &variant).is_ok())
    }

    pub fn insert(
        &mut self,
        case: &Case,
        checksum: &str,
        variant: &Variant,
        answers: Vec<Answer>,
    ) -> Result<()> {
        let recorded = self.cases.entry(case.id.clone()).or_default();
        if recorded.checksum != checksum {
            *recorded = RecordedCase {
                checksum: checksum.into(),
                results: Vec::new(),
            };
        }
        let label = label(variant);
        for result in &mut recorded.results {
            result.variants.retain(|other| *other != label);
        }
        match recorded
            .results
            .iter_mut()
            .find(|result| result.answers == answers)
        {
            Some(result) => result.variants.push(label),
            None => recorded.results.push(Answers {
                variants: vec![label],
                answers,
            }),
        }
        recorded
            .results
            .retain(|result| !result.variants.is_empty());
        Ok(())
    }

    /// Removes the answers to cases that do not exist anymore.
    pub fn keep(&mut self, cases: &[Case]) {
        self.cases
            .retain(|id, _| cases.iter().any(|case| case.id == *id));
        for (id, recorded) in &mut self.cases {
            let Some(case) = cases.iter().find(|case| case.id == *id) else {
                continue;
            };
            let labels: Vec<_> = case.variants().map(|variant| label(&variant)).collect();
            for result in &mut recorded.results {
                result.variants.retain(|variant| labels.contains(variant));
            }
            recorded
                .results
                .retain(|result| !result.variants.is_empty());
            // The same order after each recording.
            let position = |variant: &String| labels.iter().position(|label| label == variant);
            for result in &mut recorded.results {
                result.variants.sort_by_key(position);
            }
            recorded
                .results
                .sort_by_key(|result| result.variants.first().map(position));
        }
    }
}

/// Writes a file that is committed or kept. A trace of the reference must not
/// get into it.
pub fn write_json(file: &Path, value: &impl Serialize) -> Result<()> {
    let mut text = serde_json::to_string_pretty(value)?;
    ensure!(
        !traces::is_in(&text),
        "an answer for {} holds an error trace. Do not look for it, change the case so that the \
         answer does not have it",
        file.display()
    );
    text.push('\n');
    std::fs::write(file, text).with_context(|| file.display().to_string())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_recording_with_an_error_trace_is_refused() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("tasks.json");
        let recording = |body: serde_json::Value| {
            json!({"tasks/one": {"checksum": "", "results": [{"for": ["admin v10"], "answers": [
                {"status": 200, "body": body}
            ]}]}})
        };
        let trace = "It failed: File \"/x/y.py\", line 5, in z";
        for body in [
            json!(trace),
            json!({"a": [{"b": trace}]}),
            json!({"traceback": trace}),
        ] {
            let error = write_json(&file, &recording(body)).unwrap_err().to_string();
            assert!(
                error.contains("error trace") && !error.contains("y.py"),
                "{error}"
            );
            assert!(!file.exists());
        }
        write_json(&file, &recording(json!({"traceback": "<error trace>"}))).unwrap();
        assert!(file.exists());
    }
}
