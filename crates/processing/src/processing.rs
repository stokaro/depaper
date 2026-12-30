//! The entrance: what the rest of Depaper calls.

mod barcodes;
mod zone;
pub use barcodes::{BarcodeSettings, PageCode};
pub use zone::{ZoneArea, ZonePage, ZoneReader};

use std::cell::Cell;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Once, OnceLock};
use std::time::{Duration, Instant};

use depaper_office::{Envelope, MailLayout, Missing, Recognized};
use jiff::tz::TimeZone;

use crate::child::{self, Bounds, Call, DOCUMENT, Ended, Gate, Places, Rights, Stop, plain};
use crate::error::{Error, FileError, InstallationError, Result};
use crate::folder::{ArchiveFile, PrivateFolder, is_full};
use crate::job::{self, Answer, Contents, Converted, LogoKind, Property, Request, Task};
use crate::media_type::{self, Identified, MAIL, PDF, PLAIN_TEXT, Processor, RICH_TEXT, Source};
use crate::plain_text;
use crate::programs::{MissingProgram, Programs};
use crate::report::Report;
use crate::rules::{self, Facts, Protection, Reading};
use crate::settings::{ArchiveFiles, Languages, Mode, Settings};
use crate::thumbnail::{self, ThumbnailSettings};

/// The largest text of one document, in bytes. The database and the search
/// index get it as a whole.
pub(crate) const MOST_TEXT: u64 = 64 << 20;

/// The name of the own child process in messages.
const DEPAPER: &str = "Depaper";
pub(crate) const QPDF: &str = "qpdf";
/// For a logo in the format SVG, whose user waits for the answer. A usual one
/// needs less than a second.
const DRAWING_TIME: Duration = Duration::from_secs(10);
/// For the properties of all files of a document, whose user waits too. qpdf
/// needs longer only if it has to look through a large damaged file.
const PROPERTIES_TIME: Duration = Duration::from_secs(5);

/// Nearly all office files need less than a second, and a file can be made so
/// that its conversion never ends.
const OFFICE_TIME: Duration = Duration::from_secs(300);
/// For a look at the parts of an office file. It reads two short lists.
const LOOK_TIME: Duration = Duration::from_secs(30);

/// The answer of `file`.
struct Detected {
    media_type: String,
    /// The start of the file has only letters, in any encoding.
    is_text: bool,
}

/// What the child processes may use.
#[derive(Clone, Debug, PartialEq)]
pub struct Limits {
    /// How many documents are in work at the same time. A document whose pages
    /// are recognized in parallel counts once for each of these pages.
    pub at_once: usize,
    /// How many short calls run beside these documents: facts, languages and
    /// pictures of pages. As many calls for the type of a file run beside them,
    /// so an upload waits neither for the text recognition of another document
    /// nor for the pictures of a list. The calls for properties have as many
    /// places of their own.
    pub short_at_once: usize,
    /// For one document. The time in the queue does not count.
    pub time: Duration,
    /// The same for an office file and a mail, if it is shorter.
    pub office_time: Duration,
    /// For one short call.
    pub short_time: Duration,
    /// For one process, in bytes. Below 1 GB, large pages fail.
    pub memory: u64,
    /// For one written file, in bytes.
    pub file: u64,
    /// Where the private folders are created, the value of
    /// `PAPERLESS_SCRATCH_DIR`. It is created if it is missing.
    pub folder: PathBuf,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            at_once: 1,
            short_at_once: 2,
            time: Duration::from_secs(1800),
            office_time: OFFICE_TIME,
            short_time: Duration::from_secs(300),
            memory: 1 << 30,
            file: 4 << 30,
            folder: std::env::temp_dir(),
        }
    }
}

/// Reads documents and makes archive files. One value serves the whole
/// server, because its limit is for all calls together.
///
/// All functions wait for child processes, so async code calls them on a
/// thread for blocking work. They only read the file. What they write is in a
/// private folder, which is gone when the call ends, also after an error.
#[derive(Debug)]
pub struct Processing {
    pub(crate) programs: Programs,
    limits: Limits,
    gate: Gate,
    short_gate: Gate,
    type_gate: Gate,
    properties_gate: Gate,
    mail_gate: Gate,
    /// The folder of `add_languages`.
    _languages: Option<PrivateFolder>,
    /// See [`Programs::places`]. The search needs a moment, so it is done once.
    places: OnceLock<Vec<PathBuf>>,
}

/// A checked source and a private place for the service PDF.
pub struct RemoteScan {
    pub archive: ArchiveFile,
    pages: usize,
    is_pdf: bool,
    missing: Vec<Missing>,
}

/// The result for a document.
#[derive(Debug, Default)]
pub struct Processed {
    /// The text for the search. It can be empty.
    pub text: String,
    /// The number of pages of a PDF. Pictures and texts have none, and nobody
    /// can count the pages of a PDF that needs a password.
    pub page_count: Option<usize>,
    /// The archive file, always a PDF. There can be none although the settings
    /// ask for it: then the report has the reason.
    pub archive: Option<ArchiveFile>,
    /// For the log. It contains no text of the document.
    pub report: Report,
    /// Only for an office file, a mail, a picture and a PDF: what the document does not
    /// have.
    pub missing: Vec<Missing>,
    /// Only for an office file and a mail: when it was created or sent, as the file has it.
    pub created: Option<String>,
}

/// What is left of the time for one document. Waiting for a place costs nothing.
struct Clock(Cell<Duration>);

impl Clock {
    fn new(time: Duration) -> Self {
        Self(Cell::new(time))
    }

