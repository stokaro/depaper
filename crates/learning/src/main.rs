//! Measures how good the predictions are. This is not a part of Depaper.
//! `docs/automatic-matching.md` has the results.
//!
//! ```sh
//! # 60 senders, 30 of 1,000 characters are wrong, the first number for the chance, 700 letters
//! depaper-test-documents letters german 60 30 1 700 > letters.jsonl
//! head -500 letters.jsonl > learn.jsonl && tail -200 letters.jsonl > ask.jsonl
//! LANGUAGE=de depaper-learning learn.jsonl ask.jsonl [answers.json]
//! ```
//!
//! Each line has `correspondent`, `type`, `tags`, `text`, and perhaps the number of an
//! `owner`.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use depaper_child::CHILD_PROCESS;
use depaper_learning::{
    CHARACTERS, Example, Findings, Group, Label, Language, Learner, Model, TASK, Trainer, Tuning,
};
use serde::Deserialize;
use serde_json::json;

#[derive(Clone, Deserialize)]
struct Document {
    correspondent: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    text: String,
    /// An owner sees nothing of the others, and has own labels, perhaps with the same names.
    #[serde(default)]
    owner: u32,
}

fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    if arguments.next().is_some_and(|first| first == CHILD_PROCESS) {
        assert!(arguments.next().is_some_and(|task| task == TASK));
        return depaper_learning::child_process(arguments);
    }
    match measure() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn measure() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match words[..] {
        [learn, ask] => score(&read(learn)?, &read(ask)?, None),
        [learn, ask, answers] => score(&read(learn)?, &read(ask)?, Some(answers)),
        _ => Err("see the comment in crates/learning/src/main.rs".into()),
    }
}

fn read(path: &str) -> Result<Vec<Document>, Box<dyn Error>> {
    let text = fs::read_to_string(path)?;
    Ok(text
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?)
}

/// A setting from the environment, for trials.
fn set<T: std::str::FromStr>(name: &str, value: &mut T) {
    if let Some(given) = std::env::var(name).ok().and_then(|text| text.parse().ok()) {
        *value = given;
    }
}

fn tuning() -> Tuning {
    let mut tuning = Tuning::default();
    set("CHARACTERS", &mut tuning.characters);
    set("WORDS", &mut tuning.words);
    set("STRANGE", &mut tuning.strange);
    set("WEIGHTS", &mut tuning.weights);
    set("SCALE", &mut tuning.scale);
    set("NONE", &mut tuning.none_score);
    set("TAGS", &mut tuning.tag_score);
    tuning
}

type Name = (Group, String, u32);

/// The names of the labels of a document. Two owners have labels of their own.
fn names(document: &Document) -> Vec<Name> {
    let owner = document.owner;
    let one = |group, name: &Option<String>| name.clone().map(|name| (group, name, owner));
    let mut names = Vec::from_iter(one(Group::Correspondent, &document.correspondent));
    names.extend(one(Group::DocumentType, &document.kind));
    names.extend(
        document
            .tags
            .iter()
            .map(|tag| (Group::Tag, tag.clone(), owner)),
    );
    names
}

/// One model learns from these documents. With `MEMORY`, a process of its own does it, as in
/// the server, and this is its limit in MB.
fn learn(documents: &[&Document], ids: &BTreeMap<Name, i64>) -> Result<Model, Box<dyn Error>> {
    let names_of: Vec<_> = documents.iter().map(|document| names(document)).collect();
    let all: BTreeSet<_> = names_of.iter().flatten().cloned().collect();
    let numbers: BTreeMap<_, _> = all.into_iter().zip(0_u32..).collect();
    let label = |name: &Name| Label {
        group: name.0,
        id: ids[name],
    };
    let labels = numbers.keys().map(label).collect();
    let mut language = String::from("en");
    set("LANGUAGE", &mut language);
    let language = Language::named(&language);
    let example = |(document, names): (&&Document, &Vec<Name>)| Example {
        text: document.text.chars().take(CHARACTERS as usize).collect(),
        labels: names.iter().map(|name| numbers[name]).collect(),
    };
    let mut memory = 0_u64;
    set("MEMORY", &mut memory);
    Ok(if memory == 0 {
        let mut learner = Learner::new(language, labels, tuning());
        for pair in documents.iter().zip(&names_of) {
            learner.read(&example(pair));
        }
        learner.ready().finish()
    } else {
        let own = std::env::current_exe()?;
        let mut trainer = Trainer::start(&own, memory << 20, language, labels)?;
        let pairs: Vec<_> = documents.iter().zip(&names_of).collect();
        for pairs in pairs.chunks(200) {
            trainer.read(pairs.iter().map(|pair| example(*pair)).collect())?;
        }
        let mut longest = Duration::ZERO;
        loop {
            let start = Instant::now();
            let left = trainer.go_on()?;
            longest = longest.max(start.elapsed());
            if left.is_none() {
                break;
            }
        }
        let bytes = trainer.finish()?;
        println!("{} bytes, the longest step took {longest:.1?}", bytes.len());
        Model::read(&bytes).ok_or("the bytes are no model")?
    })
}

#[derive(Default)]
struct Shares {
    right: usize,
    wrong: usize,
    missing: usize,
}

impl Shares {
    /// Nothing is right for a label that the model cannot know.
    fn add(&mut self, expected: Option<&Name>, found: Option<&Name>) {
        match found {
            _ if found == expected => self.right += 1,
            None => self.missing += 1,
            Some(_) => self.wrong += 1,
        }
    }
}

