//! Reads the query language. Input that has no clear meaning is not an error
//! here, because old saved views have it: a missing bracket is there in
//! thought, and an operator without a neighbor is a word.

use depaper_texts::Text;

use super::values::{self, Field, Range};
use super::{Context, Node, Phrase, Places, Term, TextField, dates};
use crate::Named;
use crate::pattern::{Pattern, end_of_word};
use crate::text::{base_form, folded, words};

/// How deep brackets can be inside of each other.
const DEEPEST: usize = 200;

/// The largest number behind `^`.
const LARGEST_BOOST: f32 = 1000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operator {
    And,
    Or,
    Not,
    AndNot,
    AndMaybe,
    Require,
}

const OPERATORS: [(&str, Operator); 6] = [
    ("AND", Operator::And),
    ("OR", Operator::Or),
    ("NOT", Operator::Not),
    ("ANDNOT", Operator::AndNot),
    ("ANDMAYBE", Operator::AndMaybe),
    ("REQUIRE", Operator::Require),
];

type FieldName = Option<(&'static str, Field)>;

#[derive(Clone, Debug)]
enum Token<'a> {
    Open,
    /// It can have a boost.
    Close(Option<f32>),
    Operator(Operator, &'a str),
    /// Something with a meaning of its own, or nothing for punctuation.
    Value(Option<Node>),
}

pub(super) fn read(text: &str, context: &Context) -> Result<Node, Vec<Text>> {
    let mut lexer = Lexer {
        rest: text,
        context,
        fields: Vec::new(),
        tokens: Vec::new(),
        problems: Vec::new(),
    };
    lexer.run();
    if !lexer.problems.is_empty() {
        return Err(lexer.problems);
    }
    let mut parser = Parser {
        tokens: &lexer.tokens,
        context,
    };
    let mut nodes = Vec::new();
    while !parser.tokens.is_empty() {
        nodes.extend(parser.sequence());
        // A closing bracket without an opening one.
        parser.next();
    }
    Ok(all(nodes).unwrap_or(Node::Nothing))
}

struct Lexer<'a, 'c> {
    rest: &'a str,
    context: &'c Context,
    /// The field of each open bracket.
    fields: Vec<FieldName>,
    tokens: Vec<Token<'a>>,
    problems: Vec<Text>,
}

impl<'a> Lexer<'a, '_> {
    fn run(&mut self) {
        loop {
            // A comma works like a space, except inside of a word.
            let is_between = |character: char| character.is_whitespace() || character == ',';
            self.rest = self.rest.trim_start_matches(is_between);
            if self.rest.is_empty() {
                return;
            }
            // `-tag:inbox` and `+"annual report"`: a sign has no effect.
            let unsigned = self.rest.trim_start_matches(is_sign);
            let has_sign = unsigned.len() < self.rest.len();
            self.rest = unsigned;
            let first = unsigned.chars().next();
            let Some(first) = first.filter(|first| !(has_sign && is_between(*first))) else {
                self.tokens.push(Token::Value(None));
                continue;
            };
            if first == ')' {
                self.rest = &self.rest[1..];
                let boost = self.boost();
                self.fields.pop();
                self.tokens.push(Token::Close(boost));
                continue;
            }
            if let Some(rest) = everything(self.rest) {
                self.rest = rest;
                self.value(Some(Node::All));
                continue;
            }
            let mut named = self.fields.last().copied().flatten();
            if let Some((name, field, length)) = values::field(self.rest) {
                named = Some((name, field));
                self.rest = &self.rest[length..];
            } else if let Some((name, operator)) = self.operator().filter(|_| !has_sign) {
                self.rest = &self.rest[name.len()..];
                self.tokens.push(Token::Operator(operator, name));
                continue;
            }
            match self.rest.chars().next() {
                Some('(') => {
                    self.rest = &self.rest[1..];
                    if self.fields.len() == DEEPEST {
                        let brackets = DEEPEST;
                        self.problems.push(Text::QueryBrackets { brackets });
                        return;
                    }
                    self.fields.push(named);
                    self.tokens.push(Token::Open);
                }
                Some(quote @ ('"' | '\'')) => self.phrase(quote, named),
                Some('[' | '{') if named.is_some() && self.is_range(named) => {
                    self.range(named);
                }
                _ => self.word(named),
            }
        }
    }

    fn value(&mut self, node: Option<Node>) {
        let boost = self.boost();
        let node = match (node, boost) {
            (Some(node), Some(boost)) => Some(Node::Boost(Box::new(node), boost)),
            (node, _) => node,
        };
        self.tokens.push(Token::Value(node));
    }

    fn result(&mut self, node: Result<Option<Node>, Text>) {
        match node {
            Ok(node) => self.value(node),
            Err(problem) => {
                if !self.problems.contains(&problem) {
                    self.problems.push(problem);
                }
                self.boost();
            }
        }
    }

    /// An operator stands alone between spaces and brackets.
    fn operator(&self) -> Option<(&'a str, Operator)> {
        let end = self
            .rest
            .find(|character: char| !character.is_ascii_uppercase());
        let name = &self.rest[..end.unwrap_or(self.rest.len())];
        let next = self.rest[name.len()..].chars().next();
        if next.is_some_and(|next| !next.is_whitespace() && !matches!(next, '(' | ')')) {
            return None;
        }
        let mut operators = OPERATORS.iter();
        let (_, operator) = operators.find(|(operator, _)| *operator == name)?;
        Some((name, *operator))
    }

    /// `^2` directly behind something.
    fn boost(&mut self) -> Option<f32> {
        let (boost, rest) = boost(self.rest)?;
        self.rest = rest;
        Some(boost)
    }

    fn phrase(&mut self, quote: char, named: FieldName) {
        let inside = &self.rest[1..];
        let (inside, rest) = inside.split_once(quote).unwrap_or((inside, ""));
        self.rest = rest;
        let mut reach = 1;
        if let Some(number) = self.rest.strip_prefix('~') {
            let end = number.find(|character: char| !character.is_ascii_digit());
            let (number, rest) = number.split_at(end.unwrap_or(number.len()));
            if !number.is_empty() {
                reach = number.parse().unwrap_or(u32::MAX).max(1);
                self.rest = rest;
            }
        }
        let node = match named {
            None => Ok(phrase(Places::Usual, inside, reach, self.context)),
            Some((_, Field::Text(field))) => Ok(self.visible(
                field,
                phrase(self.places(field), inside, reach, self.context),
            )),
            Some((name, field)) => self.plain_value(name, field, inside, true).map(Some),
        };
        self.result(node);
    }

    /// A bracket opens a range, except one that is a set of characters for a
    /// text.
    fn is_range(&self, named: FieldName) -> bool {
        let is_text = matches!(named, Some((_, Field::Text(_) | Field::Checksum)));
        !(is_text && end_of_word(self.rest) > 0)
    }

    fn range(&mut self, named: FieldName) {
        let Some((name, field)) = named else {
            return;
        };
        let start = self.rest;
        let Some(end) = start.find([']', '}']) else {
            self.rest = "";
            let (field, range) = (name.into(), start.into());
            return self.result(Err(Text::QueryRangeOpen { field, range }));
        };
        let inside = &start[1..end];
        let written = &start[..=end];
        self.rest = &start[end + 1..];
        let Some((first, last)) = ends(inside) else {
            let (field, text) = (name.into(), written.into());
            return self.result(Err(Text::QueryNoRange { field, text }));
        };
        let range = Range {
            start: first,
            end: last,
            includes: [start.starts_with('['), start[end..].starts_with(']')],
        };
        let node = match field {
            Field::Number(field) => values::number_range(name, field, &range)
                .map(|node| self.visible_number(field, node)),
            Field::Date(field) => values::date_range(name, field, &range, &self.context.now),
            Field::Text(_) | Field::Checksum => Err(Text::QueryRangeOfText {
                field: name.into(),
                range: written.into(),
            }),
        };
        self.result(node.map(Some));
    }

    fn word(&mut self, named: FieldName) {
        let context = self.context;
        let end = self
            .rest
            .find(|character: char| character.is_whitespace() || matches!(character, '(' | ')'));
        let mut text = &self.rest[..end.unwrap_or(self.rest.len())];
        let is_text = matches!(named, None | Some((_, Field::Text(_) | Field::Checksum)));
        if !is_text {
            let is_date = matches!(named, Some((_, Field::Date(_))));
            if let Some((name, Field::Date(_))) = named
                && let Some(value) = dates::without_quotes(self.rest, &context.now)
            {
                self.rest = &self.rest[value.len()..];
                let (field, text) = (name.into(), value.into());
                return self.result(Err(Text::QueryQuotesMissing { field, text }));
            }
            // The comma in `created:24,dec` belongs to the date.
            let is_whole = is_date && text.contains(',');
            if !(is_whole && dates::read(text, &context.now, false).is_some()) {
                text = &self.rest[..end_of_value(self.rest, is_date)];
            }
            // `created:previous month`
            let after = &self.rest[text.len()..];
            let second = after.trim_start();
            let end = second.find(|character: char| !character.is_alphabetic());
            let second = &second[..end.unwrap_or(second.len())];
            if after.starts_with(' ') && is_date && dates::has_two_words(text, second) {
                let length = self.rest.len() - after.trim_start().len() + second.len();
                text = &self.rest[..length];
            }
        }
        // `invoice,created:2005`
        for (comma, _) in text.match_indices(',') {
            let after = &self.rest[comma + 1..];
            if values::field(after).is_some() {
                text = &text[..comma];
                break;
            }
        }
        if let Some(start) = text.rfind('^')
            && boost(&text[start..]).is_some_and(|(_, rest)| rest.is_empty())
        {
            text = &text[..start];
        }
        self.rest = &self.rest[text.len()..];
        let node = match named {
            None => Ok(term(Places::Usual, text, context)),
            Some((name, Field::Text(field))) => {
                match field.allows_patterns() || !Pattern::has_wildcard(text) {
                    true => Ok(self.visible(field, term(self.places(field), text, context))),
                    false => Err(Text::QueryWildcard {
                        field: name.into(),
                        text: text.into(),
                    }),
                }
            }
            Some((name, field)) => self.plain_value(name, field, text, false).map(Some),
        };
        self.result(node);
    }

    /// A value of a field without words.
    fn plain_value(
        &self,
        name: &str,
        field: Field,
        text: &str,
        is_quoted: bool,
    ) -> Result<Node, Text> {
        match field {
            Field::Number(field) => {
                let node = values::number(name, field, text)?;
                Ok(self.visible_number(field, node))
            }
            Field::Date(field) => values::date(name, field, text, &self.context.now, is_quoted),
            Field::Checksum | Field::Text(_) => Ok(Node::Checksum(Pattern::read(text, None))),
        }
    }

    /// Where the search looks for a field that somebody names.
    fn places(&self, field: TextField) -> Places {
        match field == TextField::CustomValue && self.context.sees_custom_fields {
            true => Places::CustomValues,
            false => Places::One(field),
        }
    }

    /// Nobody learns anything about notes without the permission.
    fn visible(&self, field: TextField, node: Option<Node>) -> Option<Node> {
        let is_note = matches!(
            field,
            TextField::Note | TextField::NameOf(Named::NoteAuthor)
        );
        match is_note && !self.context.sees_notes {
            true => Some(Node::Nothing),
            false => node,
        }
    }

    fn visible_number(&self, field: super::NumberField, node: Node) -> Node {
        match field == super::NumberField::NoteCount && !self.context.sees_notes {
            true => Node::Nothing,
            false => node,
        }
    }
}