    /// Gives the work its last moment.
    fn run<T>(&self, work: impl FnOnce(Instant) -> T) -> T {
        let start = Instant::now();
        let left = self.0.get();
        let result = work(start + left);
        self.0.set(left.saturating_sub(start.elapsed()));
        result
    }
}

/// A picture of one page, as WebP without loss.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PagePicture {
    pub width: u32,
    pub height: u32,
    pub webp: Vec<u8>,
}

/// How a mail becomes pages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailPages {
    pub layout: MailLayout,
    /// For the time on the pages.
    pub zone: TimeZone,
}

/// What Depaper read from an office file or a mail.
#[derive(Debug)]
pub struct OfficeFile {
    /// In reading order, with the parts that the PDF does not show.
    pub text: String,
    /// The day or the time when somebody began to write it, as the file has it.
    pub created: Option<String>,
    /// The pages as a person sees them. It is no archive file yet.
    pub pdf: ArchiveFile,
    pub missing: Vec<Missing>,
}

/// A private folder shared between two mail parsing jobs. The parser
/// never receives the key directory or the agent socket.
pub struct EncryptedMail {
    folder: PrivateFolder,
    /// The mailbox only knows the headers on the outside.
    pub outer: Envelope,
}

impl EncryptedMail {
    /// Ciphertext in, plaintext out. Neither file needs a name in a command.
    pub fn streams(&self) -> std::io::Result<(File, File)> {
        let input = File::open(self.folder.path().join(job::pgp::CIPHER))?;
        let output = File::create_new(self.folder.path().join(job::pgp::INNER))?;
        Ok((input, output))
    }
}

/// A mail and its files. They are in a private folder, which is gone with this
/// value.
#[derive(Debug)]
pub struct MailParts {
    pub envelope: Envelope,
    folder: PrivateFolder,
}

impl MailParts {
    /// The file with this number in `envelope.files`.
    pub fn path(&self, number: usize) -> PathBuf {
        self.folder.path().join(job::mail::part(number))
    }
}

/// A checked logo of an installation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Logo {
    pub kind: LogoKind,
    pub content: Vec<u8>,
}

/// What a caller wants to see of a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preview {
    /// Counted from 0.
    pub page: usize,
    /// The largest size in pixels. The picture keeps the shape of the page. A
    /// small page is not drawn with more than 300 dpi, and a file that is itself
    /// a picture does not get more pixels.
    pub width: u32,
    pub height: u32,
    /// The most pixels of a file that is itself a picture, for example the
    /// value of `PAPERLESS_MAX_IMAGE_PIXELS`. More than twice as many are an
    /// error.
    pub pixels: Option<u64>,
}

impl Processing {
    pub fn new(programs: Programs, limits: Limits) -> Self {
        Self {
            programs,
            gate: Gate::new(limits.at_once),
            short_gate: Gate::new(limits.short_at_once),
            type_gate: Gate::new(limits.short_at_once),
            properties_gate: Gate::new(limits.short_at_once),
            mail_gate: Gate::new(1),
            _languages: None,
            places: OnceLock::new(),
            limits,
        }
    }

    /// Works on so many documents at once, whatever the limits say. Call it before the
    /// first document.
    pub fn set_at_once(&mut self, count: usize) {
        self.limits.at_once = count;
        self.limits.short_at_once = count;
        self.gate = Gate::new(count);
        self.short_gate = Gate::new(count);
        self.type_gate = Gate::new(count);
        self.properties_gate = Gate::new(count);
    }

    /// The program that starts itself as a child process.
    pub fn own_program(&self) -> &Path {
        &self.programs.own
    }

    /// The media type of the content.
    ///
    /// `name` is the one from the upload. It matters only for a text that looks
    /// like something else, for example like a program: it is a plain text,
    /// unless its name says something else too.
    ///
    /// `office` says whether the installation takes office files. Then Depaper
    /// looks into a file for which `file` has no clear answer.
    ///
    /// # Errors
    ///
    /// [`FileError::OfficeNeedsPassword`] if only the password shows the type.
    pub fn media_type(&self, file: &Path, name: &str, office: bool, stop: &Stop) -> Result<String> {
        let _place = enter(&self.type_gate, 1, stop)?;
        let end = self.short_end();
        let detected = {
            let folder = self.folder()?;
            self.detect(file, folder.path(), end, stop)?
        };
        let media_type = detected.media_type;
        if detected.is_text
            && media_type::can_be_a_guess(&media_type)
            && media_type::is_name_of_text(name)
            && plain_text::is_text(file)?
        {
            return Ok(PLAIN_TEXT.into());
        }
        if media_type::can_be_a_mail(&media_type, name) && plain_text::is_mail(file)? {
            return Ok(MAIL.into());
        }
        if office && media_type == PLAIN_TEXT && plain_text::is_rich(file)? {
            return Ok(RICH_TEXT.into());
        }
        if office && media_type::is_unclear(&media_type) {
            let folder = self.folder()?;
            let end = end.min(Instant::now() + LOOK_TIME);
            let answer = self.work(file, folder.path(), Task::Recognize, 1, end, stop);
            let answer = match answer {
                // Nobody can say what a file is that breaks even this look.
                Err(error) if is_end_of_depaper(&error) || took_too_long(&error) => {
                    Answer::Recognized(None)
                }
                answer => answer?,
            };
            match answer {
                Answer::Recognized(None) => {}
                Answer::Recognized(Some(Recognized::Type(media_type))) => return Ok(media_type),
                Answer::Recognized(Some(Recognized::NeedsPassword)) => {
                    return Err(FileError::OfficeNeedsPassword.into());
                }
                _ => return Err(unexpected()),
            }
        }
        Ok(media_type)
    }

