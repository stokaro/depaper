//! A model as bytes.
//!
//! All numbers are in little-endian order. First comes the language, then the number of
//! labels and each label, then the number of words and each word with its weights.
//!
//! The words are numbers here too. Whoever finds the file can still try which words are in
//! it, so it is as secret as the texts.

use depaper_search::Language;

use crate::model::{Model, Trained, Word};
use crate::words::FEATURES;
use crate::{Group, Tuning};

/// Another number for each change of the bytes, of the words, and of the numbers in
/// [`Tuning`] that a prediction uses. A model of another version is not read.
pub const VERSION: u32 = 1;

const GROUPS: [Group; 4] = [
    Group::Correspondent,
    Group::DocumentType,
    Group::StoragePath,
    Group::Tag,
];

impl Model {
    #[must_use]
    pub fn write(&self) -> Vec<u8> {
        let mut bytes = VERSION.to_le_bytes().to_vec();
        let mut add = |part: &[u8]| bytes.extend_from_slice(part);
        let count = |count: usize| u32::try_from(count).unwrap_or(u32::MAX).to_le_bytes();
        let language = self.language.map_or("", Language::name);
        add(&count(language.len()));
        add(language.as_bytes());
        add(&count(self.labels.len()));
        for label in &self.labels {
            let group = GROUPS.iter().position(|group| *group == label.group);
            add(&count(group.unwrap_or(0)));
            add(&u32::from(label.label.is_some()).to_le_bytes());
            add(&label.label.unwrap_or(0).to_le_bytes());
            add(&label.documents.to_le_bytes());
            add(&label.bias.to_le_bytes());
        }
        add(&count(self.words.len()));
        for (place, word) in self.words.iter().enumerate() {
            let weights = self.weights_at(place);
            add(&word.number.to_le_bytes());
            add(&word.rarity.to_le_bytes());
            add(&count(weights.len()));
            for (label, weight) in weights {
                add(&label.to_le_bytes());
                add(&weight.to_le_bytes());
            }
        }
        bytes
    }

    /// Nothing if the bytes are no model of this version.
    #[must_use]
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let mut bytes = Bytes(bytes);
        if bytes.number()? != VERSION {
            return None;
        }
        let length = usize::try_from(bytes.number()?).ok()?;
        let language = match std::str::from_utf8(bytes.take(length)?).ok()? {
            "" => None,
            name => Some(Language::named(name)?),
        };
        let mut labels = Vec::new();
        for _ in 0..bytes.number()? {
            let group = *GROUPS.get(usize::try_from(bytes.number()?).ok()?)?;
            let is_label = bytes.number()? != 0;
            let id = i64::from_le_bytes(bytes.array()?);
            labels.push(Trained {
                group,
                label: is_label.then_some(id),
                documents: bytes.number()?,
                bias: bytes.fraction()?,
                weights: Vec::new(),
            });
        }
        let mut words: Vec<Word> = Vec::new();
        let mut weights = Vec::new();
        for _ in 0..bytes.number()? {
            let (number, rarity) = (bytes.number()?, bytes.fraction()?);
            let is_behind = words.last().is_none_or(|last| last.number < number);
            if !is_behind || usize::try_from(number).ok()? >= FEATURES {
                return None;
            }
            for _ in 0..bytes.number()? {
                let label = bytes.number()?;
                if usize::try_from(label).ok()? >= labels.len() {
                    return None;
                }
                weights.push((label, bytes.fraction()?));
            }
            let end = u32::try_from(weights.len()).ok()?;
            words.push(Word {
                number,
                rarity,
                end,
            });
        }
        words.shrink_to_fit();
        weights.shrink_to_fit();
        bytes.0.is_empty().then_some(Self {
            language,
            tuning: Tuning::default(),
            labels,
            words,
            weights,
        })
    }
}

/// What is left of the bytes.
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (part, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(part)
    }

    fn array<const COUNT: usize>(&mut self) -> Option<[u8; COUNT]> {
        self.take(COUNT)?.try_into().ok()
    }

    fn number(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }

    fn fraction(&mut self) -> Option<f32> {
        let number = f32::from_le_bytes(self.array()?);
        number.is_finite().then_some(number)
    }
}
