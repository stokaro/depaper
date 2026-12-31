use std::io;
use std::path::PathBuf;
use std::time::Duration;

use rustix::io::Errno;

/// The texts are for the log and the administrator. They contain folder names,
/// so they must not reach a client of the API.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "the media folder {} is not there or is not a folder; create or mount it, or set \
         PAPERLESS_MEDIA_ROOT to the right folder",
        path.display()
    )]
    MediaRootMissing { path: PathBuf },

    #[error(
        "the folder {} for the export is not there or is not a folder; create it, or name another \
         one",
        path.display()
    )]
    NoExportFolder { path: PathBuf },

    #[error(
        "another export writes into {} now; wait for its end, and try again",
        path.display()
    )]
    ExportRuns { path: PathBuf },

    #[error("could not confirm the ZIP replacement. Check the previous file at {}",path.display())]
    ZipRecovery {
        path: PathBuf,
        #[source]
        source: Box<Self>,
    },

    #[error(
        "{} belongs to an archive, so nothing is deleted there; use another folder for the \
         export, which has only this",
        path.display()
    )]
    ArchiveInExport { path: PathBuf },

    #[error(
        "the last step of the export failed, so {} can have files of two exports now, and its \
         manifest.json does not fit all of them; repair the reason, and run the export again, \
         which compares every file then",
        path.display()
    )]
    ExportMixed {
        path: PathBuf,
        #[source]
        source: Box<Self>,
    },

    #[error("the file name {name:?} below {} is refused: {reason}", folder.display())]
    NameRefused {
        folder: PathBuf,
        name: String,
        reason: Refusal,
    },

    #[error(
        "{} has a name that is too long for the file system; use a shorter filename format",
        path.display()
    )]
    NameTooLong { path: PathBuf },

    #[error(
        "{} is missing; restore it from a backup, or check that the right folder is mounted",
        path.display()
    )]
    Missing { path: PathBuf },

    /// Depaper does not open the found file, because on a file system that
    /// keeps both forms apart it can belong to another document.
    #[error(
        "{} is missing, but a name that looks the same is there in another Unicode form; a copy \
         through macOS can cause this; rename it to the form in the database, for example with \
         the program convmv",
        path.display()
    )]
    OtherUnicodeForm { path: PathBuf, found: PathBuf },

    #[error(
        "{} is there already, and Depaper does not replace it; use another name",
        path.display()
    )]
    AlreadyExists { path: PathBuf },

    #[error(
        "another program changed {} during the export, so the export stopped there; find that \
         program, and start the export again",
        path.display()
    )]
    ExportChanged { path: PathBuf },

    #[error(
        "{} is not the file that an export has there, or it has a second name; move it \
         away{}, and start the export again",
        path.display(),
        if *is_needed { ", put a new empty file with this name there" } else { "" }
    )]
    NotAnExportMark { path: PathBuf, is_needed: bool },

    #[error("{} is not a regular file; move it away and restore the file", path.display())]
    NotAFile { path: PathBuf },

    #[error(
        "{} is a file, but the name of the document needs a folder there; use another filename \
         format, or move the file away",
        path.display()
    )]
    NotAFolder { path: PathBuf },

    #[error(
        "Depaper has no permission for {}; give the user of the process access to it",
        path.display()
    )]
    PermissionDenied { path: PathBuf },

    #[error(
        "{} is on a read-only file system; mount it with write access",
        path.display()
    )]
    ReadOnly { path: PathBuf },

    #[error(
        "the disk or the quota is full, so {} cannot be written; free some space and try again",
        path.display()
    )]
    DiskFull { path: PathBuf },

    #[error(
        "{} is damaged or was changed: its SHA-256 checksum is {found}, but the database has \
         {expected}; compare it with a backup",
        path.display()
    )]
    ChecksumMismatch {
        path: PathBuf,
        expected: String,
        found: String,
    },

    #[error(
        "the copy of {} at {} does not have the same content, so Depaper has deleted the copy and \
         keeps the old file; check the disk or the network share of the copy",
        path.display(),
        copy.display()
    )]
    BadCopy { path: PathBuf, copy: PathBuf },

    #[error("cannot read the file that is to be stored")]
    ReadSource(#[source] io::Error),

    #[error(
        "another process changes files in the media folder, and {} was still locked after {} \
         seconds; wait for the end of the import or export that runs, and try again",
        path.display(),
        limit.as_secs()
    )]
    LockTimeout { path: PathBuf, limit: Duration },

    #[error(
        "cannot lock {}; the file system of the media folder must support file locks",
        path.display()
    )]
    Lock {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("cannot read or write {}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

/// Errors of a disk or of a network share that is away. Another file would
/// meet the same one, and it can pass without any help.
const OF_THE_DISK: [Errno; 19] = [
    Errno::IO,
    Errno::STALE,
    Errno::NXIO,
    Errno::NODEV,
    Errno::NOTCONN,
    Errno::SHUTDOWN,
    Errno::TIMEDOUT,
    Errno::HOSTDOWN,
    Errno::HOSTUNREACH,
    Errno::NETDOWN,
    Errno::NETUNREACH,
    Errno::NETRESET,
    Errno::CONNRESET,
    Errno::CONNABORTED,
    Errno::CONNREFUSED,
    // These are about the system, and just as little about the file.
    Errno::NOMEM,
    Errno::NOBUFS,
    Errno::MFILE,
    Errno::NFILE,
];

impl Error {
    /// Whether the disk, or the part of it that Depaper may use, has no space left.
    pub fn is_full(&self) -> bool {
        let Self::Io { source, .. } = self else {
            return false;
        };
        let full = [io::ErrorKind::StorageFull, io::ErrorKind::QuotaExceeded];
        full.contains(&source.kind())
    }

    /// The reason for the log, for a file whose name nobody may read there.
    pub fn without_path(&self) -> String {
        match self {
            Self::Io { source, .. } | Self::Lock { source, .. } => source.to_string(),
            Self::Missing { .. } => "the file is missing".into(),
            Self::AlreadyExists { .. } => "another file has this name".into(),
            Self::LockTimeout { .. } => "another process has the media folder".into(),
            Self::PermissionDenied { .. } => "there is no permission for it".into(),
            Self::ReadOnly { .. } => "the disk is read-only".into(),
            Self::DiskFull { .. } => "the disk is full".into(),
            _ => "its name does not lead to a file".into(),
        }
    }

    /// The same error again if the disk is the reason, and not this file or its
    /// name. A disk with a bad place gives such an error for one file only, so
    /// the caller has to look whether others work.
    pub fn of_the_disk(&self) -> Option<Self> {
        match self {
            Self::DiskFull { path } => Some(Self::DiskFull { path: path.clone() }),
            Self::ReadOnly { path } => Some(Self::ReadOnly { path: path.clone() }),
            Self::Io { path, source } => {
                let errno = Errno::from_io_error(source)?;
                OF_THE_DISK.contains(&errno).then(|| Self::at(path, errno))
            }
            _ => None,
        }
    }
}

/// Why a name from the database is not used.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("it is empty")]
    Empty,
    #[error("it is an absolute path, but it must stay below the folder")]
    Absolute,
    #[error("it contains `..`, but it must stay below the folder")]
    ParentFolder,
    #[error("it contains a zero byte")]
    ZeroByte,
    #[error(
        "{} is a symbolic link, which can lead out of the folder; put the real file or folder \
         there",
        .0.display()
    )]
    SymbolicLink(PathBuf),
    #[error("Depaper uses names of this form for unfinished files and deletes them")]
    Temporary,
    #[error("the folder belongs to paperless-ngx, and Depaper only reads it")]
    ReadOnlyFolder,
}

impl Error {
    /// Gives an error of the operating system its own type if the user can do
    /// something about it.
    pub(crate) fn at(path: impl Into<PathBuf>, source: impl Into<io::Error>) -> Self {
        let path = path.into();
        let source = source.into();
        match Errno::from_io_error(&source) {
            Some(Errno::NOENT) => Self::Missing { path },
            Some(Errno::NAMETOOLONG) => Self::NameTooLong { path },
            Some(Errno::EXIST) => Self::AlreadyExists { path },
            Some(Errno::NOSPC | Errno::DQUOT) => Self::DiskFull { path },
            Some(Errno::ACCESS | Errno::PERM) => Self::PermissionDenied { path },
            Some(Errno::ROFS) => Self::ReadOnly { path },
            _ => Self::Io { path, source },
        }
    }
}