    /// Says who processes the file, and with which type it is stored.
    ///
    /// `name` matters as in [`Processing::media_type`], and for a PDF whose start
    /// is damaged: its content has no known type. Then the answer is a PDF, if
    /// a repair works. The caller goes on with the file as it is.
    ///
    /// # Errors
    ///
    /// [`FileError::Unsupported`] if nobody processes this type. `office` says
    /// whether the installation takes office files.
    pub fn identify(
        &self,
        file: &Path,
        name: &str,
        office: bool,
        stop: &Stop,
    ) -> Result<Identified> {
        let mut media_type = self.media_type(file, name, office, stop)?;
        if media_type::can_be_damaged_pdf(&media_type, name) {
            let facts = {
                let _place = enter(&self.type_gate, 1, stop)?;
                self.facts_until(file, self.short_end(), stop)
            };
            match facts {
                Ok(_) => media_type = PDF.into(),
                Err(Error::File(FileError::Damaged { .. })) => {}
                Err(error) => return Err(error),
            }
        }
        match media_type::processor(&media_type, office) {
            Some(processor) => Ok(Identified {
                media_type,
                processor,
            }),
            None => Err(FileError::Unsupported { media_type }.into()),
        }
    }

    /// Check the type of the working copy before considering external OCR.
    /// A file name or a media type from an older database is not enough.
    /// This checks the document only. The caller must also check approval
    /// and the service settings.
    pub fn remote_scan(
        &self,
        file: &Path,
        settings: &Settings,
        stop: &Stop,
    ) -> Result<Option<RemoteScan>> {
        let media_type = self.media_type(file, "", false, stop)?;
        let mut pages = None;
        let mut missing = Vec::new();
        if !rules::allows_remote(&media_type, settings, || {
            let facts = self.facts(file, stop)?;
            pages = Some(facts.pages.len());
            missing.clone_from(&facts.missing);
            Ok(facts)
        })? {
            return Ok(None);
        }
        let folder = self.folder()?;
        let pages = match pages {
            Some(count) => count,
            None => {
                let _place = self.place(stop)?;
                // Decode one frame at a time in the isolated worker. The
                // dimensions alone cannot reveal lost rows in a readable
                // picture. Do not run OCR or produce a local archive.
                let task = Task::Convert {
                    source: Source::Picture,
                    reading: Reading::Own,
                    archive: false,
                    settings: Box::new(Settings {
                        input_pixels: settings.input_pixels,
                        max_image_pixels: Some(0.0),
                        ..Settings::default()
                    }),
                };
                match self.work(file, folder.path(), task, 1, self.usual_end(), stop)? {
                    Answer::Converted(picture) => {
                        missing = picture.missing;
                        picture.pages.len()
                    }
                    _ => return Err(unexpected()),
                }
            }
        };
        if pages == 0 {
            return Err(FileError::Empty.into());
        }
        Ok(Some(RemoteScan {
            archive: ArchiveFile::new(folder, "reading.pdf"),
            pages,
            is_pdf: media_type == PDF,
            missing,
        }))
    }

    /// Validate the returned PDF with the isolated reader. Do not convert
    /// it again or normalize the text supplied by the service.
    pub fn remote_result(&self, input: RemoteScan, text: String, stop: &Stop) -> Result<Processed> {
        let pdf = &input.archive;
        if self.media_type(pdf, "", false, stop)? != PDF {
            return Err(Error::answer("remote OCR", "expected a PDF"));
        }
        let facts = self.facts(pdf, stop)?;
        if facts.protection != Protection::None
            || !facts.damage.is_empty()
            || !facts.missing.is_empty()
            || facts.pages.len() != input.pages
        {
            return Err(Error::answer(
                "remote OCR",
                "expected all pages in a readable PDF",
            ));
        }
        if text.contains('\0') {
            return Err(Error::answer(
                "remote OCR",
                "the text contains a null character",
            ));
        }
        checked(Processed {
            text,
            page_count: input.is_pdf.then_some(input.pages),
            missing: input.missing,
            archive: Some(input.archive),
            ..Processed::default()
        })
    }

    /// What a PDF says about itself. No text recognition runs.
    pub fn facts(&self, file: &Path, stop: &Stop) -> Result<Facts> {
        let _place = enter(&self.short_gate, 1, stop)?;
        self.facts_until(file, self.short_end(), stop)
    }

    fn facts_until(&self, file: &Path, end: Instant, stop: &Stop) -> Result<Facts> {
        let folder = self.folder()?;
        match self.work(file, folder.path(), Task::Facts, 1, end, stop)? {
            Answer::Facts(facts) => Ok(facts),
            _ => Err(unexpected()),
        }
    }

    /// Does everything that the settings ask for: the text, and the archive
    /// file if there should be one.
    pub fn process(
        &self,
        file: &Path,
        source: Source,
        settings: &Settings,
        stop: &Stop,
    ) -> Result<Processed> {
        let clock = Clock::new(self.limits.time);
        let processed = match source {
            Source::Pdf => self.pdf(file, settings, &clock, stop)?,
            Source::Picture => self.picture_file(file, settings, &clock, stop)?,
            // The content is stored as it is, so nothing is cleaned.
            Source::Text => {
                return Ok(Processed {
                    text: plain_text::read(file)?,
                    ..Processed::default()
                });
            }
        };
        checked(processed)
    }

    /// The same for an office file. It always gets an archive file, because
    /// nobody can see its pages otherwise. They have their text, so the text
    /// recognition never runs.
    pub fn process_office(
        &self,
        file: &Path,
        media_type: &str,
        settings: &Settings,
        stop: &Stop,
    ) -> Result<Processed> {
        self.process_drawn(file, office_task(media_type)?, settings, stop)
    }

