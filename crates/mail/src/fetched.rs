//! Reads the data that a server sends about mails and folders.
//!
//! Every value can come in several forms: as a word, in quotes, or behind the line.
//! The server can also send data that nobody asked for, in the middle of an answer.

use crate::imap::Piece;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Token {
    Open,
    Close,
    /// A word without quotes. `NIL` is one too.
    Word(Vec<u8>),
    /// A text in quotes or behind the line.
    Text(Vec<u8>),
}

/// What a server says about one mail. A value is missing if it did not send it.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Fetched {
    pub uid: Option<u32>,
    pub size: Option<u64>,
    /// The part of the mail that the command asked for.
    pub content: Option<Vec<u8>>,
}

/// The parts of an answer in their order. Broken quotes end with their line.
pub(crate) fn tokens(answer: Vec<Piece>) -> Vec<Token> {
    let mut tokens = Vec::new();
    for piece in answer {
        match piece {
            Piece::Value(value) => tokens.push(Token::Text(value)),
            Piece::Line(line) => add_line(&line, &mut tokens),
        }
    }
    tokens
}

fn add_line(line: &[u8], tokens: &mut Vec<Token>) {
    let mut rest = line;
    while let Some((first, behind)) = rest.split_first() {
        match first {
            b' ' => rest = behind,
            b'(' => {
                tokens.push(Token::Open);
                rest = behind;
            }
            b')' => {
                tokens.push(Token::Close);
                rest = behind;
            }
            b'"' => {
                let mut text = Vec::new();
                let mut bytes = behind.iter().enumerate();
                let mut end = behind.len();
                while let Some((place, byte)) = bytes.next() {
                    match byte {
                        b'"' => {
                            end = place + 1;
                            break;
                        }
                        b'\\' => text.extend(bytes.next().map(|(_, byte)| *byte)),
                        byte => text.push(*byte),
                    }
                }
                tokens.push(Token::Text(text));
                rest = &behind[end..];
            }
            _ => {
                // `BODY[HEADER.FIELDS (SUBJECT)]<0>` is one word.
                let mut is_inside = false;
                let end = rest.iter().position(|byte| {
                    match byte {
                        b'[' => is_inside = true,
                        b']' => is_inside = false,
                        _ => {}
                    }
                    !is_inside && b" ()\"".contains(byte)
                });
                let (word, behind) = rest.split_at(end.unwrap_or(rest.len()));
                tokens.push(Token::Word(word.into()));
                rest = behind;
            }
        }
    }
}

fn is_word(token: Option<&Token>, name: &str) -> bool {
    matches!(token, Some(Token::Word(word)) if word.eq_ignore_ascii_case(name.as_bytes()))
}

fn number<T: std::str::FromStr>(token: Option<&Token>) -> Option<T> {
    match token? {
        Token::Word(word) => std::str::from_utf8(word).ok()?.parse().ok(),
        _ => None,
    }
}

/// `* 5 FETCH (UID 17 RFC822.SIZE 4000 BODY[] {4000}...)`
pub(crate) fn fetched(answer: Vec<Piece>) -> Option<Fetched> {
    let tokens = tokens(answer);
    if !is_word(tokens.get(2), "FETCH") || tokens.get(3) != Some(&Token::Open) {
        return None;
    }
    let mut fetched = Fetched::default();
    let mut tokens = tokens.into_iter().skip(4).peekable();
    while let Some(Token::Word(name)) = tokens.next() {
        let name = name.to_ascii_uppercase();
        let value = tokens.next()?;
        match (&*name, value) {
            // Flags, or something that nobody asked for. The lists can be in each
            // other, and only their end matters.
            (_, Token::Open) => {
                let mut depth = 1_u32;
                while depth > 0 {
                    match tokens.next()? {
                        Token::Open => depth += 1,
                        Token::Close => depth -= 1,
                        _ => {}
                    }
                }
            }
            (b"UID", value) => fetched.uid = number(Some(&value)),
            (b"RFC822.SIZE", value) => fetched.size = number(Some(&value)),
            // `NIL` means that there is none.
            (name, Token::Text(text)) if name.starts_with(b"BODY[") => {
                fetched.content = Some(text);
            }
            (_, Token::Close) => return Some(fetched),
            _ => {}
        }
    }
    Some(fetched)
}

