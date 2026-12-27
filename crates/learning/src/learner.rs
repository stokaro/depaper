//! The training.
//!
//! For each label, the documents that have it are compared with others that do not. With many
//! documents, only a part of the others takes part: those that look most like the documents
//! of the label, and some by chance.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use depaper_search::Language;
use serde::{Deserialize, Serialize};

use crate::model::{Model, Trained};
use crate::vectors::{MOST_DOCUMENTS, Packed, Rows};
use crate::words::{FEATURES, count_words, weigh};
use crate::{Group, Label};

/// So much of a text counts, in characters.
pub const CHARACTERS: u32 = 2000;
/// How often the training goes through the documents of one label.
const ROUNDS: usize = 12;

/// The numbers that decide between a good result and little work.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    /// How much of a text counts. The sender, the subject and the matter are at the beginning.
    pub characters: usize,
    /// How much a text without known words counts in the training of each label.
    pub strange: f32,
    /// How many words of a document count at most.
    pub words: usize,
    /// How many words a label has weights for at most.
    pub weights: usize,
    /// So many other documents for each one with the label, and at least the next number.
    pub others: usize,
    pub least_others: usize,
    /// How fast the confidence grows with the distance between two labels.
    pub scale: f32,
    /// The score of "none". A text that is like no document of a label has a lower one for
    /// each of them.
    pub none_score: f32,
    /// The score that a tag needs.
    pub tag_score: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            characters: CHARACTERS as usize,
            strange: 10.0,
            words: 400,
            weights: 500,
            others: 10,
            least_others: 500,
            scale: 10.0,
            none_score: -0.55,
            tag_score: 0.0,
        }
    }
}

/// A document that the learner reads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Example {
    /// The first [`CHARACTERS`] are enough.
    pub text: String,
    /// The numbers of its labels. Labels that nobody learns are not here.
    pub labels: Vec<u32>,
}

/// The same numbers in each run, so the same documents give the same model.
struct Chance(u64);

impl Chance {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % limit as u64).unwrap_or(0)
    }
}

#[derive(Debug)]
pub struct Learner {
    tuning: Tuning,
    language: Option<Language>,
    labels: Vec<Label>,
    /// The words of the documents with their counts, before anybody knows how rare they are.
    rows: Rows,
    /// In how many documents a word is.
    frequency: Vec<u32>,
    documents: Vec<Vec<u32>>,
}

impl Learner {
    #[must_use]
    pub fn new(language: Option<Language>, labels: Vec<Label>, tuning: Tuning) -> Self {
        Self {
            tuning,
            language,
            labels,
            rows: Rows::new(),
            frequency: vec![0; FEATURES],
            documents: Vec::new(),
        }
    }

    pub fn read(&mut self, example: &Example) {
        if self.rows.len() == MOST_DOCUMENTS {
            return;
        }
        let words = count_words(&example.text, self.tuning.characters, self.language);
        for (word, _) in &words {
            self.frequency[*word as usize] += 1;
        }
        let words = words.into_iter();
        self.rows
            .push(words.map(|(word, count)| Packed::counted(word, count)));
        self.documents.push(example.labels.clone());
    }

    /// After the last document.
    #[must_use]
    #[expect(clippy::cast_precision_loss, reason = "the numbers are small")]
    pub fn ready(self) -> Training {
        let count = self.rows.len() as f32;
        let rarity = self.frequency.iter().map(|frequency| match frequency {
            0 => 0.0,
            _ => ((1.0 + count) / (1.0 + *frequency as f32)).ln() + 1.0,
        });
        let rarity = rarity.collect();
        let tasks = tasks(&self.labels, &self.documents);
        Training {
            tuning: self.tuning,
            language: self.language,
            scores: vec![0.0; self.rows.len()],
            rows: self.rows,
            turned: None,
            rarity,
            tasks,
            open: None,
            weights: vec![0.0; FEATURES],
            chance: Chance(0x2545_f491_4f6c_dd1d),
            trained: Vec::new(),
        }
    }
}