    /// The same for a mail.
    pub fn process_mail(
        &self,
        file: &Path,
        pages: &MailPages,
        settings: &Settings,
        stop: &Stop,
    ) -> Result<Processed> {
        let task = Task::Mail {
            layout: pages.layout,
            zone: pages.zone.clone(),
        };
        self.process_drawn(file, task, settings, stop)
    }

    fn process_drawn(
        &self,
        file: &Path,
        task: Task,
        settings: &Settings,
        stop: &Stop,
    ) -> Result<Processed> {
        let clock = Clock::new(self.limits.time.min(self.limits.office_time));
        let drawn = self.drawn_until(file, task, &clock, stop)?;
        let settings = Settings {
            mode: Mode::Off,
            archive_files: ArchiveFiles::Always,
            ..settings.clone()
        };
        let processed = self.pdf(&drawn.pdf, &settings, &clock, stop);
        let processed = processed.map_err(|error| self.too_much_or(error))?;
        if processed.archive.is_none() {
            return Err(FileError::Defect.into());
        }
        checked(Processed {
            text: drawn.text,
            missing: drawn.missing,
            created: drawn.created,
            ..processed
        })
    }

    fn pdf(
        &self,
        file: &Path,
        settings: &Settings,
        clock: &Clock,
        stop: &Stop,
    ) -> Result<Processed> {
        let facts = {
            let _place = enter(&self.gate, 1, stop)?;
            clock.run(|end| self.facts_until(file, end, stop))?
        };
        let plan = rules::plan_pdf(&facts, settings);
        let mut processed = match plan.conversion {
            Some(reading) => self.converted(
                file,
                Source::Pdf,
                reading,
                plan.archive,
                settings,
                clock,
                stop,
            )?,
            None => Processed {
                // A few letters are not a text, but they are better than none.
                text: facts.text(),
                report: Report {
                    warnings: facts.warnings.clone(),
                    ..Report::default()
                },
                ..Processed::default()
            },
        };
        processed.page_count = Some(facts.pages.len());
        processed.missing.clone_from(&facts.missing);
        if processed.archive.is_none() {
            // An archive file has its own lines about what it lost.
            let warnings = &mut processed.report.warnings;
            for warning in &facts.damage {
                if !warnings.contains(warning) {
                    warnings.push(warning.clone());
                }
            }
        }
        let reason = match facts.protection {
            Protection::Password => {
                processed.page_count = None;
                Some("the PDF needs a password, so it has no text and no archive file")
            }
            Protection::Restricted => Some("the PDF is protected, so it has no archive file"),
            Protection::None if facts.is_signed && !settings.ignore_signatures => {
                Some("the PDF is signed, so it has no archive file")
            }
            Protection::None => None,
        };
        processed.report.warnings.extend(reason.map(str::to_owned));
        Ok(processed)
    }

    fn picture_file(
        &self,
        file: &Path,
        settings: &Settings,
        clock: &Clock,
        stop: &Stop,
    ) -> Result<Processed> {
        let plan = rules::plan_picture(settings);
        let Some(reading) = plan.conversion else {
            if let Some(limit) = settings.input_pixels {
                let _place = enter(&self.gate, 1, stop)?;
                let folder = self.folder()?;
                let task = Task::CheckPicture(limit);
                let answer = clock.run(|end| self.work(file, folder.path(), task, 1, end, stop))?;
                if !matches!(answer, Answer::PictureChecked) {
                    return Err(unexpected());
                }
            }
            return Ok(Processed::default());
        };
        self.converted(
            file,
            Source::Picture,
            reading,
            plan.archive,
            settings,
            clock,
            stop,
        )
    }

    #[expect(clippy::too_many_arguments, reason = "each caller has other values")]
    fn converted(
        &self,
        file: &Path,
        source: Source,
        reading: Reading,
        archive: bool,
        settings: &Settings,
        clock: &Clock,
        stop: &Stop,
    ) -> Result<Processed> {
        let places = enter(&self.gate, settings.pages_at_once, stop)?;
        let at_once = places.count();
        let task = Task::Convert {
            source,
            reading,
            archive,
            // More pages at the same time would be more processes than allowed.
            settings: Box::new(Settings {
                pages_at_once: at_once,
                ..settings.clone()
            }),
        };
        let folder = self.folder()?;
        let threads = at_once as u64;
        let answer = clock.run(|end| self.work(file, folder.path(), task, threads, end, stop))?;
        let Answer::Converted(Converted {
            pages,
            report,
            has_archive,
            missing,
        }) = answer
        else {
            return Err(unexpected());
        };
        let archive = if has_archive {
            let made = folder.path().join(job::ARCHIVE);
            if !std::fs::symlink_metadata(&made)?.is_file() {
                return Err(unexpected());
            }
            Some(ArchiveFile::new(folder, job::ARCHIVE))
        } else {
            None
        };
        Ok(Processed {
            text: rules::join(&pages),
            archive,
            report,
            missing,
            ..Processed::default()
        })
    }

    /// Draws a page of a PDF or of a picture as a person sees it, on white.
    pub fn picture(
        &self,
        file: &Path,
        source: Source,
        preview: Preview,
        stop: &Stop,
    ) -> Result<PagePicture> {
        if source == Source::Text {
            let media_type = "text/plain".into();
            return Err(FileError::Unsupported { media_type }.into());
        }
        self.draw(file, source, preview, None, stop)
    }

