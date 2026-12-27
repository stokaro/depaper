//! Which files of a mail a rule wants.

use depaper_processing::MailFile;

use super::known::sum;
use crate::MailRule;
use crate::import::clean_name;
use crate::pattern::Pattern;

/// The patterns of a rule for the names of files.
#[derive(Debug, Default)]
pub(super) struct Patterns {
    include: Vec<Pattern>,
    exclude: Vec<Pattern>,
}

impl Patterns {
    pub fn of(rule: &MailRule) -> Self {
        let list = |text: &Option<String>| {
            let patterns = text.as_deref().unwrap_or_default().split(',');
            // People write a space behind a comma.
            let patterns = patterns
                .map(str::trim)
                .filter(|pattern| !pattern.is_empty());
            patterns.map(Pattern::without_case).collect()
        };
        Self {
            include: list(&rule.filter_attachment_filename_include),
            exclude: list(&rule.filter_attachment_filename_exclude),
        }
    }

    pub fn fit(&self, name: &str) -> bool {
        let fits = |patterns: &[Pattern]| patterns.iter().any(|pattern| pattern.fits(name));
        (self.include.is_empty() || fits(&self.include)) && !fits(&self.exclude)
    }
}

/// Whether the rule takes this file of a mail.
pub(super) fn is_wanted(rule: &MailRule, patterns: &Patterns, file: &MailFile) -> bool {
    let is_part = rule.attachment_type != MailRule::ALL_FILES && !file.is_attached;
    !is_part && patterns.fit(&clean_name(&file.name))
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
                .map(Pattern::without_case)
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
