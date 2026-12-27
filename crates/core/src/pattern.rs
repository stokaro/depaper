//! Patterns for the names of files, as mail rules and workflows have them: `*` for any
//! letters, `?` for one, and `[a-c]` for one of some.

/// A pattern for a whole name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pattern {
    signs: Vec<Sign>,
    ignores_case: bool,
}

impl Pattern {
    pub fn new(text: &str, ignores_case: bool) -> Self {
        Self {
            signs: signs(&letters(text, ignores_case)),
            ignores_case,
        }
    }

    pub fn without_case(text: &str) -> Self {
        Self::new(text, true)
    }

    pub fn fits(&self, name: &str) -> bool {
        fits(&self.signs, &letters(name, self.ignores_case))
    }
}

/// One place of a pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Sign {
    /// `*`: any letters, also none.
    Any,
    /// `?`: one letter.
    One,
    /// `[a-c]`, or `[!a-c]` for a letter that is not one of them.
    OneOf {
        ranges: Vec<(char, char)>,
        is_other: bool,
    },
    Letter(char),
}

fn letters(text: &str, ignores_case: bool) -> Vec<char> {
    match ignores_case {
        true => text.chars().flat_map(char::to_lowercase).collect(),
        false => text.chars().collect(),
    }
}

fn signs(letters: &[char]) -> Vec<Sign> {
    let mut signs = Vec::new();
    let mut rest = letters;
    while let Some((letter, behind)) = rest.split_first() {
        rest = behind;
        signs.push(match letter {
            '*' => Sign::Any,
            '?' => Sign::One,
            '[' => match choice(behind) {
                Some((sign, behind)) => {
                    rest = behind;
                    sign
                }
                // Without its end, it is a letter like others.
                None => Sign::Letter('['),
            },
            letter => Sign::Letter(*letter),
        });
    }
    // Several of them in a row are one, and would only cost time.
    signs.dedup_by(|next, sign| *next == Sign::Any && *sign == Sign::Any);
    signs
}

/// The letters behind `[`, and what follows after `]`. The first letter can be a `]`.
fn choice(letters: &[char]) -> Option<(Sign, &[char])> {
    let is_other = letters.first() == Some(&'!');
    let letters = &letters[usize::from(is_other)..];
    let end = letters.iter().skip(1).position(|letter| *letter == ']')? + 1;
    let mut inner = &letters[..end];
    let mut ranges = Vec::new();
    loop {
        inner = match inner {
            [] => break,
            [first, '-', last, rest @ ..] => {
                ranges.push((*first, *last));
                rest
            }
            [letter, rest @ ..] => {
                ranges.push((*letter, *letter));
                rest
            }
        };
    }
    Some((Sign::OneOf { ranges, is_other }, &letters[end + 1..]))
}

/// The time grows with the product of both lengths, and not faster.
fn fits(pattern: &[Sign], name: &[char]) -> bool {
    let (mut sign, mut letter) = (0, 0);
    // Where the last `*` is, and how many letters it takes.
    let mut last = None;
    while letter < name.len() {
        let is_same = match pattern.get(sign) {
            Some(Sign::Any) => {
                last = Some((sign, letter));
                sign += 1;
                continue;
            }
            Some(Sign::One) => true,
            Some(Sign::Letter(one)) => *one == name[letter],
            Some(Sign::OneOf { ranges, is_other }) => {
                let mut ranges = ranges.iter();
                ranges.any(|(first, last)| (first..=last).contains(&&name[letter])) != *is_other
            }
            None => false,
        };
        if is_same {
            sign += 1;
            letter += 1;
            continue;
        }
        let Some((place, taken)) = last else {
            return false;
        };
        last = Some((place, taken + 1));
        (sign, letter) = (place + 1, taken + 1);
    }
    pattern[sign..].iter().all(|sign| *sign == Sign::Any)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_matters_only_if_somebody_says_so() {
        assert!(Pattern::new("INV*", true).fits("inv 77.pdf"));
        assert!(!Pattern::new("/In/*", false).fits("/in/a.pdf"));
        assert!(Pattern::new("/In/*", false).fits("/In/a/b.pdf"));
    }
}
