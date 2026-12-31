//! The work with one account: the folders, the searches and the mails.

use std::collections::HashSet;
use std::time::Instant;

use depaper_database::escaped;
use depaper_mail::{Mailbox, PIECE, Search};
use depaper_processing::{Envelope, Error as ProcessingError, InstallationError, Stop};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};

use super::files::Letters;
use super::known::{Strangers, letter_of, move_known, sorted, without_known};
use super::row::{Letter, MailEnd, Origin, Place, about_lost, hold_origin};
use super::{Fetch, Mailroom, Open, Tried, Trouble};
use crate::import::{Incoming, blocking};
use crate::mail_rule::APPLE;
use crate::object::{Found, repeated};
use crate::{Error, MailRule};

/// The largest mail. One with a larger file cannot leave most mail servers.
const LARGEST_MAIL: u64 = 256 << 20;

/// The most files of one mail. They are all open at the same time.
const MOST_FILES: usize = 500;

/// So many headers come with one command.
const HEADERS_AT_ONCE: usize = 500;

/// In the place of a name, for the files behind the end of what the server has sent.
const NO_END: &str = "the end of the mail, which the mail server did not send";

/// How often a connection may break in a row without any progress.
const ATTEMPTS: u32 = 3;

/// So many names of folders are in the message about a missing one.
const NAMED: usize = 10;

/// The work with one account.
pub(super) struct Run<'a> {
    pub room: &'a Mailroom,
    pub origin: Origin,
    pub charset: String,
    pub login: depaper_mail::MailLogin,
    pub mailbox: Option<Mailbox>,
    pub open: Open,
    pub fetch: Fetch,
    pub start: Instant,
    /// Whether this fetch has worked with a mail.
    pub has_begun: bool,
    /// The mails with fewer bytes than the server has said.
    pub shorter: u64,
}

