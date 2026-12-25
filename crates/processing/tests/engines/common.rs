//! The documents, the calls, and programs that look at the results. Poppler
//! and veraPDF are independent of the engines of Depaper.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, LazyLock, Mutex};

use depaper_processing::{
    ArchiveFiles, Languages, Limits, Output, PageReport, Processed, Processing, Programs, Result,
    Settings, Source, Stop,
};
use depaper_test_documents::{Document, Language, Word};

pub static PROCESSING: LazyLock<Processing> = LazyLock::new(|| processing(|_, _| {}));

/// An own entrance with other programs or limits.
pub fn processing(change: impl FnOnce(&mut Programs, &mut Limits)) -> Processing {
    let mut programs = Programs {
        own: env!("CARGO_BIN_EXE_depaper-processing").into(),
        pdfium: pdfium(),
        ..Programs::find()
    };
    let mut limits = Limits {
        at_once: std::thread::available_parallelism().map_or(1, usize::from),
        ..Limits::default()
    };
    change(&mut programs, &mut limits);
    Processing::new(programs, limits)
}

/// The library that `DEPAPER_PDFIUM` names, or the one of `cargo xtask`.
pub fn pdfium() -> PathBuf {
    let name = format!("libpdfium{}", std::env::consts::DLL_SUFFIX);
    let own = std::env::var_os("DEPAPER_PDFIUM");
    own.map_or_else(|| installed("pdfium").join(name), PathBuf::from)
}

/// Where `cargo xtask check --engines` installs a tool.
pub fn installed(tool: &str) -> PathBuf {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    workspace.join("target").join(tool)
}

/// A place for files of one test. Cargo empties it only with `target`, so old
/// files are removed first.
pub fn folder(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

pub struct Sample {
    pub file: PathBuf,
    pub facts: Document,
}

/// One of the shared documents, written to a file once.
pub fn sample(name: &'static str) -> Arc<Sample> {
    static FOLDER: LazyLock<PathBuf> = LazyLock::new(|| folder("documents"));
    static SAMPLES: LazyLock<Mutex<HashMap<&str, Arc<Sample>>>> = LazyLock::new(Mutex::default);
    let mut samples = SAMPLES.lock().unwrap();
    let make = || {
        let facts = depaper_test_documents::create(name).expect(name);
        let file = FOLDER.join(name);
        std::fs::write(&file, &facts.content).unwrap();
        Arc::new(Sample { file, facts })
    };
    samples.entry(name).or_insert_with(make).clone()
}

/// The type that the program `file` gives.
pub fn type_of_file(file: &Path) -> String {
    let arguments = ["--brief", "--mime-type", file.to_str().unwrap()];
    let answer = String::from_utf8(run("file", &arguments)).unwrap();
    answer.trim().to_owned()
}

pub fn source(name: &str) -> Source {
    if name.ends_with(".pdf") {
        Source::Pdf
    } else {
        Source::Picture
    }
}

pub fn settings(change: impl FnOnce(&mut Settings)) -> Settings {
    let mut settings = Settings {
        pages_at_once: 2,
        ..Settings::default()
    };
    change(&mut settings);
    settings
}

/// The languages of the document are set, if `change` does not set others.
pub fn try_process(name: &'static str, change: impl FnOnce(&mut Settings)) -> Result<Processed> {
    let sample = sample(name);
    let settings = settings(|settings| {
        let pages = sample.facts.pages.iter();
        let mut codes: Vec<_> = pages.filter_map(|page| page.language.map(code)).collect();
        codes.dedup();
        if !codes.is_empty() {
            settings.languages = Languages::parse(&codes.join("+")).unwrap();
        }
        change(settings);
    });
    PROCESSING.process(&sample.file, source(name), &settings, &Stop::default())
}

fn code(language: Language) -> &'static str {
    match language {
        Language::Ara => "ara",
        Language::ChiSim => "chi_sim",
        Language::Deu => "deu",
        Language::Fra => "fra",
        Language::Heb => "heb",
        Language::Jpn => "jpn",
        // The other ones are not installed for the tests.
        _ => "eng",
    }
}

pub fn process(name: &'static str, change: impl FnOnce(&mut Settings)) -> Processed {
    try_process(name, change).unwrap_or_else(|error| panic!("{name}: {error}"))
}

