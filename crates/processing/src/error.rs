use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::folder::is_full;

/// Why a file was not processed. The kind says who can do something about it.
#[derive(Clone, Debug, PartialEq, thiserror::Error, Serialize, Deserialize)]
pub enum Error {
    /// The file is the reason. Another attempt gives the same result.
    #[error(transparent)]
    File(#[from] FileError),
    /// A setting has a value that cannot be used.
    #[error(transparent)]
    Settings(#[from] SettingsError),
    /// The installation is the reason. It says nothing about the file, and the
    /// same file can work after the repair of the installation.
    #[error(transparent)]
    Installation(#[from] InstallationError),
    #[error("the processing was canceled")]
    Canceled,
}

#[derive(Clone, Debug, PartialEq, thiserror::Error, Serialize, Deserialize)]
pub enum FileError {
    #[error("Depaper cannot process files of the type {media_type}")]
    Unsupported { media_type: String },
    /// Only a build without the feature `heic` gives this answer.
    #[error(
        "this build of Depaper has no decoder for HEIC pictures. Save the picture in another \
         format, for example JPEG or PDF, and import it again"
    )]
    HeicLeftOut,
    /// The file can be fine. Other programs may show it.
    #[error(
        "Depaper does not support this kind of picture: {reason}. Save it in another format, \
         for example PDF or PNG, and import it again"
    )]
    PictureNotSupported { reason: String },
    #[error("the file is empty")]
    Empty,
    #[error("the file is damaged and cannot be repaired: {reason}")]
    Damaged { reason: String },
    #[error("the PDF needs a password")]
    NeedsPassword,
    #[error("the password is wrong")]
    WrongPassword,
    #[error("the office file needs a password")]
    OfficeNeedsPassword,
    #[error(
        "the office file is from a version of Office before 97, which Depaper does not read; \
         save it in a newer format, for example DOCX, XLSX or PPTX, and import it again"
    )]
    OfficeTooOld,
    #[error(
        "the conversion of this file did not end within {seconds} seconds, which is the limit \
         for office files and mails"
    )]
    OfficeTooSlow { seconds: u64 },
    #[error(
        "this file needs more than {megabytes} MB of memory, which is the limit for the \
         conversion of one file"
    )]
    OfficeTooLarge { megabytes: u64 },
    /// Nobody can say from outside which of the two it was. So another attempt can
    /// have another result here.
    #[error(
        "the system stopped the conversion of this file; either the file needs too much \
         memory, or the computer had too little of it at this moment, and then another attempt \
         can succeed"
    )]
    OfficeKilled,
    #[error(
        "Depaper does not import this office file, because most of its text would be missing: \
         {words} words are neither in the text nor on the pages"
    )]
    OfficeTextLost { words: u64 },
    /// The file is damaged, or it is of a version that Depaper does not know.
    #[error("Depaper cannot read this file: {reason}")]
    OfficeNotReadable { reason: String },
    #[error("the mail has no sender, and a message always has one")]
    MailWithoutSender,
    #[error("the encrypted mail has a damaged envelope or an unreadable message")]
    EncryptedMail,
    #[error(
        "PDF/A does not allow the size of page {page}, which is {width} x {height} points; \
         set PAPERLESS_OCR_OUTPUT_TYPE=pdf or PAPERLESS_ARCHIVE_FILE_GENERATION=never \
         to import the file"
    )]
    PageSize {
        page: usize,
        width: f32,
        height: f32,
    },
    #[error("the file has no page {page}")]
    NoSuchPage { page: usize },
    #[error("the scan has {backs} back pages but only {fronts} front pages")]
    ExtraBackPages { fronts: usize, backs: usize },
    #[error("no pages would remain")]
    NoPagesLeft,
    #[error(
        "a picture has {pixels} pixels, which is more than twice the limit of {limit}; \
         PAPERLESS_OCR_MAX_IMAGE_PIXELS sets the limit, and PAPERLESS_MAX_IMAGE_PIXELS for \
         previews"
    )]
    PictureTooLarge { pixels: u64, limit: u64 },
    #[error(
        "a picture has {pixels} pixels, more than the limit of {limit} set by PAPERLESS_MAX_IMAGE_PIXELS"
    )]
    InputTooLarge { pixels: u64, limit: u64 },
    #[error("a logo must be a JPEG, PNG, GIF or SVG file")]
    NoLogo,
    #[error(
        "the logo has {pixels} pixels, which is more than the limit of {limit}; \
         PAPERLESS_MAX_IMAGE_PIXELS sets the limit"
    )]
    LogoTooLarge { pixels: u64, limit: u64 },
    /// An SVG file with something that does not only draw.
    #[error("this SVG file is not allowed: {reason}")]
    SvgNotAllowed { reason: String },
    #[error("a picture has CMYK colors without a color profile, so its colors are not known")]
    ColorsNotKnown,
    #[error("the text has more than {limit} bytes")]
    TextTooLong { limit: u64 },
    /// A mistake in Depaper or in one of its libraries.
    #[error("Depaper itself has an error that this file shows, please report it")]
    Defect,
}

