//! Finds the documents for a tree of conditions, and gives them scores.
//!
//! A search sees only the documents that its caller allows. The numbers behind
//! the scores come from these documents alone: how many there are, how long
//! they are and how many of them have a word. So a score tells nothing about
//! any other document.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::time::Instant;

use aho_corasick::{AhoCorasick, MatchKind};
use tantivy::fieldnorm::FieldNormReader;
use tantivy::postings::{Postings, TermInfo};
use tantivy::schema::{Field, IndexRecordOption};
use tantivy::{DocSet, InvertedIndexReader, SegmentReader};

use crate::bits::Bits;
use crate::names::Name;
use crate::near::{finder, has_near_words};
use crate::pattern::Pattern;
use crate::query::{Named, Node, NumberField, Phrase, Places, Search, Term, TextField};
use crate::schema::Fields;
use crate::simple::{Part, Simple};
use crate::text::{CONTINUED, words};
use crate::{Error, Language, Names};

/// The usual numbers of BM25: how fast more matches in one document lose their
/// worth, and how much the length of a text counts.
const SATURATION: f32 = 1.2;
const LENGTH: f32 = 0.75;

/// How many words of the index a search reads before it looks at the time.
const WORDS_AT_ONCE: usize = 4096;

/// The highest score for a document that has only a word with a typing error.
/// It gets it if the word is in the title, and half of it otherwise. If an exact
/// match is worth less, both numbers are lower.
const NEAR: f32 = 0.1;

/// The lowest score of an exact match, if there are others with a typing error.
/// It leaves room below for them.
const LEAST: f32 = 1e-6;

/// The words that can stand for a word of a phrase, in one part of the index.
/// Nothing means that only the word itself counts.
type Similar<'a> = &'a dyn Fn(&str) -> Option<Vec<TermInfo>>;

/// How many different words a phrase looks for, if its words can have typing
/// errors. For each one, a list of places is in memory, which needs about 2 KB.
const MOST_LISTS: usize = 1024;

/// The documents of all parts of the index one after the other.
pub(crate) struct Space<'a> {
    segments: Vec<(usize, &'a SegmentReader)>,
    size: usize,
    around: Around<'a>,
    allowed: Bits,
    lengths: RefCell<HashMap<TextField, Rc<Lengths>>>,
    names: RefCell<HashMap<Named, Rc<HashMap<i64, Name>>>>,
}

/// What a search needs beside the entries.
pub(crate) struct Around<'a> {
    pub fields: &'a Fields,
    pub language: Option<Language>,
    pub names: &'a Names,
    /// When the search gives up.
    pub until: Instant,
}

/// The lengths of the texts in one field, as codes of one byte.
struct Lengths {
    codes: Vec<u8>,
    /// Turns a code into its part of the score.
    parts: [f32; 256],
}

impl<'a> Space<'a> {
    pub fn new(
        readers: &'a [SegmentReader],
        around: Around<'a>,
        allowed: impl Fn(i64) -> bool,
    ) -> Result<Self, Error> {
        let mut size = 0;
        let mut segments = Vec::new();
        for reader in readers {
            segments.push((size, reader));
            size += reader.max_doc() as usize;
        }
        let mut space = Self {
            segments,
            size,
            around,
            allowed: Bits::new(size),
            lengths: RefCell::default(),
            names: RefCell::default(),
        };
        for (first, reader) in &space.segments {
            let ids = reader.fast_fields().i64(crate::schema::ID)?;
            for document in reader.doc_ids_alive() {
                if ids.first(document).is_some_and(&allowed) {
                    space.allowed.insert(first + document as usize);
                }
            }
        }
        Ok(space)
    }

    /// The positions of the documents and a score for every position.
    pub fn find(&self, search: &Search) -> Result<(Bits, Vec<f32>), Error> {
        let mut scores = vec![0.0; self.size];
        let found = self.matches(&search.node, &self.allowed, Some((&mut scores, 1.0)))?;
        if let Some(exact) = &search.exact {
            let exact = self.matches(exact, &self.allowed, None)?;
            put_first(&exact, &found, &mut scores);
        }
        Ok((found, scores))
    }

    /// The IDs of these documents.
    pub fn ids(&self, documents: &Bits) -> Result<Vec<(i64, usize)>, Error> {
        let mut ids = Vec::with_capacity(documents.len());
        let mut positions = documents.iter().peekable();
        for (first, reader) in &self.segments {
            let column = reader.fast_fields().i64(crate::schema::ID)?;
            let end = first + reader.max_doc() as usize;
            while let Some(position) = positions.next_if(|position| *position < end) {
                let id = column.first(local(position - first));
                ids.extend(id.map(|id| (id, position)));
            }
        }
        Ok(ids)
    }

