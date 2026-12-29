//! What a user looks for, as a tree of conditions.

mod dates;
mod reader;
mod values;

use depaper_texts::Text;
use jiff::ZonedDateTime;

use crate::Language;
use crate::near::has_near_words;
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
    ChoiceLabel,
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
    /// Literal terms from a document, before picking the most descriptive ones.
    Sample(Vec<crate::sample::Candidate>),
    /// The same, and also the documents with a small typing error in a word.
    Near(Places, Term),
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

    /// Lets words match with a small typing error. Nothing changes below a `Not`,
    /// because a document must not be missing for a word that it does not have.
    fn tolerate_errors(self) -> Self {
        let all = |nodes: Vec<Self>| nodes.into_iter().map(Self::tolerate_errors).collect();
        let both = |nodes: Box<[Self; 2]>| Box::new(nodes.map(Self::tolerate_errors));
        match self {
            Self::Term(places, term) if places.have_near_words() && term.has_near_words() => {
                Self::Near(places, term)
            }
            Self::And(nodes) => Self::And(all(nodes)),
            Self::Or(nodes) => Self::Or(all(nodes)),
            Self::Maybe(nodes) => Self::Maybe(both(nodes)),
            Self::Require(nodes) => Self::Require(both(nodes)),
            Self::Boost(node, boost) => Self::Boost(Box::new(node.tolerate_errors()), boost),
            node => node,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Places {
    /// The fields for a word without the name of a field.
    Usual,
    /// The values of custom fields, with the labels of choices.
    CustomValues,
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

impl Term {
    fn has_near_words(&self) -> bool {
        match self {
            Self::Word(word) => has_near_words(word),
            Self::Phrase(phrase) => phrase.tokens.iter().any(|(_, word)| has_near_words(word)),
            _ => false,
        }
    }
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
        const CUSTOM: [(TextField, f32); 2] = [
            (TextField::CustomValue, OTHERS),
            (TextField::ChoiceLabel, OTHERS),
        ];
        let (one, several): (_, &[_]) = match self {
            Self::Usual => (None, &USUAL),
            Self::CustomValues => (None, &CUSTOM),
            Self::One(field) => (Some((field, OTHERS)), &[]),
        };
        one.into_iter().chain(several.iter().copied())
    }

    pub fn includes(self, field: TextField) -> bool {
        self.fields().any(|(one, _)| one == field)
    }

    /// Only the fields that a word without a field looks at.
    fn have_near_words(self) -> bool {
        self.fields().all(|(field, _)| Self::Usual.includes(field))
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
    /// Without it, the labels of choices do not match anything.
    pub sees_custom_fields: bool,
    /// Whether a word also finds others with a small typing error.
    pub is_tolerant: bool,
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
    /// The same without typing errors, if the search tolerates any. These
    /// documents are better than all others.
    pub(crate) exact: Option<Node>,
    pub(crate) language: Option<Language>,
}

impl Search {
    /// Documents with all of these words, or parts of words.
    pub fn of_words(text: &str, within: Within) -> Self {
        Self {
            node: Node::Simple(Simple::read(text, within)),
            exact: None,
            language: None,
        }
    }

    /// Reads the query language. The error has a text for each problem.
    pub fn of_query(text: &str, context: &Context) -> Result<Self, Vec<Text>> {
        let node = reader::read(text, context)?;
        let (node, exact) = if context.is_tolerant {
            let tolerant = node.clone().tolerate_errors();
            if tolerant == node {
                (node, None)
            } else {
                (tolerant, Some(node))
            }
        } else {
            (node, None)
        };
        Ok(Self {
            node,
            exact,
            language: context.language,
        })
    }

    /// The names that this search needs.
    pub fn names(&self) -> Vec<Named> {
        let mut names = Vec::new();
        self.node.each(&mut |node| {
            if let Node::Term(places, _) | Node::Near(places, _) = node {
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
        let require = |one, other| Node::Require(Box::new([one, other]));
        let exact = match (self.exact, other.exact) {
            (None, None) => None,
            (one, two) => Some(require(
                one.unwrap_or_else(|| self.node.clone()),
                two.unwrap_or_else(|| other.node.clone()),
            )),
        };
        Self {
            node: require(self.node, other.node),
            exact,
            language: other.language,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_query_changed_by_tolerance_keeps_an_exact_search() {
        let mut context = Context {
            language: None,
            now: "2026-05-06T10:20:30[Europe/Berlin]".parse().unwrap(),
            sees_notes: true,
            sees_custom_fields: true,
            is_tolerant: false,
        };
        for query in [
            "*a* *e*",
            "NOT greenhouse",
            "NOT (greenhouse OR letters)",
            // Only a word without the name of a field finds others with a typing error.
            "custom_fields:greenhouse",
        ] {
            let plain = Search::of_query(query, &context).unwrap();
            context.is_tolerant = true;
            assert_eq!(Search::of_query(query, &context).unwrap(), plain, "{query}");
            context.is_tolerant = false;
        }
        context.is_tolerant = true;
        assert!(
            Search::of_query("greenhouse", &context)
                .unwrap()
                .exact
                .is_some()
        );
    }
}