/// Whether a character has no meaning at the start of a word.
fn is_sign(character: char) -> bool {
    let has_meaning = matches!(character, '(' | ')' | '"' | '\'' | '*' | '?' | '[' | ',');
    !has_meaning && !character.is_alphanumeric() && !character.is_whitespace()
}

/// Where a date or a number ends. A second one behind a comma or behind `to`
/// belongs to it, and makes it wrong. Otherwise a user who forgets the brackets
/// of a range gets an empty result, and does not know why.
fn end_of_value(text: &str, is_date: bool) -> usize {
    let end = |start: usize| {
        let end = text[start..]
            .find(|character: char| character.is_whitespace() || matches!(character, '(' | ')'));
        end.map_or(text.len(), |end| start + end)
    };
    let word = end(0);
    let (value, second) = match text[..word].split_once(',') {
        Some((value, _)) => (value.len(), Some(&text[value.len() + 1..])),
        None => {
            let next = text[word..].trim_start();
            let is_to = |next: &&str| is_date && next[..2].eq_ignore_ascii_case("to");
            let next = Some(next)
                .filter(|next| next.is_char_boundary(2))
                .filter(is_to);
            let behind = next.map(|next| &next[2..]);
            (
                word,
                behind.filter(|behind| behind.starts_with(char::is_whitespace)),
            )
        }
    };
    let second = second.map_or("", str::trim_start);
    match second.starts_with(|first: char| first.is_ascii_digit()) {
        true => end(text.len() - second.len()),
        false => value,
    }
}

