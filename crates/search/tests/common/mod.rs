//! An index in a temporary folder, with a few names.

#![allow(dead_code, reason = "not every test file needs everything")]

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use depaper_search::{
    Context, Entry, Hit, Index, Language, Named, Names, SMALLEST_MEMORY, Search, Within, Writer,
};
use tempfile::TempDir;

/// An index in a folder of its own, with a writer that stays open.
pub struct TestIndex {
    pub folder: TempDir,
    pub index: Index,
    pub writer: Writer,
    pub names: Names,
    pub language: Option<Language>,
    /// Whether queries find words with a typing error.
    pub is_tolerant: bool,
}

pub fn index(language: Option<Language>) -> TestIndex {
    let folder = tempfile::tempdir().unwrap();
    let index = Index::create(folder.path(), language, "").unwrap();
    let writer = index.writer(SMALLEST_MEMORY, 1).unwrap();
    let mut names = Names::default();
    let of = |names: &[(i64, &str)]| -> Vec<(i64, String)> {
        names
            .iter()
            .map(|(id, name)| (*id, (*name).into()))
            .collect()
    };
    names.add(
        Named::Correspondent,
        of(&[(1, "Garden Club"), (2, "Water Works")]),
    );
    names.add(Named::DocumentType, of(&[(1, "Invoice")]));
    names.add(Named::Tag, of(&[(1, "Tax 2025"), (2, "Urgent letters")]));
    names.add(Named::StoragePath, of(&[(1, "Archive/Private")]));
    names.add(Named::NoteAuthor, of(&[(1, "alice"), (2, "bob")]));
    names.add(Named::CustomField, of(&[(1, "Contract Number")]));
    TestIndex {
        folder,
        index,
        writer,
        names,
        language,
        is_tolerant: false,
    }
}

pub fn entry(id: i64, title: &str, content: &str) -> Entry {
    Entry {
        id,
        title: title.into(),
        content: content.into(),
        ..Entry::default()
    }
}

impl TestIndex {
    pub fn put(&mut self, entries: impl IntoIterator<Item = Entry>) {
        for entry in entries {
            self.writer.put(&entry).unwrap();
        }
        self.writer.commit().unwrap();
    }

    pub fn read(&self, query: &str) -> Result<Search, Vec<depaper_texts::Text>> {
        let context = Context {
            language: self.language,
            now: "2026-05-06T10:20:30+02:00[Europe/Berlin]".parse().unwrap(),
            sees_notes: true,
            sees_custom_fields: true,
            is_tolerant: self.is_tolerant,
        };
        Search::of_query(query, &context)
    }

    pub fn hits(&self, search: &Search) -> Vec<Hit> {
        self.among(search, &self.ids())
    }

    pub fn among(&self, search: &Search, ids: &[i64]) -> Vec<Hit> {
        self.index
            .find(search, ids, &self.names, in_a_minute())
            .unwrap()
    }

    /// The IDs of all documents in the index.
    pub fn ids(&self) -> Vec<i64> {
        let stamps = self.index.stamps().unwrap().into_iter();
        let ids: BTreeSet<_> = stamps.map(|(id, _)| id).collect();
        ids.into_iter().collect()
    }

    /// The best document first.
    pub fn query(&self, query: &str) -> Vec<i64> {
        let search = self.read(query).expect(query);
        self.hits(&search).iter().map(|hit| hit.id).collect()
    }

    pub fn text(&self, text: &str) -> Vec<i64> {
        self.simple(text, Within::TitleAndContent)
    }

    pub fn simple(&self, text: &str, within: Within) -> Vec<i64> {
        let hits = self.hits(&Search::of_words(text, within));
        hits.iter().map(|hit| hit.id).collect()
    }
}

/// The end time of a search that has enough time.
pub fn in_a_minute() -> Instant {
    Instant::now() + Duration::from_secs(60)
}
