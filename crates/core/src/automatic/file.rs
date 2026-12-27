//! The files with the models, one for each view.
//!
//! They have the words of the documents in the form of numbers, so nobody else may read them.
//! The signature says that this server wrote a file for this view. Otherwise somebody could
//! give each new document the labels that this person wants, or give a user the model of
//! another one. The name of a file does not say whose it is.

use std::fs::{self, DirBuilder, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use depaper_learning::{Label, Model};
use ring::hmac;
use tempfile::NamedTempFile;

use super::KINDS;
use super::view::{Seen, View};

/// What a file begins with. The signature of the name and of all bytes behind it follows.
const HEAD: &[u8] = b"Depaper model\n";
const SIGNATURE: usize = 32;
const ENDING: &str = "model";

/// How many files there are at most, and how large they are together. The ones that nobody has
/// used for the longest time go first.
const MOST_FILES: usize = 100;
const MOST_BYTES: u64 = 256 << 20;

/// One that is not in use for so long belongs to somebody who is gone, or who adds nothing.
const UNUSED: Duration = Duration::from_hours(24 * 90);

/// A file that is in use gets a new time after this.
const DAY: Duration = Duration::from_hours(24);

pub(super) type Fingerprint = [u8; 32];

/// What a file has beside the model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct About {
    pub seen: Seen,
    /// All labels that the view had at the training, also the ones without a document.
    pub labels: Vec<Label>,
    /// Of the documents and labels that the training has read.
    pub fingerprint: Fingerprint,
}

#[derive(Debug)]
pub(super) struct Learned {
    pub about: About,
    pub model: Model,
    /// The size of the file, which is about the memory that the model needs.
    pub size: u64,
}

/// Two states are equal if the file is the same one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct State {
    modified: SystemTime,
    size: u64,
    number: u64,
}

impl State {
    /// In microseconds since 1970.
    pub fn modified(self) -> Option<i64> {
        let time = self.modified.duration_since(SystemTime::UNIX_EPOCH).ok()?;
        i64::try_from(time.as_micros()).ok()
    }
}

/// Nothing if there is no file.
pub(super) fn state(path: &Path) -> Option<State> {
    let file = fs::metadata(path).ok()?;
    Some(State {
        modified: file.modified().ok()?,
        size: file.len(),
        number: file.ino(),
    })
}

/// The file of a view in this folder.
pub(super) fn path(folder: &Path, key: &hmac::Key, view: View) -> PathBuf {
    let view = match view {
        View::Everything => "everything".into(),
        View::WithoutOwner => "without an owner".into(),
        View::User(user) => format!("user {user}"),
    };
    let name = hmac::sign(key, format!("name of the file for {view}").as_bytes());
    let name = name.as_ref().iter().take(16);
    let name: String = name.map(|byte| format!("{byte:02x}")).collect();
    folder.join(name).with_extension(ENDING)
}

fn signed_name(path: &Path) -> &[u8] {
    let name = path.file_name();
    name.map_or(&[], std::os::unix::ffi::OsStrExt::as_bytes)
}

/// The error is the reason for the log.
pub(super) fn read(path: &Path, key: &hmac::Key) -> Result<Learned, String> {
    let of_system = |error: io::Error| error.to_string();
    let is_file = fs::metadata(path).map_err(of_system)?.is_file();
    let mut content = Vec::new();
    if is_file {
        // The memory of the server is not for a wrong file.
        let mut file = File::open(path).map_err(of_system)?.take(MOST_BYTES);
        let mut head = file.by_ref().take(HEAD.len() as u64);
        head.read_to_end(&mut content).map_err(of_system)?;
        if content == HEAD {
            file.read_to_end(&mut content).map_err(of_system)?;
        }
    }
    let rest = content.strip_prefix(HEAD);
    let parts = rest.and_then(|rest| rest.split_at_checked(SIGNATURE));
    let (signature, signed) = parts.ok_or("Depaper did not write it")?;
    let whole = [signed_name(path), signed].concat();
    hmac::verify(key, &whole, signature).map_err(|_| {
        "its signature is wrong, so somebody has changed it, or PAPERLESS_SECRET_KEY is another \
         one now"
    })?;
    let learned = || {
        let (time, rest) = signed.split_first_chunk()?;
        let (last, rest) = rest.split_first_chunk()?;
        let (checksum, rest) = rest.split_first_chunk()?;
        let (fingerprint, rest) = rest.split_first_chunk()?;
        let (labels, model) = read_labels(rest)?;
        let seen = Seen {
            time: i64::from_le_bytes(*time),
            last: i64::from_le_bytes(*last),
            checksum: *checksum,
        };
        Some(Learned {
            about: About {
                seen,
                labels,
                fingerprint: *fingerprint,
            },
            model: Model::read(model)?,
            size: content.len() as u64,
        })
    };
    learned().ok_or_else(|| "another version of Depaper wrote it".into())
}

