//! The fields of the index. `VERSION` must change with every change here and in
//! `text.rs`, because old entries do not fit new queries.

use tantivy::TantivyDocument;
use tantivy::schema::{
    FAST, Field, INDEXED, IndexRecordOption, NumericOptions, Schema, TextFieldIndexing, TextOptions,
};
use tantivy::tokenizer::{RawTokenizer, TokenizerManager};

use crate::Language;
use crate::query::{Named, NumberField, TextField};
use crate::text::{ChunkTokenizer, WholeWordTokenizer, WordTokenizer};

pub(crate) const VERSION: u32 = 3;

/// What the index knows about one document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub id: i64,
    /// Which state of the document this is.
    pub stamp: i64,
    pub title: String,
    pub content: String,
    pub correspondent: Option<i64>,
    pub document_type: Option<i64>,
    pub storage_path: Option<i64>,
    pub tags: Vec<i64>,
    pub original_name: Option<String>,
    pub checksum: String,
    pub serial_number: Option<i64>,
    pub page_count: Option<i64>,
    /// The days since 1970.
    pub created: i64,
    /// Times are in microseconds since 1970.
    pub added: i64,
    pub modified: i64,
    /// The text and the author of each note.
    pub notes: Vec<(String, Option<i64>)>,
    /// The ID and the value of each custom field that has a value.
    pub custom_fields: Vec<(i64, CustomText)>,
    /// The value and the format.
    pub barcodes: Vec<(String, String)>,
}

/// The value of a custom field as text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CustomText {
    Value(String),
    /// The label of a choice. The documents have only its ID, and the label is for users who
    /// may see custom fields.
    Label(String),
}

/// The two ways in which a text can be in the index.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Forms {
    /// The base forms of the words, with their places.
    pub words: Field,
    /// The text between spaces. Only fields that allow patterns have it.
    pub chunks: Option<Field>,
}

#[derive(Clone, Debug)]
pub(crate) struct Fields {
    pub schema: Schema,
    pub id: Field,
    pub stamp: Field,
    pub checksum: Field,
    texts: [Forms; 8],
    /// The words of the title and the text as they are and not in their base form, to
    /// complete a word.
    pub(crate) whole_words: Field,
    named: [Field; 6],
    numbers: [Field; 6],
}

pub(crate) const ID: &str = "id";
pub(crate) const STAMP: &str = "stamp";

const TEXTS: [(TextField, &str); 8] = [
    (TextField::Title, "title"),
    (TextField::Content, "content"),
    (TextField::OriginalName, "original_name"),
    (TextField::Note, "note"),
    (TextField::CustomValue, "custom_value"),
    (TextField::ChoiceLabel, "choice_label"),
    (TextField::BarcodeValue, "barcode_value"),
    (TextField::BarcodeFormat, "barcode_format"),
];

const NAMED: [Named; 6] = [
    Named::Correspondent,
    Named::DocumentType,
    Named::Tag,
    Named::StoragePath,
    Named::NoteAuthor,
    Named::CustomField,
];

impl Named {
    pub(crate) fn field(self) -> &'static str {
        match self {
            Self::Correspondent => "correspondent",
            Self::DocumentType => "document_type",
            Self::Tag => "tag",
            Self::StoragePath => "storage_path",
            Self::NoteAuthor => "note_author",
            Self::CustomField => "custom_field",
        }
    }
}

impl NumberField {
    pub fn name(self) -> &'static str {
        match self {
            Self::SerialNumber => "serial_number",
            Self::PageCount => "page_count",
            Self::NoteCount => "note_count",
            Self::Created => "created",
            Self::Added => "added",
            Self::Modified => "modified",
        }
    }
}

const NUMBERS: [NumberField; 6] = [
    NumberField::SerialNumber,
    NumberField::PageCount,
    NumberField::NoteCount,
    NumberField::Created,
    NumberField::Added,
    NumberField::Modified,
];

const WORDS: &str = "words";
const CHUNKS: &str = "chunks";
const WHOLE_WORDS: &str = "whole_words";
/// The engine wants one with this name, also for fields without words.
const WHOLE: &str = "default";