/// What there is to learn. The last one is the first.
fn tasks(labels: &[Label], documents: &[Vec<u32>]) -> Vec<Task> {
    let mut with_label: Vec<Vec<u32>> = vec![Vec::new(); labels.len()];
    // The documents without any label of a group, for the groups with one label.
    let mut without = Group::SINGLE.map(|_| Vec::new());
    for (document, of_document) in (0..).zip(documents) {
        let mut has = Group::SINGLE.map(|_| false);
        for number in of_document {
            let Some(label) = labels.get(*number as usize) else {
                continue;
            };
            with_label[*number as usize].push(document);
            for (has, group) in has.iter_mut().zip(Group::SINGLE) {
                *has |= label.group == group;
            }
        }
        for (documents, has) in without.iter_mut().zip(has) {
            if !has {
                documents.push(document);
            }
        }
    }
    let mut tasks = Vec::new();
    for (number, (label, documents)) in (0..).zip(labels.iter().zip(with_label)) {
        if !documents.is_empty() {
            tasks.push(Task {
                group: label.group,
                label: Some((number, *label)),
                documents,
            });
        }
    }
    for (group, documents) in Group::SINGLE.into_iter().zip(without) {
        // Where every document has a label, nobody can learn what none looks like.
        if !documents.is_empty() && tasks.iter().any(|task| task.group == group) {
            tasks.push(Task {
                group,
                label: None,
                documents,
            });
        }
    }
    tasks.reverse();
    tasks
}

/// One label to learn, or "none" of a group.
#[derive(Debug)]
struct Task {
    group: Group,
    label: Option<(u32, Label)>,
    documents: Vec<u32>,
}

/// A document in the training of one label.
struct Member {
    /// Nothing is a text without any known word.
    document: Option<u32>,
    /// 1 with the label and -1 without it.
    side: f32,
    /// How much it holds the border between the two sides.
    force: f32,
}

/// A label that is not finished. Its weights are in the training.
struct Open {
    task: Task,
    members: Vec<Member>,
    bias: f32,
    rounds: usize,
}

/// Learns in small steps, so that a stop does not wait.
pub struct Training {
    tuning: Tuning,
    language: Option<Language>,
    rows: Rows,
    /// It is there when all rows have weights.
    turned: Option<Rows>,
    rarity: Vec<f32>,
    /// The last one is the next.
    tasks: Vec<Task>,
    open: Option<Open>,
    weights: Vec<f32>,
    /// Zeros between two uses.
    scores: Vec<f32>,
    chance: Chance,
    trained: Vec<Trained>,
}

impl Training {
    /// How many labels are left.
    #[must_use]
    pub fn left(&self) -> usize {
        self.tasks.len() + usize::from(self.open.is_some())
    }

    /// Works for about this time. The result is false when nothing is left.
    pub fn go_on(&mut self, time: Duration) -> bool {
        let begin = Instant::now();
        while self.step() {
            if begin.elapsed() >= time {
                return true;
            }
        }
        false
    }

    /// One small part of the work. The result is false if there was none.
    fn step(&mut self) -> bool {
        /// So many documents at a time.
        const DOCUMENTS: usize = 500;
        if self.turned.is_none() {
            let weights = |counted: &[Packed]| {
                let words = counted.iter().map(|word| word.count());
                weigh(words, |word| self.rarity[word as usize], self.tuning.words)
            };
            if (0..DOCUMENTS).all(|_| self.rows.rewrite(weights)) {
                return true;
            }
            self.turned = Some(self.rows.turned());
        } else if let Some(mut open) = self.open.take() {
            let is_better = self.go_through(&mut open);
            open.rounds += 1;
            if is_better && open.rounds < ROUNDS {
                self.open = Some(open);
            } else {
                let trained = self.close(open);
                self.trained.push(trained);
            }
        } else if let Some(task) = self.tasks.pop() {
            let others = self.others(&task);
            let member = |document: &u32, side| Member {
                document: Some(*document),
                side,
                force: 0.0,
            };
            let with = task.documents.iter().map(|document| member(document, 1.0));
            let without = others.iter().map(|document| member(document, -1.0));
            // Nothing speaks for a label in a text without known words. In a small archive
            // where most documents have the label, nothing else says so.
            let strange = Member {
                document: None,
                side: if task.label.is_some() { -1.0 } else { 1.0 },
                force: 0.0,
            };
            self.open = Some(Open {
                members: with.chain(without).chain([strange]).collect(),
                task,
                bias: 0.0,
                rounds: 0,
            });
        } else {
            return false;
        }
        true
    }

    #[must_use]
    pub fn finish(mut self) -> Model {
        while self.step() {}
        self.trained
            .sort_unstable_by_key(|trained| (trained.group, trained.label));
        Model::new(self.language, self.tuning, &self.rarity, self.trained)
    }

