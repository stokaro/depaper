//! What the training has found, and what it says about a new document.

use depaper_search::Language;

use crate::words::{count_words, weigh};
use crate::{Group, Label, Tuning};

/// What the training has found out about one label, or about "none" of a group.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Trained {
    pub group: Group,
    /// Its ID, and nothing for "none".
    pub label: Option<i64>,
    /// How many documents had it.
    pub documents: u32,
    pub bias: f32,
    /// By the number of the word. They are empty in a model, which has them by the word.
    pub weights: Vec<(u32, f32)>,
}

impl Trained {
    /// Its label, unless it is of another group or stands for "none".
    fn of_group(&self, group: Group) -> Option<Label> {
        let id = self.label.filter(|_| self.group == group)?;
        Some(Label { group, id })
    }
}

/// A label for a document, with the confidence of the model between 0 and 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prediction {
    pub label: Label,
    pub confidence: f32,
}

/// What a model says about one text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Findings {
    /// The labels of the groups with one label, the most probable one of each group first.
    /// Labels that are less probable than none are not here.
    pub single: Vec<Prediction>,
    pub tags: Vec<Label>,
}

/// A word in the texts that the training has read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Word {
    pub number: u32,
    /// How much it says.
    pub rarity: f32,
    /// The end of its weights in [`Model::weights`]. They begin where those of the word before
    /// it end.
    pub end: u32,
}

/// The server keeps it in memory, so it has only the words of the archive.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub(crate) language: Option<Language>,
    pub(crate) tuning: Tuning,
    pub(crate) labels: Vec<Trained>,
    /// In the order of their numbers.
    pub(crate) words: Vec<Word>,
    /// The number of the label in `labels`, and the weight.
    pub(crate) weights: Vec<(u32, f32)>,
}

impl Model {
    /// `rarity` has a value for each number that a word can have.
    pub(crate) fn new(
        language: Option<Language>,
        tuning: Tuning,
        rarity: &[f32],
        mut labels: Vec<Trained>,
    ) -> Self {
        let mut begins = vec![0_u32; rarity.len() + 1];
        for (word, _) in labels.iter().flat_map(|label| &label.weights) {
            begins[*word as usize + 1] += 1;
        }
        for place in 1..begins.len() {
            begins[place] += begins[place - 1];
        }
        let words = (0..).zip(rarity).zip(&begins[1..]);
        let words = words.map(|((number, rarity), end)| Word {
            number,
            rarity: *rarity,
            end: *end,
        });
        let words: Vec<_> = words.filter(|word| word.rarity > 0.0).collect();
        let mut weights = vec![(0, 0.0); labels.iter().map(|label| label.weights.len()).sum()];
        for (number, label) in (0..).zip(&labels) {
            for (word, weight) in &label.weights {
                let next = &mut begins[*word as usize];
                weights[*next as usize] = (number, *weight);
                *next += 1;
            }
        }
        for label in &mut labels {
            label.weights = Vec::new();
        }
        Self {
            language,
            tuning,
            labels,
            words,
            weights,
        }
    }

    /// How many labels it knows.
    #[must_use]
    pub fn len(&self) -> usize {
        self.labels
            .iter()
            .filter(|label| label.label.is_some())
            .count()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// How many weights it has.
    #[must_use]
    pub fn size(&self) -> usize {
        self.weights.len()
    }

    /// The place of a word in `words`.
    fn place(&self, number: u32) -> Option<usize> {
        let place = self.words.binary_search_by_key(&number, |word| word.number);
        place.ok()
    }

    /// The weights of the word at this place.
    pub(crate) fn weights_at(&self, place: usize) -> &[(u32, f32)] {
        let before = place.checked_sub(1);
        let begin = before.map_or(0, |before| self.words[before].end);
        &self.weights[begin as usize..self.words[place].end as usize]
    }

    /// The labels that a text needs.
    #[must_use]
    pub fn predict(&self, text: &str) -> Findings {
        let words = count_words(text, self.tuning.characters, self.language);
        let rarity = |word| {
            self.place(word)
                .map_or(0.0, |place| self.words[place].rarity)
        };
        let words = weigh(words, rarity, self.tuning.words);
        // Without any known word, the bias alone would decide.
        if words.is_empty() {
            return Findings::default();
        }
        let mut scores: Vec<_> = self.labels.iter().map(|label| label.bias).collect();
        for (word, weight) in words {
            let known = self.place(word).map(|place| self.weights_at(place));
            for (label, of_label) in known.unwrap_or_default() {
                scores[*label as usize] += of_label * weight;
            }
        }
        let mut findings = Findings::default();
        for group in Group::SINGLE {
            self.add_single(group, &scores, &mut findings.single);
        }
        for (trained, score) in self.labels.iter().zip(&scores) {
            if let Some(label) = trained.of_group(Group::Tag)
                && *score > self.tuning.tag_score
            {
                findings.tags.push(label);
            }
        }
        findings
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "the number of documents is small"
    )]
    fn add_single(&self, group: Group, scores: &[f32], found: &mut Vec<Prediction>) {
        let scores = self.labels.iter().zip(scores);
        let of_group = scores.filter(|(trained, _)| trained.group == group);
        let mut none = self.tuning.none_score;
        let mut labels = Vec::new();
        for (trained, score) in of_group {
            match trained.of_group(group) {
                Some(label) => labels.push((label, trained.documents, *score)),
                None => none = none.max(*score),
            }
        }
        let best = labels.iter().map(|label| label.2).fold(none, f32::max);
        let share = |score: f32| ((score - best) * self.tuning.scale).exp();
        let all = share(none) + labels.iter().map(|label| share(label.2)).sum::<f32>();
        let begin = found.len();
        for (label, documents, score) in labels {
            if score > none {
                // Nobody can be more certain than the number of examples allows.
                let most = documents as f32 / (documents as f32 + 1.0);
                let confidence = (share(score) / all).min(most);
                found.push(Prediction { label, confidence });
            }
        }
        found[begin..].sort_by(|a, b| {
            b.confidence
                .total_cmp(&a.confidence)
                .then(a.label.cmp(&b.label))
        });
    }
}
