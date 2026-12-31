//! The files of the documents in the media folder.
//!
//! The names, folders and checksums are those of an existing installation of
//! paperless-ngx v3.6.3, so that it can be used as it is, and so that a user can
//! go back. The functions block. Asynchronous callers run them on a thread for
//! blocking work. This crate does not know the database.
//!
//! [`MediaStore`] reads. Every change needs a [`MediaLock`].
//!
//! ```no_run
//! # fn main() -> Result<(), depaper_storage::Error> {
//! use depaper_storage::{Folder, LOCK_LIMIT, MediaStore, default_name, extension};
//!
//! let store = MediaStore::open("/usr/src/paperless/media".as_ref())?;
//! let name = default_name(12, &extension("application/pdf", false));
//! let lock = store.lock(LOCK_LIMIT)?;
//! let stored = lock.store(Folder::Originals, &name, &mut &b"%PDF-"[..], None)?;
//! drop(lock);
//! store.verify(Folder::Originals, &name, &stored.sha256)?;
//! # Ok(())
//! # }
//! ```
//!
//! # What Depaper adds to the media folder
//!
//! - The folders of the contract, if they are missing.
//! - `documents/depaper-thumbnails`, with the thumbnails that Depaper makes.
//!   Depaper writes no picture into `documents/thumbnails`, because paperless-ngx
//!   replaces the files there.
//! - `media.lock`, if it is missing. The file stays empty.
//! - `.depaper-tmp-` and 32 characters, in the folder of a file that is being
//!   stored. The name disappears when the file is complete. After a crash,
//!   [`MediaLock::remove_leftovers`] deletes it.
//! - `.depaper-archive`, in `documents`, the folders there and `logo`. No Depaper
//!   imports from a folder with this file, see [`MediaStore::mark`].
//!
//! No existing file is renamed or written by opening the store.
//!
//! # Names
//!
//! A name from the database is opened byte for byte. If only a name in another
//! Unicode form is there, the result is [`Error::OtherUnicodeForm`] and not the
//! file: on most Linux file systems, both names can exist, so the found file can
//! belong to another document.
//!
//! The folders of [`Folder`] and the media folder may be symbolic links of the
//! administrator. Below them, every link is refused.
//!
//! # Changes
//!
//! A change never replaces an existing file, and a crash at any moment leaves a
//! stored file under its old or its new name. The order of the writes is meant
//! to keep this true after a power failure, as far as the disk obeys.
//!
//! The database is a second system. The caller stores a file first and commits
//! its record then, and deletes a record first and its file then. A crash
//! between the two leaves a file without a record, never the opposite.
//!
//! A file gets another name in the same order: [`MediaLock::add_name`] gives it
//! a second one, the caller commits the record, and [`MediaLock::remove_name`]
//! takes the first one away.
//!
//! # The folder for removed originals
//!
//! An administrator can name a folder that gets the originals of removed
//! documents, see [`TrashFolder`]. It is not a part of the media folder, but the
//! same lock protects it, and an unfinished copy there has a temporary name too.
//!
//! # The folder of an export
//!
//! [`ExportFolder`] writes an export, so that the last one stays complete until the new one is.
//! Until the export has ended, an [`ExportMark`] keeps the files in the media folder that the
//! export can still need. Whoever deletes one asks [`MediaStore::is_exported`] first.
//!
//! # The folders of users
//!
//! [`SourceFolder`] opens the consumption folder and what is below it. A file there
//! gets a name of Depaper before it is deleted, see [`SourceFolder::remove`]. [`Apart`]
//! makes certain that such a folder is no part of the media folder.

mod apart;
mod checksum;
mod draft;
mod error;
mod export;
mod exported;
mod identity;
mod lock;
mod marker;
mod media;
mod mounts;
mod names;
mod place;
mod removal;
mod rename;
mod second_name;
mod source;
mod space;
mod survey;
mod system_files;
mod trash;
mod write;

pub use apart::{Apart, NotApart, OwnFolder, is_look_name, try_to_write};
pub use checksum::StoredFile;
pub use draft::Draft;
pub use error::{Error, Refusal};
pub use export::{
    Cleaned, EXPORT_WORK, ExportFile, ExportFolder, OldFiles, Seen, ZipDraft, ZipPlan,
    each_written, is_same_time, is_sha256, written_line,
};
pub use exported::{ExportSource, ExportedContent};
pub use identity::Identity;
pub use lock::{ExportMark, LOCK as MEDIA_LOCK, LOCK_LIMIT, LOCK_RETRY, MediaLock};
pub use marker::ARCHIVE_MARKER;
pub use media::{Folder, LoadedFile, MediaStore};
pub use mounts::{is_remote, mount_of};
pub use names::{bundle_name, default_name, extension, new_thumbnail_name, thumbnail_name};
pub use removal::{Imported, Removed, Why, invented_name, is_removal_name, removal_identity};
pub use second_name::{Extra, NameRemoved, SecondName};
pub use source::{Entry, SourceFolder, forget_pages, is_of_the_network};
pub use space::{Space, free_space, space};
pub use survey::{Found, FoundFile};
pub use system_files::{COMPANION, SYSTEM_FILES, SYSTEM_FOLDERS, is_of_the_system};
pub use trash::TrashFolder;
pub use write::{Leftovers, PreparedFile, is_temporary_name};
