/// A text from a request, a file or a database error, as a part of a line in
/// the log. It stands in quotes, and line breaks and everything else that a
/// terminal does not show as it is are escaped.
///
/// The backtick becomes `_`, because a filter such as fail2ban finds a failed
/// sign-in by its backticks, and blocks the address between them.
pub fn escaped(text: impl std::fmt::Display) -> String {
    format!("{:?}", text.to_string().replace('`', "_"))
}

#[cfg(test)]
mod tests {
    use super::*;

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
