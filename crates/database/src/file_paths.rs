//! The paths of files in `depaper_document_files`, and which of them can be one
//! file.

use sea_query::{Alias, CaseStatement, Expr, ExprTrait, Order, Query, Value};
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

use crate::{Database, Error};

const FILES: &str = "depaper_document_files";

/// How many rows get their keys with one statement.
const PORTION: u64 = 500;

/// The form in which two paths are equal if some file system takes them for one:
/// without regard to case, to the Unicode form, and to characters that nobody
/// sees. File systems differ in the details, so this is the coarsest rule. Names
/// that are equal here can still be two files on the disk.
///
/// `folded` is for a person who searches, and keeps `ß` and `ss` apart.
pub fn folded_path(path: &str) -> String {
    if path.is_ascii() {
        return path.to_ascii_lowercase();
    }
    path.nfd()
        .filter(|character| !is_ignored(*character))
        // `ẞ` has only a small form, and only `ß` has the capital form `SS`.
        .flat_map(char::to_lowercase)
        .flat_map(char::to_uppercase)
        .flat_map(char::to_lowercase)
        .nfd()
        .collect()
}

/// The characters with the property `Default_Ignorable_Code_Point` of Unicode.
fn is_ignored(character: char) -> bool {
    matches!(
        character,
        '\u{ad}'
            | '\u{34f}'
            | '\u{61c}'
            | '\u{115f}'..='\u{1160}'
            | '\u{17b4}'..='\u{17b5}'
            | '\u{180b}'..='\u{180f}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{ffa0}'
            | '\u{fff0}'..='\u{fff8}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0000}'..='\u{e0fff}'
    )
}

/// A number for the folded form of a path. It finds the rows that can have the
/// path, with an index of a fixed length: the folded form can be longer than the
/// path, and too long for an index of MariaDB. Two paths can have one number, so
/// compare the folded forms of what you find.
///
/// The numbers are in the database. A change of [`folded_path`] needs a
/// migration that sets them all to `NULL`, and then the start makes new ones.
pub fn path_key(path: &str) -> i64 {
    let hash = Sha256::digest(folded_path(path));
    let (first, _) = hash.split_first_chunk().expect("the hash has 32 bytes");
    i64::from_be_bytes(*first)
}

/// A column with a path of a version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathColumn {
    Original,
    Archive,
}

impl PathColumn {
    pub const ALL: [Self; 2] = [Self::Original, Self::Archive];

    pub fn name(self) -> &'static str {
        match self {
            Self::Original => "original_path",
            Self::Archive => "archive_path",
        }
    }

    /// The column with the [`path_key`]. It is 0 without a path, and `NULL` if
    /// the row has none yet. Such a row can have every path.
    pub fn key(self) -> &'static str {
        match self {
            Self::Original => "original_path_key",
            Self::Archive => "archive_path_key",
        }
    }

    /// Both columns for this path. Whoever writes a path writes these two, and no
    /// other code does it. A path with the key of another one would look free.
    pub fn values(self, path: Option<&str>) -> [(&'static str, Value); 2] {
        [
            (self.name(), path.into()),
            (self.key(), key_of(path).into()),
        ]
    }
}

fn key_of(path: Option<&str>) -> i64 {
    path.map_or(0, path_key)
}