pub(crate) fn tokenizers(language: Option<Language>) -> TokenizerManager {
    let tokenizers = TokenizerManager::new();
    tokenizers.register(WORDS, WordTokenizer(language));
    tokenizers.register(CHUNKS, ChunkTokenizer);
    tokenizers.register(WHOLE_WORDS, WholeWordTokenizer);
    tokenizers.register(WHOLE, RawTokenizer::default());
    tokenizers
}

impl Fields {
    pub fn new() -> Self {
        let mut schema = Schema::builder();
        let text = |tokenizer: &str, option| {
            let indexing = TextFieldIndexing::default()
                .set_tokenizer(tokenizer)
                .set_index_option(option)
                .set_fieldnorms(tokenizer == WORDS);
            TextOptions::default().set_indexing_options(indexing)
        };
        let words = text(WORDS, IndexRecordOption::WithFreqsAndPositions);
        let chunks = text(CHUNKS, IndexRecordOption::Basic);
        let whole = text(WHOLE, IndexRecordOption::Basic);
        let id = schema.add_i64_field(ID, INDEXED | FAST);
        let stamp = schema.add_i64_field(STAMP, FAST);
        let checksum = schema.add_text_field("checksum", whole);
        let texts = TEXTS.map(|(field, name)| Forms {
            words: schema.add_text_field(name, words.clone()),
            chunks: field
                .allows_patterns()
                .then(|| schema.add_text_field(&format!("{name}_chunks"), chunks.clone())),
        });
        let whole_words = text(WHOLE_WORDS, IndexRecordOption::Basic);
        let whole_words = schema.add_text_field(WHOLE_WORDS, whole_words);
        let number = NumericOptions::from(FAST);
        let named = NAMED.map(|named| schema.add_i64_field(named.field(), number.clone()));
        let numbers = NUMBERS.map(|field| schema.add_i64_field(field.name(), number.clone()));
        Self {
            schema: schema.build(),
            id,
            stamp,
            checksum,
            texts,
            whole_words,
            named,
            numbers,
        }
    }

    pub fn text(&self, field: TextField) -> Forms {
        let position = TEXTS.iter().position(|(known, _)| *known == field);
        self.texts[position.unwrap_or_default()]
    }

    pub fn document(&self, entry: &Entry) -> TantivyDocument {
        let mut document = TantivyDocument::new();
        document.add_i64(self.id, entry.id);
        document.add_i64(self.stamp, entry.stamp);
        document.add_text(self.checksum, entry.checksum.to_lowercase());
        document.add_text(self.whole_words, &entry.title);
        document.add_text(self.whole_words, &entry.content);
        let mut add = |field, text: &str| {
            let forms = self.text(field);
            document.add_text(forms.words, text);
            if let Some(chunks) = forms.chunks {
                document.add_text(chunks, text);
            }
        };
        add(TextField::Title, &entry.title);
        add(TextField::Content, &entry.content);
        if let Some(name) = &entry.original_name {
            add(TextField::OriginalName, name);
        }
        for (note, _) in &entry.notes {
            add(TextField::Note, note);
        }
        for (_, value) in &entry.custom_fields {
            match value {
                CustomText::Value(value) => add(TextField::CustomValue, value),
                CustomText::Label(label) => add(TextField::ChoiceLabel, label),
            }
        }
        for (value, format) in &entry.barcodes {
            add(TextField::BarcodeValue, value);
            add(TextField::BarcodeFormat, format);
        }
        let ids: [Vec<i64>; 6] = [
            entry.correspondent.into_iter().collect(),
            entry.document_type.into_iter().collect(),
            entry.tags.clone(),
            entry.storage_path.into_iter().collect(),
            entry
                .notes
                .iter()
                .filter_map(|(_, author)| *author)
                .collect(),
            entry
                .custom_fields
                .iter()
                .map(|(field, _)| *field)
                .collect(),
        ];
        for (field, ids) in self.named.iter().zip(ids) {
            for id in ids {
                document.add_i64(*field, id);
            }
        }
        let note_count = i64::try_from(entry.notes.len()).unwrap_or(i64::MAX);
        let numbers = [
            entry.serial_number,
            entry.page_count,
            Some(note_count),
            Some(entry.created),
            Some(entry.added),
            Some(entry.modified),
        ];
        for (field, number) in self.numbers.iter().zip(numbers) {
            if let Some(number) = number {
                document.add_i64(*field, number);
            }
        }
        document
    }
}
