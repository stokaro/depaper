//! Expressions in the syntax of Python, for the engines that Depaper has.
//!
//! The rules of old installations were written for Python and its common extensions. The
//! engines here have nearly the same syntax, and the differences are silent: `\Z`, `$` and
//! `[[]` mean something else, for example. So nothing goes to an engine that this module
//! does not know.
//!
//! Most expressions need no lookaround and no references. For them, the time of a search
//! grows only with the length of the text. The others need an engine that tries one way
//! after the other.

pub(super) mod mapping;

use std::collections::{BTreeSet, HashMap};
use std::iter::Peekable;
use std::str::Chars;

use regex_syntax::is_meta_character;

use super::{Engine, Expression, Mistake};

/// The largest number of repetitions that an engine takes.
const MOST_REPETITIONS: u32 = 1000;
/// How deep groups can be inside each other.
const DEEPEST: usize = 100;

/// What the flags say at one place. A group has the ones around it, until it has its own.
#[derive(Clone, Copy, Default)]
struct Mode {
    /// White space and comments have no meaning.
    is_verbose: bool,
    /// `^` and `$` are also at line breaks.
    is_multiline: bool,
}

/// A piece of the result. The wider expression is the one without all conditions that have
/// no length, see [`Expression::wide`].
enum Piece {
    Text(String),
    /// Something that has another form in the wider expression.
    Narrow {
        text: String,
        wide: &'static str,
    },
    /// The opening of a group with a number. It matters only for a reference.
    Group,
    /// The opening of a condition around this place. The wider expression has nothing of it.
    Around(&'static str),
    /// The end of such a condition.
    EndOfAround,
}

/// A group whose end is still to come.
struct Open {
    /// The mode around it.
    mode: Mode,
    /// It is a condition around its place.
    is_around: bool,
    number: Option<u32>,
}

struct Translation<'a> {
    rest: Peekable<Chars<'a>>,
    pieces: Vec<Piece>,
    open: Vec<Open>,
    mode: Mode,
    /// Several groups can have one name.
    names: HashMap<String, Vec<u32>>,
    groups: u32,
    /// Something needs the engine that tries one way after the other.
    needs_steps: bool,
    has_references: bool,
    /// The fast way of an engine does not know where words end in all languages.
    has_borders: bool,
    /// The flags for the whole expression.
    flags: BTreeSet<char>,
    /// Whether something is there that can be repeated.
    can_repeat: bool,
    ignores_case: bool,
    /// The text has one of the letters that only Turkish has, see [`Self::letter`].
    has_turkish: bool,
}

pub(super) fn translate(
    pattern: &str,
    ignores_case: bool,
    has_turkish: bool,
) -> Result<Expression, Mistake> {
    let translation = read(pattern, ignores_case, has_turkish)?;
    let needs_wide = translation.needs_steps || translation.has_borders;
    Ok(Expression {
        source: translation.exact(),
        wide: needs_wide.then(|| translation.wide()),
        engine: match translation.needs_steps {
            true => Engine::Steps,
            false => Engine::Linear,
        },
    })
}

fn read(pattern: &str, ignores_case: bool, has_turkish: bool) -> Result<Translation<'_>, Mistake> {
    let mut translation = Translation {
        rest: pattern.chars().peekable(),
        pieces: Vec::new(),
        open: Vec::new(),
        names: HashMap::new(),
        groups: 0,
        needs_steps: false,
        has_references: false,
        has_borders: false,
        mode: Mode::default(),
        flags: BTreeSet::from_iter(ignores_case.then_some('i')),
        can_repeat: false,
        ignores_case,
        has_turkish,
    };
    translation.all()?;
    Ok(translation)
}

fn unknown(part: impl Into<String>) -> Mistake {
    Mistake::Unknown { part: part.into() }
}

