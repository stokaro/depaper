//! The file of the logo in the media folder.

use std::io::Cursor;

use depaper_processing::LogoKind;
use depaper_storage::{Error as StorageError, Folder, Identity, MediaLock, MediaStore};
use depaper_texts::Text;

use crate::Error;
use crate::random::{hexadecimal, random_bytes};

/// The start of each path in the database.
const FOLDER: &str = "logo/";

const LONGEST_NAME: usize = 100;

/// File systems have place for 255 bytes. The rest is for an addition.
const MOST_BYTES: usize = 200;

/// The name for the file on the disk and in its address. The last part of the
/// sent name stays readable, and it ends with the type of the content.
pub fn file_name(sent: &str, kind: LogoKind) -> Result<String, Text> {
    let sent = sent.rsplit(['/', '\\']).next().unwrap_or_default().trim();
    if sent.chars().count() > LONGEST_NAME {
        return Err(Text::FileNameTooLong {
            characters: LONGEST_NAME,
        });
    }
    let (stem, ending) = match sent.rsplit_once('.') {
        Some((stem, ending)) if is_ending(ending) => (stem, ending.to_lowercase()),
        _ => (sent, String::new()),
    };
    let ending = match (kind, ending.as_str()) {
        (LogoKind::Jpeg, "jpeg") => "jpeg",
        _ => kind.extension(),
    };
    let letters = stem
        .chars()
        .map(|c| if c.is_whitespace() { '_' } else { c });
    let letters = letters.filter(|c| c.is_alphanumeric() || "-_.".contains(*c));
    let mut stem = String::new();
    for letter in letters.skip_while(|c| *c == '.') {
        if stem.len() + letter.len_utf8() > MOST_BYTES {
            break;
        }
        stem.push(letter);
    }
    if stem.is_empty() {
        stem = "logo".into();
    }
    Ok(format!("{stem}.{ending}"))
}

fn is_ending(text: &str) -> bool {
    ["gif", "jpeg", "jpg", "png", "svg"]
        .iter()
        .any(|ending| text.eq_ignore_ascii_case(ending))
}

/// A logo that Depaper has stored. paperless-ngx v3.6.3 uses the same folder. So
/// a logo of the old installation has no identity here, and Depaper never deletes
/// it.
#[derive(Clone, Debug)]
pub struct OwnLogo {
    /// As it is in the database.
    pub path: String,
    pub identity: Identity,
}

impl OwnLogo {
    /// Deletes the file, and never another one with its name. A file that stays
    /// is no reason to refuse a change that is saved.
    pub fn delete(&self, media: &MediaStore, lock: &MediaLock) {
        let Some(name) = self.path.strip_prefix(FOLDER) else {
            return;
        };
        match media.identity(Folder::Logo, name) {
            Some(found) if found == self.identity => {}
            Some(_) => {
                tracing::info!(
                    "{} is not the logo of Depaper anymore, so it stays",
                    self.path
                );
                return;
            }
            None => return,
        }
        if let Err(error) = lock.delete(Folder::Logo, name) {
            tracing::warn!("cannot delete an old logo: {}", crate::escaped(error));
        }
    }
}

/// Stores the file under a free name. No file is replaced, also not the present
/// logo: perhaps the change does not come to its end.
pub fn store(lock: &MediaLock, name: &str, content: &[u8]) -> Result<OwnLogo, Error> {
    let mut free = name.to_owned();
    loop {
        let stored = lock
            .prepare(Folder::Logo, &free, &mut Cursor::new(content), None)
            .and_then(|file| {
                let metadata = file.metadata()?;
                file.keep(lock)?;
                Ok(Identity::of(&metadata))
            });
        match stored {
            Ok(identity) => {
                return Ok(OwnLogo {
                    path: format!("{FOLDER}{free}"),
                    identity,
                });
            }
            Err(StorageError::AlreadyExists { .. }) => {
                let addition = hexadecimal(&random_bytes::<4>()?);
                let (stem, ending) = name.rsplit_once('.').unwrap_or((name, ""));
                free = format!("{stem}_{addition}.{ending}");
            }
            Err(error) => return Err(error.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_safe_and_ends_with_the_type() {
        use LogoKind::{Gif, Jpeg, Png, Svg};
        for (sent, kind, expected) in [
            ("My Logo (1).png", Png, "My_Logo_1.png"),
            ("../../x.png", Png, "x.png"),
            ("C:\\a\\x.PNG", Png, "x.png"),
            ("Äö ß.png", Png, "Äö_ß.png"),
            ("photo.jpeg", Jpeg, "photo.jpeg"),
            ("photo.png", Jpeg, "photo.jpg"),
            ("a.b.svg", Svg, "a.b.svg"),
            ("logo.html", Svg, "logo.html.svg"),
            ("..svg", Svg, "logo.svg"),
            (".png", Png, "logo.png"),
            ("", Gif, "logo.gif"),
            ("..", Gif, "logo.gif"),
            ("a\u{202e}\n%\"<>.gif", Gif, "a_.gif"),
        ] {
            assert_eq!(file_name(sent, kind).unwrap(), expected, "{sent}");
        }
        assert!(file_name(&"a".repeat(101), Png).is_err());
        let long = file_name(&"\u{20000}".repeat(100), Png).unwrap();
        assert!(long.len() < 220, "{}", long.len());
    }
}