    /// The small picture for lists: the first page of a PDF or of a picture, or
    /// the beginning of a text. [`neutral_thumbnail`](crate::neutral_thumbnail)
    /// can take its place after an error.
    pub fn thumbnail(
        &self,
        file: &Path,
        source: Source,
        settings: &ThumbnailSettings,
        stop: &Stop,
    ) -> Result<PagePicture> {
        let (width, height) = thumbnail::SIZE;
        let preview = Preview {
            page: 0,
            width,
            height,
            pixels: settings.pixels,
        };
        self.draw(file, source, preview, settings.font.clone(), stop)
    }

    fn draw(
        &self,
        file: &Path,
        source: Source,
        preview: Preview,
        font: Option<PathBuf>,
        stop: &Stop,
    ) -> Result<PagePicture> {
        let _place = enter(&self.short_gate, 1, stop)?;
        let folder = self.folder()?;
        let task = Task::Picture {
            source,
            page: preview.page,
            size: (preview.width.max(1), preview.height.max(1)),
            pixels: preview.pixels,
            font,
        };
        let end = self.short_end();
        let answer = self.work(file, folder.path(), task, 1, end, stop)?;
        let Answer::Picture(width, height) = answer else {
            return Err(unexpected());
        };
        Ok(PagePicture {
            width,
            height,
            webp: std::fs::read(folder.path().join(job::PICTURE))?,
        })
    }

    /// Reads an office file of any type that Depaper has a library for, and draws
    /// it as a PDF. `docs/decisions/office-files.md` says what is missing for each
    /// type.
    pub fn office(&self, file: &Path, media_type: &str, stop: &Stop) -> Result<OfficeFile> {
        let clock = Clock::new(self.limits.time.min(self.limits.office_time));
        self.drawn_until(file, office_task(media_type)?, &clock, stop)
    }

    /// Extract only the payload of a PGP/MIME envelope.
    pub fn encrypted_mail(
        &self,
        file: &Path,
        zone: &TimeZone,
        stop: &Stop,
    ) -> Result<Option<EncryptedMail>> {
        let _place = enter(&self.mail_gate, 1, stop)?;
        let folder = self.folder()?;
        let end = Instant::now() + self.limits.time.min(self.limits.office_time);
        let task = Task::PgpEnvelope { zone: zone.clone() };
        match self.work(file, folder.path(), task, 1, end, stop)? {
            Answer::PgpEnvelope(found) => Ok(found.map(|outer| EncryptedMail { folder, outer })),
            _ => Err(unexpected()),
        }
    }

    /// Return a complete mail after GnuPG reported success.
    pub fn decrypted_mail(
        &self,
        mail: EncryptedMail,
        limit: u64,
        stop: &Stop,
    ) -> Result<ArchiveFile> {
        let _place = enter(&self.mail_gate, 1, stop)?;
        let folder = mail.folder.path();
        let file = folder.join(job::pgp::INNER);
        if file.metadata()?.len() > limit {
            return Err(FileError::EncryptedMail.into());
        }
        let end = Instant::now() + self.limits.time.min(self.limits.office_time);
        match self.work(&file, folder, Task::PgpMail { limit }, 1, end, stop)? {
            Answer::PgpMail => Ok(ArchiveFile::new(mail.folder, job::pgp::JOINED)),
            _ => Err(unexpected()),
        }
    }

    /// Reads what a mail says about itself, and takes its files out. `zone` is for a
    /// time without one. This has a place of its own, so it does not wait for an
    /// import that takes long.
    pub fn mail_parts(&self, file: &Path, zone: &TimeZone, stop: &Stop) -> Result<MailParts> {
        let _place = enter(&self.mail_gate, 1, stop)?;
        let folder = self.folder()?;
        let end = Instant::now() + self.limits.time.min(self.limits.office_time);
        let task = Task::MailFiles { zone: zone.clone() };
        // An error of the child process stays one of the installation: the mail can be
        // the reason, or a computer that has too much to do. The caller tries it again.
        match self.work(file, folder.path(), task, 1, end, stop)? {
            Answer::MailFiles(envelope) => Ok(MailParts { envelope, folder }),
            _ => Err(unexpected()),
        }
    }

    /// Reads the lines of some headers. One that nobody can read has an empty envelope.
    pub fn mail_headers(
        &self,
        headers: &[Vec<u8>],
        zone: &TimeZone,
        stop: &Stop,
    ) -> Result<Vec<Envelope>> {
        let _place = enter(&self.mail_gate, 1, stop)?;
        let folder = self.folder()?;
        let input = folder.path().join("headers");
        std::fs::write(&input, job::mail::headers_as_text(headers))?;
        let task = Task::MailHeaders { zone: zone.clone() };
        match self.work(&input, folder.path(), task, 1, self.usual_end(), stop)? {
            Answer::MailHeaders(envelopes) if envelopes.len() == headers.len() => Ok(envelopes),
            _ => Err(unexpected()),
        }
    }

    /// The file is the reason if its conversion needs too much, and not the
    /// server. No setting changes these limits.
    fn too_much_or(&self, error: Error) -> Error {
        use InstallationError::{Killed, OutOfMemory, Stopped, TookTooLong};
        let Error::Installation(reason) = error else {
            return error;
        };
        let too_much = match reason {
            TookTooLong { .. } => {
                let seconds = self.limits.time.min(self.limits.office_time).as_secs();
                FileError::OfficeTooSlow { seconds }
            }
            OutOfMemory { megabytes, .. } => FileError::OfficeTooLarge { megabytes },
            Killed { .. } => FileError::OfficeKilled,
            // It crashed, or it wrote too much.
            Stopped { reason, .. } => {
                let reason = format!("the conversion was stopped: {reason}");
                FileError::OfficeNotReadable { reason }
            }
            reason => return reason.into(),
        };
        too_much.into()
    }

