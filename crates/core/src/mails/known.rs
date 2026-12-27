//! Finds the mails of a folder that a rule has handled already.
//!
//! The number of a mail counts only together with the UIDVALIDITY of its folder. A
//! folder gets another value when somebody creates it again or moves the mailbox to
//! another server, and an old installation has records without a value. Then the
//! subject and the date say whether a mail is known. The record gets the new number.

use std::collections::{BTreeSet, HashMap};

use depaper_database::sea_query::{Alias, Cond, Expr, ExprTrait, Order, Query};
use depaper_database::{Connection, Error as DatabaseError, FromRow};
use depaper_processing::Envelope;
use jiff::civil::date;
use jiff::tz::TimeZone;
use ring::digest::{SHA256, digest};

use super::row::{Letter, RECORDS, WORK, in_work};

/// A question to the database names at most so many mails.
const AT_ONCE: usize = 500;

/// So many letters of a subject count. A record has only its start, with the spaces
/// that the mail has.
const COMPARED: usize = 200;

/// A record that does not fit the folder of today.
#[derive(Clone, Debug, FromRow)]
pub(super) struct Stranger {
    id: i64,
    uid: String,
    uid_validity: Option<String>,
    subject: String,
    received_at: i64,
}

/// The records of a rule and a folder that have another UIDVALIDITY or none, and the
/// mails in work.
#[derive(Debug, Default)]
pub(super) struct Strangers {
    /// By the subject and the second of the date.
    by_letter: HashMap<(String, i64), Vec<Stranger>>,
    /// The subjects of the records without a value, by the number and the second. The
    /// old program has read a subject with a mistake in another way.
    old: HashMap<(String, i64), String>,
    /// The rows of mails in work, by the sum of the message ID.
    in_work: HashMap<String, Vec<i64>>,
    count: usize,
}

/// What belongs to this mail of today.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Match {
    pub known: Known,
    pub uid: u32,
}

/// The number of the record or of the row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Known {
    Record(i64),
    InWork(i64),
}

/// The mails that no record and no row of this folder names.
pub(super) async fn without_known(
    connection: &mut Connection,
    rule: i64,
    folder: &str,
    validity: Option<u32>,
    uids: &[u32],
) -> Result<Vec<u32>, DatabaseError> {
    let mut known = in_work(connection, rule, folder, validity).await?;
    let column = |name| Expr::col(Alias::new(name));
    for uids in uids.chunks(AT_ONCE) {
        let mut records = Query::select()
            .column(Alias::new("uid"))
            .from(Alias::new(RECORDS))
            .and_where(column("rule_id").eq(rule))
            .and_where(column("folder").eq(folder))
            .and_where(column("uid").is_in(uids.iter().map(ToString::to_string)))
            .take();
        // A server that says nothing leaves nothing to compare.
        if let Some(validity) = validity {
            records.and_where(column("uid_validity").eq(validity.to_string()));
        }
        let records: Vec<(String,)> = connection.fetch_all(&records).await?;
        known.extend(records.iter().filter_map(|(uid,)| uid.parse::<u32>().ok()));
    }
    let new = uids.iter().copied();
    Ok(new.filter(|uid| !known.contains(uid)).collect())
}

impl Strangers {
    pub async fn read(
        connection: &mut Connection,
        rule: i64,
        folder: &str,
        validity: Option<u32>,
    ) -> Result<Self, DatabaseError> {
        let Some(validity) = validity else {
            return Ok(Self::default());
        };
        let column = |name| Expr::col(Alias::new(name));
        let is_other = Cond::any()
            .add(column("uid_validity").is_null())
            .add(column("uid_validity").ne(validity.to_string()));
        let records = Query::select()
            .columns(["id", "uid", "uid_validity", "subject", "received_at"].map(Alias::new))
            .from(Alias::new(RECORDS))
            .and_where(column("rule_id").eq(rule))
            .and_where(column("folder").eq(folder))
            .cond_where(is_other)
            .order_by(Alias::new("id"), Order::Asc)
            .take();
        let rows = Query::select()
            .columns(["id", "letter_key"].map(Alias::new))
            .from(Alias::new(WORK))
            .and_where(column("rule_id").eq(rule))
            .and_where(column("folder").eq(folder))
            .and_where(column("uid_validity").ne(i64::from(validity)))
            .order_by(Alias::new("id"), Order::Asc)
            .take();
        let records = connection.fetch_all(&records).await?;
        Ok(Self::of(records, connection.fetch_all(&rows).await?))
    }