/// `*:*`, and the text behind it.
fn everything(text: &str) -> Option<&str> {
    let rest = text.strip_prefix("*:*")?;
    let ends = |next: char| next.is_whitespace() || matches!(next, ')' | '^' | ',');
    rest.chars().next().is_none_or(ends).then_some(rest)
}

/// The words of `[fox]`. Whoever copies them from a text does not look for a word
/// of one letter. `[a-f]` and `[!a-f]` are sets of characters.
fn in_brackets(text: &str) -> Option<&str> {
    let inside = text.strip_prefix('[')?.strip_suffix(']')?;
    let letters: Vec<_> = inside.trim_start_matches('!').chars().collect();
    let is_set = matches!(*letters, [_, '-', _]) || inside.contains('[');
    (!is_set).then_some(inside)
}

/// Splits `a to b`, `a to` and `to b`.
fn ends(text: &str) -> Option<(&str, &str)> {
    let mut words = text.match_indices(|character: char| "tT".contains(character));
    let (position, _) = words.find(|(position, _)| {
        let is_word = text
            .get(*position..position + 2)
            .is_some_and(|word| word.eq_ignore_ascii_case("to"));
        let before = text[..*position].chars().next_back();
        let is_apart = |next: Option<char>| next.is_none_or(char::is_whitespace);
        is_word && is_apart(before) && is_apart(text[position + 2..].chars().next())
    })?;
    Some((text[..position].trim(), text[position + 2..].trim()))
}