    fn drawn_until(
        &self,
        file: &Path,
        task: Task,
        clock: &Clock,
        stop: &Stop,
    ) -> Result<OfficeFile> {
        let _place = enter(&self.gate, 1, stop)?;
        let folder = self.folder()?;
        let answer = clock.run(|end| self.work(file, folder.path(), task, 1, end, stop));
        let answer = answer.map_err(|error| self.too_much_or(error))?;
        let Answer::Drawn(Contents {
            text,
            created,
            missing,
        }) = answer
        else {
            return Err(unexpected());
        };
        Ok(OfficeFile {
            text,
            created,
            pdf: ArchiveFile::new(folder, job::DRAWN),
            missing,
        })
    }

    /// Checks a file that everybody will load as the logo. The result is a
    /// picture, and JPEG and PNG files have nothing but their pixels in it. A
    /// drawing in the format SVG becomes a PNG file.
    pub fn logo(&self, content: &[u8], pixels: Option<u64>, stop: &Stop) -> Result<Logo> {
        let folder = self.folder()?;
        let file = folder.path().join("sent");
        std::fs::write(&file, content)?;
        let is_drawing = job::is_xml(content);
        let mut end = self.short_end();
        if is_drawing {
            end = end.min(Instant::now() + DRAWING_TIME);
        }
        let answer = self.work(&file, folder.path(), Task::Logo { pixels }, 1, end, stop);
        let Answer::Logo(kind) = answer.map_err(|error| match error {
            // A few lines can draw thousands of millions of copies.
            error if is_drawing && (is_end_of_depaper(&error) || took_too_long(&error)) => {
                let reason = "it needs too much time or memory".into();
                FileError::SvgNotAllowed { reason }.into()
            }
            error => error,
        })?
        else {
            return Err(unexpected());
        };
        Ok(Logo {
            kind,
            content: std::fs::read(folder.path().join(job::LOGO))?,
        })
    }

    /// The properties inside each file, in their order. Next to a file is its
    /// media type, see [`has_properties`]. All files of a call share one time
    /// limit. A file can be a stored one: nothing changes what the
    /// system says about it.
    ///
    /// A user can ask for the same slow file again and again. So these calls
    /// have places of their own, and no import waits for them. `zone` is for the
    /// time of a mail that names no zone.
    pub fn properties(
        &self,
        files: &[(PathBuf, String)],
        zone: &TimeZone,
        stop: &Stop,
    ) -> Result<Vec<Result<Vec<Property>>>> {
        let _place = enter(&self.properties_gate, 1, stop)?;
        let end = self.short_end().min(Instant::now() + PROPERTIES_TIME);
        let read = |(file, media_type): &(PathBuf, String)| {
            let task = match media_type::processor(media_type, true) {
                Some(Processor::Depaper(Source::Pdf)) => Task::Properties,
                Some(Processor::Office) => Task::OfficeProperties,
                Some(Processor::Mail) => Task::MailProperties { zone: zone.clone() },
                _ => return Ok(Vec::new()),
            };
            let read = |file: &Path, task| {
                let folder = self.folder()?;
                match self.work(file, folder.path(), task, 1, end, stop)? {
                    Answer::Properties(properties) => Ok(properties),
                    _ => Err(unexpected()),
                }
            };
            match read(file, task) {
                Err(Error::Installation(InstallationError::NoAccess { program, .. }))
                    if program == QPDF =>
                {
                    let folder = self.folder()?;
                    read(&copy_for_qpdf(file, folder.path(), 0)?, Task::Properties)
                }
                properties => properties,
            }
        };
        Ok(files.iter().map(read).collect())
    }

    /// The languages with data for the text recognition.
    pub fn languages(&self, stop: &Stop) -> Result<Vec<String>> {
        let _place = enter(&self.short_gate, 1, stop)?;
        let folder = self.folder()?;
        let program = &self.programs.tesseract;
        let ended = self.run(
            "tesseract",
            program,
            vec!["--list-langs".into()],
            Vec::new(),
            &[],
            folder.path(),
            self.short_end(),
            1,
            stop,
        )?;
        let ended = not_silent(ended, folder.path())?;
        if ended.code != 0 {
            let reason = plain(ended.messages.lines().next().unwrap_or("no reason"));
            return Err(Error::answer("tesseract", reason));
        }
        let list = String::from_utf8_lossy(&ended.output);
        // The first line is a title.
        Ok(list
            .lines()
            .skip(1)
            .map(|line| line.trim().to_owned())
            .collect())
    }

    /// Tesseract reads the data of all languages from one folder. If there are
    /// two, this makes a third one with links to the files of both. `usual` has
    /// the settings of Tesseract too, and its files win.
    pub fn add_languages(&mut self, usual: &Path, added: &Path) -> Result<()> {
        let folder = self.folder()?;
        link_files(usual, folder.path())?;
        link_files(added, folder.path())?;
        self.programs.language_data = Some(folder.path().into());
        self.places = OnceLock::new();
        self._languages = Some(folder);
        Ok(())
    }

