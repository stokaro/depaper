//! Reads the mails in a folder. Nothing here changes a mail, also not whether
//! somebody has read it.

use encoding_rs::Encoding;
use jiff::civil::Date;
use tokio::time::timeout;

use crate::fetched::{Fetched, code, fetched, found, listed};
use crate::imap::{Heard, ImapError, Part, SHORT, fits_in_quotes, quoted};
use crate::names::{decoded, encoded};
use crate::{Mailbox, MailboxError};

/// How many bytes of a mail one command brings.
pub const PIECE: u64 = 4 << 20;

/// The most bytes for the numbers of the mails that a search has found, about a
/// million of them.
const NUMBERS: usize = 12 << 20;

/// The most bytes for the names of all folders.
const NAMES: usize = 4 << 20;

/// The most bytes for the lines of the header of one mail that somebody asks for.
const LINES: usize = 64 << 10;

/// A command that brings much gets this many times the usual patience.
const LONG: u32 = 10;

/// What must be true for a mail. An empty value does not count.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Search {
    /// The day when the mail came to the server.
    pub since: Option<Date>,
    pub from: String,
    pub to: String,
    pub subject: String,
    pub body: String,
    pub is_unread: bool,
    pub is_unflagged: bool,
    pub without_keyword: Option<String>,
}

/// An open folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Folder {
    /// The numbers of the mails are only valid with this value. The folder has
    /// another one when somebody creates it again.
    pub validity: Option<u32>,
}

/// The lines of a header that say which mail it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeaderLines {
    pub uid: u32,
    /// The lines with the subject, the date and the message ID.
    pub content: Vec<u8>,
}

impl Mailbox {
    /// Whether the connection can still be used after an error.
    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// Opens a folder for reading. The result is nothing if there is none with this
    /// name.
    pub async fn open_folder(&mut self, name: &str) -> Result<Option<Folder>, MailboxError> {
        self.select("EXAMINE", name).await
    }

    pub(crate) async fn select(
        &mut self,
        command: &str,
        name: &str,
    ) -> Result<Option<Folder>, MailboxError> {
        let command = format!("{command} {}", quoted(&encoded(name)));
        let heard = match self.ask(&[Part::Text(&command)], SHORT, 1).await {
            Ok(heard) => heard,
            Err(ImapError::Refused(_)) if !self.has_folder(name).await? => return Ok(None),
            Err(error) => return Err(self.failed("the opening of the folder", &error)),
        };
        let mut words = heard.words.iter();
        let validity = words.find_map(|words| code(words, "UIDVALIDITY"));
        Ok(Some(Folder { validity }))
    }

    /// Whether somebody can open a folder with this name.
    pub async fn has_folder(&mut self, name: &str) -> Result<bool, MailboxError> {
        // `*` and `%` stand for other letters here.
        let command = format!("LIST \"\" {}", quoted(&encoded(name)));
        let names = self.names(&command).await?;
        let is_inbox = |name: &str| name.eq_ignore_ascii_case("INBOX");
        Ok(names
            .iter()
            .any(|known| known == name || is_inbox(known) && is_inbox(name)))
    }

    /// The names of all folders, for a message.
    pub async fn folders(&mut self) -> Result<Vec<String>, MailboxError> {
        self.names("LIST \"\" \"*\"").await
    }

    async fn names(&mut self, command: &str) -> Result<Vec<String>, MailboxError> {
        let heard = self.ask(&[Part::Text(command)], NAMES, 1).await;
        let heard = heard.map_err(|error| self.failed("the list of the folders", &error))?;
        let names = heard.data.into_iter().filter_map(listed);
        let names = names.map(|name| decoded(&String::from_utf8_lossy(&name)));
        Ok(names.collect())
    }

    /// The numbers of the mails in the open folder, the oldest first. `charset` is
    /// for a search with letters outside ASCII.
    pub async fn search(
        &mut self,
        search: &Search,
        charset: &str,
    ) -> Result<Vec<u32>, MailboxError> {
        let step = "the search";
        let mut parts = Vec::new();
        let mut is_ascii = true;
        for (key, text) in [
            ("FROM", &search.from),
            ("TO", &search.to),
            ("SUBJECT", &search.subject),
            ("BODY", &search.body),
        ] {
            if text.is_empty() {
                continue;
            }
            if fits_in_quotes(text) {
                parts.push(Owned::Text(format!(" {key} {}", quoted(text))));
                continue;
            }
            is_ascii = false;
            let known = Encoding::for_label(charset.trim().as_bytes());
            let value = known.map(|known| known.encode(text));
            let Some((value, _, false)) = value else {
                let reason = format!("the character set {charset:?} does not have all letters");
                return Err(self.other(step, &reason));
            };
            parts.push(Owned::Text(format!(" {key} ")));
            parts.push(Owned::Value(value.into_owned()));
        }
        let mut start = "UID SEARCH".to_owned();
        if !is_ascii {
            start += &format!(" CHARSET {}", quoted(charset.trim()));
        }
        // One word must always be there.
        start += " ALL";
        for (is_there, words) in [
            (search.is_unread, " UNSEEN"),
            (search.is_unflagged, " UNFLAGGED"),
        ] {
            start += if is_there { words } else { "" };
        }
        if let Some(keyword) = &search.without_keyword {
            if self.has_labels().await? {
                start += &format!(" NOT X-GM-LABELS {}", quoted(&encoded(keyword)));
            } else if is_keyword(keyword) {
                start += &format!(" UNKEYWORD {keyword}");
            } else {
                // A person has written it, and it has no quotes in the command.
                let reason = format!("{keyword:?} cannot be a keyword");
                return Err(self.other(step, &reason));
            }
        }
        if let Some(day) = search.since {
            start += &format!(" SINCE {}", day_of(day));
        }
        let command: Vec<_> = [Part::Text(&start)]
            .into_iter()
            .chain(parts.iter().map(Owned::part))
            .collect();
        self.found_by(&command).await
    }

