//! Complete whole words, counting each matching document once.

use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Instant;

use tantivy::schema::IndexRecordOption;
use tantivy::tokenizer::{TokenStream, Tokenizer};
use tantivy::{DocId, SegmentReader};

use crate::index::Stamp;
use crate::query::{Named, NumberField};
use crate::schema::{Fields, ID, STAMP};
use crate::text::{WholeWordTokenizer, folded, is_too_long, words};
use crate::{Error, Names};

pub(crate) const LABELS: [Named; 3] = [Named::Correspondent, Named::DocumentType, Named::Tag];

pub(crate) fn prefix(term: &str) -> Option<String> {
    let term = folded(term);
    if is_too_long(&term) || words(&term).next().is_none_or(|word| word.text != term) {
        return None;
    }
    Some(term)
}

/// One word from an indexed document. Before showing it, the caller
/// must check the visibility and both parts of the state in the database.
#[derive(Debug)]
pub struct SingleCompletion {
    pub word: String,
    pub document: i64,
    pub state: Stamp,
}

pub(crate) fn single(
    segments: &[SegmentReader],
    fields: &Fields,
    term: &str,
    names: &Names,
    until: Instant,
) -> Result<Option<SingleCompletion>, Error> {
    let Some(prefix) = prefix(term) else {
        return Ok(None);
    };
    // A competing label might be on a different document. Leave its
    // association and the count to the full search.
    let mut tokenizer = WholeWordTokenizer;
    for kind in LABELS {
        for (_, name) in names.raw(kind) {
            check_time(until)?;
            let mut words = tokenizer.token_stream(name);
            while words.advance() {
                if words.token().text.starts_with(&prefix) {
                    return Ok(None);
                }
            }
        }
    }

    let mut candidate: Option<SingleCompletion> = None;
    for reader in segments {
        check_time(until)?;
        let index = reader.inverted_index(fields.whole_words)?;
        let mut stream = index.terms().range().ge(prefix.as_bytes()).into_stream()?;
        while stream.advance() && stream.key().starts_with(prefix.as_bytes()) {
            check_time(until)?;
            if let Some(first) = &candidate {
                if first.word.as_bytes() != stream.key() {
                    return Ok(None);
                }
                continue;
            }

            // One live occurrence is enough. An entire dictionary entry
            // may belong to documents removed since the last segment merge.
            let mut postings = index
                .read_block_postings_from_terminfo(stream.value(), IndexRecordOption::Basic)?;
            while !postings.docs().is_empty() {
                check_time(until)?;
                if let Some(&doc) = postings.docs().iter().find(|&&id| !reader.is_deleted(id)) {
                    let field = |name| {
                        reader
                            .fast_fields()
                            .i64(name)
                            .map(|values| values.first(doc))
                    };
                    let (Some(document), Some(stamp), Some(modified)) = (
                        field(ID)?,
                        field(STAMP)?,
                        field(NumberField::Modified.name())?,
                    ) else {
                        return Ok(None);
                    };
                    let Ok(word) = std::str::from_utf8(stream.key()) else {
                        return Ok(None);
                    };
                    candidate = Some(SingleCompletion {
                        word: word.to_owned(),
                        document,
                        state: Stamp { stamp, modified },
                    });
                    break;
                }
                postings.advance();
            }
        }
    }
    Ok(candidate)
}

pub(crate) fn complete(
    segments: &[SegmentReader],
    fields: &Fields,
    term: &str,
    among: &HashMap<i64, Stamp>,
    names: &Names,
    limit: usize,
    until: Instant,
) -> Result<Vec<String>, Error> {
    let Some(prefix) = prefix(term) else {
        return Ok(Vec::new());
    };
    let mut tokenizer = WholeWordTokenizer;
    let labels = LABELS.map(|kind| {
        let names = names.raw(kind).filter_map(|(id, name)| {
            let mut matching = HashSet::new();
            tokenizer.token_stream(name).process(&mut |token| {
                if token.text.starts_with(&prefix) {
                    matching.insert(token.text.clone());
                }
            });
            (!matching.is_empty()).then_some((*id, matching))
        });
        (kind, names.collect::<HashMap<_, _>>())
    });
    let mut counts = HashMap::<Vec<u8>, usize>::new();
    for reader in segments {
        check_time(until)?;
        let [ids, stamps, modified] = [ID, STAMP, NumberField::Modified.name()]
            .map(|column| reader.fast_fields().i64(column));
        let (ids, stamps, modified) = (ids?, stamps?, modified?);
        let mut allowed = vec![false; reader.max_doc() as usize];
        for document in reader.doc_ids_alive() {
            let stamp = stamps.first(document).zip(modified.first(document));
            let stamp = stamp.map(|(stamp, modified)| Stamp { stamp, modified });
            let expected = ids.first(document).and_then(|id| among.get(&id));
            allowed[document as usize] = expected.is_some() && stamp.as_ref() == expected;
        }
        if !allowed.contains(&true) {
            continue;
        }
        // A word in both the text and a label of a document counts only once.
        let mut named = HashMap::<&[u8], HashSet<DocId>>::new();
        for (kind, words) in &labels {
            if words.is_empty() {
                continue;
            }
            let column = reader.fast_fields().i64(kind.field())?;
            for document in reader.doc_ids_alive().filter(|id| allowed[*id as usize]) {
                for name in column
                    .values_for_doc(document)
                    .filter_map(|id| words.get(&id))
                {
                    for word in name {
                        named.entry(word.as_bytes()).or_default().insert(document);
                    }
                }
            }
            check_time(until)?;
        }
        let index = reader.inverted_index(fields.whole_words)?;
        let mut stream = index.terms().range().ge(prefix.as_bytes()).into_stream()?;
        while stream.advance() && stream.key().starts_with(prefix.as_bytes()) {
            check_time(until)?;
            let in_names = named.remove(stream.key()).unwrap_or_default();
            let mut postings = index
                .read_block_postings_from_terminfo(stream.value(), IndexRecordOption::Basic)?;
            let mut total = in_names.len();
            while !postings.docs().is_empty() {
                total += postings
                    .docs()
                    .iter()
                    .filter(|id| allowed[**id as usize] && !in_names.contains(id))
                    .count();
                postings.advance();
                check_time(until)?;
            }
            if total > 0 {
                *counts.entry(stream.key().to_vec()).or_default() += total;
            }
        }
        for (word, documents) in named {
            *counts.entry(word.to_vec()).or_default() += documents.len();
        }
    }
    // Keep only the best matches when ordering a large dictionary of possible words.
    let mut best = BTreeSet::new();
    for (word, count) in counts {
        best.insert((Reverse(count), word));
        if best.len() > limit {
            best.pop_last();
        }
    }
    Ok(best
        .into_iter()
        .filter_map(|(_, word)| String::from_utf8(word).ok())
        .collect())
}

fn check_time(until: Instant) -> Result<(), Error> {
    if Instant::now() >= until {
        Err(Error::TooExpensive)
    } else {
        Ok(())
    }
}