    /// The programs and libraries that are not there now.
    pub fn missing_programs(&self) -> Vec<MissingProgram<'_>> {
        self.programs.missing()
    }

    /// The languages that have no data. The start of the server looks for those
    /// of the environment.
    pub fn missing_languages(&self, languages: &Languages, stop: &Stop) -> Result<Vec<String>> {
        let installed = self.languages(stop)?;
        let is_missing = |code: &&str| !installed.iter().any(|installed| installed == code);
        Ok(languages
            .codes()
            .filter(is_missing)
            .map(Into::into)
            .collect())
    }

    pub(crate) fn short_end(&self) -> Instant {
        Instant::now() + self.limits.short_time
    }

    /// The end for a work that has the time of one document.
    pub(crate) fn usual_end(&self) -> Instant {
        Instant::now() + self.limits.time
    }

    pub(crate) fn place(&self, stop: &Stop) -> Result<Places<'_>> {
        enter(&self.gate, 1, stop)
    }

    pub(crate) fn short_place(&self, stop: &Stop) -> Result<Places<'_>> {
        enter(&self.short_gate, 1, stop)
    }

    pub(crate) fn folder(&self) -> Result<PrivateFolder> {
        Ok(PrivateFolder::create(&self.limits.folder)?)
    }

    /// An unnamed file for large results that the importer may need again.
    /// Only the open handle survives the private folder.
    pub fn temporary_file(&self) -> Result<File> {
        let folder = self.folder()?;
        Ok(tempfile::tempfile_in(folder.path())?)
    }

    fn detect(&self, file: &Path, folder: &Path, end: Instant, stop: &Stop) -> Result<Detected> {
        let file = std::path::absolute(file)?;
        let size = std::fs::metadata(&file)
            .map_err(|error| cannot_read(&error))?
            .len();
        if size == 0 {
            return Err(FileError::Empty.into());
        }
        let arguments = ["--brief", "--mime", "--dereference"].map(Into::into);
        let arguments = arguments.into_iter().chain([file.clone().into()]).collect();
        let program = &self.programs.file;
        let input = Vec::new();
        let ended = self.run(
            "file",
            program,
            arguments,
            input,
            &[file],
            folder,
            end,
            1,
            stop,
        )?;
        let ended = not_silent(ended, folder)?;
        let answer = String::from_utf8_lossy(&ended.output);
        let answer = answer.trim();
        let (media_type, encoding) = answer
            .split_once("; charset=")
            .unwrap_or((answer, "binary"));
        // The program also ends with 0 when it cannot read the file, and then
        // its answer is a sentence.
        let is_type = media_type.split_once('/').is_some_and(|(group, kind)| {
            let is_part = |part: &str| {
                let mut signs = part.bytes();
                !part.is_empty() && signs.all(|sign| sign.is_ascii_graphic() && sign != b'/')
            };
            is_part(group) && is_part(kind)
        });
        if ended.code == 0 && is_type {
            Ok(Detected {
                media_type: media_type.into(),
                is_text: encoding != "binary",
            })
        } else {
            Err(Error::answer("file", plain(answer)))
        }
    }

    /// Runs a task in a child process of Depaper.
    fn work(
        &self,
        file: &Path,
        folder: &Path,
        task: Task,
        threads: u64,
        end: Instant,
        stop: &Stop,
    ) -> Result<Answer> {
        let input = std::path::absolute(file)?;
        std::fs::File::open(&input).map_err(|error| cannot_read(&error))?;
        let is_pdf = task.is_for_a_pdf();
        let link = if is_pdf { self.link(&input)? } else { None };
        let mut request = Request {
            programs: self.programs.clone(),
            bounds: Bounds {
                file: task.largest_file().min(self.limits.file),
                ..self.bounds()
            },
            seconds: seconds_until(end),
            input,
            named: link.as_ref().map(|(_, link)| link.clone()),
            read: Vec::new(),
            is_second_try: false,
            task,
        };
        let mut read = vec![request.input.clone()];
        read.extend(request.named.clone());
        read.extend(request.task.font().map(Into::into));
        request.read = [self.places(), &read].concat();
        let attempt = |request: &Request| {
            request.write(folder)?;
            let arguments = [child::CHILD_PROCESS, DOCUMENT].map(Into::into).to_vec();
            let own = &self.programs.own;
            let ended = self.run(
                DEPAPER,
                own,
                arguments,
                Vec::new(),
                &read,
                folder,
                end,
                threads,
                stop,
            )?;
            if ended.code != 0 {
                if is_full(folder) {
                    return Err(Error::no_space());
                }
                let reason = plain(ended.messages.lines().next().unwrap_or("no reason"));
                return Err(Error::answer(DEPAPER, reason));
            }
            job::read_answer(folder)
        };
        match attempt(&request) {
            // PDFium ended the process. If the reason is a drawing that
            // contains itself, the document can be read without it.
            Err(first) if is_pdf && is_end_of_depaper(&first) => {
                empty(folder)?;
                request.is_second_try = true;
                request.seconds = seconds_until(end);
                match attempt(&request) {
                    Err(second) if is_end_of_depaper(&second) => Err(first),
                    other => other,
                }
            }
            other => other,
        }
    }

    /// The file under a name that ends in `.pdf`, in a folder with nothing else.
    /// Nothing if the file is on another disk or belongs to another user.
    fn link(&self, file: &Path) -> Result<Option<(PrivateFolder, PathBuf)>> {
        let folder = self.folder()?;
        // A link to a link would lead to the wrong place.
        let file = file.canonicalize().map_err(|error| cannot_read(&error))?;
        let link = folder.path().join("original.pdf");
        let is_linked =
            has_same_owner(&file, folder.path()) && std::fs::hard_link(&file, &link).is_ok();
        Ok(is_linked.then_some((folder, link)))
    }

    #[expect(clippy::too_many_arguments, reason = "each caller has other values")]
    pub(crate) fn run(
        &self,
        name: &str,
        program: &Path,
        arguments: Vec<std::ffi::OsString>,
        input: Vec<u8>,
        read: &[PathBuf],
        folder: &Path,
        end: Instant,
        threads: u64,
        stop: &Stop,
    ) -> Result<Ended> {
        let mut environment = Vec::new();
        if let Some(data) = &self.programs.language_data {
            environment.push(("TESSDATA_PREFIX", data.into()));
        }
        if name == DEPAPER {
            // The libraries for office files start one thread for each
            // processor otherwise.
            environment.push(("RAYON_NUM_THREADS", threads.max(1).to_string().into()));
        }
        let call = Call {
            name,
            own: &self.programs.own,
            program,
            arguments,
            environment,
            input,
            folder,
            read: self.places().iter().chain(read).cloned().collect(),
            bounds: self.bounds(),
            end,
            threads,
            leads_group: true,
        };
        Ok(child::run(call, stop)?)
    }

    fn places(&self) -> &[PathBuf] {
        self.places.get_or_init(|| self.programs.places())
    }

    /// What a child process can still do on this system, beside its work. `closed` are the
    /// folders with the documents and the data of the server.
    ///
    /// # Errors
    ///
    /// The child process does not start, or cannot do it for another reason.
    pub fn rights_left(&self, closed: &[&Path]) -> Result<Rights> {
        let (folder, other) = (self.folder()?, self.folder()?);
        let foreign = other.path().join("foreign");
        std::fs::write(&foreign, "")?;
        Ok(child::rights_left(
            &self.programs.own,
            folder.path(),
            &foreign,
            closed,
            self.places(),
        )?)
    }

    fn bounds(&self) -> Bounds {
        Bounds {
            memory: self.limits.memory,
            file: self.limits.file,
        }
    }
}