pub fn always(settings: &mut Settings) {
    settings.archive_files = ArchiveFiles::Always;
}

pub fn words(facts: &Document) -> Vec<&str> {
    let pages = facts.pages.iter();
    pages.flat_map(|page| texts(&page.words)).collect()
}

pub fn texts(words: &[Word]) -> Vec<&str> {
    words.iter().map(|word| word.text.as_str()).collect()
}

/// The part of the wanted words that the text has. Each word counts as often
/// as it is there.
pub fn found<'a>(wanted: impl IntoIterator<Item = &'a str>, text: &str) -> f64 {
    let mut there: HashMap<String, usize> = HashMap::new();
    for word in text.split_whitespace() {
        *there.entry(plain_letters(word)).or_default() += 1;
    }
    let (mut count, mut all) = (0, 0);
    for word in wanted {
        all += 1;
        if let Some(left) = there
            .get_mut(&plain_letters(word))
            .filter(|left| **left > 0)
        {
            *left -= 1;
            count += 1;
        }
    }
    f64::from(count) / f64::from(all.max(1))
}

/// Some fonts have one letter for two, and the facts have two.
fn plain_letters(word: &str) -> String {
    let word = word.replace('\u{fb00}', "ff").replace('\u{fb01}', "fi");
    word.replace('\u{fb02}', "fl").replace('\u{fb03}', "ffi")
}

/// What poppler sees in a PDF.
pub struct Seen {
    pub pages: Vec<SeenPage>,
    /// In the order for reading.
    pub text: String,
}

pub struct SeenPage {
    pub width: f64,
    pub height: f64,
    /// Letters from right to left stand here as they are drawn.
    pub words: Vec<Word>,
}

pub fn run(program: &str, arguments: &[&str]) -> Vec<u8> {
    let output = Command::new(program).args(arguments).output();
    let output = output.unwrap_or_else(|error| panic!("{program}: {error}"));
    let messages = String::from_utf8_lossy(&output.stderr);
    // The arguments can contain a password.
    assert!(output.status.success(), "{program}: {messages}");
    output.stdout
}

/// Reads a PDF with `pdftotext`. The places are upright and in points.
pub fn see(file: &Path) -> Seen {
    let file = file.to_str().unwrap();
    let read = |program, arguments: &[&str]| String::from_utf8(run(program, arguments)).unwrap();
    let number = |line: &str, name: &str| -> f32 {
        let (_, rest) = line.split_once(&format!("{name}=\"")).expect(name);
        rest.split('"').next().unwrap().parse().unwrap()
    };
    let mut pages = Vec::new();
    for line in read("pdfinfo", &["-l", "-1", file]).lines() {
        let words: Vec<_> = line.split_whitespace().collect();
        match words[..] {
            ["Page", _, "size:", width, "x", height, ..] => pages.push(SeenPage {
                width: width.parse().unwrap(),
                height: height.parse().unwrap(),
                words: Vec::new(),
            }),
            ["Page", _, "rot:", "90" | "270"] => {
                let page = pages.last_mut().unwrap();
                std::mem::swap(&mut page.width, &mut page.height);
            }
            _ => {}
        }
    }
    let mut page = 0;
    for line in read("pdftotext", &["-bbox", file, "-"])
        .lines()
        .map(str::trim)
    {
        if line.starts_with("<page ") {
            page += 1;
        } else if line.starts_with("<word ") {
            let (_, text) = line.split_once('>').unwrap();
            let text = text.strip_suffix("</word>").unwrap();
            let text = text.replace("&lt;", "<").replace("&gt;", ">");
            pages[page - 1].words.push(Word {
                text: text.replace("&quot;", "\"").replace("&amp;", "&"),
                left: number(line, "xMin"),
                top: number(line, "yMin"),
                right: number(line, "xMax"),
                bottom: number(line, "yMax"),
            });
        }
    }
    // The signs around a text from right to left are not a part of it.
    let is_sign = |letter: char| matches!(letter, '\u{202a}'..='\u{202e}');
    let text = read("pdftotext", &[file, "-"]).replace(is_sign, "");
    Seen { pages, text }
}