impl Run<'_> {
    /// Whether the last connection is gone, and nobody could open another one.
    pub(super) fn is_lost(&self) -> bool {
        !self.mailbox.as_ref().is_some_and(Mailbox::is_open)
    }

    /// The mailbox with this folder open for reading, and its UIDVALIDITY.
    async fn open(&mut self, folder: &str) -> Tried<Option<u32>> {
        if self.is_lost() {
            self.mailbox = Some(self.room.mailboxes.open(&self.login).await?);
        }
        let mailbox = self.mailbox.as_mut().expect("it is open");
        if let Some(folder) = mailbox.open_folder(folder).await? {
            return Ok(folder.validity);
        }
        let folders = mailbox.folders().await?;
        let names = folders.iter().take(NAMED);
        let names: Vec<_> = names.map(|name| escaped(name).to_string()).collect();
        let more = match folders.len().saturating_sub(NAMED) {
            0 => String::new(),
            more => format!(" and {more} more"),
        };
        Err(Trouble::Rule(format!(
            "there is no folder {}; the account has {}{more}",
            escaped(folder),
            names.join(", ")
        )))
    }

    fn mailbox(&mut self) -> &mut Mailbox {
        self.mailbox.as_mut().expect("a folder is open")
    }

    pub(super) async fn rule(&mut self, found: &Found<MailRule>) -> Tried<()> {
        let rule = &found.object;
        let validity = self.open(&rule.folder).await?;
        if rule.action == MailRule::MOVE {
            let target = rule.action_parameter.as_deref().unwrap_or_default();
            // Otherwise all mails would be imported, and none of them would go.
            if target.is_empty() || !self.mailbox().has_folder(target).await? {
                let target = escaped(target);
                return Err(Trouble::Rule(format!(
                    "there is no folder {target} for the mails, so none is imported"
                )));
            }
        }
        let search = search_of(rule, &self.room.imports.settings().time_zone);
        let charset = self.charset.clone();
        let mut uids = self.mailbox().search(&search, &charset).await?;
        let taken = self.open.taken.entry(rule.folder.clone()).or_default();
        uids.retain(|uid| taken.get(uid).is_none_or(|taken| *taken == rule.id));
        let new = self.new_mails(rule, validity, &uids).await?;
        // Also the ones that a problem stops are for this rule.
        let taken = self.open.taken.entry(rule.folder.clone()).or_default();
        taken.extend(new.iter().map(|uid| (*uid, rule.id)));

        let mut broken = 0;
        let mut skipped = 0;
        let mut rest = new.into_iter().peekable();
        while let Some(uid) = rest.peek().copied() {
            if self.open.failed.contains(&(rule.id, uid)) {
                rest.next();
                continue;
            }
            let has_room = self.room.has_room(self.origin.account, 1).await?;
            let is_over = self.has_begun && self.start.elapsed() >= self.room.turn;
            if is_over || !has_room {
                self.fetch.is_open = true;
                self.fetch.has_room = has_room;
                return Ok(());
            }
            let place = Place {
                folder: rule.folder.clone(),
                uid,
                validity,
            };
            if self.room.has_to_wait(rule.id, &place) {
                rest.next();
                continue;
            }
            let mail = async {
                if self.is_lost() && self.open(&rule.folder).await? != validity {
                    return Err(Trouble::Rule(
                        "somebody has made the folder again at this moment".into(),
                    ));
                }
                self.mail(found, place).await
            };
            match mail.await {
                Ok(()) => skipped = 0,
                // A missing key says nothing about the next message.
                Err(trouble @ Trouble::Decryption) => {
                    skipped = 0;
                    self.open.failed.insert((rule.id, uid));
                    let words = format!("rule {}: mail {uid}: {trouble}", escaped(&rule.name));
                    self.fetch.errors.push(words);
                }
                Err(Trouble::Mailbox(error)) if self.is_lost() && broken + 1 < ATTEMPTS => {
                    broken += 1;
                    tracing::info!(
                        "the connection to a mail server ended, and Depaper opens it again: {error}"
                    );
                    continue;
                }
                // The next mail has no better chance.
                Err(trouble) if trouble.is_for_all() || skipped + 1 == ATTEMPTS => {
                    return Err(trouble);
                }
                // The others must not wait behind this one for good. The next run tries
                // it again.
                Err(trouble) => {
                    skipped += 1;
                    self.open.failed.insert((rule.id, uid));
                    let (rule, folder) = (escaped(&rule.name), escaped(&rule.folder));
                    let words = format!("rule {rule}: the mail {uid} in {folder}: {trouble}");
                    self.fetch.problems.push(words);
                }
            }
            broken = 0;
            self.has_begun = true;
            rest.next();
        }
        Ok(())
    }

    /// The found mails that the rule has not handled yet, the oldest first.
    async fn new_mails(
        &mut self,
        rule: &MailRule,
        validity: Option<u32>,
        uids: &[u32],
    ) -> Tried<Vec<u32>> {
        let database = self.room.archive().database().clone();
        let mut connection = database.connection().await?;
        let new = without_known(&mut connection, rule.id, &rule.folder, validity, uids).await?;
        if new.is_empty() {
            return Ok(new);
        }
        let read = Strangers::read(&mut connection, rule.id, &rule.folder, validity);
        let mut strangers = read.await?;
        drop(connection);
        let (Some(validity), false) = (validity, strangers.is_empty()) else {
            return Ok(new);
        };
        let zone = self.room.imports.settings().time_zone.clone();
        let mut matches = Vec::new();
        for uids in new.chunks(HEADERS_AT_ONCE) {
            let lines = self.mailbox().header_lines(uids).await?;
            let uids: Vec<_> = lines.iter().map(|lines| lines.uid).collect();
            let headers = lines.into_iter().map(|lines| lines.content).collect();
            let envelopes = self.room.envelopes(headers).await?;
            for (uid, envelope) in uids.into_iter().zip(envelopes) {
                let letter = letter_of(&envelope, &zone);
                matches.extend(strangers.take(uid, &letter, &zone));
            }
        }
        if matches.is_empty() {
            return Ok(new);
        }
        repeated(async || {
            let mut transaction = database.begin().await?;
            hold_origin(&mut transaction, rule.id, &self.origin).await?;
            move_known(&mut transaction, &matches, validity).await?;
            transaction.commit().await?;
            Ok(())
        })
        .await?;
        let known: HashSet<_> = matches.iter().map(|found| found.uid).collect();
        self.fetch.recognized += known.len() as u64;
        tracing::warn!(
            rule = rule.id,
            "the folder {} is not the one that the records of the rule know; {} of {} mails were \
             handled before",
            escaped(&rule.folder),
            known.len(),
            new.len()
        );
        Ok(sorted(new.into_iter().filter(|uid| !known.contains(uid))))
    }

    /// Takes one mail. Afterward, it has a row with its imports, or a record.
    async fn mail(&mut self, found: &Found<MailRule>, place: Place) -> Tried<()> {
        let (room, rule, uid) = (self.room, &found.object, place.uid);
        let zone = room.imports.settings().time_zone.clone();
        // Somebody can have moved or deleted it since the search.
        let Some(size) = self.mailbox().size(uid).await? else {
            return Ok(());
        };
        let largest = room.imports.settings().largest_upload.unwrap_or(u64::MAX);
        let largest = Ord::min(largest, LARGEST_MAIL);
        if size > largest {
            let lines = self.mailbox().header_lines(&[uid]).await?;
            let headers = lines.into_iter().map(|lines| lines.content).collect();
            let envelope = room.envelopes(headers).await?.into_iter().next();
            let letter = letter_of(&envelope.unwrap_or_default(), &zone);
            let words = format!(
                "The mail has {} MiB, and Depaper reads mails with up to {} MiB.",
                size.div_ceil(1 << 20),
                largest >> 20
            );
            return self
                .end(rule.id, &place, &letter, MailEnd::Failed, Some(&words))
                .await;
        }
        let Some((mail, length)) = self.download(uid, size).await? else {
            return Ok(());
        };
        let is_shorter = length < size;
        self.shorter += u64::from(is_shorter);
        let (mail, outer) = room.open_mail(mail, largest).await?;
        let path = mail.path().to_owned();
        let imports = room.imports.clone();
        let parts = blocking(move || {
            let zone = &imports.settings().time_zone;
            imports.processing().mail_parts(&path, zone, &Stop::new())
        });
        let parts = match parts.await {
            Ok(parts) => parts,
            Err(error) if self.is_for_good(rule.id, &place, &error) => {
                let letter = letter_of(&Envelope::default(), &zone);
                let words = format!("Depaper cannot read this mail: {error}");
                return self
                    .end(rule.id, &place, &letter, MailEnd::Failed, Some(&words))
                    .await;
            }
            // The next run tries it again.
            Err(error) => return Err(Error::Processing(error).into()),
        };
        let letters = Letters {
            rule: found,
            place,
            // Actions and recognition after a UID reset see the outer headers.
            decrypted: outer.is_some(),
            letter: outer.unwrap_or_else(|| letter_of(&parts.envelope, &zone)),
            parts: &parts,
        };
        if letters.parts.envelope.files.len() > MOST_FILES {
            let words = format!("The mail has more than {MOST_FILES} files.");
            let Letters { place, letter, .. } = &letters;
            let end = self.end(rule.id, place, letter, MailEnd::Failed, Some(&words));
            return end.await;
        }
        let (mut chosen, mut lost) = match room.choose(&letters).await {
            Err(Error::Processing(error)) if self.is_for_good(rule.id, &letters.place, &error) => {
                let words = format!("Depaper cannot read a file of this mail: {error}");
                let Letters { place, letter, .. } = &letters;
                let end = self.end(rule.id, place, letter, MailEnd::Failed, Some(&words));
                return end.await;
            }
            chosen => chosen?,
        };
        // Some servers only estimate the size, so a smaller mail is usual there.
        if is_shorter && letters.parts.envelope.lacks_end {
            lost.push(NO_END.into());
        }
        if rule.consumption_scope != MailRule::ONLY_FILES {
            chosen.push(room.whole_mail(&letters, mail).await?);
        }
        if chosen.is_empty() {
            let Letters { place, letter, .. } = &letters;
            // A later rule of this run can want it.
            let taken = self.open.taken.get_mut(&place.folder);
            taken.map(|taken| taken.remove(&uid));
            return self
                .end(
                    rule.id,
                    place,
                    letter,
                    MailEnd::Nothing,
                    about_lost(&lost).as_deref(),
                )
                .await;
        }
        let files = chosen.len() as u64;
        if room.queue(&self.origin, &letters, chosen, &lost).await? {
            self.fetch.mails += 1;
            self.fetch.files += files;
            self.open.has_files = true;
        }
        Ok(())
    }

    async fn end(
        &mut self,
        rule: i64,
        place: &Place,
        letter: &Letter,
        end: MailEnd,
        error: Option<&str>,
    ) -> Tried<()> {
        self.room
            .write_record(rule, &self.origin, place, letter, end, error)
            .await?;
        self.fetch.others += 1;
        Ok(())
    }

    /// Whether another run would have the same problem with this mail. If a child process
    /// has ended without an answer, nobody knows the reason, so there are some attempts.
    fn is_for_good(&self, rule: i64, place: &Place, error: &ProcessingError) -> bool {
        use InstallationError::{Killed, OutOfMemory, Stopped, TookTooLong};
        match error {
            ProcessingError::File(_) => true,
            ProcessingError::Installation(
                Killed { .. } | OutOfMemory { .. } | Stopped { .. } | TookTooLong { .. },
            ) => self.room.is_last_attempt(rule, place),
            _ => false,
        }
    }

    /// The bytes of the mail as the server has them, and their number, or nothing if it is
    /// gone.
    async fn download(&mut self, uid: u32, size: u64) -> Tried<Option<(Box<Incoming>, u64)>> {
        let imports = self.room.imports.clone();
        let mut file = imports.new_file().await?;
        let mut start = 0;
        let mut has_nothing_more = false;
        loop {
            let piece = self.mailbox().piece(uid, start).await?;
            let length = piece.as_ref().map_or(0, Vec::len) as u64;
            let is_there = match piece {
                Some(_) => true,
                // Behind the end, some servers send nothing in place of an empty text.
                None => start >= size && start > 0 || self.mailbox().size(uid).await?.is_some(),
            };
            if !is_there {
                return Ok(None);
            }
            let Some(piece) = piece.filter(|piece| !piece.is_empty()) else {
                if start == 0 && size > 0 {
                    let words = "the server says that it is there, and sends nothing of it";
                    return Err(Trouble::Rule(words.into()));
                }
                // Before the size that the server has said, it has to say it twice.
                if start < size && !std::mem::replace(&mut has_nothing_more, true) {
                    continue;
                }
                return Ok(Some((file, start)));
            };
            has_nothing_more = false;
            start += length;
            // The size that a server says is not always right.
            if start > Ord::max(size, PIECE).saturating_mul(2) {
                let words = "the server sends a mail without an end";
                return Err(Trouble::Rule(words.into()));
            }
            file = imports.write_to(file, piece).await?;
            // A server can send less than somebody asks for, and only the size says
            // whether this is the end.
            if length < PIECE && start >= size {
                return Ok(Some((file, start)));
            }
        }
    }
}

/// The search of a rule. The action says which mails are done already, for example
/// the ones that somebody has read.
fn search_of(rule: &MailRule, zone: &TimeZone) -> Search {
    let text = |text: &Option<String>| text.clone().unwrap_or_default().trim().to_owned();
    let mut search = Search {
        from: text(&rule.filter_from),
        to: text(&rule.filter_to),
        subject: text(&rule.filter_subject),
        body: text(&rule.filter_body),
        ..Search::default()
    };
    if rule.maximum_age_days > 0 {
        let today = Timestamp::now().to_zoned_datetime(zone.clone()).date();
        // Before the first day of the calendar, all mails are young enough.
        search.since = today.checked_sub(rule.maximum_age_days.days()).ok();
    }
    match rule.action {
        3 => search.is_unread = true,
        4 => search.is_unflagged = true,
        MailRule::TAG => {
            let keyword = rule.action_parameter.clone().unwrap_or_default();
            match keyword.starts_with(APPLE) {
                // The color is a flag.
                true => search.is_unflagged = true,
                false => search.without_keyword = Some(keyword),
            }
        }
        _ => {}
    }
    search
}
