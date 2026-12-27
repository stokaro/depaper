//! The part of IMAP that Depaper needs (RFC 3501).
//!
//! Nobody has to trust the server. The reader does not call itself, every command
//! has a limit for the bytes of its answers, and memory is only taken for what has
//! arrived. The caller limits the time. An error has no raw answer in it, because
//! a server can repeat a password in any form.

use std::collections::HashSet;
use std::io::{self, ErrorKind};
use std::time::Duration;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};

/// The most bytes that a server may send for one short command.
pub(crate) const SHORT: usize = 64 * 1024;

/// How often a server may ask again during a sign-in.
const QUESTIONS: usize = 3;

#[derive(Debug, thiserror::Error)]
pub(crate) enum ImapError {
    #[error(transparent)]
    Io(#[from] io::Error),

    /// The words of the server, which can repeat what it got.
    #[error("{0}")]
    Refused(String),

    /// The same from a server that does not understand the command.
    #[error("the server does not understand this: {0}")]
    Bad(String),

    /// The same, but the server ends the connection.
    #[error("the server ended the connection: {0}")]
    Bye(String),

    #[error("the server gave no answer within {0:?}")]
    Silent(Duration),

    #[error("the server sent too much")]
    TooMuch,

    #[error("the server takes everybody without a login, so nobody knows whose mails it has")]
    NoLogin,

    #[error("this is no IMAP server")]
    Nonsense,
}

pub(crate) type Result<T> = std::result::Result<T, ImapError>;

pub(crate) struct Connection<S> {
    stream: BufReader<S>,
    /// The number of the last command.
    count: u32,
    /// How many bytes the server may still send for this command.
    left: usize,
}

/// One answer. A long value can be behind its line, with its size at the end of
/// the line. Then the answer goes on with another line behind the value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Piece {
    /// Without the end of the line and without the size.
    Line(Vec<u8>),
    Value(Vec<u8>),
}

/// What a server has said about a command.
#[derive(Debug, Default)]
pub(crate) struct Heard {
    pub data: Vec<Vec<Piece>>,
    /// The texts for people. A code in brackets can be in front of one.
    pub words: Vec<String>,
}

