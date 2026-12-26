//! Lists of cell addresses, where the name of a sheet can have quotes.

/// The parts of `text` between letters that `is_end` knows, if they stand outside of
/// quotes. A quote in a name stands there twice, so it changes nothing.
pub fn parts(text: &str, is_end: impl Fn(char) -> bool) -> impl Iterator<Item = &str> {
    let mut is_quoted = false;
    let parts = text.split(move |letter: char| {
        is_quoted ^= letter == '\'';
        !is_quoted && is_end(letter)
    });
    parts.filter(|part| !part.is_empty())
}

/// The name of a sheet without its quotes.
pub fn name(text: &str) -> String {
    let text = text.strip_prefix('$').unwrap_or(text);
    let inner = text
        .strip_prefix('\'')
        .and_then(|text| text.strip_suffix('\''));
    inner.map_or_else(|| text.to_owned(), |inner| inner.replace("''", "'"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_can_have_every_letter() {
        let list = "'a b: c'.A1:.B2  'it''s'.C3 d.E5";
        let all: Vec<_> = parts(list, char::is_whitespace).collect();
        assert_eq!(all, ["'a b: c'.A1:.B2", "'it''s'.C3", "d.E5"]);
        let ends: Vec<_> = parts(all[0], |letter| letter == ':').collect();
        assert_eq!(ends, ["'a b: c'.A1", ".B2"]);
        assert_eq!(name("$'it''s'"), "it's");
        assert_eq!((name("$d"), name("'")), ("d".into(), "'".into()));
    }
}