impl std::fmt::Display for Shares {
    #[expect(clippy::cast_precision_loss, reason = "the numbers are small")]
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let all = (self.right + self.wrong + self.missing).max(1) as f64;
        let [right, wrong, missing] =
            [self.right, self.wrong, self.missing].map(|count| 100.0 * count as f64 / all);
        write!(f, "right {right:.1} wrong {wrong:.1} missing {missing:.1}")
    }
}

#[expect(clippy::cast_precision_loss, reason = "the numbers are small")]
fn score(
    learned: &[Document],
    asked: &[Document],
    answers: Option<&str>,
) -> Result<(), Box<dyn Error>> {
    let start = Instant::now();
    let all: BTreeSet<_> = learned.iter().flat_map(names).collect();
    let ids: BTreeMap<_, _> = all.into_iter().zip(1_i64..).collect();
    // Each owner sees only the own documents, so each one has a model.
    let mut models = BTreeMap::new();
    for owner in learned.iter().map(|document| document.owner) {
        if let Entry::Vacant(place) = models.entry(owner) {
            let own = learned.iter().filter(|document| document.owner == owner);
            place.insert(learn(&own.collect::<Vec<_>>(), &ids)?);
        }
    }
    let time = start.elapsed();
    let of_id: BTreeMap<_, _> = ids.iter().map(|(name, id)| (*id, name)).collect();
    let mut examples: BTreeMap<Name, usize> = BTreeMap::new();
    for name in learned.iter().flat_map(names) {
        *examples.entry(name).or_default() += 1;
    }
    let start = Instant::now();
    let ask = |document: &Document| {
        let model = models.get(&document.owner);
        model.map_or_else(Findings::default, |model| model.predict(&document.text))
    };
    let findings: Vec<Findings> = asked.iter().map(ask).collect();
    let each = start.elapsed() / u32::try_from(asked.len().max(1))?;

    let mut limit = 0.3_f32;
    set("LIMIT", &mut limit);
    // The best label of a group, if it is certain enough.
    let best = |findings: &Findings, group, limit| {
        let mut single = findings.single.iter();
        let found = single.find(|found| found.label.group == group);
        let found = found.filter(|found| found.confidence >= limit)?;
        Some(of_id[&found.label.id])
    };
    for limit in [limit, 0.0] {
        for (name, group) in [
            ("correspondent", Group::Correspondent),
            ("type", Group::DocumentType),
        ] {
            let mut all = Shares::default();
            let mut by_count: BTreeMap<usize, Shares> = BTreeMap::new();
            for (document, findings) in asked.iter().zip(&findings) {
                let names = names(document);
                let expected = names.iter().find(|name| name.0 == group);
                let count = expected
                    .and_then(|name| examples.get(name))
                    .copied()
                    .unwrap_or(0);
                let expected = expected.filter(|_| count > 0);
                let found = best(findings, group, limit);
                all.add(expected, found);
                let class = [0, 1, 2, 3, 5, 10, 20]
                    .into_iter()
                    .rfind(|least| count >= *least);
                by_count
                    .entry(class.unwrap_or(0))
                    .or_default()
                    .add(expected, found);
            }
            println!("limit {limit}: {name} {all}");
            if group == Group::Correspondent && std::env::var_os("COUNTS").is_some() {
                for (least, shares) in by_count {
                    let documents = shares.right + shares.wrong + shares.missing;
                    println!("    with {least} or more examples ({documents} documents): {shares}");
                }
            }
        }
    }
    let (mut found, mut given, mut expected) = (0, 0, 0);
    let mut by_count: BTreeMap<usize, [usize; 2]> = BTreeMap::new();
    for (document, findings) in asked.iter().zip(&findings) {
        let tags = |name: &Name| name.0 == Group::Tag && examples.contains_key(name);
        let wanted: BTreeSet<_> = names(document).into_iter().filter(tags).collect();
        let tags = findings.tags.iter().map(|label| of_id[&label.id].clone());
        let tags: BTreeSet<_> = tags.collect();
        found += wanted.intersection(&tags).count();
        (given, expected) = (given + tags.len(), expected + wanted.len());
        for name in &wanted {
            let class = [1, 2, 3, 5, 10, 20]
                .into_iter()
                .rfind(|least| examples[name] >= *least);
            let counts = by_count.entry(class.unwrap_or(1)).or_default();
            counts[0] += usize::from(tags.contains(name));
            counts[1] += 1;
        }
    }
    let percent = |part: usize, all: usize| 100.0 * part as f64 / all.max(1) as f64;
    println!(
        "tags found {:.1}, wrong {:.1} of {given} given",
        percent(found, expected),
        percent(given - found, given)
    );
    if std::env::var_os("COUNTS").is_some() {
        for (least, [found, all]) in by_count {
            println!("    with {least} or more examples: found {found} of {all}");
        }
    }
    println!(
        "{} documents, {} labels, learned in {time:.1?}, {} models with {} weights, {each:.0?} for \
         each prediction",
        learned.len(),
        ids.len(),
        models.len(),
        models.values().map(Model::size).sum::<usize>()
    );
    if let Some(path) = answers {
        let rows = findings.iter().map(|findings| {
            let one = |group| best(findings, group, limit).map(|name| &name.1);
            let tags = findings.tags.iter().map(|label| &of_id[&label.id].1);
            json!({
                "correspondent": one(Group::Correspondent),
                "type": one(Group::DocumentType),
                "tags": tags.collect::<Vec<_>>(),
            })
        });
        fs::write(path, serde_json::to_string(&rows.collect::<Vec<_>>())?)?;
    }
    Ok(())
}