    /// The documents among `within` that fit. Each one gets its score added.
    /// Other documents can get a score too, so a caller with several branches
    /// uses `apart`.
    fn matches(
        &self,
        node: &Node,
        within: &Bits,
        mut scores: Option<(&mut Vec<f32>, f32)>,
    ) -> Result<Bits, Error> {
        if within.is_empty() {
            return Ok(Bits::new(self.size));
        }
        self.check_time()?;
        fn again<'s>(
            scores: &'s mut Option<(&mut Vec<f32>, f32)>,
        ) -> Option<(&'s mut Vec<f32>, f32)> {
            scores
                .as_mut()
                .map(|(scores, weight)| (&mut **scores, *weight))
        }
        Ok(match node {
            Node::Nothing => Bits::new(self.size),
            Node::All => self.constant(within.clone(), scores),
            Node::Term(places, term) => self.term(*places, term, within, scores)?,
            Node::Sample(candidates) => {
                let query = crate::sample::describe(candidates, |field, word| {
                    self.check_time()?;
                    let count = self.word(field, word)?.len();
                    Ok((count > 0).then(|| self.idf(count)))
                })?;
                self.matches(&query, within, scores)?
            }
            Node::Near(places, term) => self.near(*places, term, within, scores)?,
            Node::Has(field) => {
                let found = self.numbers(*field, within, |_| true)?;
                self.constant(found, scores)
            }
            Node::Range(field, first, last) => {
                let found =
                    self.numbers(*field, within, |number| (*first..=*last).contains(&number));
                self.constant(found?, scores)
            }
            Node::Checksum(pattern) => {
                let mut found = self.scan(self.around.fields.checksum, |checksum| {
                    pattern.matches(checksum)
                })?;
                found.keep(within);
                self.constant(found, scores)
            }
            Node::And(nodes) => {
                let mut found = within.clone();
                // Conditions without a score only make the set smaller.
                let (others, first): (Vec<_>, Vec<_>) =
                    nodes.iter().partition(|node| matches!(node, Node::Not(_)));
                for node in first.into_iter().chain(others) {
                    found = self.matches(node, &found, again(&mut scores))?;
                }
                found
            }
            Node::Or(nodes) => {
                let mut found = Bits::new(self.size);
                for node in nodes {
                    found.add(&self.apart(node, within, again(&mut scores))?);
                }
                found
            }
            Node::Not(node) => {
                let mut found = within.clone();
                found.remove(&self.matches(node, within, None)?);
                found
            }
            Node::Maybe(nodes) => {
                let [node, better] = &**nodes;
                let found = self.matches(node, within, again(&mut scores))?;
                if scores.is_some() {
                    self.apart(better, &found, scores)?;
                }
                found
            }
            Node::Require(nodes) => {
                let [node, required] = &**nodes;
                let found = self.matches(node, within, scores)?;
                self.matches(required, &found, None)?
            }
            Node::Boost(node, boost) => {
                let scores = scores.map(|(scores, weight)| (scores, weight * boost));
                self.matches(node, within, scores)?
            }
            Node::Simple(simple) => self.simple(simple, within, scores)?,
        })
    }

    /// Like `matches`, but only the found documents get a score.
    fn apart(
        &self,
        node: &Node,
        within: &Bits,
        scores: Option<(&mut Vec<f32>, f32)>,
    ) -> Result<Bits, Error> {
        let is_simple = matches!(
            node,
            Node::Term(..) | Node::Near(..) | Node::Range(..) | Node::Has(_) | Node::All
        );
        let (scores, weight) = match scores {
            Some(scores) if !is_simple => scores,
            scores => return self.matches(node, within, scores),
        };
        let mut own = vec![0.0; self.size];
        let found = self.matches(node, within, Some((&mut own, weight)))?;
        for position in found.iter() {
            scores[position] += own[position];
        }
        Ok(found)
    }

    fn constant(&self, found: Bits, scores: Option<(&mut Vec<f32>, f32)>) -> Bits {
        if let Some((scores, weight)) = scores {
            for position in found.iter() {
                scores[position] += weight;
            }
        }
        found
    }

    fn check_time(&self) -> Result<(), Error> {
        match Instant::now() < self.around.until {
            true => Ok(()),
            false => Err(Error::TooExpensive),
        }
    }

    fn numbers(
        &self,
        field: NumberField,
        within: &Bits,
        is_right: impl Fn(i64) -> bool,
    ) -> Result<Bits, Error> {
        let mut found = Bits::new(self.size);
        let mut positions = within.iter().peekable();
        for (first, reader) in &self.segments {
            let column = reader.fast_fields().i64(field.name())?;
            let end = first + reader.max_doc() as usize;
            while let Some(position) = positions.next_if(|position| *position < end) {
                if column.first(local(position - first)).is_some_and(&is_right) {
                    found.insert(position);
                }
            }
        }
        Ok(found)
    }

    fn term(
        &self,
        places: Places,
        term: &Term,
        within: &Bits,
        mut scores: Option<(&mut Vec<f32>, f32)>,
    ) -> Result<Bits, Error> {
        let mut found = Bits::new(self.size);
        for (field, worth) in places.fields() {
            let scores = scores
                .as_mut()
                .map(|(scores, weight)| (&mut **scores, *weight * worth));
            let of_field = match term {
                Term::Word(word) => {
                    let matches = self.word(field, word)?;
                    let idf = self.idf(matches.len());
                    self.scored(field, matches, idf, within, scores)?
                }
                Term::Letter(letter) => {
                    let matches = self.letter(field, letter)?;
                    let idf = self.idf(matches.len());
                    self.scored(field, matches, idf, within, scores)?
                }
                Term::Phrase(phrase) => self.phrase(field, phrase, within, scores)?,
                Term::Pattern(pattern) => {
                    let mut matches = self.pattern(field, pattern)?;
                    matches.keep(within);
                    self.constant(matches, scores)
                }
                Term::Any => {
                    let matches = self.any(field, within)?;
                    self.constant(matches, scores)
                }
            };
            found.add(&of_field);
        }
        Ok(found)
    }

    /// Like `term`, but a word can have a typing error. A document without an
    /// exact match is worth less than all others.
    fn near(
        &self,
        places: Places,
        term: &Term,
        within: &Bits,
        scores: Option<(&mut Vec<f32>, f32)>,
    ) -> Result<Bits, Error> {
        let mut own = vec![0.0; self.size];
        let mut found = self.term(places, term, within, Some((&mut own, 1.0)))?;
        let of_exact = found.iter().map(|position| own[position]);
        let highest = of_exact.fold(2.0 * NEAR, f32::min) / 2.0;
        for (field, _) in places.fields() {
            let mut near = match term {
                Term::Word(word) => self.near_word(field, word)?,
                Term::Phrase(phrase) => self.near_phrase(field, phrase)?,
                _ => continue,
            };
            near.keep(within);
            near.remove(&found);
            let worth = match field {
                TextField::Title => highest,
                _ => highest / 2.0,
            };
            near.iter().for_each(|position| own[position] = worth);
            found.add(&near);
        }
        if let Some((scores, weight)) = scores {
            for position in found.iter() {
                scores[position] += weight * own[position];
            }
        }
        Ok(found)
    }

    /// The allowed documents with a word that is near to this one.
    fn near_word(&self, field: TextField, word: &str) -> Result<Bits, Error> {
        let mut found = Bits::new(self.size);
        if let TextField::NameOf(named) = field {
            for (position, _) in self.named(named, |name| u32::from(name.has_near(word)))? {
                found.insert(position);
            }
            return Ok(found);
        }
        let field = self.around.fields.text(field).words;
        for (first, reader) in &self.segments {
            let index = reader.inverted_index(field)?;
            self.each_near(field, &index, word, |_, info| {
                self.insert_all(&index, info, *first, &mut [&mut found])
            })?;
        }
        Ok(found)
    }

    /// Goes through the near words in one part of the index.
    fn each_near(
        &self,
        field: Field,
        index: &InvertedIndexReader,
        word: &str,
        mut visit: impl FnMut(&[u8], &TermInfo) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let mut stream = index.terms().search(finder(field, word)?).into_stream()?;
        while stream.advance() {
            self.check_time()?;
            visit(stream.key(), stream.value())?;
        }
        Ok(())
    }

    fn near_phrase(&self, field: TextField, phrase: &Phrase) -> Result<Bits, Error> {
        let mut found = Bits::new(self.size);
        if let TextField::NameOf(named) = field {
            let is_there = |name: &Name| u32::from(name.has_near_phrase(phrase));
            for (position, _) in self.named(named, is_there)? {
                found.insert(position);
            }
            return Ok(found);
        }
        let mut candidates = self.allowed.clone();
        let words: HashSet<_> = phrase.tokens.iter().map(|(_, word)| word).collect();
        for word in words {
            if candidates.is_empty() {
                return Ok(found);
            }
            candidates.keep(&match has_near_words(word) {
                true => self.near_word(field, word)?,
                false => positions(self.word(field, word)?, self.size),
            });
        }
        if let Some((_, letter)) = &phrase.letter {
            candidates.keep(&positions(self.letter(field, letter)?, self.size));
        }
        let most = Ord::max(MOST_LISTS / phrase.tokens.len(), 1);
        let mut nearest = HashMap::new();
        for (_, word) in &phrase.tokens {
            if has_near_words(word) && !nearest.contains_key(&**word) {
                nearest.insert(&**word, self.nearest(field, word, &candidates, most)?);
            }
        }
        let mut counts = Vec::new();
        for (number, (first, reader)) in self.segments.iter().enumerate() {
            let near = |word: &str| nearest.get(word).map(|parts| parts[number].clone());
            self.phrase_in(
                field,
                phrase,
                Some(&near),
                &candidates,
                *first,
                reader,
                &mut counts,
            )?;
        }
        Ok(positions(counts, self.size))
    }

    /// The allowed documents with this word, and how often each one has it.
    fn word(&self, field: TextField, word: &str) -> Result<Vec<(usize, u32)>, Error> {
        if let TextField::NameOf(named) = field {
            return self.named(named, |name| name.count_word(word));
        }
        let mut matches = Vec::new();
        let field = self.around.fields.text(field).words;
        for (first, reader) in &self.segments {
            let index = reader.inverted_index(field)?;
            let Some(info) = index.terms().get(word.as_bytes())? else {
                continue;
            };
            self.each_count(&index, &info, *first, |position, count| {
                matches.push((position, count));
            })?;
        }
        Ok(matches)
    }

    /// The same for one Asian letter. Each one begins a token.
    fn letter(&self, field: TextField, letter: &str) -> Result<Vec<(usize, u32)>, Error> {
        if let TextField::NameOf(named) = field {
            return self.named(named, |name| name.count_letter(letter));
        }
        let mut counts = vec![0_u32; self.size];
        for (first, reader) in &self.segments {
            let index = reader.inverted_index(self.around.fields.text(field).words)?;
            let mut stream = index.terms().range().ge(letter).into_stream()?;
            while stream.advance() && stream.key().starts_with(letter.as_bytes()) {
                self.check_time()?;
                self.each_count(&index, stream.value(), *first, |position, count| {
                    counts[position] = counts[position].saturating_add(count);
                })?;
            }
        }
        let counts = counts.into_iter().enumerate();
        Ok(counts.filter(|(_, count)| *count > 0).collect())
    }

    /// Goes through the allowed documents of a word, with the number of times
    /// that each one has it.
    fn each_count(
        &self,
        index: &InvertedIndexReader,
        info: &TermInfo,
        first: usize,
        mut add: impl FnMut(usize, u32),
    ) -> Result<(), Error> {
        let option = IndexRecordOption::WithFreqs;
        let mut postings = index.read_block_postings_from_terminfo(info, option)?;
        while !postings.docs().is_empty() {
            for (document, count) in postings.docs().iter().zip(postings.freqs()) {
                let position = first + *document as usize;
                if self.allowed.contains(position) {
                    add(position, *count);
                }
            }
            postings.advance();
        }
        Ok(())
    }

    /// The names of one kind that the user may know.
    fn names(&self, named: Named) -> Rc<HashMap<i64, Name>> {
        let mut known = self.names.borrow_mut();
        let names = known.entry(named).or_insert_with(|| {
            let names = self.around.names.read(named, self.around.language);
            Rc::new(names)
        });
        Rc::clone(names)
    }

    /// The allowed documents with a right name, and the sum of what `count`
    /// says about their names.
    fn named(
        &self,
        named: Named,
        count: impl Fn(&Name) -> u32,
    ) -> Result<Vec<(usize, u32)>, Error> {
        let names = self.names(named);
        let counts = names.iter().map(|(id, name)| (*id, count(name)));
        let counts: HashMap<_, _> = counts.filter(|(_, count)| *count > 0).collect();
        let mut matches = Vec::new();
        if counts.is_empty() {
            return Ok(matches);
        }
        let mut positions = self.allowed.iter().peekable();
        for (first, reader) in &self.segments {
            let column = reader.fast_fields().i64(named.field())?;
            let end = first + reader.max_doc() as usize;
            while let Some(position) = positions.next_if(|position| *position < end) {
                let ids = column.values_for_doc(local(position - first));
                let count = ids.filter_map(|id| counts.get(&id)).sum();
                if count > 0 {
                    matches.push((position, count));
                }
            }
        }
        Ok(matches)
    }

    /// How near a document with this score is to one with the best score,
    /// between 0 and 1. Each found document has something in common with the
    /// others, so the relation of the scores alone would be too low. It counts as
    /// much as a word that only one document has.
    pub fn relation(&self, score: f32, best: f32) -> f32 {
        let common = self.idf(1);
        (common + score) / (common + best)
    }

    /// How much a word is worth that this many documents have.
    #[expect(clippy::cast_precision_loss, reason = "a score is not exact")]
    fn idf(&self, count: usize) -> f32 {
        let (all, count) = (self.allowed.len() as f32, count as f32);
        ((all - count + 0.5) / (count + 0.5)).ln_1p()
    }

    #[expect(clippy::cast_precision_loss, reason = "a score is not exact")]
    fn scored(
        &self,
        field: TextField,
        matches: Vec<(usize, u32)>,
        worth: f32,
        within: &Bits,
        mut scores: Option<(&mut Vec<f32>, f32)>,
    ) -> Result<Bits, Error> {
        let mut found = Bits::new(self.size);
        let lengths = match (&scores, matches.is_empty()) {
            (Some(_), false) => Some(self.lengths(field)?),
            _ => None,
        };
        for (position, count) in matches {
            if !within.contains(position) {
                continue;
            }
            found.insert(position);
            if let (Some((scores, weight)), Some(lengths)) = (&mut scores, &lengths) {
                let length = lengths.parts[usize::from(lengths.codes[position])];
                let count = count as f32;
                let often = count * (SATURATION + 1.0) / (count + length);
                scores[position] += *weight * worth * often;
            }
        }
        Ok(found)
    }

    #[expect(clippy::cast_precision_loss, reason = "a score is not exact")]
    fn lengths(&self, field: TextField) -> Result<Rc<Lengths>, Error> {
        if let Some(lengths) = self.lengths.borrow().get(&field) {
            return Ok(Rc::clone(lengths));
        }
        let mut codes = vec![0; self.size];
        if let TextField::NameOf(named) = field {
            for (position, length) in self.named(named, Name::length)? {
                codes[position] = FieldNormReader::fieldnorm_to_id(length);
            }
        } else {
            let words = self.around.fields.text(field).words;
            for (first, reader) in &self.segments {
                let norms = reader.get_fieldnorms_reader(words)?;
                for document in 0..reader.max_doc() {
                    codes[first + document as usize] = norms.fieldnorm_id(document);
                }
            }
        }
        let length = |code| FieldNormReader::id_to_fieldnorm(code);
        let of_allowed = self.allowed.iter().map(|position| length(codes[position]));
        let sum: u64 = of_allowed.map(u64::from).sum();
        let average = sum as f32 / self.allowed.len() as f32;
        let mut parts = [0.0; 256];
        for (code, part) in (0..=u8::MAX).zip(&mut parts) {
            let words = length(code) as f32;
            *part = SATURATION * (1.0 - LENGTH + LENGTH * words / average);
        }
        let lengths = Rc::new(Lengths { codes, parts });
        self.lengths.borrow_mut().insert(field, Rc::clone(&lengths));
        Ok(lengths)
    }

    fn phrase(
        &self,
        field: TextField,
        phrase: &Phrase,
        within: &Bits,
        scores: Option<(&mut Vec<f32>, f32)>,
    ) -> Result<Bits, Error> {
        let mut worth = 0.0;
        let mut candidates = self.allowed.clone();
        let words = phrase.tokens.iter().map(|(_, word)| self.word(field, word));
        let letter = phrase.letter.iter();
        let letter = letter.map(|(_, letter)| self.letter(field, letter));
        for matches in words.chain(letter) {
            let matches = matches?;
            worth += self.idf(matches.len());
            candidates.keep(&positions(matches, self.size));
        }
        candidates.keep(within);
        let mut found = Vec::new();
        if let TextField::NameOf(named) = field {
            found = self.named(named, |name| name.count_phrase(phrase))?;
        } else if !candidates.is_empty() {
            for (first, reader) in &self.segments {
                self.phrase_in(field, phrase, None, &candidates, *first, reader, &mut found)?;
            }
        }
        self.scored(field, found, worth, within, scores)
    }

    /// Counts the phrase in the candidates of one part of the index. `near` has
    /// other words of this part that can stand for a word of the phrase.
    #[expect(clippy::too_many_arguments, reason = "all of them are different")]
    fn phrase_in(
        &self,
        field: TextField,
        phrase: &Phrase,
        near: Option<Similar<'_>>,
        candidates: &Bits,
        first: usize,
        reader: &SegmentReader,
        found: &mut Vec<(usize, u32)>,
    ) -> Result<(), Error> {
        let end = first + reader.max_doc() as usize;
        let mut documents = candidates.between(first, end).peekable();
        if documents.peek().is_none() {
            return Ok(());
        }
        let field = self.around.fields.text(field).words;
        let index = reader.inverted_index(field)?;
        // The words of the index that each token stands for. There are several ones
        // for a letter that begins them, and for a word with typing errors.
        let mut words: HashMap<&str, Vec<TermInfo>> = HashMap::new();
        for (_, word) in &phrase.tokens {
            if !words.contains_key(&**word) {
                let infos = match near.and_then(|near| near(word)) {
                    Some(infos) => infos,
                    None => Vec::from_iter(index.terms().get(word.as_bytes())?),
                };
                words.insert(word, infos);
            }
        }
        let mut of_letter = Vec::new();
        if let Some((_, letter)) = &phrase.letter {
            let mut stream = index.terms().range().ge(letter).into_stream()?;
            while stream.advance() && stream.key().starts_with(letter.as_bytes()) {
                of_letter.push(stream.value().clone());
            }
        }
        let tokens = phrase.tokens.iter();
        let tokens = tokens.map(|(distance, word)| (*distance, &words[&**word]));
        let letter = phrase.letter.iter();
        let letter = letter.map(|(distance, _)| (*distance, &of_letter));
        let mut lists = Vec::new();
        for (distance, infos) in tokens.chain(letter) {
            let option = IndexRecordOption::WithFreqsAndPositions;
            let postings = infos.iter();
            let postings = postings.map(|info| index.read_postings_from_terminfo(info, option));
            lists.push((distance, postings.collect::<Result<Vec<_>, _>>()?));
        }
        let (mut ends, mut places, mut next) = (Vec::new(), Vec::new(), Vec::new());
        for (count, position) in documents.enumerate() {
            if near.is_some() || phrase.letter.is_some() || count % WORDS_AT_ONCE == 0 {
                self.check_time()?;
            }
            let document = local(position - first);
            let mut last = None;
            for (distance, lists) in &mut lists {
                places.clear();
                for postings in &mut *lists {
                    if postings.doc() < document {
                        postings.seek(document);
                    }
                    if postings.doc() == document {
                        postings.append_positions_with_offset(0, &mut places);
                    }
                }
                if lists.len() > 1 {
                    places.sort_unstable();
                }
                if let Some(last) = last {
                    let nearest = *distance - last;
                    let farthest = nearest + phrase.reach - 1;
                    reachable(&ends, &places, nearest, farthest, &mut next);
                    std::mem::swap(&mut ends, &mut next);
                } else {
                    std::mem::swap(&mut ends, &mut places);
                }
                last = Some(*distance);
            }
            if !ends.is_empty() {
                let count = u32::try_from(ends.len()).unwrap_or(u32::MAX);
                found.push((position, count));
            }
        }
        Ok(())
    }

    /// The words that are nearest to this one, for each part of the index. They
    /// have the least additional letters. Only words of the candidates count.
    /// Otherwise the words of a hidden document could take their places, and a
    /// user could find out which words it has.
    fn nearest(
        &self,
        field: TextField,
        word: &str,
        candidates: &Bits,
        most: usize,
    ) -> Result<Vec<Vec<TermInfo>>, Error> {
        let field = self.around.fields.text(field).words;
        let mut parts = Vec::new();
        for (first, reader) in &self.segments {
            let index = reader.inverted_index(field)?;
            let mut nearest = BTreeMap::new();
            self.each_near(field, &index, word, |other, info| {
                let key = (other.len(), other.to_vec());
                let farthest = nearest.last_key_value().map(|(key, _)| key);
                let has_place = nearest.len() < most || farthest.is_some_and(|last| key < *last);
                if has_place && self.has_any(&index, info, *first, candidates)? {
                    nearest.insert(key, info.clone());
                    if nearest.len() > most {
                        nearest.pop_last();
                    }
                }
                Ok(())
            })?;
            parts.push(nearest);
        }
        // The limit is for all parts together, because hidden documents have an
        // effect on which documents are in the same part.
        let mut words: Vec<_> = parts.iter().flat_map(BTreeMap::keys).cloned().collect();
        words.sort_unstable();
        words.dedup();
        if let Some(first_far) = words.get(most) {
            for part in &mut parts {
                part.split_off(first_far);
            }
        }
        let parts = parts.into_iter();
        Ok(parts.map(|part| part.into_values().collect()).collect())
    }

    /// Whether one of these documents has the word.
    fn has_any(
        &self,
        index: &InvertedIndexReader,
        info: &TermInfo,
        first: usize,
        documents: &Bits,
    ) -> Result<bool, Error> {
        let mut postings =
            index.read_block_postings_from_terminfo(info, IndexRecordOption::Basic)?;
        while !postings.docs().is_empty() {
            let mut positions = postings.docs().iter().map(|one| first + *one as usize);
            if positions.any(|position| documents.contains(position)) {
                return Ok(true);
            }
            postings.advance();
        }
        Ok(false)
    }

    /// The allowed documents that have a value in this field.
    fn any(&self, field: TextField, within: &Bits) -> Result<Bits, Error> {
        let lengths = self.lengths(field)?;
        let mut found = Bits::new(self.size);
        for position in within
            .iter()
            .filter(|position| lengths.codes[*position] > 0)
        {
            found.insert(position);
        }
        Ok(found)
    }

    fn pattern(&self, field: TextField, pattern: &Pattern) -> Result<Bits, Error> {
        if let TextField::NameOf(named) = field {
            let matches = self.named(named, |name| u32::from(name.fits(pattern)))?;
            let mut found = Bits::new(self.size);
            for (position, _) in matches {
                found.insert(position);
            }
            return Ok(found);
        }
        let forms = self.around.fields.text(field);
        // The base forms, and the words as the text has them.
        let mut found = self.scan(forms.words, |base| pattern.matches_base(base))?;
        if let Some(chunks) = forms.chunks {
            let fixed = pattern.fixed_part();
            found.add(&self.scan(chunks, |chunk| {
                chunk.contains(fixed) && words(chunk).any(|word| pattern.matches(word.text))
            })?);
        }
        Ok(found)
    }

    /// Goes through all words of a field, and returns the allowed documents of
    /// the right ones.
    fn scan(&self, field: Field, is_right: impl Fn(&str) -> bool) -> Result<Bits, Error> {
        let mut documents = Bits::new(self.size);
        for (first, reader) in &self.segments {
            let index = reader.inverted_index(field)?;
            let mut stream = index.terms().stream()?;
            let mut count = 0;
            while stream.advance() {
                count += 1;
                if count % WORDS_AT_ONCE == 0 {
                    self.check_time()?;
                }
                let word = str::from_utf8(stream.key()).unwrap_or_default();
                if is_right(word) {
                    self.insert_all(&index, stream.value(), *first, &mut [&mut documents])?;
                }
            }
        }
        Ok(documents)
    }

    /// Adds the documents of a word to several sets.
    fn insert_all(
        &self,
        index: &InvertedIndexReader,
        info: &TermInfo,
        first: usize,
        sets: &mut [&mut Bits],
    ) -> Result<(), Error> {
        let mut postings =
            index.read_block_postings_from_terminfo(info, IndexRecordOption::Basic)?;
        while !postings.docs().is_empty() {
            for document in postings.docs() {
                let position = first + *document as usize;
                if self.allowed.contains(position) {
                    sets.iter_mut().for_each(|set| set.insert(position));
                }
            }
            postings.advance();
        }
        Ok(())
    }

    fn simple(
        &self,
        simple: &Simple,
        within: &Bits,
        mut scores: Option<(&mut Vec<f32>, f32)>,
    ) -> Result<Bits, Error> {
        if simple.words.is_empty() {
            return Ok(Bits::new(self.size));
        }
        let finder = PartFinder::new(&simple.parts)?;
        let mut of_words = vec![Bits::new(self.size); simple.words.len()];
        for (field, worth) in simple.fields() {
            let of_parts = self.parts(*field, simple, &finder)?;
            for (word, of_word) in simple.words.iter().zip(&mut of_words) {
                let mut found = within.clone();
                for part in &word.parts {
                    found.keep(&of_parts[*part]);
                }
                for letters in &word.letters {
                    if !found.is_empty() {
                        found.keep(&self.letters(*field, letters, &found)?);
                    }
                }
                of_word.add(&found);
                let scores = scores
                    .as_mut()
                    .map(|(scores, weight)| (&mut **scores, *weight * worth));
                self.constant(found, scores);
            }
        }
        let mut all = within.clone();
        for of_word in &of_words {
            all.keep(of_word);
        }
        Ok(all)
    }

    /// The allowed documents with each part.
    fn parts(
        &self,
        field: TextField,
        simple: &Simple,
        finder: &PartFinder,
    ) -> Result<Vec<Bits>, Error> {
        let mut of_parts = vec![Bits::new(self.size); simple.parts.len()];
        let Some(chunks) = self
            .around
            .fields
            .text(field)
            .chunks
            .filter(|_| !of_parts.is_empty())
        else {
            return Ok(of_parts);
        };
        let all = self.allowed.len();
        // A part that is already in all documents needs no more work.
        let mut is_complete = vec![false; of_parts.len()];
        let mut found = Vec::new();
        for (first, reader) in &self.segments {
            let index = reader.inverted_index(chunks)?;
            let mut stream = index.terms().stream()?;
            let mut count = 0;
            while stream.advance() {
                count += 1;
                if count % WORDS_AT_ONCE == 0 {
                    self.check_time()?;
                    for (is_complete, documents) in is_complete.iter_mut().zip(&of_parts) {
                        *is_complete = *is_complete || documents.len() == all;
                    }
                    if is_complete.iter().all(|is_complete| *is_complete) {
                        return Ok(of_parts);
                    }
                }
                let chunk = str::from_utf8(stream.key()).unwrap_or_default();
                finder.find(chunk, &mut found);
                found.retain(|part| !is_complete[*part]);
                if !found.is_empty() {
                    let mut sets: Vec<_> = of_parts
                        .iter_mut()
                        .enumerate()
                        .filter(|(part, _)| found.contains(part))
                        .map(|(_, documents)| documents)
                        .collect();
                    self.insert_all(&index, stream.value(), *first, &mut sets)?;
                }
            }
        }
        Ok(of_parts)
    }

    /// The documents with Asian letters that stand together.
    fn letters(&self, field: TextField, letters: &str, within: &Bits) -> Result<Bits, Error> {
        let letters: Vec<_> = letters.chars().collect();
        let mut pairs = letters.windows(2).map(String::from_iter);
        if letters.len() > 1 {
            let phrase = Phrase {
                tokens: (0..).zip(&mut pairs).collect(),
                letter: None,
                reach: 1,
            };
            return self.phrase(field, &phrase, within, None);
        }
        let matches = self.letter(field, &String::from_iter(letters))?;
        self.scored(field, matches, 0.0, within, None)
    }
}

