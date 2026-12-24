//! What a user looks for, as a tree of conditions.

mod dates;
mod reader;
mod values;

use depaper_texts::Text;
use jiff::ZonedDateTime;

use crate::Language;
use crate::pattern::Pattern;
use crate::simple::Simple;

/// The longest text that the search accepts, in characters.
pub const LONGEST: usize = 4096;

/// A field with words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum TextField {
    Title,
    Content,
    OriginalName,
    Note,
    CustomValue,
    BarcodeValue,
    BarcodeFormat,
    /// The name of something that has an ID of its own.
    NameOf(Named),
}

/// Something with a name that documents have. The index has only the IDs, and
/// each search brings the names that its user may know. So a new name counts at
/// once, and nobody finds a document by a name that he cannot see.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Named {
    Correspondent,
    DocumentType,
    Tag,
    StoragePath,
    NoteAuthor,
    CustomField,
}

/// A field with one number for each document. Days count from 1970, and times
/// are in microseconds since then.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum NumberField {
    SerialNumber,
    PageCount,
    NoteCount,
    Created,
    Added,
    Modified,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Node {
    Nothing,
    All,
    Term(Places, Term),
    /// The field has a value.
    Has(NumberField),
    /// Both ends belong to the range.
    Range(NumberField, i64, i64),
    Checksum(Pattern),
    And(Vec<Node>),
    Or(Vec<Node>),
    Not(Box<Node>),
    /// The second one only improves the score.
    Maybe(Box<[Node; 2]>),
    /// The second one does not count for the score.
    Require(Box<[Node; 2]>),
    Boost(Box<Node>, f32),
    Simple(Simple),
}

impl Node {
    /// Calls the function for this node and all below it.
    fn each(&self, visit: &mut impl FnMut(&Self)) {
        visit(self);
        match self {
            Self::And(nodes) | Self::Or(nodes) => nodes.iter().for_each(|node| node.each(visit)),
            Self::Maybe(nodes) | Self::Require(nodes) => {
                nodes.iter().for_each(|node| node.each(visit));
            }
            Self::Not(node) | Self::Boost(node, _) => node.each(visit),
            _ => {}
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Places {
    /// The fields for a word without the name of a field.
    Usual,
    One(TextField),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Term {
    /// The base form of a word.
    Word(String),
    /// One Asian letter. The tokens of the index are pairs of them, and each
    /// letter begins one.
    Letter(String),
    Phrase(Phrase),
    Pattern(Pattern),
    /// Any word at all.
    Any,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Phrase {
    /// The tokens, each one with its distance to the first. There is always
    /// one.
    pub tokens: Vec<(u32, String)>,
    /// One Asian letter at the end, like in `Term::Letter`.
    pub letter: Option<(u32, String)>,
    /// How far a word may be away from the one before it. 1 is the next word.
    pub reach: u32,
}

/// Weights for the score of a document.
const TITLE: f32 = 2.0;
const OTHERS: f32 = 1.0;

impl Places {
    pub fn fields(self) -> impl Iterator<Item = (TextField, f32)> {
        const USUAL: [(TextField, f32); 5] = [
            (TextField::Title, TITLE),
            (TextField::Content, OTHERS),
            (TextField::NameOf(Named::Correspondent), OTHERS),
            (TextField::NameOf(Named::DocumentType), OTHERS),
            (TextField::NameOf(Named::Tag), OTHERS),
        ];
        let (one, usual): (_, &[_]) = match self {
            Self::Usual => (None, &USUAL),
            Self::One(field) => (Some((field, OTHERS)), &[]),
        };
        one.into_iter().chain(usual.iter().copied())
    }

    pub fn includes(self, field: TextField) -> bool {
        self.fields().any(|(one, _)| one == field)
    }
}

/// What the meaning of a query depends on.
#[derive(Clone, Debug)]
pub struct Context {
    pub language: Option<Language>,
    /// The time zone decides where a day begins.
    pub now: ZonedDateTime,
    /// Without it, notes do not match anything.
    pub sees_notes: bool,
}

/// Where the simple search looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Within {
    TitleAndContent,
    Title,
}

/// A question to the index.
#[derive(Clone, Debug, PartialEq)]
pub struct Search {
    pub(crate) node: Node,
    pub(crate) language: Option<Language>,
}

impl Search {
    /// Documents with all of these words, or parts of words.
    pub fn of_words(text: &str, within: Within) -> Self {
        Self {
            node: Node::Simple(Simple::read(text, within)),
            language: None,
        }
    }

    /// Reads the query language. The error has a text for each problem.
    pub fn of_query(text: &str, context: &Context) -> Result<Self, Vec<Text>> {
        Ok(Self {
            node: reader::read(text, context)?,
            language: context.language,
        })
    }

    /// The names that this search needs.
    pub fn names(&self) -> Vec<Named> {
        let mut names = Vec::new();
        self.node.each(&mut |node| {
            if let Node::Term(places, _) = node {
                for (field, _) in places.fields() {
                    match field {
                        TextField::NameOf(named) if !names.contains(&named) => names.push(named),
                        _ => {}
                    }
                }
            }
        });
        names
    }

    /// The same search, but only among the documents that the other one finds.
    /// The scores stay.
    #[must_use]
    pub fn among(self, other: Self) -> Self {
        Self {
            node: Node::Require(Box::new([self.node, other.node])),
            language: other.language,
        }
    }
}