    fn of(records: Vec<Stranger>, rows: Vec<(i64, String)>) -> Self {
        let mut strangers = Self {
            count: records.len() + rows.len(),
            ..Self::default()
        };
        for (id, key) in rows {
            strangers.in_work.entry(key).or_default().push(id);
        }
        for record in records {
            let place = place_of(&record.subject, record.received_at);
            if record.uid_validity.is_none() {
                let number = (record.uid.clone(), place.1);
                strangers.old.insert(number, place.0.clone());
            }
            strangers.by_letter.entry(place).or_default().push(record);
        }
        strangers
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The record of this mail. Each record is for one mail, so of three equal mails
    /// with two records, one is new. With another subject, the number and the date must
    /// both be the ones of an old record.
    pub fn take(&mut self, uid: u32, letter: &Letter, zone: &TimeZone) -> Option<Match> {
        if let Some(rows) = self.in_work.get_mut(&letter.key)
            && let Some(row) = rows.pop()
        {
            self.count -= 1;
            return Some(Match {
                known: Known::InWork(row),
                uid,
            });
        }
        // Without a date, the subject says too little about a mail with another number.
        let has_date = letter.sent_at != no_date(zone);
        let mut place = place_of(&letter.subject, letter.sent_at);
        let is_known = |records: &Vec<Stranger>| !records.is_empty();
        let has_other_subject = !self.by_letter.get(&place).is_some_and(is_known);
        if has_other_subject && has_date {
            place.0 = self.old.get(&(uid.to_string(), place.1))?.clone();
        }
        let records = self.by_letter.get_mut(&place)?;
        let has_number = |record: &Stranger| record.uid == uid.to_string();
        // The same number is the better sign, among mails that look the same.
        let same = records.iter().position(has_number);
        let place = match same {
            Some(place) if has_date || records[place].uid_validity.is_none() => place,
            _ if has_date && !has_other_subject => 0,
            _ => return None,
        };
        if place >= records.len() {
            return None;
        }
        let known = Known::Record(records.remove(place).id);
        self.count -= 1;
        Some(Match { known, uid })
    }
}

/// The records and rows get the numbers of today. The action of a mail in work needs
/// them.
pub(super) async fn move_known(
    connection: &mut Connection,
    matches: &[Match],
    validity: u32,
) -> Result<(), DatabaseError> {
    for found in matches {
        let mut update = Query::update();
        let id = match found.known {
            Known::Record(id) => {
                update
                    .table(Alias::new(RECORDS))
                    .value(Alias::new("uid"), found.uid.to_string())
                    .value(Alias::new("uid_validity"), validity.to_string());
                id
            }
            Known::InWork(id) => {
                update
                    .table(Alias::new(WORK))
                    .value(Alias::new("uid"), i64::from(found.uid))
                    .value(Alias::new("uid_validity"), i64::from(validity));
                id
            }
        };
        update.and_where(Expr::col(Alias::new("id")).eq(id));
        connection.execute(&update).await?;
    }
    Ok(())
}

/// Old records have the subject as another program has read it, with other spaces.
fn place_of(subject: &str, time: i64) -> (String, i64) {
    let words: Vec<_> = subject.split_whitespace().collect();
    let start = words.join(" ").chars().take(COMPARED).collect();
    (start, time.div_euclid(1_000_000))
}

/// The time in the record of a mail without a date that anybody can read.
pub(super) fn no_date(zone: &TimeZone) -> i64 {
    let day = date(1900, 1, 1).to_datetime(jiff::civil::Time::midnight());
    let time = zone.to_ambiguous_timestamp(day).compatible();
    time.map_or(0, |time| time.as_microsecond())
}

/// A short text for a column that only compares.
pub(super) fn sum(text: &str) -> String {
    let sum = digest(&SHA256, text.as_bytes());
    let bytes = sum.as_ref().iter();
    bytes.map(|byte| format!("{byte:02x}")).collect()
}

pub(super) fn letter_of(envelope: &Envelope, zone: &TimeZone) -> Letter {
    let key = match envelope.message_id.is_empty() {
        false => format!("id {}", envelope.message_id),
        true => format!("other {:?} {}", envelope.sent_at, envelope.subject),
    };
    Letter {
        subject: envelope.subject.clone(),
        key: sum(&key),
        sent_at: envelope.sent_at.unwrap_or_else(|| no_date(zone)),
    }
}

/// The numbers in the order in which the mails came.
pub(super) fn sorted(uids: impl IntoIterator<Item = u32>) -> Vec<u32> {
    let uids: BTreeSet<_> = uids.into_iter().collect();
    uids.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400_000_000;

    fn record(id: i64, uid: u32, validity: Option<u32>, subject: &str, time: i64) -> Stranger {
        Stranger {
            id,
            uid: uid.to_string(),
            uid_validity: validity.map(|validity| validity.to_string()),
            subject: subject.into(),
            received_at: time,
        }
    }

    fn letter(subject: &str, sent_at: i64) -> Letter {
        Letter {
            subject: subject.into(),
            key: String::new(),
            sent_at,
        }
    }

    #[test]
    fn a_record_belongs_to_one_mail_with_its_subject_and_date() {
        let zone = TimeZone::UTC;
        let none = no_date(&zone);
        let records = vec![
            record(1, 5, None, "Scan", DAY),
            record(2, 6, Some(9), "Scan", DAY + 400),
            record(3, 7, Some(9), "Long  subject", 2 * DAY),
            record(4, 8, None, "No date", none),
            record(5, 9, Some(9), "No date", none),
            record(7, 12, None, "abcdef", 4 * DAY),
            record(8, 13, Some(9), "abcdef", 5 * DAY),
        ];
        let mut strangers = Strangers::of(records, vec![(6, "sum".into())]);
        let mut take = |uid, subject, time| {
            let found = strangers.take(uid, &letter(subject, time), &zone);
            found.map(|found| match found.known {
                Known::Record(id) => id,
                Known::InWork(id) => -id,
            })
        };
        // The number finds the right one of two, and then the other one is left.
        assert_eq!(take(6, "Scan", DAY), Some(2));
        assert_eq!(take(70, "Scan", DAY), Some(1));
        assert_eq!(take(71, "Scan", DAY), None);
        assert_eq!(take(5, "Other", DAY), None);
        assert_eq!(take(7, "Long subject", 3 * DAY), None);
        assert_eq!(take(1, "Long subject", 2 * DAY + 5), Some(3));
        // The old program has read this subject in another way.
        assert_eq!(take(14, "abc\u{fffd}def", 4 * DAY), None);
        assert_eq!(take(12, "abc\u{fffd}def", 4 * DAY + 400), Some(7));
        assert_eq!(take(12, "abc\u{fffd}def", 4 * DAY), None);
        assert_eq!(take(13, "abc\u{fffd}def", 5 * DAY), None);
        // Without a date, only a record from an old installation with this number.
        assert_eq!(take(80, "No date", none), None);
        assert_eq!(take(9, "No date", none), None);
        assert_eq!(take(8, "No date", none), Some(4));

        let mut mail = letter("Any", 0);
        mail.key = "sum".into();
        let known = strangers.take(1, &mail, &zone).map(|found| found.known);
        assert_eq!(known, Some(Known::InWork(6)));
        assert_eq!(strangers.count, 2);
    }

    #[test]
    fn a_long_subject_is_cut_like_the_one_in_the_record() {
        let long = "ä".repeat(400);
        let records = vec![record(1, 1, None, &"ä".repeat(256), DAY)];
        let mut strangers = Strangers::of(records, Vec::new());
        assert!(
            strangers
                .take(2, &letter(&long, DAY), &TimeZone::UTC)
                .is_some()
        );
        assert!(strangers.is_empty());
    }
}
