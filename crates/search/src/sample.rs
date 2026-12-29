//! Build a word query from a document. The ordinary search computes rarity
//! and scores over the caller's visible documents.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};

use crate::query::{Node, Places, Term, TextField};
use crate::{Entry, Error, Language, Named, Names, Search, for_each_word};

/// Bound the number of frequency lookups for long sources. Each short
/// field has its own budget.
const MAX_WORDS: usize = 96;
const MAX_LABEL_WORDS: usize = 12;
const DESCRIPTIVE: usize = 12;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Candidate {
    field: TextField,
    word: String,
    count: u16,
}

impl Search {
    /// Compare words in the title, content and readable labels. Tokens are
    /// literal words, even if the document contains query syntax.
    pub fn from_sample(source: &Entry, names: &Names, language: Option<Language>) -> Self {
        let mut terms = Vec::new();
        let mut add = |field, texts: Vec<&str>, limit| {
            let mut counts = BTreeMap::<String, u16>::new();
            for text in texts {
                for_each_word(language, text, |word| {
                    if let Some(count) = counts.get_mut(word) {
                        *count = count.saturating_add(1);
                    } else {
                        counts.insert(word.to_owned(), 1);
                    }
                });
            }
            let mut counts: Vec<_> = counts.into_iter().collect();
            counts.sort_by_key(|(_, count)| Reverse(*count));
            for (word, count) in counts.into_iter().take(limit) {
                terms.push(Candidate { field, word, count });
            }
        };
        add(TextField::Title, vec![&source.title], MAX_LABEL_WORDS);
        add(TextField::Content, vec![&source.content], MAX_WORDS);
        for (kind, ids) in [
            (Named::Correspondent, source.correspondent.as_slice()),
            (Named::DocumentType, source.document_type.as_slice()),
            (Named::Tag, source.tags.as_slice()),
        ] {
            if ids.is_empty() {
                continue;
            }
            let keys: HashSet<_> = ids.iter().copied().collect();
            let labels = names
                .raw(kind)
                .filter(|(id, _)| keys.contains(id))
                .map(|(_, text)| text.as_str());
            add(TextField::NameOf(kind), labels.collect(), MAX_LABEL_WORDS);
        }
        Self {
            node: Node::Sample(terms),
            exact: None,
            language,
        }
    }
}

/// Pick a handful of terms by frequency in the source and rarity among
/// the other readable documents. Use an ordinary word query for scoring.
pub(crate) fn describe(
    candidates: &[Candidate],
    mut rarity: impl FnMut(TextField, &str) -> Result<Option<f32>, Error>,
) -> Result<Node, Error> {
    let mut ranked = Vec::new();
    for candidate in candidates {
        let weight = 1.0 + f32::from(candidate.count).ln();
        let rare = rarity(candidate.field, &candidate.word)?;
        // A word with no peer in the same field can still occur elsewhere.
        // Leave those words for searches with few useful matches.
        ranked.push((weight * rare.unwrap_or_default(), candidate));
    }
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut terms = Vec::new();
    for (weight, candidate) in ranked.into_iter().take(DESCRIPTIVE) {
        // A routine word in a letter can be rare in a title. Give most
        // weight to words shared by the same part of both documents.
        let word = Term::Word(candidate.word.clone());
        let same = Node::Term(Places::One(candidate.field), word.clone());
        let any = Node::Term(Places::Usual, word);
        terms.push(Node::Boost(Box::new(same), weight));
        terms.push(Node::Boost(Box::new(any), 0.05));
    }
    Ok(Node::Or(terms))
}