#[derive(Clone, Debug, PartialEq, thiserror::Error, Serialize, Deserialize)]
pub enum SettingsError {
    #[error("the data for the OCR language {language} is not installed")]
    MissingLanguage { language: String },
    #[error("{name}: {reason}")]
    Value { name: String, reason: String },
}

#[derive(Clone, Debug, PartialEq, thiserror::Error, Serialize, Deserialize)]
pub enum InstallationError {
    #[error("remote OCR failed: {reason}")]
    RemoteOcr { reason: String },
    #[error("{program} did not run: {reason}")]
    NotStarted { program: String, reason: String },
    #[error("{program} was stopped by the system: {reason}")]
    Stopped { program: String, reason: String },
    /// Signal 9. Nobody can say from outside who sent it, and the system does so
    /// when the computer has no memory left.
    #[error(
        "{program} was stopped by the system: the memory was probably full (signal 9). Give \
         Depaper more memory, or set PAPERLESS_THREADS_PER_WORKER to a smaller number"
    )]
    Killed { program: String },
    #[error("{program} needed more than its limit of {megabytes} MB of memory")]
    OutOfMemory { program: String, megabytes: u64 },
    #[error("{program} took too long and was stopped after {seconds} seconds{}", work(*.worked, *.was_idle))]
    TookTooLong {
        program: String,
        seconds: u64,
        /// The seconds of processor time, where the system tells it.
        worked: Option<u64>,
        /// It waited for something, so it hangs. Otherwise the file needs more
        /// time, or the machine is busy.
        was_idle: bool,
    },
    #[error("{program} gave an answer that Depaper cannot read: {reason}")]
    Answer { program: String, reason: String },
    #[error("cannot use the folder for temporary files: {reason}")]
    Folder { reason: String },
    #[error("cannot use the folder for temporary files: there is no space left")]
    NoSpace,
    /// The file is there, but the system does not give it to the program.
    #[error(
        "{program} cannot use a file: {reason}. The reason can be the permissions of the file, \
         or a security profile of the system for this program"
    )]
    NoAccess { program: String, reason: String },
}

fn work(seconds: Option<u64>, was_idle: bool) -> String {
    let end = if was_idle {
        ". It did nothing then"
    } else {
        ""
    };
    seconds.map_or_else(String::new, |seconds| {
        format!(", with {seconds} seconds of processor time{end}")
    })
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub(crate) fn damaged(reason: impl Into<String>) -> Self {
        let reason = reason.into();
        FileError::Damaged { reason }.into()
    }

    pub(crate) fn no_space() -> Self {
        InstallationError::NoSpace.into()
    }

    /// A program that cannot write its result often calls the file damaged.
    pub(crate) fn unless_full(self, folder: &Path) -> Self {
        let can_be_the_reason = matches!(
            self,
            Self::Installation(_) | Self::File(FileError::Damaged { .. } | FileError::Defect)
        );
        match can_be_the_reason && is_full(folder) {
            true => Self::no_space(),
            false => self,
        }
    }

    /// The result or the messages of a program are not complete, and the program
    /// did not say so. `folder` is where it wrote.
    pub(crate) fn incomplete(program: &str, folder: &Path) -> Self {
        if is_full(folder) {
            return Self::no_space();
        }
        // Something else can have needed the space for a moment.
        Self::answer(
            program,
            "its output is not complete, so there was probably no space left in the folder for \
             temporary files",
        )
    }

    pub(crate) fn no_access(program: &str, reason: impl ToString) -> Self {
        let error = InstallationError::NoAccess {
            program: program.into(),
            reason: reason.to_string(),
        };
        error.into()
    }

    pub(crate) fn answer(program: &str, reason: impl ToString) -> Self {
        let error = InstallationError::Answer {
            program: program.into(),
            reason: reason.to_string(),
        };
        error.into()
    }
}

/// Input and output of this crate happen in the folder for temporary files.
/// The caller of a function that reads the document itself handles its error.
impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        if matches!(
            error.kind(),
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded
        ) {
            return Self::no_space();
        }
        let reason = error.to_string();
        InstallationError::Folder { reason }.into()
    }
}

impl From<depaper_child::Error> for Error {
    fn from(error: depaper_child::Error) -> Self {
        use depaper_child::Error as Child;

        let error = match error {
            Child::Canceled => return Self::Canceled,
            Child::NotStarted { program, reason } => {
                InstallationError::NotStarted { program, reason }
            }
            Child::Stopped { program, reason } => InstallationError::Stopped { program, reason },
            Child::Killed { program } => InstallationError::Killed { program },
            Child::OutOfMemory { program, megabytes } => {
                InstallationError::OutOfMemory { program, megabytes }
            }
            Child::TookTooLong {
                program,
                seconds,
                worked,
                was_idle,
            } => InstallationError::TookTooLong {
                program,
                seconds,
                worked,
                was_idle,
            },
            Child::Answer { program, reason } => InstallationError::Answer { program, reason },
            Child::Files { reason } => InstallationError::Folder { reason },
        };
        error.into()
    }
}
