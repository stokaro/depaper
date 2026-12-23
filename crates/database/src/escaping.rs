/// A text from a request, a file or a database error, as a part of a line in
/// the log. It stands in quotes, and line breaks and everything else that a
/// terminal does not show as it is are escaped.
///
/// The backtick becomes `_`, because a filter such as fail2ban finds a failed
/// sign-in by its backticks, and blocks the address between them.
pub fn escaped(text: impl std::fmt::Display) -> String {
    format!("{:?}", text.to_string().replace('`', "_"))
}

/// A number with its noun for a message, for example "1 file" or "2 files".
pub fn counted(count: impl std::fmt::Display, noun: &str) -> String {
    let count = count.to_string();
    let end = if count == "1" { "" } else { "s" };
    format!("{count} {noun}{end}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_noun_follows_its_number() {
        let texts = [0, 1, 2, 11].map(|count| counted(count, "file"));
        assert_eq!(texts, ["0 files", "1 file", "2 files", "11 files"]);
    }

    #[test]
    fn a_text_stays_in_its_line() {
        assert_eq!(escaped("scan.pdf"), r#""scan.pdf""#);
        // The line breaks of Unicode, a command for the terminal, and a change
        // of the direction.
        let strange = "a\" `b`\n\u{85}\u{2028}\u{9b}31m\u{202e}";
        let expected = r#""a\" _b_\n\u{85}\u{2028}\u{9b}31m\u{202e}""#;
        assert_eq!(escaped(strange), expected);
    }
}