fn boost(text: &str) -> Option<(f32, &str)> {
    let number = text.strip_prefix('^')?;
    let is_number = |character: char| character.is_ascii_digit() || character == '.';
    let end = number.find(|character| !is_number(character));
    let (number, rest) = number.split_at(end.unwrap_or(number.len()));
    let ends = |next: char| next.is_whitespace() || matches!(next, '(' | ')' | ',');
    let boost: f32 = number.parse().ok()?;
    let is_last = rest.chars().next().is_none_or(ends);
    is_last.then_some((boost.clamp(0.0, LARGEST_BOOST), rest))
}

/// The conditions for a word in the query. It can have several parts.
fn term(places: Places, text: &str, context: &Context) -> Option<Node> {
    if Pattern::is_everything(text) {
        return Some(Node::Term(places, Term::Any));
    }
    if !Pattern::has_wildcard(text) {
        return all(words_of(places, text, context));
    }
    let mut nodes = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let end = end_of_word(rest);
        let (word, others) = rest.split_at(Ord::max(end, first.len_utf8()));
        rest = others;
        if Pattern::is_everything(word) {
            continue;
        }
        let word = in_brackets(word).unwrap_or(word);
        let is_asian = words(word).any(|word| word.is_asian);
        if Pattern::has_wildcard(word) && !is_asian {
            let pattern = Pattern::read(word, context.language);
            nodes.push(Node::Term(places, Term::Pattern(pattern)));
        } else {
            nodes.extend(words_of(places, word, context));
        }
    }
    all(nodes)
}

fn words_of(places: Places, text: &str, context: &Context) -> Vec<Node> {
    let nodes = words(text).filter_map(|word| {
        let folded = folded(word.text);
        if word.is_asian {
            let letters: Vec<_> = folded.chars().collect();
            let tokens = pairs(&letters, 0);
            let term = match tokens.is_empty() {
                true => Term::Letter(folded),
                false => Term::Phrase(Phrase {
                    tokens,
                    letter: None,
                    reach: 1,
                }),
            };
            return Some(Node::Term(places, term));
        }
        let base = base_form(context.language, &folded)?;
        Some(Node::Term(places, Term::Word(base)))
    });
    nodes.collect()
}

/// The tokens of an Asian word that the index has for all of its letters.
fn pairs(letters: &[char], first: u32) -> Vec<(u32, String)> {
    let pairs = letters.windows(2).map(|pair| pair.iter().collect());
    (first..).zip(pairs).collect()
}

fn phrase(places: Places, text: &str, reach: u32, context: &Context) -> Option<Node> {
    let mut tokens = Vec::new();
    // One letter alone. If a word follows, no other letter is between them.
    let mut letter = None;
    let mut position = 0;
    for word in words(text) {
        let folded = folded(word.text);
        tokens.extend(letter.take());
        if word.is_asian {
            let letters: Vec<_> = folded.chars().collect();
            match &*letters {
                [_] => letter = Some((position, folded)),
                letters => tokens.extend(pairs(letters, position)),
            }
            position += u32::try_from(letters.len()).unwrap_or(0);
        } else if let Some(base) = base_form(context.language, &folded) {
            tokens.push((position, base));
            position += 1;
        }
    }
    let term = match (tokens.len(), letter) {
        (0, letter) => Term::Letter(letter?.1),
        (1, None) => Term::Word(tokens.remove(0).1),
        (_, letter) => Term::Phrase(Phrase {
            tokens,
            letter,
            reach,
        }),
    };
    Some(Node::Term(places, term))
}