/// `* SEARCH 2 3 5`, with other things behind the numbers.
pub(crate) fn found(answer: Vec<Piece>) -> Vec<u32> {
    let tokens = tokens(answer);
    if !is_word(tokens.get(1), "SEARCH") {
        return Vec::new();
    }
    let numbers = tokens[2..].iter();
    numbers.map_while(|token| number(Some(token))).collect()
}

/// `* LIST (\HasNoChildren) "/" "INBOX"`: the name, if somebody can open the folder.
pub(crate) fn listed(answer: Vec<Piece>) -> Option<Vec<u8>> {
    let mut tokens = tokens(answer);
    if !is_word(tokens.get(1), "LIST") {
        return None;
    }
    let is_closed =
        |token: &Token| is_word(Some(token), "\\Noselect") || is_word(Some(token), "\\NonExistent");
    if tokens.iter().any(is_closed) {
        return None;
    }
    // Some servers send more behind the name.
    let end = tokens.iter().position(|token| *token == Token::Close)?;
    match tokens.get(end + 2) {
        Some(Token::Word(_) | Token::Text(_)) => match tokens.swap_remove(end + 2) {
            Token::Word(name) | Token::Text(name) => Some(name),
            _ => None,
        },
        _ => None,
    }
}

/// The number in `[UIDVALIDITY 3857529045]`, and the same for other codes.
pub(crate) fn code(words: &str, name: &str) -> Option<u32> {
    let (_, rest) = words.split_once('[')?;
    let (code, _) = rest.split_once(']')?;
    let (known, value) = code.split_once(' ')?;
    known
        .eq_ignore_ascii_case(name)
        .then(|| value.trim().parse().ok())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> Piece {
        Piece::Line(text.into())
    }

    fn value(text: &str) -> Piece {
        Piece::Value(text.into())
    }

    #[test]
    fn a_mail_has_its_values_in_any_order() {
        let content = |text: &str| Some(text.as_bytes().to_vec());
        for (answer, expected) in [
            (
                vec![
                    line("* 1 FETCH (UID 5 RFC822.SIZE 90 BODY[]<0> "),
                    value("a) \"b"),
                    line(" FLAGS (\\Seen))"),
                ],
                Fetched {
                    uid: Some(5),
                    size: Some(90),
                    content: content("a) \"b"),
                },
            ),
            (
                vec![line(
                    r#"* 1 fetch (body[HEADER.FIELDS (SUBJECT DATE)] "a \"b\"" uid 7)"#,
                )],
                Fetched {
                    uid: Some(7),
                    size: None,
                    content: content("a \"b\""),
                },
            ),
            (
                vec![line(
                    "* 1 FETCH (FLAGS (\\Seen (a (b))) MODSEQ (5) X NIL BODY[] NIL UID 8)",
                )],
                Fetched {
                    uid: Some(8),
                    ..Fetched::default()
                },
            ),
            (vec![line("* 1 FETCH ()")], Fetched::default()),
        ] {
            assert_eq!(fetched(answer), Some(expected));
        }
        for other in ["* 1 EXISTS", "* 1 FETCH", "* 1 FETCH (FLAGS ((((", "*", ""] {
            assert_eq!(fetched(vec![line(other)]), None, "{other}");
        }
    }

    #[test]
    fn numbers_and_folders_are_found() {
        assert_eq!(
            found(vec![line("* SEARCH 5 3 4294967295")]),
            [5, 3, u32::MAX]
        );
        assert_eq!(found(vec![line("* search 5 (MODSEQ 9)")]), [5]);
        for none in ["* SEARCH", "* 5 EXISTS", "* SEARCH x", ""] {
            assert_eq!(found(vec![line(none)]), []);
        }
        for (answer, expected) in [
            (
                vec![line(r#"* LIST (\HasNoChildren) "/" INBOX"#)],
                Some("INBOX"),
            ),
            (vec![line(r#"* LIST () NIL "a \"b\"""#)], Some("a \"b\"")),
            (vec![line(r#"* LIST () "/" "#), value("x y")], Some("x y")),
            (vec![line(r#"* LIST (\Noselect) "/" x"#)], None),
            (vec![line(r#"* LIST () "/""#)], None),
            (vec![line("* LIST")], None),
        ] {
            assert_eq!(listed(answer).as_deref(), expected.map(str::as_bytes));
        }
        assert_eq!(code("[UIDVALIDITY 17] UIDs valid", "uidvalidity"), Some(17));
        assert_eq!(code("[UIDNEXT 17] x", "UIDVALIDITY"), None);
        assert_eq!(code("done", "UIDVALIDITY"), None);
    }
}
