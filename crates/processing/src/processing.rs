//! The entrance: what the rest of Depaper calls.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::child::{self, Bounds, Call, DOCUMENT, Ended, Gate, Places, Stop, plain};
use crate::error::{Error, FileError, InstallationError, Result};
use crate::folder::{ArchiveFile, PrivateFolder, is_full};
use crate::job::{self, Answer, Contents, Converted, LogoKind, Property, Request, Task};
use crate::media_type::{self, Identified, PDF, PLAIN_TEXT, Source};
use crate::plain_text;
use crate::programs::Programs;
use crate::report::Report;
use crate::rules::{self, Facts, Protection, Reading};
use crate::settings::{Languages, Settings};
use crate::thumbnail::{self, ThumbnailSettings};

/// The largest text of one document, in bytes. The database and the search
/// index get it as a whole.
pub(crate) const MOST_TEXT: u64 = 64 << 20;

/// The name of the own child process in messages.
const DEPAPER: &str = "Depaper";
/// For a logo in the format SVG, whose user waits for the answer. A usual one
/// needs less than a second.
const DRAWING_TIME: Duration = Duration::from_secs(10);
/// For the properties of all files of a document, whose user waits too. qpdf
/// needs longer only if it has to look through a large damaged file.
const PROPERTIES_TIME: Duration = Duration::from_secs(5);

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
    programs: Programs,
    limits: Limits,
    gate: Gate,
    short_gate: Gate,
    type_gate: Gate,
    properties_gate: Gate,
    /// The folder of `add_languages`.
    _languages: Option<PrivateFolder>,
}

/// The result for a document.
#[derive(Debug)]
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
}

/// A picture of one page, as WebP without loss.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PagePicture {
    pub width: u32,
    pub height: u32,
    pub webp: Vec<u8>,
}

