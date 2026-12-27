//! Which files of a mail a rule wants.

use depaper_processing::MailFile;

use super::known::sum;
use crate::MailRule;
use crate::import::clean_name;

/// The patterns of a rule for the names of files.
#[derive(Debug, Default)]
pub(super) struct Patterns {
    include: Vec<Vec<Sign>>,
    exclude: Vec<Vec<Sign>>,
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

impl Patterns {
    pub fn of(rule: &MailRule) -> Self {
        let list = |text: &Option<String>| {
            let patterns = text.as_deref().unwrap_or_default().split(',');
            // People write a space behind a comma.
            let patterns = patterns
                .map(str::trim)
                .filter(|pattern| !pattern.is_empty());
            patterns.map(signs).collect()
        };
        Self {
            include: list(&rule.filter_attachment_filename_include),
            exclude: list(&rule.filter_attachment_filename_exclude),
        }
    }

    pub fn fit(&self, name: &str) -> bool {
        let name: Vec<_> = lower(name).collect();
        let fits = |patterns: &[Vec<Sign>]| patterns.iter().any(|pattern| fits(pattern, &name));
        (self.include.is_empty() || fits(&self.include)) && !fits(&self.exclude)
    }
}

/// Whether the rule takes this file of a mail.
pub(super) fn is_wanted(rule: &MailRule, patterns: &Patterns, file: &MailFile) -> bool {
    let is_part = rule.attachment_type != MailRule::ALL_FILES && !file.is_attached;
    !is_part && patterns.fit(&clean_name(&file.name))
}

fn lower(text: &str) -> impl Iterator<Item = char> {
    text.chars().flat_map(char::to_lowercase)
}

fn signs(pattern: &str) -> Vec<Sign> {
    let letters: Vec<_> = lower(pattern).collect();
    let mut signs = Vec::new();
    let mut rest = &letters[..];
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

/// What the rule says about the files. With another sum, it can want other ones.
pub(super) fn sum_of_choice(rule: &MailRule) -> String {
    let parts = (
        rule.consumption_scope,
        rule.attachment_type,
        &rule.filter_attachment_filename_include,
        &rule.filter_attachment_filename_exclude,
    );
    sum(&format!("{parts:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patterns(include: &str, exclude: &str) -> Patterns {
        let list = |text: &str| {
            let patterns = text.split(',').map(str::trim);
            patterns
                .filter(|pattern| !pattern.is_empty())
                .map(signs)
                .collect()
        };
        Patterns {
            include: list(include),
            exclude: list(exclude),
        }
    }

    #[test]
    fn a_pattern_is_for_the_whole_name() {
        for (pattern, name, expected) in [
            ("", "a.pdf", true),
            ("*.pdf", "a.PDF", true),
            ("*.pdf", "a.pdf.zip", false),
            ("a*", "xa.pdf", false),
            ("*2024*", "2024", true),
            ("invoice*,*2024*", "my invoice.pdf", false),
            ("invoice*, *.txt", "a.txt", true),
            ("?.pdf", "ä.pdf", true),
            ("?.pdf", ".pdf", false),
            ("[a-c]1.pdf", "B1.pdf", true),
            ("[a-c]1.pdf", "d1.pdf", false),
            ("[!a-c]1.pdf", "d1.pdf", true),
            ("[]a].pdf", "].pdf", true),
            ("[a.pdf", "[a.pdf", true),
            ("a**b***c", "a-b-c", true),
            ("*a*b*a*", "abb", false),
            ("*a*b*a*", "ababa", true),
            ("ÄB*", "äbc", true),
        ] {
            assert_eq!(
                patterns(pattern, "").fit(name),
                expected,
                "{pattern} {name}"
            );
        }
        let both = patterns("invoice*", "*draft*");
        assert!(both.fit("Invoice 1.pdf") && !both.fit("invoice draft.pdf"));
    }

    #[test]
    fn a_pattern_cannot_take_long() {
        let begin = std::time::Instant::now();
        let pattern = "*a".repeat(120) + "b";
        assert!(!patterns(&pattern, "").fit(&"a".repeat(100_000)));
        assert!(begin.elapsed().as_secs() < 10);
    }
}