/// Finds all parts of a simple search in a text at once.
struct PartFinder {
    finder: AhoCorasick,
    must_start: Vec<bool>,
}

impl PartFinder {
    fn new(parts: &[Part]) -> Result<Self, Error> {
        let texts = parts.iter().map(|part| &part.text);
        let finder = AhoCorasick::builder()
            .match_kind(MatchKind::Standard)
            .build(texts)
            .map_err(|_| Error::TooExpensive)?;
        Ok(Self {
            finder,
            must_start: parts.iter().map(|part| part.is_start).collect(),
        })
    }

    fn find(&self, text: &str, found: &mut Vec<usize>) {
        found.clear();
        for part in self.finder.find_overlapping_iter(text) {
            let number = part.pattern().as_usize();
            if found.contains(&number) {
                continue;
            }
            // The piece of a long text does not show what was before it.
            let before = text[..part.start()].chars().next_back();
            let is_start =
                before.is_none_or(|before| before != CONTINUED && !before.is_alphanumeric());
            if is_start || !self.must_start[number] {
                found.push(number);
            }
        }
    }
}

/// Gives all documents that are not exact matches lower scores than the exact
/// ones have. Their own order stays.
fn put_first(exact: &Bits, found: &Bits, scores: &mut [f32]) {
    let mut others = found.clone();
    others.remove(exact);
    if exact.is_empty() || others.is_empty() {
        return;
    }
    let mut lowest = f32::INFINITY;
    for position in exact.iter() {
        scores[position] = scores[position].max(LEAST);
        lowest = lowest.min(scores[position]);
    }
    let highest = others.iter().map(|position| scores[position]);
    let factor = lowest / 2.0 / highest.fold(0.0, f32::max);
    if factor < 1.0 {
        others
            .iter()
            .for_each(|position| scores[position] *= factor);
    }
}