/// The conditions together. The same one several times counts several times for
/// the score, and costs the time of one.
fn all(nodes: Vec<Node>) -> Option<Node> {
    let mut different: Vec<(Node, f32)> = Vec::new();
    for node in nodes {
        match different.iter_mut().find(|(known, _)| *known == node) {
            Some((_, count)) => *count += 1.0,
            None => different.push((node, 1.0)),
        }
    }
    let nodes = different.into_iter().map(|(node, count)| match count {
        1.0 => node,
        count => Node::Boost(Box::new(node), count),
    });
    let mut nodes: Vec<_> = nodes.collect();
    match nodes.len() {
        0 | 1 => nodes.pop(),
        _ => Some(Node::And(nodes)),
    }
}

struct Parser<'t, 'a, 'c> {
    tokens: &'t [Token<'a>],
    context: &'c Context,
}

impl Parser<'_, '_, '_> {
    fn next(&mut self) {
        self.tokens = self.tokens.get(1..).unwrap_or_default();
    }

    /// Whether an operator with a right side comes next. If so, it is behind
    /// the parser.
    fn takes(&mut self, wanted: &[Operator]) -> Option<Operator> {
        let [Token::Operator(operator, _), next, ..] = self.tokens else {
            return None;
        };
        if !wanted.contains(operator) || matches!(next, Token::Close(_)) {
            return None;
        }
        self.next();
        Some(*operator)
    }

    /// Everything up to a closing bracket. A space binds less than all
    /// operators.
    fn sequence(&mut self) -> Option<Node> {
        let mut nodes = Vec::new();
        while !matches!(self.tokens, [] | [Token::Close(_), ..]) {
            nodes.extend(self.alternatives());
        }
        all(nodes)
    }

    fn alternatives(&mut self) -> Option<Node> {
        let mut nodes: Vec<_> = self.conditions().into_iter().collect();
        while self.takes(&[Operator::Or]).is_some() {
            nodes.extend(self.conditions());
        }
        match nodes.len() {
            0 | 1 => nodes.pop(),
            _ => Some(Node::Or(nodes)),
        }
    }

    fn conditions(&mut self) -> Option<Node> {
        use Operator::{And, AndMaybe, AndNot, Require};
        let mut left = self.condition();
        while let Some(operator) = self.takes(&[And, AndNot, AndMaybe, Require]) {
            let right = self.condition();
            left = match (left, right) {
                (Some(left), Some(right)) => Some(match operator {
                    AndMaybe => Node::Maybe(Box::new([left, right])),
                    Require => Node::Require(Box::new([left, right])),
                    AndNot => both(left, Node::Not(Box::new(right))),
                    _ => both(left, right),
                }),
                // Punctuation has no meaning.
                (left, right) => left.or(match operator {
                    AndNot => right.map(|right| Node::Not(Box::new(right))),
                    _ => right,
                }),
            };
        }
        left
    }

    fn condition(&mut self) -> Option<Node> {
        let mut is_negated = false;
        while self.takes(&[Operator::Not]).is_some() {
            is_negated = !is_negated;
        }
        let node = self.single();
        match is_negated {
            true => node.map(|node| Node::Not(Box::new(node))),
            false => node,
        }
    }

    fn single(&mut self) -> Option<Node> {
        let token = self.tokens.first()?.clone();
        match token {
            Token::Value(node) => {
                self.next();
                node
            }
            Token::Operator(_, name) => {
                self.next();
                all(words_of(Places::Usual, name, self.context))
            }
            Token::Open => {
                self.next();
                let node = self.sequence();
                let boost = match self.tokens.first() {
                    Some(Token::Close(boost)) => *boost,
                    _ => None,
                };
                self.next();
                match (node, boost) {
                    (Some(node), Some(boost)) => Some(Node::Boost(Box::new(node), boost)),
                    (node, _) => node,
                }
            }
            Token::Close(_) => None,
        }
    }
}