/// A page in shades of gray, or with three bytes for each pixel.
pub struct Drawn {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

/// Draws the visible part of all pages with poppler. A file that poppler cannot
/// read has none.
pub fn draw(file: &Path, dpi: u32, is_gray: bool) -> Vec<Drawn> {
    let output = tempfile::tempdir().unwrap();
    let mut command = Command::new("pdftoppm");
    command
        .args(["-cropbox", "-r", &dpi.to_string()])
        .args(is_gray.then_some("-gray"));
    let ended = command.arg(file).arg(output.path().join("page")).output();
    ended.expect("pdftoppm starts");
    let mut files: Vec<_> = std::fs::read_dir(output.path()).unwrap().collect();
    files.sort_by_key(|file| file.as_ref().unwrap().path());
    let read = |file: std::io::Result<std::fs::DirEntry>| {
        let data = std::fs::read(file.unwrap().path()).unwrap();
        let mut parts = data.splitn(4, |byte| *byte == b'\n').skip(1);
        let size = std::str::from_utf8(parts.next().unwrap())
            .unwrap()
            .to_owned();
        let (width, height) = size.split_once(' ').unwrap();
        Drawn {
            width: width.parse().unwrap(),
            height: height.parse().unwrap(),
            pixels: parts.nth(1).unwrap().to_vec(),
        }
    };
    files.into_iter().map(read).collect()
}

/// Draws the pages of both files with poppler and says which ones differ.
/// Poppler ignores the size of a unit, so a page with one is left out.
pub fn differences(original: &Path, archive: &Path, pages: &[PageReport]) -> Vec<String> {
    let before = draw(original, 36, true);
    let after = draw(archive, 36, true);
    let mut differences = Vec::new();
    if before.len() != after.len() && !before.is_empty() {
        differences.push(format!("{} pages and {}", before.len(), after.len()));
    }
    for ((before, after), page) in before.iter().zip(&after).zip(pages) {
        let number = page.number;
        let reason = page.picture.as_deref();
        if reason.is_some_and(|reason| reason.contains("UserUnit")) {
            continue;
        }
        let sizes = [(before.width, before.height), (after.width, after.height)];
        if sizes[0] != sizes[1] {
            differences.push(format!("page {number} has the sizes {sizes:?}"));
            continue;
        }
        let pairs = before.pixels.iter().zip(&after.pixels);
        let count = pairs
            .filter(|(before, after)| before.abs_diff(**after) > 90)
            .count();
        let most = if reason.is_some() {
            before.pixels.len() / 100
        } else {
            5
        };
        if count > most {
            differences.push(format!(
                "page {number} differs in {count} points ({reason:?})"
            ));
        }
    }
    differences
}

/// Asks veraPDF. One call for many files, because its start takes a second.
pub fn assert_valid(output: Output, files: &[PathBuf]) {
    let jar = std::env::var_os("DEPAPER_VERAPDF").map(PathBuf::from);
    let jar = jar.unwrap_or_else(|| installed("verapdf").join("verapdf.jar"));
    let flavor = match output {
        Output::PdfA1 => "1b",
        Output::PdfA2 => "2b",
        Output::PdfA3 => "3b",
        Output::Pdf => panic!("a normal PDF cannot be valid PDF/A"),
    };
    let answer = Command::new("java")
        // A call is short, so the slow compiler of Java takes more time than it saves.
        .args(["-XX:TieredStopAtLevel=1", "-XX:+UseSerialGC", "-cp"])
        .arg(jar)
        .arg("org.verapdf.apps.GreenfieldCliWrapper")
        .args(["--flavour", flavor, "--format", "text"])
        .args(files)
        .output()
        .expect("java starts");
    let answer = String::from_utf8_lossy(&answer.stdout).into_owned();
    let (valid, others): (Vec<_>, Vec<_>) =
        answer.lines().partition(|line| line.starts_with("PASS "));
    assert_eq!(valid.len(), files.len(), "PDF/A-{flavor}: {others:#?}");
}

/// Checks one archive file.
pub fn assert_archive(processed: &Processed, output: Output) -> PathBuf {
    let archive = processed
        .archive
        .as_ref()
        .expect("there is an archive file");
    let archive = archive.to_path_buf();
    if output != Output::Pdf {
        assert_valid(output, std::slice::from_ref(&archive));
    }
    archive
}

pub fn assert_near(value: f64, wanted: f64, tolerance: f64) {
    assert!(
        (value - wanted).abs() <= tolerance,
        "{value} instead of {wanted}"
    );
}