/// The set of these documents.
fn positions(matches: Vec<(usize, u32)>, size: usize) -> Bits {
    let mut documents = Bits::new(size);
    for (position, _) in matches {
        documents.insert(position);
    }
    documents
}

/// The places among `places` that are near enough behind one of `starts`.
pub(crate) fn reachable(
    starts: &[u32],
    places: &[u32],
    nearest: u32,
    farthest: u32,
    found: &mut Vec<u32>,
) {
    found.clear();
    let mut start = 0;
    for place in places {
        while starts
            .get(start)
            .is_some_and(|start| start.saturating_add(farthest) < *place)
        {
            start += 1;
        }
        if starts
            .get(start)
            .is_some_and(|start| start.saturating_add(nearest) <= *place)
        {
            found.push(*place);
        }
    }
}

/// The number of a document in its part of the index.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a part has fewer documents"
)]
fn local(position: usize) -> u32 {
    position as u32
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tantivy::TantivyDocument;

    use super::*;
    use crate::schema::{Entry, tokenizers};

    /// A short word can be near to all words of the index.
    #[test]
    fn the_time_ends_between_two_near_words() {
        let fields = Fields::new();
        let mut engine = tantivy::Index::create_in_ram(fields.schema.clone());
        engine.set_tokenizers(tokenizers(None));
        let writer = engine.writer_with_num_threads::<TantivyDocument>(1, 16 << 20);
        let mut writer = writer.unwrap();
        let entry = Entry {
            id: 1,
            content: "zebra".into(),
            ..Entry::default()
        };
        writer.add_document(fields.document(&entry)).unwrap();
        writer.commit().unwrap();
        let searcher = engine.reader().unwrap().searcher();
        let names = Names::default();
        let near = |until| {
            let around = Around {
                fields: &fields,
                language: None,
                names: &names,
                until,
            };
            let space = Space::new(searcher.segment_readers(), around, |_| true).unwrap();
            space.near_word(TextField::Content, "zebre")
        };
        let later = near(Instant::now() + Duration::from_secs(60));
        assert_eq!(later.unwrap().len(), 1);
        let now = near(Instant::now());
        assert!(matches!(now, Err(Error::TooExpensive)));
    }

    #[test]
    fn a_place_can_be_near_enough() {
        let near = |starts: &[u32], places: &[u32], nearest, farthest| {
            let mut found = Vec::new();
            reachable(starts, places, nearest, farthest, &mut found);
            found
        };
        assert_eq!(near(&[1, 9], &[0, 2, 3, 10], 1, 1), [2, 10]);
        assert_eq!(near(&[1, 9], &[0, 2, 3, 12], 1, 2), [2, 3]);
        assert_eq!(near(&[4], &[5, 6], 2, 2), [6]);
    }

    #[test]
    fn a_number_can_need_a_start() {
        let part = |text: &str, is_start| Part {
            text: text.into(),
            is_start,
        };
        let finder = PartFinder::new(&[part("67", true), part("8", false)]).unwrap();
        let find = |text: &str| {
            let mut found = Vec::new();
            finder.find(text, &mut found);
            found
        };
        assert_eq!(find("6789"), [0, 1]);
        assert_eq!(find("a-67"), [0]);
        assert_eq!(find("5678"), [1]);
        assert!(find("\u{1}67").is_empty());
    }
}
