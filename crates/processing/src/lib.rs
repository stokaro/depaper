//! Reads documents: text, archive files and pictures of pages.
//!
//! [`Processing`] is the entrance. Behind it, child processes with limits read
//! the files, because a file can come from anybody. The rest of Depaper does
//! not know which programs and libraries do the work. The record of the
//! engines (`docs/decisions/document-engines.md`) has the reasons.
//!
//! The program that uses this crate must call [`child_process`] when its first
//! argument is [`CHILD_PROCESS`].

mod child;
mod ending;
mod error;
mod folder;
mod job;
mod media_type;
mod pages;
mod pdf;
mod plain_text;
mod processing;
mod programs;
mod report;
mod rules;
mod settings;
mod thumbnail;
mod user_arguments;

pub use child::{CHILD_PROCESS, Rights, Stop, child_process};
pub use depaper_office::{Envelope, LogLine, MailFile, MailLayout, Missing, Names};
pub use ending::lacks_end;
pub use error::{Error, FileError, InstallationError, Result, SettingsError};
pub use folder::{ArchiveFile, PrivateFolder, remove_leftovers};
pub use job::{LogoKind, Property};
pub use media_type::{
    Identified, Processor, Source, extensions, has_properties, is_accepted, processor, refusal,
    type_of_name,
};
pub use pages::{Merged, PageChoice};
pub use processing::{
    BarcodeSettings, EncryptedMail, Limits, Logo, MailPages, MailParts, OfficeFile, PageCode,
    PagePicture, Preview, Processed, Processing, RemoteScan, ZoneArea, ZonePage, ZoneReader,
};
pub use programs::{MissingProgram, Programs};
pub use report::{Line, PageReport, Report};
pub use rules::{Facts, Protection};
pub use settings::{
    ArchiveFiles, BarcodeRules, Clean, Colors, Languages, MOST_DPI, Mode, Output, Pages, Settings,
};
pub use thumbnail::{ThumbnailSettings, neutral_thumbnail};
pub use user_arguments::{Refusal, UserArguments};