impl Translation<'_> {
    fn flags_in_front(&self) -> String {
        let flags: String = self.flags.iter().collect();
        match flags.is_empty() {
            true => flags,
            false => format!("(?{flags})"),
        }
    }

    fn exact(&self) -> String {
        let mut source = self.flags_in_front();
        for piece in &self.pieces {
            source.push_str(match piece {
                Piece::Text(text) | Piece::Narrow { text, .. } => text,
                // Without a reference, nobody needs to know what a group has found.
                Piece::Group if self.has_references => "(",
                Piece::Group => "(?:",
                Piece::Around(opening) => opening,
                Piece::EndOfAround => ")",
            });
        }
        source
    }

    fn wide(&self) -> String {
        let mut source = self.flags_in_front();
        let mut inside = 0;
        for piece in &self.pieces {
            match piece {
                // An empty group, because a number of repetitions can follow.
                Piece::Around(_) => {
                    if inside == 0 {
                        source.push_str("(?:");
                    }
                    inside += 1;
                }
                Piece::EndOfAround => {
                    inside -= 1;
                    if inside == 0 {
                        source.push(')');
                    }
                }
                _ if inside > 0 => {}
                Piece::Text(text) => source.push_str(text),
                Piece::Narrow { wide, .. } => source.push_str(wide),
                Piece::Group => source.push_str("(?:"),
            }
        }
        source
    }

    fn text(&mut self, text: impl Into<String>) {
        self.pieces.push(Piece::Text(text.into()));
    }

    /// Something that can be repeated.
    fn part(&mut self, text: impl Into<String>) {
        self.text(text);
        self.can_repeat = true;
    }

    fn narrow(&mut self, text: impl Into<String>, wide: &'static str) {
        let text = text.into();
        self.pieces.push(Piece::Narrow { text, wide });
    }

    /// A place where a word begins or ends.
    fn border(&mut self, text: impl Into<String>) {
        self.has_borders = true;
        self.narrow(text, "");
        self.can_repeat = false;
    }

    /// Something without a length, such as `^`.
    fn place(&mut self, text: impl Into<String>) {
        self.text(text);
        self.can_repeat = false;
    }

    fn is_next(&mut self, character: char) -> bool {
        self.rest.next_if_eq(&character).is_some()
    }

    fn all(&mut self) -> Result<(), Mistake> {
        while let Some(character) = self.rest.next() {
            match character {
                _ if self.mode.is_verbose && character.is_whitespace() => {}
                '#' if self.mode.is_verbose => while self.rest.next_if(|c| *c != '\n').is_some() {},
                '\\' => self.escape()?,
                '[' => {
                    let class = self.class()?;
                    self.part(class);
                }
                '(' => self.group()?,
                ')' => {
                    let open = self.open.pop().ok_or(Mistake::ClosedTooOften)?;
                    let Open {
                        mode, is_around, ..
                    } = open;
                    self.mode = mode;
                    match is_around {
                        true => self.pieces.push(Piece::EndOfAround),
                        false => self.text(")"),
                    }
                    self.can_repeat = true;
                }
                '|' => self.place("|"),
                '.' => self.part("."),
                '^' => self.place("^"),
                '$' => self.end(),
                '*' | '+' | '?' => self.repeat(character.into())?,
                '{' => match self.numbers()? {
                    Some(numbers) => self.repeat(numbers)?,
                    None => self.letter('{'),
                },
                _ => self.letter(character),
            }
        }
        match self.open.is_empty() {
            true => Ok(()),
            false => Err(Mistake::NotClosed { what: '(' }),
        }
    }

    fn letter(&mut self, character: char) {
        // For Python, these four belong together in pairs: `i` and `İ`, and `ı` and `I`. The
        // engines do not know that. Only few texts need it, and without it they are faster.
        let turkish = match character {
            _ if !self.ignores_case => None,
            'i' if self.has_turkish => Some("[iİ]"),
            'I' if self.has_turkish => Some("[Iıİ]"),
            'İ' => Some("[İi]"),
            // The small `i` is another letter, and the engine must not add it.
            'ı' => Some("(?-i:[ıI])"),
            _ => None,
        };
        let text = turkish.map_or_else(|| escaped(character), Into::into);
        self.part(text);
    }

    /// `$` is also before a line break that ends the text.
    fn end(&mut self) {
        let mut rest = self.rest.clone();
        while rest.next_if_eq(&')').is_some() {}
        match rest.peek() {
            _ if self.mode.is_multiline => self.place("$"),
            // Nothing follows, so it does no harm to take the line break.
            None => self.place(r"(?:\n?\z)"),
            Some('|') if self.open.is_empty() => self.place(r"(?:\n?\z)"),
            Some(_) => {
                self.needs_steps = true;
                self.narrow(r"(?=\n?\z)", "");
                self.can_repeat = false;
            }
        }
    }

    fn repeat(&mut self, how: String) -> Result<(), Mistake> {
        if !self.can_repeat {
            return Err(Mistake::NothingToRepeat { sign: how });
        }
        self.text(how);
        if self.is_next('+') {
            // It gives nothing back.
            self.needs_steps = true;
            self.narrow("+", "");
        } else if self.is_next('?') {
            self.text("?");
        }
        self.can_repeat = false;
        Ok(())
    }

    /// The numbers of repetitions behind `{`. Everything else there is only a text.
    fn numbers(&mut self) -> Result<Option<String>, Mistake> {
        let inside: String = self.rest.clone().take_while(|c| *c != '}').collect();
        if !self.rest.clone().any(|character| character == '}') {
            return Ok(None);
        }
        let number = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
        let (least, most) = match inside.split_once(',') {
            Some((least, most)) => (least, most),
            None => (&*inside, &*inside),
        };
        if inside.is_empty() || inside == "," || !(number(least) && number(most)) {
            let is_number_of_mistakes = |character| "eids<=+,0123456789".contains(character);
            let is_about_mistakes = inside.contains(['e', 'i', 'd', 's'])
                && inside.chars().all(is_number_of_mistakes)
                && self.can_repeat;
            return match is_about_mistakes {
                true => Err(unknown(format!("{{{inside}}}"))),
                false => Ok(None),
            };
        }
        for _ in 0..=inside.chars().count() {
            self.rest.next();
        }
        let read = |text: &str| match text {
            "" => Ok(None),
            _ => match text.parse() {
                Ok(number) if number <= MOST_REPETITIONS => Ok(Some(number)),
                _ => Err(Mistake::TooManyRepetitions {
                    most: MOST_REPETITIONS,
                }),
            },
        };
        let least = read(least)?.unwrap_or(0);
        Ok(Some(match read(most)? {
            Some(most) if most < least => return Err(Mistake::WrongOrder { part: inside }),
            Some(most) => format!("{{{least},{most}}}"),
            None => format!("{{{least},}}"),
        }))
    }

    fn open(&mut self, opening: &str) -> Result<(), Mistake> {
        if self.open.len() >= DEEPEST {
            return Err(Mistake::TooDeep);
        }
        self.open.push(Open {
            mode: self.mode,
            is_around: false,
            number: None,
        });
        self.can_repeat = false;
        if !opening.is_empty() {
            self.text(opening);
        }
        Ok(())
    }

    fn numbered(&mut self, name: Option<String>) -> Result<(), Mistake> {
        self.open("")?;
        self.groups += 1;
        if let Some(open) = self.open.last_mut() {
            open.number = Some(self.groups);
        }
        if let Some(name) = name {
            self.names.entry(name).or_default().push(self.groups);
        }
        self.pieces.push(Piece::Group);
        Ok(())
    }

    fn around(&mut self, opening: &'static str) -> Result<(), Mistake> {
        self.needs_steps = true;
        self.open("")?;
        self.pieces.push(Piece::Around(opening));
        if let Some(open) = self.open.last_mut() {
            open.is_around = true;
        }
        Ok(())
    }

    fn group(&mut self) -> Result<(), Mistake> {
        if !self.is_next('?') {
            return self.numbered(None);
        }
        let kind = self.rest.next().ok_or(Mistake::NotClosed { what: '(' })?;
        match kind {
            ':' => self.open("(?:"),
            '=' => self.around("(?="),
            '!' => self.around("(?!"),
            '>' => {
                self.needs_steps = true;
                self.open("")?;
                self.narrow("(?>", "(?:");
                Ok(())
            }
            '#' => {
                while self.rest.next().ok_or(Mistake::NotClosed { what: '(' })? != ')' {}
                Ok(())
            }
            '<' if self.is_next('=') => self.around("(?<="),
            '<' if self.is_next('!') => self.around("(?<!"),
            '<' => {
                let name = self.name('>')?;
                self.numbered(Some(name))
            }
            'P' if self.is_next('<') => {
                let name = self.name('>')?;
                self.numbered(Some(name))
            }
            'P' if self.is_next('=') => {
                let name = self.name(')')?;
                self.reference(&name)
            }
            '(' => {
                let name = self.name(')')?;
                let group = self.number_of(&name)?;
                self.needs_steps = true;
                self.has_references = true;
                self.open("")?;
                self.narrow(format!("(?({group})"), "(?:");
                Ok(())
            }
            _ => self.flags(kind),
        }
    }

    /// The flags behind `(?`, for the rest or for a group of their own.
    fn flags(&mut self, first: char) -> Result<(), Mistake> {
        let (mut flags, mut is_off) = (String::new(), false);
        let mut mode = self.mode;
        let mut next = Some(first);
        let is_group = loop {
            match next.ok_or(Mistake::NotClosed { what: '(' })? {
                'x' => mode.is_verbose = !is_off,
                flag @ ('i' | 'm' | 's') => {
                    if flag == 'm' {
                        mode.is_multiline = !is_off;
                    }
                    flags.push(flag);
                }
                // Without it, the letters of all languages are letters too.
                'u' if !is_off => {}
                '-' if !is_off => {
                    is_off = true;
                    flags.push('-');
                }
                ':' => break true,
                ')' if !is_off => break false,
                other => return Err(unknown(format!("(?{other}"))),
            }
            next = self.rest.next();
        };
        let flags = flags.trim_end_matches('-');
        if is_group {
            self.open(&format!("(?{flags}:"))?;
        } else {
            // They are for the whole expression, wherever they stand.
            self.flags.extend(flags.chars());
        }
        self.mode = mode;
        Ok(())
    }

    fn name(&mut self, end: char) -> Result<String, Mistake> {
        let mut name = String::new();
        loop {
            match self.rest.next().ok_or(Mistake::NotClosed { what: '(' })? {
                character if character == end => return Ok(name),
                character if character == '_' || character.is_alphanumeric() => {
                    name.push(character)
                }
                other => return Err(unknown(format!("(?<{name}{other}"))),
            }
        }
    }

    fn number_of(&self, name: &str) -> Result<u32, Mistake> {
        let number = match name.parse() {
            Ok(number) => Some(number).filter(|number| (1..=self.groups).contains(number)),
            // The engine knows only numbers, and one of them would not be enough.
            Err(_) => match self.names.get(name).map(Vec::as_slice) {
                Some([number]) => Some(*number),
                Some(_) => {
                    return Err(Mistake::SeveralGroups { name: name.into() });
                }
                None => None,
            },
        };
        let number = number.ok_or_else(|| Mistake::NoGroup { name: name.into() })?;
        // The engine gives wrong answers there, or ends with a fault.
        if self.open.iter().any(|open| open.number == Some(number)) {
            return Err(Mistake::OpenGroup { name: name.into() });
        }
        Ok(number)
    }

    /// The text that a group has found before.
    fn reference(&mut self, name: &str) -> Result<(), Mistake> {
        let group = self.number_of(name)?;
        self.needs_steps = true;
        self.has_references = true;
        self.narrow(format!(r"(?:\{group})"), r"(?s:.*)");
        self.can_repeat = true;
        Ok(())
    }

    fn escape(&mut self) -> Result<(), Mistake> {
        let character = self.rest.next().ok_or(Mistake::EndsWithBackslash)?;
        match character {
            'A' | 'G' => self.place(r"\A"),
            'Z' | 'z' => self.place(r"\z"),
            'b' | 'B' => self.border(format!(r"\{character}")),
            'm' => self.border(r"\b{start}"),
            'M' => self.border(r"\b{end}"),
            // It only changes what was found, and here only the answer counts.
            'K' => self.place(""),
            'd' | 'D' | 's' | 'S' | 'w' | 'W' => self.part(format!(r"\{character}")),
            'h' => self.part(r"[\t\p{Zs}]"),
            'R' => self.part(r"(?:\r\n|[\n\x0B\f\r\x{85}\x{2028}\x{2029}])"),
            'p' | 'P' => {
                let property = self.property(character)?;
                self.part(property);
            }
            'g' if self.is_next('<') => {
                let name = self.name('>')?;
                self.reference(&name)?;
            }
            '1'..='9' => {
                let mut number = String::from(character);
                number.extend(self.rest.next_if(char::is_ascii_digit));
                self.reference(&number)?;
            }
            _ => {
                let character = self.character(character)?;
                self.letter(character);
            }
        }
        Ok(())
    }

    /// The character that an escape stands for, in a class or outside.
    fn character(&mut self, escape: char) -> Result<char, Mistake> {
        let digits = match escape {
            't' => return Ok('\t'),
            'n' => return Ok('\n'),
            'r' => return Ok('\r'),
            'f' => return Ok('\u{c}'),
            'v' => return Ok('\u{b}'),
            'a' => return Ok('\u{7}'),
            'x' => 2,
            'u' => 4,
            'U' => 8,
            '0'..='7' => {
                let mut code = escape.to_digit(8).unwrap_or(0);
                for _ in 0..2 {
                    let Some(digit) = self.rest.next_if(|c| c.is_digit(8)) else {
                        break;
                    };
                    code = code * 8 + digit.to_digit(8).unwrap_or(0);
                }
                return char::from_u32(code).ok_or_else(|| unknown(format!(r"\{escape}")));
            }
            _ if escape.is_ascii_alphanumeric() => return Err(unknown(format!(r"\{escape}"))),
            _ => return Ok(escape),
        };
        let mut code = String::new();
        while code.len() < digits {
            let Some(digit) = self.rest.next_if(char::is_ascii_hexdigit) else {
                return Err(unknown(format!(r"\{escape}{code}")));
            };
            code.push(digit);
        }
        let number = u32::from_str_radix(&code, 16).ok();
        let character = number.and_then(char::from_u32);
        character.ok_or_else(|| unknown(format!(r"\{escape}{code}")))
    }

    /// `\p{L}`, `\pL` and `\P{L}`. The engine knows the names.
    fn property(&mut self, letter: char) -> Result<String, Mistake> {
        let next = self
            .rest
            .next()
            .ok_or_else(|| unknown(format!(r"\{letter}")))?;
        if next != '{' {
            return match next.is_ascii_alphabetic() {
                true => Ok(format!(r"\{letter}{{{next}}}")),
                false => Err(unknown(format!(r"\{letter}{next}"))),
            };
        }
        let is_not = self.is_next('^');
        let mut name = String::new();
        loop {
            match self.rest.next() {
                Some('}') if !name.is_empty() => break,
                Some(c) if c.is_ascii_alphanumeric() || " _-=:".contains(c) => name.push(c),
                _ => return Err(unknown(format!(r"\{letter}{{{name}"))),
            }
        }
        let letter = if is_not != (letter == 'P') { 'P' } else { 'p' };
        Ok(format!(r"\{letter}{{{name}}}"))
    }

    /// One part of a class: a character, or a set such as `\d`.
    fn member(&mut self, first: char) -> Result<Result<char, String>, Mistake> {
        if first == '[' && self.is_next(':') {
            return self.posix().map(Err);
        }
        if first != '\\' {
            return Ok(Ok(first));
        }
        let character = self.rest.next().ok_or(Mistake::EndsWithBackslash)?;
        Ok(match character {
            'd' | 'D' | 's' | 'S' | 'w' | 'W' => Err(format!(r"\{character}")),
            'h' => Err(r"\t\p{Zs}".into()),
            'p' | 'P' => Err(self.property(character)?),
            'b' => Ok('\u{8}'),
            _ => Ok(self.character(character)?),
        })
    }

    /// `[:alpha:]` and the like, for the letters of all languages.
    fn posix(&mut self) -> Result<String, Mistake> {
        let is_not = self.is_next('^');
        let mut name = String::new();
        while let Some(character) = self.rest.next_if(char::is_ascii_alphabetic) {
            name.push(character);
        }
        let end = [self.rest.next(), self.rest.next()];
        let set = match &*name {
            "alpha" => r"\p{Alphabetic}",
            "digit" => r"\d",
            "alnum" => r"\p{Alphabetic}\d",
            "lower" => r"\p{Lowercase}",
            "upper" => r"\p{Uppercase}",
            "space" => r"\s",
            "punct" => r"\p{P}",
            "word" => r"\w",
            _ => "",
        };
        match set {
            "" => Err(unknown(format!("[:{name}"))),
            _ if end != [Some(':'), Some(']')] => Err(unknown(format!("[:{name}"))),
            _ if is_not => Ok(format!("[^{set}]")),
            _ => Ok(set.into()),
        }
    }

    fn class(&mut self) -> Result<String, Mistake> {
        let not_closed = Mistake::NotClosed { what: '[' };
        let mut class = String::from("[");
        if self.is_next('^') {
            class.push('^');
        }
        let mut is_first = true;
        loop {
            let first = self.rest.next().ok_or_else(|| not_closed.clone())?;
            if first == ']' && !is_first {
                break;
            }
            is_first = false;
            let from = match self.member(first)? {
                Ok(character) => character,
                Err(set) => {
                    class.push_str(&set);
                    continue;
                }
            };
            // A hyphen at the end, or before a set, is only a hyphen.
            let mut after = self.rest.clone();
            let is_range = after.next() == Some('-') && after.next().is_some_and(|c| c != ']');
            if !is_range {
                class.push_str(&escaped(from));
                continue;
            }
            self.rest.next();
            let next = self.rest.next().ok_or_else(|| not_closed.clone())?;
            match self.member(next)? {
                Ok(to) if to < from => {
                    return Err(Mistake::WrongOrder {
                        part: format!("{from}-{to}"),
                    });
                }
                Ok(to) => class.push_str(&format!("{}-{}", escaped(from), escaped(to))),
                Err(set) => class.push_str(&format!(r"{}\-{set}", escaped(from))),
            }
        }
        class.push(']');
        Ok(class)
    }
}

/// The character itself, without any meaning.
fn escaped(character: char) -> String {
    match character {
        // A comment or nothing at all, if an engine ignores white space.
        _ if is_meta_character(character) => format!(r"\{character}"),
        _ if character.is_control() => format!(r"\x{{{:x}}}", u32::from(character)),
        _ => character.into(),
    }
}