/// A part of a command.
pub(crate) enum Part<'a> {
    Text(&'a str),
    /// Any bytes.
    Value(&'a [u8]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Ok,
    No,
    Bad,
    Preauth,
    Bye,
}

/// What an answer is about.
#[derive(Debug, PartialEq, Eq)]
enum Meaning {
    /// The server waits for more of the command.
    Question,
    /// The end of the command with this number.
    End(u32, Status, String),
    /// Something else that the server says, also without a question.
    Word(Status, String),
    Data,
}

impl<S: AsyncRead + AsyncWrite + Unpin> Connection<S> {
    pub fn new(stream: S) -> Self {
        Self {
            stream: BufReader::new(stream),
            count: 0,
            left: 0,
        }
    }

    /// The stream without what the server has sent already. Before the
    /// encryption, that can be of somebody else.
    pub fn into_stream(self) -> S {
        self.stream.into_inner()
    }

    /// The first words of the server.
    pub async fn greeting(&mut self) -> Result<()> {
        self.left = SHORT;
        match meaning(&self.answer().await?)? {
            Meaning::Word(Status::Ok, _) => Ok(()),
            Meaning::Word(Status::Bye | Status::No | Status::Bad, words) => {
                Err(ImapError::Bye(words))
            }
            Meaning::Word(Status::Preauth, _) => Err(ImapError::NoLogin),
            _ => Err(ImapError::Nonsense),
        }
    }

    /// Sends a short command, and waits until the server has done it.
    pub async fn run(&mut self, command: &str) -> Result<()> {
        self.ask(command, SHORT).await.map(drop)
    }

    /// The same, with what the server says until then. It can also say something
    /// that nobody has asked for. `most` is the limit for all bytes of it.
    pub async fn ask(&mut self, command: &str, most: usize) -> Result<Heard> {
        self.ask_with(&[Part::Text(command)], most).await
    }

    /// Sends a command with values that cannot be in quotes. The server says for each
    /// one that it waits for it.
    pub async fn ask_with(&mut self, parts: &[Part<'_>], most: usize) -> Result<Heard> {
        self.count += 1;
        self.left = most;
        let mut heard = Heard::default();
        let mut line = format!("D{} ", self.count);
        for part in parts {
            match part {
                Part::Text(text) => line.push_str(text),
                Part::Value(value) => {
                    self.send(&format!("{line}{{{}}}", value.len())).await?;
                    line.clear();
                    match self.next(&mut heard).await? {
                        Next::Question => self.stream.write_all(value).await?,
                        Next::Done => return Err(ImapError::Nonsense),
                    }
                }
            }
        }
        self.send(&line).await?;
        match self.next(&mut heard).await? {
            Next::Done => Ok(heard),
            Next::Question => Err(ImapError::Nonsense),
        }
    }

    /// What the server can do. It can be more after the encryption.
    pub async fn abilities(&mut self) -> Result<Abilities> {
        let heard = self.ask("CAPABILITY", SHORT).await?;
        let lines = heard.data.iter().filter_map(|answer| match answer.first() {
            Some(Piece::Line(line)) => Some(String::from_utf8_lossy(line).to_uppercase()),
            _ => None,
        });
        let mut abilities = HashSet::new();
        for line in lines {
            if let Some(words) = line.strip_prefix("* CAPABILITY ") {
                abilities.extend(words.split(' ').map(ToOwned::to_owned));
            }
        }
        Ok(Abilities(abilities))
    }

    /// Signs in with a method that sends one text, for example `PLAIN`.
    ///
    /// Google and Microsoft document only the form with the text in the command.
    /// The standard allows it for servers that offer it (RFC 4959).
    pub async fn authenticate(
        &mut self,
        method: &str,
        answer: &str,
        abilities: &Abilities,
    ) -> Result<()> {
        let mut answer = BASE64_STANDARD.encode(answer);
        let command = match abilities.has("SASL-IR") {
            true => format!("AUTHENTICATE {method} {}", std::mem::take(&mut answer)),
            false => format!("AUTHENTICATE {method}"),
        };
        self.count += 1;
        self.left = SHORT;
        self.send(&format!("D{} {command}", self.count)).await?;
        let mut heard = Heard::default();
        for _ in 0..QUESTIONS {
            match self.next(&mut heard).await? {
                Next::Done => return Ok(()),
                // After a refusal, some servers ask once more and want an empty
                // answer.
                Next::Question => self.send(&std::mem::take(&mut answer)).await?,
            }
        }
        Err(ImapError::Nonsense)
    }

    async fn send(&mut self, line: &str) -> Result<()> {
        // One write, so that it is one packet.
        self.stream
            .write_all(format!("{line}\r\n").as_bytes())
            .await?;
        self.stream.flush().await?;
        Ok(())
    }

    /// Reads until the end of the command, or until the server asks something.
    async fn next(&mut self, heard: &mut Heard) -> Result<Next> {
        let mut bye = None;
        loop {
            let answer = match (self.answer().await, bye) {
                (Err(ImapError::Io(error)), Some(words)) if is_end(&error) => {
                    return Err(ImapError::Bye(words));
                }
                (answer, _) => answer?,
            };
            bye = match meaning(&answer)? {
                Meaning::Question => return Ok(Next::Question),
                Meaning::End(count, status, words) if count == self.count => {
                    return match status {
                        Status::Ok => {
                            heard.words.push(words);
                            Ok(Next::Done)
                        }
                        Status::No => Err(ImapError::Refused(words)),
                        _ => Err(ImapError::Bad(words)),
                    };
                }
                Meaning::End(..) => return Err(ImapError::Nonsense),
                // The answer to a logout has one before its end.
                Meaning::Word(Status::Bye, words) => Some(words),
                Meaning::Word(_, words) => {
                    heard.words.push(words);
                    None
                }
                Meaning::Data => {
                    heard.data.push(answer);
                    None
                }
            };
        }
    }

    async fn answer(&mut self) -> Result<Vec<Piece>> {
        let mut pieces = Vec::new();
        loop {
            let mut line = self.line().await?;
            // The words of a person can end like a size.
            let size = match pieces.is_empty() && has_words(&line) {
                true => None,
                false => cut_size(&mut line),
            };
            pieces.push(Piece::Line(line));
            let Some(size) = size else {
                return Ok(pieces);
            };
            pieces.push(Piece::Value(self.value(size).await?));
        }
    }

    /// A line without its end.
    async fn line(&mut self) -> Result<Vec<u8>> {
        let mut line = Vec::new();
        let most = u64::try_from(self.left).unwrap_or(u64::MAX);
        let mut part = (&mut self.stream).take(most);
        part.read_until(b'\n', &mut line).await?;
        self.left -= line.len();
        match line.pop() {
            Some(b'\n') => {}
            Some(_) if self.left == 0 => return Err(ImapError::TooMuch),
            None if self.left == 0 => return Err(ImapError::TooMuch),
            _ => return Err(io::Error::from(ErrorKind::UnexpectedEof).into()),
        }
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        Ok(line)
    }

    /// A value of this size. The memory grows with what arrives, and not with what
    /// the server promises.
    async fn value(&mut self, size: usize) -> Result<Vec<u8>> {
        if size > self.left {
            return Err(ImapError::TooMuch);
        }
        self.left -= size;
        let mut value = Vec::new();
        let most = u64::try_from(size).unwrap_or(u64::MAX);
        let mut part = (&mut self.stream).take(most);
        if part.read_to_end(&mut value).await? < size {
            return Err(io::Error::from(ErrorKind::UnexpectedEof).into());
        }
        Ok(value)
    }
}

/// The names in upper case.
#[derive(Debug, Default)]
pub(crate) struct Abilities(HashSet<String>);

impl Abilities {
    pub fn has(&self, name: &str) -> bool {
        self.0.contains(name)
    }
}

enum Next {
    Done,
    Question,
}

fn is_end(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::UnexpectedEof | ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted
    )
}

/// The word at the start, and the rest behind the space.
fn first_word(line: &[u8]) -> (&[u8], &[u8]) {
    let end = line.iter().position(|byte| *byte == b' ');
    match end {
        Some(end) => (&line[..end], &line[end + 1..]),
        None => (line, &[]),
    }
}

fn status(word: &[u8]) -> Option<Status> {
    let known: [(&[u8], Status); 5] = [
        (b"OK", Status::Ok),
        (b"NO", Status::No),
        (b"BAD", Status::Bad),
        (b"PREAUTH", Status::Preauth),
        (b"BYE", Status::Bye),
    ];
    let known = known.into_iter();
    let mut same = known.filter(|(name, _)| word.eq_ignore_ascii_case(name));
    same.next().map(|(_, status)| status)
}

/// Whether the rest of the line is a text for people.
fn has_words(line: &[u8]) -> bool {
    let (start, rest) = first_word(line);
    start == b"+" || status(first_word(rest).0).is_some()
}

/// Takes the size of the value behind the line away: `{12}`, or `~{12}` for one
/// with any bytes.
fn cut_size(line: &mut Vec<u8>) -> Option<usize> {
    let inner = line.strip_suffix(b"}")?;
    let start = inner.iter().rposition(|byte| *byte == b'{')?;
    let digits = &inner[start + 1..];
    let digits = digits.strip_suffix(b"+").unwrap_or(digits);
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    // A number that is too large for the type is too large for every limit.
    let size = std::str::from_utf8(digits).ok()?.parse();
    let start = match line[..start].last() {
        Some(b'~') => start - 1,
        _ => start,
    };
    line.truncate(start);
    Some(size.unwrap_or(usize::MAX))
}

fn meaning(answer: &[Piece]) -> Result<Meaning> {
    let Some(Piece::Line(line)) = answer.first() else {
        return Err(ImapError::Nonsense);
    };
    let (start, rest) = first_word(line);
    let (word, words) = first_word(rest);
    let words = || String::from_utf8_lossy(words).trim().to_owned();
    match (start, status(word)) {
        (b"+", _) => Ok(Meaning::Question),
        (b"*", Some(status)) => Ok(Meaning::Word(status, words())),
        (b"*", None) if !rest.is_empty() => Ok(Meaning::Data),
        (tag, Some(status)) => match count_of(tag) {
            Some(count) => Ok(Meaning::End(count, status, words())),
            None => Err(ImapError::Nonsense),
        },
        _ => Err(ImapError::Nonsense),
    }
}

/// The number in the tag of a command, see [`Connection::start`].
fn count_of(tag: &[u8]) -> Option<u32> {
    let digits = tag.strip_prefix(b"D").or_else(|| tag.strip_prefix(b"d"))?;
    std::str::from_utf8(digits).ok()?.parse().ok()
}

/// A text for a command, in quotes. Only [`fits_in_quotes`] can say whether that is
/// possible.
pub(crate) fn quoted(text: &str) -> String {
    format!("\"{}\"", escaped(text))
}

/// The part between the quotes.
pub(crate) fn escaped(text: &str) -> String {
    text.replace('\\', r"\\").replace('"', r#"\""#)
}

/// Letters outside ASCII and the end of a line cannot be in quotes.
pub(crate) fn fits_in_quotes(text: &str) -> bool {
    text.chars().all(|sign| matches!(sign, ' '..='~'))
}

#[cfg(test)]
mod tests {
    use tokio::io::duplex;

    use super::*;

    /// What the client makes of these bytes, when the server ends behind them.
    async fn read(bytes: &[u8]) -> Result<Vec<Piece>> {
        let mut connection = with(bytes).await;
        connection.left = SHORT;
        connection.answer().await
    }

    async fn with(bytes: &[u8]) -> Connection<tokio::io::DuplexStream> {
        let (near, mut far) = duplex(1 << 20);
        far.write_all(bytes).await.unwrap();
        // The commands go nowhere, and nothing more arrives.
        tokio::spawn(async move {
            far.shutdown().await.unwrap();
            let _ = tokio::io::copy(&mut far, &mut tokio::io::sink()).await;
        });
        Connection::new(near)
    }

    fn line(text: &str) -> Piece {
        Piece::Line(text.into())
    }

    #[tokio::test]
    async fn an_answer_has_lines_and_values() {
        for (bytes, expected) in [
            (&b"* OK hello\r\n"[..], vec![line("* OK hello")]),
            (b"* 3 EXISTS\n* 4 EXISTS\r\n", vec![line("* 3 EXISTS")]),
            (
                b"* 1 FETCH (BODY[] {5}\r\na\0\r\nb FLAGS ())\r\n",
                vec![
                    line("* 1 FETCH (BODY[] "),
                    Piece::Value(b"a\0\r\nb".into()),
                    line(" FLAGS ())"),
                ],
            ),
            (
                b"* 1 FETCH (BINARY[] ~{0}\r\n X {1+}\r\n{)\r\n",
                vec![
                    line("* 1 FETCH (BINARY[] "),
                    Piece::Value(Vec::new()),
                    line(" X "),
                    Piece::Value(b"{".into()),
                    line(")"),
                ],
            ),
            // These are only words.
            (b"* OK look at {5}\r\n", vec![line("* OK look at {5}")]),
            (b"d1 no {5}\r\n", vec![line("d1 no {5}")]),
            (b"+ {5}\r\n", vec![line("+ {5}")]),
            (b"* LIST {x}\r\n", vec![line("* LIST {x}")]),
            (b"* LIST {}\r\n", vec![line("* LIST {}")]),
        ] {
            assert_eq!(read(bytes).await.unwrap(), expected);
        }
    }

    #[tokio::test]
    async fn too_much_and_too_little_are_errors() {
        let long = vec![b'('; SHORT + 1];
        let many = b"* X {0}\r\n".repeat(SHORT / 9 + 1);
        for bytes in [
            &long[..],
            &many,
            // Nobody waits for these bytes, and no memory is taken for them.
            b"* LIST () \"/\" {536000000}\r\n",
            b"* LIST {99999999999999999999999999}\r\n",
        ] {
            let error = read(bytes).await.unwrap_err();
            assert!(matches!(error, ImapError::TooMuch), "{error}");
        }
        for bytes in [
            &b""[..],
            b"* OK",
            b"* LIST {5}\r\nabc",
            b"* LIST {5}\r\nabcde",
        ] {
            let error = read(bytes).await.unwrap_err();
            assert!(matches!(error, ImapError::Io(_)), "{error}");
        }
    }

    #[tokio::test]
    async fn a_command_ends_with_its_own_number() {
        for (bytes, expected) in [
            (&b"D1 OK done\r\n"[..], "Ok(())"),
            (b"d1 ok\r\n", "Ok(())"),
            (
                b"* 5 EXISTS\r\n* OK still here\r\n* X {2}\r\n\r\n\r\nD1 OK x\r\n",
                "Ok(())",
            ),
            (b"* BYE see you\r\nD1 OK done\r\n", "Ok(())"),
            (
                b"D1 NO [AUTH] \xd0\xbd\xd0\xb5\xd1\x82\r\n",
                "Err(Refused(\"[AUTH] нет\"))",
            ),
            (b"D1 BAD\r\n", "Err(Bad(\"\"))"),
            (b"* BYE too many\r\n", "Err(Bye(\"too many\"))"),
            (b"D2 OK done\r\n", "Err(Nonsense)"),
            (b"A1 OK done\r\n", "Err(Nonsense)"),
            (b"D1 done\r\n", "Err(Nonsense)"),
            (b"HTTP/1.1 400 Bad Request\r\n", "Err(Nonsense)"),
            (b"\r\n", "Err(Nonsense)"),
            (b"*\r\n", "Err(Nonsense)"),
            (b"+ more\r\n", "Err(Nonsense)"),
        ] {
            let end = with(bytes).await.run("NOOP").await;
            assert_eq!(format!("{end:?}"), expected);
        }
        let ended = with(b"* 1 EXISTS\r\n").await.run("NOOP").await;
        assert!(matches!(ended, Err(ImapError::Io(_))));
        // An endless line of answers.
        let many = b"* 1 EXISTS\r\n".repeat(SHORT / 12 + 1);
        let end = with(&many).await.run("NOOP").await;
        assert!(matches!(end, Err(ImapError::TooMuch)));
    }

    #[tokio::test]
    async fn a_sign_in_answers_only_a_few_questions() {
        for (bytes, is_good) in [
            (&b"+\r\nD1 OK\r\n"[..], true),
            (b"+ \r\n+ e30=\r\nD1 NO wrong\r\n", false),
            (b"D1 NO unknown method\r\n", false),
            (b"+\r\n+\r\n+\r\n+\r\nD1 OK\r\n", false),
        ] {
            let abilities = Abilities::default();
            let mut connection = with(bytes).await;
            let end = connection.authenticate("PLAIN", "x", &abilities).await;
            assert_eq!(end.is_ok(), is_good, "{end:?}");
        }
    }

    #[tokio::test]
    async fn a_value_waits_for_the_server() {
        let (near, far) = duplex(1 << 10);
        let mut connection = Connection::new(near);
        let server = async {
            let mut far = BufReader::new(far);
            let mut line = String::new();
            far.read_line(&mut line).await.unwrap();
            assert_eq!(line, "D1 SEARCH TEXT {3}\r\n");
            far.write_all(b"* 4 EXISTS\r\n+ go on\r\n").await.unwrap();
            let mut rest = [0; 7];
            far.read_exact(&mut rest).await.unwrap();
            assert_eq!(&rest, b"\"\r\n X\r\n");
            far.write_all(b"* OK [X 5] y\r\nD1 OK done\r\n")
                .await
                .unwrap();
        };
        let parts = [
            Part::Text("SEARCH TEXT "),
            Part::Value(b"\"\r\n"),
            Part::Text(" X"),
        ];
        let (heard, ()) = tokio::join!(connection.ask_with(&parts, SHORT), server);
        let heard = heard.unwrap();
        assert_eq!(heard.data, [[line("* 4 EXISTS")]]);
        assert_eq!(heard.words, ["[X 5] y", "done"]);
    }

    #[tokio::test]
    async fn a_server_says_what_it_can_do() {
        let bytes = b"* 1 EXISTS\r\n* capability IMAP4rev1 Sasl-IR auth=PLAIN\r\nD1 OK\r\n";
        let abilities = with(bytes).await.abilities().await.unwrap();
        for (name, is_there) in [("SASL-IR", true), ("AUTH=PLAIN", true), ("PLAIN", false)] {
            assert_eq!(abilities.has(name), is_there, "{name}");
        }
    }

    #[test]
    fn a_text_in_quotes_stays_one_text() {
        assert_eq!(quoted(r#"a "b" \"#), r#""a \"b\" \\""#);
        assert!(fits_in_quotes(r#"a "b" \ ~"#));
        for text in ["ä", "a\r\nb", "a\0", "a\tb"] {
            assert!(!fits_in_quotes(text));
        }
    }

    /// Changes good conversations at random places. Every end is fine if it is one:
    /// no panic, no full stack, and no waiting. `DEPAPER_TEST_ROUNDS` sets how many.
    #[tokio::test]
    async fn no_server_can_stop_the_client() {
        let rounds = std::env::var("DEPAPER_TEST_ROUNDS");
        let rounds = rounds.map_or(20_000, |rounds| rounds.parse().unwrap());
        let good: [&[u8]; 6] = [
            b"* OK hello\r\nD1 OK done\r\n* CAPABILITY SASL-IR\r\nD2 OK\r\n+ \r\nD3 OK in\r\n",
            b"* 1 FETCH (UID 5 BODY[]<0> {10}\r\n0123456789 FLAGS (\\Seen))\r\nD1 OK\r\n",
            b"* LIST (\\HasNoChildren) \"/\" {5}\r\nINBOX\r\nD1 NO x\r\n* BYE\r\n",
            b"* SEARCH 1 2 3 4294967295\r\n* 1 EXISTS\r\nD1 OK\r\n",
            b"* 1 FETCH (BODYSTRUCTURE ((((((\"text\" \"plain\")))))))\r\nD1 BAD\r\n",
            b"+ e30=\r\n+ \r\nD1 NO [AUTHENTICATIONFAILED] no\r\n",
        ];
        let pieces: [&[u8]; 14] = [
            b"{",
            b"}",
            b"\r\n",
            b"\n",
            b"(",
            b"\"",
            b"* ",
            b"+ ",
            b"D1 ",
            b"{4294967296}\r\n",
            b"~{3}\r\n",
            b"\0",
            b"\xff",
            b"OK ",
        ];
        let mut random = Random(0x5eed);
        for _ in 0..rounds {
            let mut bytes = good[random.below(good.len())].to_vec();
            for _ in 0..=random.below(6) {
                let place = random.below(bytes.len() + 1);
                match random.below(5) {
                    0 => bytes.truncate(place),
                    1 => {
                        let end = (place + random.below(12)).min(bytes.len());
                        bytes.drain(place..end);
                    }
                    2 => {
                        let piece = pieces[random.below(pieces.len())];
                        let piece = piece.repeat(1 + random.below(3) * random.below(400));
                        bytes.splice(place..place, piece);
                    }
                    3 => {
                        let other = good[random.below(good.len())];
                        bytes.splice(place..place, other.iter().copied());
                    }
                    _ => {
                        if let Some(byte) = bytes.get_mut(place) {
                            *byte = random.below(256) as u8;
                        }
                    }
                }
            }
            let talk = async {
                let mut connection = with(&bytes).await;
                let _ = connection.greeting().await;
                let _ = connection.run("NOOP").await;
                let heard = connection.ask("NOOP", SHORT).await.unwrap_or_default();
                for answer in heard.data {
                    let _ = crate::fetched::listed(answer.clone());
                    let _ = crate::fetched::found(answer.clone());
                    let _ = crate::fetched::fetched(answer);
                }
                let abilities = connection.abilities().await.unwrap_or_default();
                let _ = connection.authenticate("PLAIN", "x", &abilities).await;
            };
            let end = tokio::time::timeout(Duration::from_secs(20), talk).await;
            assert!(end.is_ok(), "{:?}", String::from_utf8_lossy(&bytes));
        }
    }

    /// Always the same numbers, so that a failure comes again.
    struct Random(u64);

    impl Random {
        fn below(&mut self, end: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            usize::try_from(self.0 % end as u64).unwrap()
        }
    }
}
