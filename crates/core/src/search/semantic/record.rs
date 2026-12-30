//! Keep notes and custom values separate so a reader can exclude either
//! without asking the provider to encode the document again.

use super::{AiError, Archive, Embeddings, current};
use depaper_search::{CustomText, Entry, Stamp};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub(super) struct Record {
    pub id: i64,
    pub title: String,
    tags: Vec<i64>,
    correspondent: Option<i64>,
    document_type: Option<i64>,
    storage_path: Option<i64>,
    serial_number: Option<i64>,
    created: i64,
    added: i64,
    pub modified: i64,
    pub pieces: Vec<Piece>,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) enum Source {
    Body,
    Note,
    Field(i64),
}

#[derive(Serialize, Deserialize)]
pub(super) struct Piece {
    pub source: Source,
    pub text: String,
    pub vector: Vec<f32>,
}

// There is no common tokenizer across servers. Bound ASCII words in
// groups of three characters, counting punctuation and non-ASCII scalars
// separately. The service must reject an over-limit piece, never truncate.
fn split(mut text: &str, limit: usize) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        if text.is_empty() {
            return None;
        }
        let (mut count, mut letters) = (0, 0);
        let mut end = text.len();
        for (pos, ch) in text.char_indices() {
            let word = ch.is_ascii_alphanumeric();
            if !word || letters == 3 {
                letters = 0;
            }
            if letters == 0 {
                if count == limit {
                    end = pos;
                    break;
                }
                count += 1;
            }
            if word {
                letters += 1;
            }
        }
        let (part, rest) = text.split_at(end);
        text = rest;
        Some(part)
    })
}

pub(super) fn chunks(entry: &Entry, limit: usize) -> impl Iterator<Item = (Source, &str)> {
    let body = std::iter::once((Source::Body, entry.content.as_str()));
    let notes = entry
        .notes
        .iter()
        .map(|(note, _)| (Source::Note, note.as_str()));
    let fields = entry.custom_fields.iter().map(
        |(id, CustomText::Value(text) | CustomText::Label(text))| {
            (Source::Field(*id), text.as_str())
        },
    );
    body.chain(notes)
        .chain(fields)
        .flat_map(move |(source, text)| {
            split(text, limit)
                .filter(|s| !s.trim().is_empty())
                .map(move |part| (source, part))
        })
}

// Only the first block carries the document metadata. Subsequent
// blocks represent the same version and need only its ID and time.
pub(super) async fn block(
    archive: &Archive,
    service: &Embeddings,
    entry: &Entry,
    batch: Vec<(Source, &str)>,
    first: bool,
    dimensions: Option<usize>,
) -> Result<(Vec<u8>, Option<usize>), AiError> {
    let id = entry.id;
    let stamp = Stamp {
        stamp: entry.stamp,
        modified: entry.modified,
    };
    let (sources, texts): (Vec<_>, Vec<_>) = batch
        .into_iter()
        .map(|(s, text)| (s, text.to_owned()))
        .unzip();
    let valid = || current(archive, id, stamp);
    let vectors = service.encode(archive, &texts, valid).await?;
    let mut width = dimensions;
    for vector in &vectors {
        if *width.get_or_insert(vector.len()) != vector.len() {
            return Err(AiError::Failed);
        }
    }
    let pieces = texts
        .into_iter()
        .zip(sources)
        .zip(vectors)
        .map(|((text, source), vector)| Piece {
            text,
            source,
            vector,
        })
        .collect();
    let row = Record {
        id,
        title: if first {
            entry.title.clone()
        } else {
            String::new()
        },
        tags: if first {
            entry.tags.clone()
        } else {
            Vec::new()
        },
        correspondent: entry.correspondent,
        document_type: entry.document_type,
        storage_path: entry.storage_path,
        serial_number: entry.serial_number,
        created: entry.created,
        added: entry.added,
        modified: entry.modified,
        pieces,
    };
    let bytes = serde_json::to_vec(&row).map_err(|_| AiError::Failed)?;
    Ok((bytes, width))
}

pub(super) fn similarity(a: &[f32], b: &[f32]) -> Option<f64> {
    if a.len() != b.len() {
        return None;
    }
    let (mut dot, mut x, mut y) = (0.0, 0.0, 0.0);
    for (&left, &right) in a.iter().zip(b) {
        let (left, right) = (f64::from(left), f64::from(right));
        dot += left * right;
        x += left * left;
        y += right * right;
    }
    let score = dot / (x * y).sqrt();
    score.is_finite().then_some(score)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn small_chunks_keep_all_the_text_including_punctuation() {
        let input = "April Δοκιμή. May日　\nAAAAAAAAAAAAA";
        for limit in 1..=12 {
            let chunks: Vec<_> = split(input, limit).collect();
            assert_eq!(chunks.concat(), input);
            assert!(
                chunks
                    .iter()
                    .all(|v| !v.is_empty() && v.chars().count() <= 3 * limit)
            );
        }
    }

    #[test]
    fn scores_do_not_depend_on_the_scale_or_overflow_the_model_precision() {
        assert_eq!(similarity(&[f32::MAX, 0.0], &[2.0, 0.0]), Some(1.0));
        assert_eq!(similarity(&[1.0], &[0.0]), None);
        assert_eq!(similarity(&[1.0], &[1.0, 0.0]), None);
    }
}