/// Their number, and then the group and the ID of each one.
fn write_labels(labels: &[Label]) -> Vec<u8> {
    let mut bytes = (labels.len() as u64).to_le_bytes().to_vec();
    for label in labels {
        let group = KINDS.iter().position(|(group, _)| *group == label.group);
        bytes.push(
            group
                .and_then(|place| place.try_into().ok())
                .unwrap_or(u8::MAX),
        );
        bytes.extend(label.id.to_le_bytes());
    }
    bytes
}

/// The labels, and the bytes behind them.
fn read_labels(bytes: &[u8]) -> Option<(Vec<Label>, &[u8])> {
    let (count, mut rest) = bytes.split_first_chunk()?;
    let mut labels = Vec::new();
    for _ in 0..u64::from_le_bytes(*count) {
        let (group, of_label) = rest.split_first()?;
        let (id, behind) = of_label.split_first_chunk()?;
        labels.push(Label {
            group: KINDS.get(usize::from(*group))?.0,
            id: i64::from_le_bytes(*id),
        });
        rest = behind;
    }
    Some((labels, rest))
}

/// The new file, before there is anything to write. If this fails, nobody needs to learn. An
/// error later removes the file.
pub(super) fn begin(folder: &Path) -> io::Result<NamedTempFile> {
    // Only the account of the server can look into it.
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    tempfile::Builder::new().prefix(".new-").tempfile_in(folder)
}

/// Replaces the file when the new one is complete, and removes the ones that are too many.
pub(super) fn write(
    mut file: NamedTempFile,
    path: &Path,
    key: &hmac::Key,
    about: &About,
    model: &[u8],
) -> io::Result<()> {
    let head = [
        &about.seen.time.to_le_bytes()[..],
        &about.seen.last.to_le_bytes(),
        &about.seen.checksum,
        &about.fingerprint,
        &write_labels(&about.labels),
    ];
    let head = head.concat();
    let mut signature = hmac::Context::with_key(key);
    signature.update(signed_name(path));
    signature.update(&head);
    signature.update(model);
    for part in [HEAD, signature.sign().as_ref(), &head, model] {
        file.write_all(part)?;
    }
    file.as_file().sync_all()?;
    file.persist(path).map_err(|error| error.error)?;
    let folder = path.parent().unwrap_or(Path::new("."));
    File::open(folder)?.sync_all()?;
    remove_unused(folder, path)
}

/// Notes about once a day that somebody uses the file.
pub(super) fn touch(path: &Path, state: State) -> Option<State> {
    let is_old = state.modified.elapsed().is_ok_and(|age| age >= DAY);
    if !is_old {
        return None;
    }
    let file = File::options().write(true).open(path).ok()?;
    file.set_modified(SystemTime::now()).ok()?;
    self::state(path)
}

/// The files in the folder, the last used one first.
fn all(folder: &Path) -> io::Result<Vec<(PathBuf, State)>> {
    let files = match fs::read_dir(folder) {
        Ok(files) => files,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut all = Vec::new();
    for file in files {
        let path = file?.path();
        if path.extension().is_some_and(|ending| ending == ENDING)
            && let Some(state) = state(&path)
        {
            all.push((path, state));
        }
    }
    all.sort_by_key(|(_, state)| std::cmp::Reverse(state.modified));
    Ok(all)
}

fn remove_unused(folder: &Path, new: &Path) -> io::Result<()> {
    let mut size = 0;
    for (place, (path, state)) in all(folder)?.into_iter().enumerate() {
        size += state.size;
        let is_old = state.modified.elapsed().is_ok_and(|age| age >= UNUSED);
        if (is_old || place >= MOST_FILES || size > MOST_BYTES) && path != new {
            remove(&path)?;
        }
    }
    Ok(())
}

pub(super) fn is_empty(folder: &Path) -> io::Result<bool> {
    Ok(all(folder)?.is_empty())
}

/// Whether there was one.
pub(super) fn remove(path: &Path) -> io::Result<bool> {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Whether there was one.
pub(super) fn remove_all(folder: &Path) -> io::Result<bool> {
    let all = all(folder)?;
    for (path, _) in &all {
        remove(path)?;
    }
    Ok(!all.is_empty())
}