fn office_task(media_type: &str) -> Result<Task> {
    let kind = depaper_office::Kind::of(media_type);
    kind.map(|kind| Task::Office { kind }).ok_or_else(|| {
        let media_type = media_type.into();
        FileError::Unsupported { media_type }.into()
    })
}

/// The rules for every document, whatever it was before.
fn checked(mut processed: Processed) -> Result<Processed> {
    // PostgreSQL stores no text with this sign, and nobody can see it.
    processed.text.retain(|letter| letter != '\0');
    if processed.text.len() as u64 > MOST_TEXT {
        return Err(FileError::TextTooLong { limit: MOST_TEXT }.into());
    }
    if processed.text.is_empty() {
        let warning = "the document has no text, so a search finds only its other fields";
        processed.report.warnings.push(warning.into());
    }
    Ok(processed)
}

/// Makes a link in `to` for each file in `from`, if nothing has its name there.
fn link_files(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let link = to.join(entry.file_name());
        // Both can have data for scripts, in a folder with this name.
        if entry.file_name() == "script" {
            link_files(&entry.path(), &link)?;
        } else if link.symlink_metadata().is_err() {
            std::os::unix::fs::symlink(std::path::absolute(entry.path())?, link)?;
        }
    }
    Ok(())
}

fn has_same_owner(one: &Path, other: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let owner = |path: &Path| path.metadata().map(|metadata| metadata.uid()).ok();
    owner(one).is_some_and(|user| owner(other) == Some(user))
}

fn enter<'a>(gate: &'a Gate, count: usize, stop: &Stop) -> Result<Places<'a>> {
    gate.enter(count, stop).map_err(|_| Error::Canceled)
}

fn seconds_until(end: Instant) -> f64 {
    end.saturating_duration_since(Instant::now()).as_secs_f64()
}

/// Tells whether the child process of Depaper did not come to its end, and not
/// a program that it started.
fn is_end_of_depaper(error: &Error) -> bool {
    use InstallationError::{Killed, OutOfMemory, Stopped};
    let Error::Installation(
        OutOfMemory { program, .. } | Stopped { program, .. } | Killed { program },
    ) = error
    else {
        return false;
    };
    program == DEPAPER
}

fn took_too_long(error: &Error) -> bool {
    matches!(
        error,
        Error::Installation(InstallationError::TookTooLong { .. })
    )
}

/// Removes what a process left that did not come to its end.
fn empty(folder: &Path) -> Result<()> {
    for entry in std::fs::read_dir(folder)? {
        std::fs::remove_file(entry?.path())?;
    }
    Ok(())
}

fn unexpected() -> Error {
    Error::answer("Depaper", "it belongs to another question")
}

/// A program that always writes an answer has no place for it on a full disk.
fn not_silent(ended: Ended, folder: &Path) -> Result<Ended> {
    if ended.output.is_empty() && is_full(folder) {
        return Err(Error::no_space());
    }
    Ok(ended)
}

/// A copy of a stored file in a private folder, after qpdf could not open the
/// file. The system can have a profile that keeps qpdf out of the archive, as the
/// one of Ubuntu does. A second name for the file would change what the system
/// says about it.
pub(crate) fn copy_for_qpdf(file: &Path, folder: &Path, index: usize) -> Result<PathBuf> {
    static SAID: Once = Once::new();
    let mut opened = File::open(file).map_err(|error| cannot_read(&error))?;
    SAID.call_once(|| {
        tracing::warn!(
            "qpdf cannot open the stored file {file:?}, and Depaper can. The reason can be the \
             permissions of the file, or a security profile of the system for qpdf. qpdf gets a \
             copy of each such file now; docs/imports.md explains how to avoid this"
        );
    });
    let copy = folder.join(format!("stored-{index}.pdf"));
    std::io::copy(&mut opened, &mut File::create(&copy)?)?;
    Ok(copy)
}

/// An unreadable file is not a damaged one.
pub(crate) fn cannot_read(error: &std::io::Error) -> Error {
    Error::no_access(DEPAPER, error)
}