/// What Depaper read from an office file.
#[derive(Debug)]
pub struct OfficeFile {
    /// In reading order, with the parts that the PDF does not show.
    pub text: String,
    pub metadata: depaper_office::Metadata,
    /// The pages as a person sees them. It is no archive file yet.
    pub pdf: ArchiveFile,
    /// Sentences about parts of the file that are missing in the result.
    pub missing: Vec<String>,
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
            _languages: None,
            limits,
        }
    }

    /// The media type of the content.
    ///
    /// `name` is the one from the upload. It matters only for a text that looks
    /// like something else, for example like a program: it is a plain text,
    /// unless its name says something else too.
    pub fn media_type(&self, file: &Path, name: &str, stop: &Stop) -> Result<String> {
        let _place = enter(&self.type_gate, 1, stop)?;
        let detected = {
            let folder = self.folder()?;
            self.detect(file, folder.path(), self.short_end(), stop)?
        };
        let media_type = detected.media_type;
        if detected.is_text
            && media_type::can_be_a_guess(&media_type)
            && media_type::is_name_of_text(name)
            && plain_text::is_text(file)?
        {
            return Ok(PLAIN_TEXT.into());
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
        let mut media_type = self.media_type(file, name, stop)?;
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
        let mut processed = match source {
            Source::Pdf => self.pdf(file, settings, stop)?,
            Source::Picture => self.picture_file(file, settings, stop)?,
            // The content is stored as it is, so nothing is cleaned.
            Source::Text => {
                return Ok(Processed {
                    text: plain_text::read(file)?,
                    page_count: None,
                    archive: None,
                    report: Report::default(),
                });
            }
        };
        if processed.text.len() as u64 > MOST_TEXT {
            return Err(FileError::TextTooLong { limit: MOST_TEXT }.into());
        }
        if processed.text.is_empty() {
            let warning = "the document has no text, so a search finds only its other fields";
            processed.report.warnings.push(warning.into());
        }
        Ok(processed)
    }

    fn pdf(&self, file: &Path, settings: &Settings, stop: &Stop) -> Result<Processed> {
        let facts = {
            let _place = enter(&self.gate, 1, stop)?;
            self.facts_until(file, self.end(), stop)?
        };
        let plan = rules::plan_pdf(&facts, settings);
        let mut processed = match plan.conversion {
            Some(reading) => {
                self.converted(file, Source::Pdf, reading, plan.archive, settings, stop)?
            }
            None => Processed {
                // A few letters are not a text, but they are better than none.
                text: facts.text(),
                page_count: None,
                archive: None,
                report: Report {
                    warnings: facts.warnings.clone(),
                    ..Report::default()
                },
            },
        };
        processed.page_count = Some(facts.pages.len());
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

    fn picture_file(&self, file: &Path, settings: &Settings, stop: &Stop) -> Result<Processed> {
        let plan = rules::plan_picture(settings);
        let Some(reading) = plan.conversion else {
            return Ok(Processed {
                text: String::new(),
                page_count: None,
                archive: None,
                report: Report::default(),
            });
        };
        self.converted(file, Source::Picture, reading, plan.archive, settings, stop)
    }

    fn converted(
        &self,
        file: &Path,
        source: Source,
        reading: Reading,
        archive: bool,
        settings: &Settings,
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
        let end = self.end();
        let answer = self.work(file, folder.path(), task, at_once as u64, end, stop)?;
        let Answer::Converted(Converted {
            pages,
            report,
            has_archive,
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
            page_count: None,
            archive,
            report,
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

    /// Reads an office file and draws it as a PDF.
    ///
    /// The import does not use this yet, see #116. `docs/decisions/office-files.md`
    /// says what is missing for each type.
    pub fn office(&self, file: &Path, media_type: &str, stop: &Stop) -> Result<OfficeFile> {
        let Some(kind) = depaper_office::Kind::of(media_type) else {
            let media_type = media_type.into();
            return Err(FileError::Unsupported { media_type }.into());
        };
        let _place = enter(&self.gate, 1, stop)?;
        let folder = self.folder()?;
        let task = Task::Office { kind };
        let answer = self.work(file, folder.path(), task, 1, self.end(), stop)?;
        let Answer::Office(Contents {
            text,
            metadata,
            missing,
        }) = answer
        else {
            return Err(unexpected());
        };
        Ok(OfficeFile {
            text,
            metadata,
            pdf: ArchiveFile::new(folder, job::OFFICE),
            missing,
        })
    }

    /// Checks a file that everybody will load as the logo. The result is a
    /// picture, and JPEG and PNG files have nothing but their pixels in it. A
    /// drawing in the format SVG becomes a PNG file.
    pub fn logo(&self, content: &[u8], pixels: Option<u64>, stop: &Stop) -> Result<Logo> {
        let _place = enter(&self.short_gate, 1, stop)?;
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

    /// The properties inside each PDF, in their order. All files of a call share
    /// one time limit. A file can be a stored one: nothing changes what the
    /// system says about it.
    ///
    /// A user can ask for the same slow file again and again. So these calls
    /// have places of their own, and no import waits for them.
    pub fn properties(&self, files: &[PathBuf], stop: &Stop) -> Result<Vec<Result<Vec<Property>>>> {
        let _place = enter(&self.properties_gate, 1, stop)?;
        let end = self.short_end().min(Instant::now() + PROPERTIES_TIME);
        let read = |file: &PathBuf| {
            let folder = self.folder()?;
            match self.work(file, folder.path(), Task::Properties, 1, end, stop)? {
                Answer::Properties(properties) => Ok(properties),
                _ => Err(unexpected()),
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
        self._languages = Some(folder);
        Ok(())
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

    fn end(&self) -> Instant {
        Instant::now() + self.limits.time
    }

    fn short_end(&self) -> Instant {
        Instant::now() + self.limits.short_time
    }

    fn folder(&self) -> Result<PrivateFolder> {
        Ok(PrivateFolder::create(&self.limits.folder)?)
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
        let arguments = arguments.into_iter().chain([file.into()]).collect();
        let program = &self.programs.file;
        let ended = self.run("file", program, arguments, folder, end, 1, stop)?;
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
        let mut request = Request {
            programs: self.programs.clone(),
            bounds: Bounds {
                file: task.largest_file().min(self.limits.file),
                ..self.bounds()
            },
            seconds: seconds_until(end),
            input,
            is_second_try: false,
            task,
        };
        let attempt = |request: &Request| {
            request.write(folder)?;
            let arguments = [child::CHILD_PROCESS, DOCUMENT].map(Into::into).to_vec();
            let own = &self.programs.own;
            let ended = self.run(DEPAPER, own, arguments, folder, end, threads, stop)?;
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

    #[expect(clippy::too_many_arguments, reason = "each caller has other values")]
    fn run(
        &self,
        name: &str,
        program: &Path,
        arguments: Vec<std::ffi::OsString>,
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
            folder,
            bounds: self.bounds(),
            end,
            threads,
            leads_group: true,
        };
        child::run(call, stop)
    }

    fn bounds(&self) -> Bounds {
        Bounds {
            memory: self.limits.memory,
            file: self.limits.file,
        }
    }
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

fn enter<'a>(gate: &'a Gate, count: usize, stop: &Stop) -> Result<Places<'a>> {
    gate.enter(count, stop).map_err(|_| Error::Canceled)
}

fn seconds_until(end: Instant) -> f64 {
    end.saturating_duration_since(Instant::now()).as_secs_f64()
}

/// Tells whether the child process of Depaper did not come to its end, and not
/// a program that it started.
fn is_end_of_depaper(error: &Error) -> bool {
    use InstallationError::{OutOfMemory, Stopped};
    let Error::Installation(OutOfMemory { program, .. } | Stopped { program, .. }) = error else {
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

/// An unreadable file is not a damaged one.
pub(crate) fn cannot_read(error: &std::io::Error) -> Error {
    Error::no_access(DEPAPER, error)
}