    /// Takes the weights of a label, and leaves zeros for the next one.
    fn close(&mut self, open: Open) -> Trained {
        let members = open.members.iter();
        let mut words: Vec<_> = members
            .filter_map(|member| member.document)
            .flat_map(|document| self.rows.row(document as usize))
            .map(|word| word.number())
            .collect();
        words.sort_unstable();
        words.dedup();
        let mut weights = Vec::with_capacity(words.len());
        for word in words {
            let weight = std::mem::take(&mut self.weights[word]);
            if weight.abs() > 1e-4 {
                weights.push((u32::try_from(word).unwrap_or(0), weight));
            }
        }
        if weights.len() > self.tuning.weights {
            weights.sort_unstable_by(|a, b| b.1.abs().total_cmp(&a.1.abs()).then(a.0.cmp(&b.0)));
            weights.truncate(self.tuning.weights);
        }
        weights.shrink_to_fit();
        Trained {
            group: open.task.group,
            label: open.task.label.map(|(_, label)| label.id),
            documents: u32::try_from(open.task.documents.len()).unwrap_or(u32::MAX),
            bias: open.bias,
            weights,
        }
    }

    /// Documents without the label: the most similar ones, and some by chance.
    fn others(&mut self, task: &Task) -> Vec<u32> {
        let count = u32::try_from(self.rows.len()).unwrap_or(u32::MAX);
        let mut is_out = vec![false; self.rows.len()];
        for document in &task.documents {
            is_out[*document as usize] = true;
        }
        let wanted = (self.tuning.others * task.documents.len()).max(self.tuning.least_others);
        let all = (0..count).filter(|document| !is_out[*document as usize]);
        if is_out.iter().filter(|is_out| !**is_out).count() <= wanted {
            return all.collect();
        }

        // The words that say most about the documents of the label.
        let mut center: HashMap<usize, f32> = HashMap::new();
        for document in task.documents.iter().take(200) {
            for word in self.rows.row(*document as usize) {
                *center.entry(word.number()).or_default() += word.weight();
            }
        }
        let mut center: Vec<_> = center.into_iter().collect();
        center.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        center.truncate(60);
        let mut similar = Vec::new();
        let turned = self.turned.as_ref();
        for (word, weight) in &center {
            for document in turned.map_or(&[][..], |turned| turned.row(*word)) {
                let score = &mut self.scores[document.number()];
                if *score == 0.0 {
                    similar.push(u32::try_from(document.number()).unwrap_or(0));
                }
                *score += weight * document.weight() + f32::MIN_POSITIVE;
            }
        }
        let scores = &self.scores;
        let mut chosen: Vec<_> = similar.clone();
        chosen.retain(|document| !is_out[*document as usize]);
        chosen.sort_unstable_by(|a, b| {
            let [first, second] = [a, b].map(|document| scores[*document as usize]);
            second.total_cmp(&first).then(a.cmp(b))
        });
        chosen.truncate(wanted / 2);
        for document in &chosen {
            is_out[*document as usize] = true;
        }
        for document in similar {
            self.scores[document as usize] = 0.0;
        }
        // Not every try finds one, and there can be few of them.
        for _ in 0..4 * wanted {
            if chosen.len() >= wanted {
                break;
            }
            let document = self.chance.below(is_out.len());
            if !std::mem::replace(&mut is_out[document], true) {
                chosen.push(u32::try_from(document).unwrap_or(0));
            }
        }
        chosen.sort_unstable();
        chosen
    }

    /// Moves the weights so that they separate the two sides with a wider gap: a support
    /// vector machine with a squared loss, one document after the other in the dual form. The
    /// bias is one more word that every document has. The result is false when another round
    /// would change little.
    fn go_through(&mut self, open: &mut Open) -> bool {
        for place in (1..open.members.len()).rev() {
            open.members.swap(place, self.chance.below(place + 1));
        }
        let mut most = 0.0_f32;
        for member in &mut open.members {
            // Each text has the length 1, and the bias adds another 1. `cost` is how much a
            // text on the wrong side counts.
            let (words, length, cost) = match member.document {
                Some(document) => (self.rows.row(document as usize), 2.0, 1.0),
                None => (&[][..], 1.0, self.tuning.strange),
            };
            let diagonal = 0.5 / cost;
            let known = words
                .iter()
                .map(|word| self.weights[word.number()] * word.weight());
            let score = known.sum::<f32>() + open.bias;
            let slope = member.side * score - 1.0 + diagonal * member.force;
            let way = if member.force <= 0.0 {
                slope.min(0.0)
            } else {
                slope
            };
            most = most.max(way.abs());
            if way.abs() > 1e-6 {
                let force = (member.force - slope / (length + diagonal)).max(0.0);
                let step = (force - member.force) * member.side;
                member.force = force;
                open.bias += step;
                for word in words {
                    self.weights[word.number()] += step * word.weight();
                }
            }
        }
        most >= 0.1 || open.rounds < 2
    }
}
