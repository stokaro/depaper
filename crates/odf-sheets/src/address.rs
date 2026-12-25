//! The addresses of cells: `Sales.A1`, `'Two words'.$A$1:.C5` and lists of them.

use gridcraft_core::{CellRef, RangeRef};

/// The name of the sheet and the cell. The name can be missing.
fn split(text: &str) -> Option<(Option<String>, &str)> {
    let text = text.strip_prefix('$').unwrap_or(text);
    if let Some(quoted) = text.strip_prefix('\'') {
        let mut name = String::new();
        let mut letters = quoted.char_indices().peekable();
        while let Some((at, letter)) = letters.next() {
            if letter != '\'' {
                name.push(letter);
            } else if letters.next_if(|next| next.1 == '\'').is_some() {
                name.push('\'');
            } else {
                return Some((Some(name), quoted[at + 1..].strip_prefix('.')?));
            }
        }
        return None;
    }
    Some(match text.rsplit_once('.') {
        Some(("", cell)) => (None, cell),
        Some((name, cell)) => (Some(name.to_owned()), cell),
        None => (None, text),
    })
}

fn cell(text: &str) -> Option<CellRef> {
    CellRef::parse(&text.replace('$', "")).filter(CellRef::is_valid)
}

/// Where the first sheet name of a range ends, with its quotes.
fn end_of_first(text: &str) -> Option<usize> {
    let mut is_quoted = false;
    text.char_indices().find_map(|(at, letter)| {
        is_quoted ^= letter == '\'';
        (letter == ':' && !is_quoted).then_some(at)
    })
}

/// A cell or a range, with the name of its sheet.
pub fn range(text: &str) -> Option<(Option<String>, RangeRef)> {
    let text = text.trim();
    let (first, last) = match end_of_first(text) {
        Some(at) => (&text[..at], &text[at + 1..]),
        None => (text, text),
    };
    let (name, first) = split(first)?;
    let (_, last) = split(last)?;
    Some((name, RangeRef::new(cell(first)?, cell(last)?)))
}

/// The parts of a list with spaces between them.
pub fn parts(text: &str) -> impl Iterator<Item = &str> {
    let mut is_quoted = false;
    let parts = text.split(move |letter: char| {
        is_quoted ^= letter == '\'';
        letter == ' ' && !is_quoted
    });
    parts.filter(|part| !part.is_empty())
}

/// Ranges with spaces between them.
pub fn ranges(text: &str) -> Vec<RangeRef> {
    let ranges = parts(text).filter_map(|part| Some(range(part)?.1));
    ranges.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_can_have_a_name_with_dots_spaces_and_quotes() {
        let place = |text: &str| {
            let (name, range) = range(text).unwrap();
            (name.unwrap_or_default(), range.a1())
        };
        assert_eq!(place("Sales.B2"), ("Sales".into(), "B2".into()));
        assert_eq!(place("$Sales.$B$2:.$C$5"), ("Sales".into(), "B2:C5".into()));
        assert_eq!(place(".B2"), (String::new(), "B2".into()));
        assert_eq!(place("B2:C3"), (String::new(), "B2:C3".into()));
        let odd = "$'It''s v1.5: two'.A1:$'It''s v1.5: two'.B2";
        assert_eq!(place(odd), ("It's v1.5: two".into(), "A1:B2".into()));
        for wrong in [
            "",
            "'",
            "'a",
            "'a'",
            "a.",
            ".",
            "a.1",
            ":",
            "a.A1:",
            "a.A99999999",
        ] {
            assert!(range(wrong).is_none(), "{wrong}");
        }
        let all = ranges("'a b'.A1:'a b'.B2  c.C3:c.D4 #REF!");
        assert_eq!(
            all.iter().map(RangeRef::a1).collect::<Vec<_>>(),
            ["A1:B2", "C3:D4"]
        );
    }
}