/// Adds a condition to others without another level.
fn both(left: Node, right: Node) -> Node {
    match left {
        Node::And(mut nodes) => {
            nodes.push(right);
            Node::And(nodes)
        }
        left => Node::And(vec![left, right]),
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write;

    use super::*;
    use crate::Language;

    fn context() -> Context {
        Context {
            language: Some(Language::English),
            now: "2026-05-06T10:20:30+02:00[Europe/Berlin]".parse().unwrap(),
            sees_notes: true,
            sees_custom_fields: true,
            is_tolerant: false,
        }
    }

    /// A short form of the tree. Words without a field are as they are.
    fn shown(node: &Node) -> String {
        let list = |name: &str, nodes: &[Node]| {
            let nodes: Vec<_> = nodes.iter().map(shown).collect();
            format!("{name}({})", nodes.join(" "))
        };
        match node {
            Node::Nothing => "nothing".into(),
            Node::All => "all".into(),
            Node::Term(places, term) => {
                let mut text = match places {
                    Places::Usual => String::new(),
                    Places::CustomValues => "CustomValues:".into(),
                    Places::One(field) => format!("{field:?}:"),
                };
                match term {
                    Term::Word(word) => text.push_str(word),
                    Term::Letter(letter) => write!(text, "{letter}?").unwrap(),
                    Term::Any => text.push('*'),
                    Term::Pattern(pattern) => {
                        write!(text, "~{}", pattern.fixed_part()).unwrap();
                    }
                    Term::Phrase(phrase) => {
                        let tokens = phrase.tokens.iter();
                        let tokens: Vec<_> =
                            tokens.map(|(at, word)| format!("{at}{word}")).collect();
                        let letter = phrase.letter.iter();
                        let letter = letter.map(|(at, letter)| format!(" {at}{letter}?"));
                        let tokens = tokens.join(" ") + &letter.collect::<String>();
                        write!(text, "\"{tokens}\"{}", phrase.reach).unwrap();
                    }
                }
                text
            }
            Node::Near(..) => unreachable!("the parser knows only exact words"),
            Node::Has(field) => format!("{field:?}:*"),
            Node::Range(field, from, to) => format!("{field:?}:{from}..{to}"),
            Node::Checksum(pattern) => format!("checksum:{}", pattern.fixed_part()),
            Node::And(nodes) => list("and", nodes),
            Node::Or(nodes) => list("or", nodes),
            Node::Not(node) => list("not", std::slice::from_ref(node)),
            Node::Maybe(nodes) => list("maybe", &**nodes),
            Node::Require(nodes) => list("require", &**nodes),
            Node::Boost(node, boost) => format!("{}^{boost}", shown(node)),
            Node::Simple(_) => unreachable!("a query has no simple search"),
            Node::Sample(_) => unreachable!("a query string cannot refer to a sample"),
        }
    }

    fn tree(text: &str) -> String {
        match read(text, &context()) {
            Ok(node) => shown(&node),
            Err(problems) => format!("{} problems", problems.len()),
        }
    }

    #[test]
    fn operators_bind_in_their_order() {
        for (query, expected) in [
            ("a b", "and(a b)"),
            ("a AND b OR c", "or(and(a b) c)"),
            ("x a OR b", "and(x or(a b))"),
            ("NOT a AND b", "and(not(a) b)"),
            ("a ANDNOT b", "and(a not(b))"),
            ("a ANDMAYBE b", "maybe(a b)"),
            ("a REQUIRE b", "require(a b)"),
            ("a NOT (b OR c)", "and(a not(or(b c)))"),
            ("(a b)^2 c", "and(and(a b)^2 c)"),
            ("a^2.5 OR b", "or(a^2.5 b)"),
            ("NOT NOT a", "a"),
            ("a OR b OR c", "or(a b c)"),
            ("a a b", "and(a^2 b)"),
        ] {
            assert_eq!(tree(query), expected, "{query}");
        }
    }

    #[test]
    fn unclear_input_is_no_error() {
        for (query, expected) in [
            ("a AND", "and(a and)"),
            ("OR a", "and(or a)"),
            ("NOT", "not"),
            ("a or b", "and(a or b)"),
            ("(((a", "a"),
            ("a) b", "and(a b)"),
            ("\"a b", "\"0a 1b\"1"),
            ("a && b || c", "and(a b c)"),
            ("+a -b", "and(a b)"),
            ("-title:a", "Title:a"),
            ("(+title:a) !-title:b*", "and(Title:a Title:~b)"),
            ("-\"a b\"", "\"0a 1b\"1"),
            ("-*:*", "all"),
            ("-asn:1", "SerialNumber:1..1"),
            ("a -NOT b", "and(a not b)"),
            ("a AND -", "a"),
            ("a - b", "and(a b)"),
            ("^2", "2"),
            (",.", "nothing"),
            ("", "nothing"),
            ("()", "nothing"),
            ("NOT ,", "not"),
            ("a^b", "and(a b)"),
            ("don't", "and(don t)"),
            ("a,b", "and(a b)"),
        ] {
            assert_eq!(tree(query), expected, "{query}");
        }
    }

    #[test]
    fn fields_have_names() {
        for (query, expected) in [
            ("title:a b", "and(Title:a b)"),
            ("title:(a OR b)", "or(Title:a Title:b)"),
            ("title:(a tag:b)", "and(Title:a NameOf(Tag):b)"),
            ("tag:a,b", "and(NameOf(Tag):a NameOf(Tag):b)"),
            ("a,tag:b", "and(a NameOf(Tag):b)"),
            ("type:a", "NameOf(DocumentType):a"),
            ("path:a", "NameOf(StoragePath):a"),
            ("notes:a", "Note:a"),
            (
                "custom_fields.name:\"a b\"",
                "NameOf(CustomField):\"0a 1b\"1",
            ),
            ("Title:a", "and(titl a)"),
            ("title: a", "and(titl a)"),
            ("owner:a", "and(owner a)"),
            ("asn:5", "SerialNumber:5..5"),
            ("asn:*", "SerialNumber:*"),
            ("asn:{5 to 9]", "SerialNumber:6..9"),
            ("asn:[to 9}", "SerialNumber:0..8"),
            ("asn:[9 TO 5]", "nothing"),
            ("num_notes:[1 to]", "NoteCount:1..9223372036854775807"),
            ("checksum:05C6*", "checksum:05c6"),
            ("tag:*", "NameOf(Tag):*"),
            ("*", "*"),
            ("*:*", "all"),
        ] {
            assert_eq!(tree(query), expected, "{query}");
        }
    }

    #[test]
    fn dates_become_days_and_moments() {
        for (query, expected) in [
            ("created:1970", "Created:0..364"),
            ("created:1970,a", "and(Created:0..364 a)"),
            ("created:1970, a", "and(Created:0..364 a)"),
            ("created:1970,", "Created:0..364"),
            ("created:1970 to a", "and(Created:0..364 to a)"),
            ("created:1970 a 1971", "and(Created:0..364 a 1971)"),
            ("created:midnight", "Created:20579..20579"),
            ("a,created:1970", "and(a Created:0..364)"),
            ("created:[1970-01-05 to 1970-01-02]", "Created:1..4"),
            ("created:{1970-01-02 to 1970-01-03}", "Created:1..2"),
            ("created:[1971 to]", "Created:365..9223372036854775807"),
            ("created:this week a", "and(Created:20577..20583 a)"),
            ("created:[-1 week to now]", "Created:20572..20579"),
            (
                "created:[previous month to 'today']",
                "Created:20544..20579",
            ),
            ("created:\"last monday\"", "Created:20577..20577"),
            ("created:december a", "and(Created:20788..20818 a)"),
            ("created:today 2005", "and(Created:20579..20579 2005)"),
            ("created:january,1970", "Created:0..30"),
            ("created:2,jan,1970 a", "and(Created:1..1 a)"),
            (
                "created:jan,2,1970,tag:a",
                "and(Created:1..1 NameOf(Tag):a)",
            ),
            ("created:may,6^2", "Created:20579..20579^2"),
            ("created:\"6 may\" a", "and(Created:20579..20579 a)"),
            ("created:[2 jan, 1970 to jan 5, 1970]", "Created:1..4"),
            ("created:december,a", "and(Created:20788..20818 a)"),
            ("created:[2005 to 9999]", "Created:12784..2932895"),
            ("added:1970-01-02", "Added:82800000000..169199999999"),
            (
                "added:\"1970-01-02T00:00:00Z\"",
                "Added:86400000000..86400999999",
            ),
        ] {
            assert_eq!(tree(query), expected, "{query}");
        }
    }

    #[test]
    fn phrases_and_patterns() {
        for (query, expected) in [
            ("\"quick foxes\"~2", "\"0quick 1fox\"2"),
            ("'a b' c", "and(\"0a 1b\"1 c)"),
            ("\"a\"", "a"),
            ("ORD-2003", "and(ord 2003)"),
            ("light*", "~light"),
            ("title:*house", "Title:~house"),
            ("A-13*", "and(a ~13)"),
            ("[kl]ettle", "~ettl"),
            ("title:201[2-9]", "Title:~201"),
            // Nobody looks for a word of one letter in this way.
            ("[fox]", "fox"),
            ("a [fox-dog]^2", "and(a and(fox dog)^2)"),
            ("title:[fox]", "Title:fox"),
            ("tag:[a] b", "and(NameOf(Tag):a b)"),
            ("[a-f]", "~"),
            ("[!a-f]", "~"),
            ("[!ab]", "ab"),
            ("title:[!a]", "Title:a"),
            ("[!ab]c", "~c"),
            ("東京都", "\"0東京 1京都\"1"),
            ("東", "東?"),
            ("\"東\"", "東?"),
            ("2020東", "and(2020 東?)"),
            ("\"東京 2020\"", "\"0東京 22020\"1"),
            ("\"第3回\"", "\"0第 13 2回?\"1"),
        ] {
            let expected = expected.replace("~ettl", "~ettle");
            assert_eq!(tree(query), expected, "{query}");
        }
    }

    #[test]
    fn each_wrong_value_has_a_text() {
        for (query, count) in [
            ("title:[a to b] asn:abc", 2),
            ("created:foo asn:abc", 2),
            ("created:[", 1),
            ("created:2024 TO 2025", 1),
            ("created:2024 to 2025 a", 1),
            ("created:2024,2025", 1),
            ("created:2024, 2025", 1),
            ("asn:1,2", 1),
            ("created:202*", 1),
            ("created:*", 1),
            ("created:next month", 1),
            ("created:december 2026", 1),
            ("created:december 12 2019", 1),
            ("created:december 12", 1),
            ("created:24 dec a", 1),
            ("created:december,2019,a", 1),
            ("created:december, 2019", 1),
            ("created:12 december 2019 a", 1),
            ("created:last monday,a", 1),
            ("(created:-1 week)", 1),
            ("created:2005-03-04 15:30", 1),
            ("created:0000", 1),
            ("asn:>100", 1),
            ("asn:-5", 1),
            ("asn:1.5", 1),
            ("asn:99999999999999999999", 1),
            ("asn:1*", 1),
            ("notes.note:zeb*", 1),
            ("notes:*", 1),
            ("custom_fields.value:[1 to 5]", 1),
            ("created:[\"2005\" to 2006]", 1),
            ("created:[2005]", 1),
            (&"(".repeat(201), 1),
        ] {
            assert_eq!(tree(query), format!("{count} problems"), "{query}");
        }
        let problems = read("created:foo", &context()).unwrap_err();
        assert!(
            problems[0]
                .to_string()
                .starts_with("created: \"foo\" is not a date.")
        );
        let problems = read("a created:december 2026 b", &context()).unwrap_err();
        let expected = "created: Write quotes around several words: created:\"december 2026\".";
        assert_eq!(problems[0].to_string(), expected);
        assert_eq!(problems.len(), 1);
    }

    #[test]
    fn notes_match_nothing_without_the_permission() {
        let context = Context {
            sees_notes: false,
            is_tolerant: false,
            ..context()
        };
        for query in [
            "notes:a",
            "notes.user:\"a b\"",
            "num_notes:1",
            "num_notes:[1 to]",
        ] {
            assert_eq!(read(query, &context).unwrap(), Node::Nothing, "{query}");
        }
    }

    #[test]
    fn labels_of_choices_need_the_permission() {
        let places = |sees_custom_fields| {
            let context = Context {
                sees_custom_fields,
                is_tolerant: false,
                ..context()
            };
            match read("custom_fields:a", &context).unwrap() {
                Node::Term(places, _) => places,
                node => panic!("{node:?}"),
            }
        };
        assert_eq!(places(true), Places::CustomValues);
        assert_eq!(places(false), Places::One(TextField::CustomValue));
    }

    #[test]
    fn deep_and_long_queries_are_fine() {
        assert_eq!(tree(&format!("{}a", "NOT ".repeat(301))), "not(a)");
        assert_eq!(
            tree(&format!("{}a{}", "(".repeat(100), ")".repeat(100))),
            "a"
        );
        tree(&"a ANDMAYBE b ".repeat(300));
    }
}