impl Database {
    /// Gives the rows of an older version their keys. SQL cannot fold a path in
    /// the same way. An interrupted run goes on at the next start.
    pub(crate) async fn fill_path_keys(&self) -> Result<(), Error> {
        let mut connection = self.connection().await?;
        let column = |name| Expr::col(Alias::new(name));
        let [original, archive] = PathColumn::ALL;
        let (mut count, mut last) = (0, i64::MIN);
        loop {
            let open = Query::select()
                .columns(["id", original.name(), archive.name()].map(Alias::new))
                .from(Alias::new(FILES))
                .and_where(column(original.key()).is_null())
                // Without this, PostgreSQL passes the old forms of all rows that
                // have their keys already, again for each portion.
                .and_where(column("id").gt(last))
                .order_by(Alias::new("id"), Order::Asc)
                .limit(PORTION)
                .take();
            let rows: Vec<(i64, Option<String>, Option<String>)> =
                connection.fetch_all(&open).await?;
            let Some((highest, ..)) = rows.last() else {
                break;
            };
            last = *highest;
            let (mut originals, mut archives) = (CaseStatement::new(), CaseStatement::new());
            for (id, original, archive) in &rows {
                let is_row = || column("id").eq(*id);
                originals = originals.case(is_row(), key_of(original.as_deref()));
                archives = archives.case(is_row(), key_of(archive.as_deref()));
            }
            // Whoever writes a path in the meantime writes its key too, and that
            // one stays.
            let fill = Query::update()
                .table(Alias::new(FILES))
                .value(Alias::new(original.key()), originals)
                .value(Alias::new(archive.key()), archives)
                .and_where(column("id").is_in(rows.iter().map(|(id, ..)| *id)))
                .and_where(column(original.key()).is_null())
                .take();
            connection.execute(&fill).await?;
            count += rows.len();
        }
        if count > 0 {
            tracing::info!(files = count, "the paths of the files have their keys now");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_one_disk_can_take_for_one_are_equal() {
        for (one, other) in [
            ("2024/Rent.pdf", "2024/rent.PDF"),
            ("Müller/a.pdf", "MU\u{308}LLER/a.pdf"),
            ("Straße.pdf", "STRASSE.pdf"),
            ("STRAẞE.pdf", "strasse.pdf"),
            ("ΟΔΟΣ.pdf", "οδος.pdf"),
            ("ﬁnal.pdf", "FINAL.pdf"),
            ("Mus\u{ad}ter\u{200b}.pdf", "muster.pdf"),
            ("a\u{323}\u{307}.pdf", "a\u{307}\u{323}.pdf"),
        ] {
            assert_eq!(folded_path(one), folded_path(other), "{one} and {other}");
            assert_eq!(path_key(one), path_key(other));
        }
        for (one, other) in [("e.pdf", "é.pdf"), ("a/b.pdf", "a_b.pdf"), ("か", "が")] {
            assert_ne!(folded_path(one), folded_path(other), "{one} and {other}");
        }
    }

    /// The planes behind them have no letters.
    const LETTERS: std::ops::RangeInclusive<char> = char::MIN..='\u{3ffff}';

    #[test]
    fn no_character_differs_from_its_other_forms() {
        for character in LETTERS {
            let folded = folded_path(&character.to_string());
            let forms: [String; 5] = [
                character.to_lowercase().collect(),
                character.to_uppercase().collect(),
                character
                    .to_uppercase()
                    .flat_map(char::to_lowercase)
                    .collect(),
                character.nfc().collect(),
                character.nfd().collect(),
            ];
            for form in forms {
                assert_eq!(folded_path(&form), folded, "{character:?} and {form:?}");
            }
            assert!(!folded.contains('/') || character == '/');
            assert_eq!(folded_path(&folded), folded, "{character:?} twice");
        }
    }

    /// The keys of all installations come from this function. If the test fails
    /// after an update of Rust or of a crate, other names count as equal now.
    /// Write a migration that sets both columns with keys to `NULL`, and then
    /// change the number here.
    #[test]
    fn the_keys_in_the_databases_stay_valid() {
        let mut hash = Sha256::new();
        for character in LETTERS {
            hash.update(folded_path(&character.to_string()));
            hash.update([0]);
        }
        let hash = hash.finalize();
        let all = i64::from_be_bytes(*hash.first_chunk().unwrap());
        assert_eq!(all, -2_996_664_084_110_388_510);
        assert_eq!(path_key("2024/Rent.pdf"), 1_587_153_073_349_449_729);
    }
}