    /// The numbers that a search finds, sorted.
    pub(crate) async fn found_by(
        &mut self,
        command: &[Part<'_>],
    ) -> Result<Vec<u32>, MailboxError> {
        let heard = self.ask(command, NUMBERS, LONG).await;
        let heard = heard.map_err(|error| self.failed("the search", &error))?;
        let mut uids: Vec<_> = heard.data.into_iter().flat_map(found).collect();
        uids.sort_unstable();
        uids.dedup();
        Ok(uids)
    }

    /// The lines that say which mails these are. A mail that is gone is missing.
    pub async fn header_lines(&mut self, uids: &[u32]) -> Result<Vec<HeaderLines>, MailboxError> {
        let numbers: Vec<_> = uids.iter().map(ToString::to_string).collect();
        let what = "BODY.PEEK[HEADER.FIELDS (SUBJECT DATE MESSAGE-ID)]";
        let command = format!("UID FETCH {} (UID {what})", numbers.join(","));
        let most = SHORT + uids.len() * LINES;
        let fetched = self.fetch(&command, most, LONG).await?;
        let lines = fetched.into_iter().filter_map(|mail| {
            let uid = mail.uid.filter(|uid| uids.contains(uid))?;
            let content = mail.content?;
            Some(HeaderLines { uid, content })
        });
        Ok(lines.collect())
    }

    /// The bytes of a mail, or nothing if it is gone.
    pub async fn size(&mut self, uid: u32) -> Result<Option<u64>, MailboxError> {
        let command = format!("UID FETCH {uid} (UID RFC822.SIZE)");
        let fetched = self.fetch(&command, SHORT, 1).await?;
        let mut mails = fetched.into_iter().filter(|mail| mail.uid == Some(uid));
        Ok(mails.find_map(|mail| mail.size))
    }

    /// At most [`PIECE`] bytes of a mail from this place on. Fewer bytes mean that it
    /// ends there. The result is nothing if the mail is gone.
    pub async fn piece(&mut self, uid: u32, start: u64) -> Result<Option<Vec<u8>>, MailboxError> {
        let command = format!("UID FETCH {uid} (UID BODY.PEEK[]<{start}.{PIECE}>)");
        let most = SHORT + usize::try_from(PIECE).unwrap_or(usize::MAX);
        let fetched = self.fetch(&command, most, LONG).await?;
        let mut mails = fetched.into_iter().filter(|mail| mail.uid == Some(uid));
        Ok(mails.find_map(|mail| mail.content))
    }

    async fn fetch(
        &mut self,
        command: &str,
        most: usize,
        times: u32,
    ) -> Result<Vec<Fetched>, MailboxError> {
        let heard = self.ask(&[Part::Text(command)], most, times).await;
        let heard = heard.map_err(|error| self.failed("the reading of a mail", &error))?;
        Ok(heard.data.into_iter().filter_map(fetched).collect())
    }

    /// Sends a command, and gives the server this many times the usual patience.
    pub(crate) async fn ask(
        &mut self,
        parts: &[Part<'_>],
        most: usize,
        times: u32,
    ) -> Result<Heard, ImapError> {
        let patience = self.patience * times;
        let answer = timeout(patience, self.connection.ask_with(parts, most)).await;
        let answer = answer.unwrap_or(Err(ImapError::Silent(patience)));
        // After every other error, nobody knows what the next bytes belong to.
        self.is_open &= matches!(
            answer,
            Ok(_) | Err(ImapError::Refused(_) | ImapError::Bad(_))
        );
        answer
    }

    pub(crate) fn failed(&self, step: &str, error: &ImapError) -> MailboxError {
        self.other(step, &error.to_string())
    }

    pub(crate) fn other(&self, step: &str, reason: &str) -> MailboxError {
        MailboxError::Failed {
            server: self.server.clone(),
            step: step.into(),
            reason: self.password.hidden_in(reason, &self.user),
        }
    }
}

enum Owned {
    Text(String),
    Value(Vec<u8>),
}

impl Owned {
    fn part(&self) -> Part<'_> {
        match self {
            Self::Text(text) => Part::Text(text),
            Self::Value(value) => Part::Value(value),
        }
    }
}

/// Whether a server can have this keyword (`atom` in RFC 3501).
pub fn is_keyword(text: &str) -> bool {
    let is_good = |sign: char| sign.is_ascii_graphic() && !"(){%*\"\\]".contains(sign);
    !text.is_empty() && text.chars().all(is_good)
}

/// `1-Feb-2024`. The names of the months are always English.
fn day_of(day: Date) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month = usize::try_from(day.month() - 1).unwrap_or_default();
    format!("{}-{}-{:04}", day.day(), MONTHS[month], day.year())
}
