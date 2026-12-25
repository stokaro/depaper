//! The languages that `PAPERLESS_OCR_LANGUAGES` adds to those of the image.
//!
//! Their data stays in the data folder, so the next container has it without a
//! network. `languages.txt` has the checksum of each file, and
//! `tools/language-data.sh` writes that list.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, bail, ensure};
use depaper_config::Settings;
use sha2::{Digest, Sha256};

const LIST: &str = include_str!("languages.txt");
const SOURCE: &str = "https://github.com/tesseract-ocr/tessdata_fast/raw/4.1.0";

/// Where Tesseract in the image has its data.
pub const OF_IMAGE: &str = "/usr/share/tesseract-ocr/5/tessdata";

struct Language {
    /// The name in the setting, for example `chi-tra`.
    name: &'static str,
    /// The code of Tesseract, for example `chi_tra`.
    code: &'static str,
    size: u64,
    checksum: &'static str,
}

fn all() -> impl Iterator<Item = Language> {
    LIST.lines().map(|line| {
        let mut fields = line.split(' ');
        let mut next = || fields.next().expect("each line has four fields");
        Language {
            name: next(),
            code: next(),
            size: next().parse().expect("the third field is a number"),
            checksum: next(),
        }
    })
}

/// What the setting asks for.
struct Wanted<'a> {
    known: Vec<Language>,
    unknown: Vec<&'a str>,
}

impl<'a> Wanted<'a> {
    /// The names are separated by spaces. The code of Tesseract is accepted too,
    /// because it is what PAPERLESS_OCR_LANGUAGE has.
    fn read(setting: &'a str) -> Self {
        let mut wanted = Self {
            known: Vec::new(),
            unknown: Vec::new(),
        };
        for name in setting.split_whitespace() {
            match all().find(|language| language.name == name || language.code == name) {
                Some(language) => wanted.known.push(language),
                None => wanted.unknown.push(name),
            }
        }
        wanted
    }
}

/// The folder for the data of added languages.
pub fn folder(settings: &Settings) -> PathBuf {
    settings.directories.data.join("tessdata")
}

/// Whether the start of the container will add the language with this code.
pub fn comes_later(settings: &Settings, code: &str) -> bool {
    let wanted = Wanted::read(&settings.ocr.added_languages);
    wanted.known.iter().any(|language| language.code == code)
}

/// How somebody can add a language to the container.
pub fn advice(codes: &[String]) -> String {
    let names: Option<Vec<_>> = codes
        .iter()
        .map(|code| all().find(|language| language.code == code))
        .map(|language| Some(language?.name))
        .collect();
    match names {
        Some(names) => format!(
            "add {} to PAPERLESS_OCR_LANGUAGES, and the start of the container gets the data",
            names.join(" ")
        ),
        None => format!("mount the files with the data into {OF_IMAGE}"),
    }
}

/// Gets the data of all languages of the setting that are not there yet. It is
/// an error if one of them cannot be had. A wrong name is none.
pub fn install(settings: &Settings) -> anyhow::Result<()> {
    let wanted = Wanted::read(&settings.ocr.added_languages);
    if !wanted.unknown.is_empty() {
        tracing::warn!(
            "PAPERLESS_OCR_LANGUAGES has names that are no languages of Tesseract, and they are \
             not used: {}",
            wanted.unknown.join(", ")
        );
    }
    let folder = folder(settings);
    remove_old_parts(&folder);
    for language in wanted.known {
        let file = file_name(language.code);
        if Path::new(OF_IMAGE).join(&file).exists() {
            continue;
        }
        match checksum(&folder.join(&file)) {
            Ok(found) if found == language.checksum => continue,
            Ok(_) => tracing::warn!("{:?} is damaged, so it is replaced", folder.join(&file)),
            Err(_) => {}
        }
        tracing::info!(
            "getting the data of Tesseract for the language {}, {:.1} MB",
            language.name,
            language.size as f64 / 1e6
        );
        let address = format!("{SOURCE}/{file}");
        get(&language, &address, &folder.join(&file), &TRIES).with_context(|| {
            format!(
                "cannot get the language {} of PAPERLESS_OCR_LANGUAGES. Start the container again \
                 when the network works, or take the language out of the setting",
                language.name
            )
        })?;
    }
    Ok(())
}

fn file_name(code: &str) -> String {
    format!("{code}.traineddata")
}

/// The start of the name of a file that is not complete.
const PART: &str = ".part-";

/// If the container stops during a download, a part stays. A young one can belong
/// to another container that starts at the same time.
fn remove_old_parts(folder: &Path) {
    const OLD: Duration = Duration::from_secs(24 * 60 * 60);
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let is_part = entry.file_name().to_string_lossy().starts_with(PART);
        let changed = entry.metadata().and_then(|file| file.modified());
        let age = changed.ok().and_then(|time| time.elapsed().ok());
        if is_part
            && age > Some(OLD)
            && let Err(error) = fs::remove_file(entry.path())
        {
            tracing::warn!("cannot remove {:?}: {error}", entry.path());
        }
    }
}

/// How a download goes on after a failure.
struct Tries {
    /// What curl may use, in its own words.
    protocols: &'static str,
    /// Each pause is twice as long as the one before, up to half a minute.
    first_pause: Duration,
    /// Counted from the first failure.
    limit: Duration,
}

/// GitHub sometimes answers with 503 for a minute. The health check of the image
/// waits for ten minutes.
const TRIES: Tries = Tries {
    protocols: "=https",
    first_pause: Duration::from_secs(1),
    limit: Duration::from_secs(120),
};

/// Downloads to another name first, so a file with the right name is complete.
fn get(language: &Language, address: &str, file: &Path, tries: &Tries) -> anyhow::Result<()> {
    let folder = file.parent().context("the file has no folder")?;
    let failed = || format!("cannot write to {folder:?}");
    fs::create_dir_all(folder).with_context(failed)?;
    let part = tempfile::Builder::new()
        .prefix(PART)
        .tempfile_in(folder)
        .with_context(failed)?;
    let mut pause = tries.first_pause;
    let mut first_failure = None;
    while let Err(reason) = download(language, address, part.path(), tries)? {
        let first_failure = first_failure.get_or_insert_with(Instant::now);
        if first_failure.elapsed() >= tries.limit {
            bail!("{reason}");
        }
        tracing::warn!(
            "cannot get the language {} yet, the next try is in {} s: {reason}",
            language.name,
            pause.as_secs()
        );
        thread::sleep(pause);
        pause = (2 * pause).min(Duration::from_secs(30));
    }
    ensure!(
        checksum(part.path())? == language.checksum,
        "the file from {address} is not the expected one, its checksum is wrong"
    );
    part.as_file().sync_all().with_context(failed)?;
    part.persist(file).with_context(failed)?;
    // Other programs of the user may use it too.
    let _ = make_readable(file);
    Ok(())
}

/// Tries it once. The inner error is the reason that curl gives.
fn download(
    language: &Language,
    address: &str,
    file: &Path,
    tries: &Tries,
) -> anyhow::Result<Result<(), String>> {
    let output = Command::new("curl")
        .args(["--fail", "--silent", "--show-error", "--location"])
        .args(["--proto", tries.protocols, "--connect-timeout", "20"])
        .args(["--max-time", "900"])
        .args(["--max-filesize", &language.size.to_string()])
        .arg("--output")
        .arg(file)
        .arg(address)
        .stdin(Stdio::null())
        .output()
        .context("cannot start curl")?;
    let messages = String::from_utf8_lossy(&output.stderr);
    let is_there = output.status.success();
    Ok(is_there
        .then_some(())
        .ok_or_else(|| reason(&messages).into()))
}

/// curl can write advice after the reason.
fn reason(messages: &str) -> &str {
    let mut lines = messages.lines().rev();
    let last = lines.clone().next();
    let reason = lines.find(|line| line.starts_with("curl: ("));
    reason.or(last).unwrap_or("curl gives no reason")
}

fn make_readable(file: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(file, fs::Permissions::from_mode(0o644))
}

fn checksum(file: &Path) -> io::Result<String> {
    // The largest one has 89 MB.
    let mut file = File::open(file)?;
    let mut hash = Sha256::new();
    let mut part = vec![0; 1 << 16];
    loop {
        match file.read(&mut part)? {
            0 => break,
            count => hash.update(&part[..count]),
        }
    }
    let bytes = hash.finalize();
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::SystemTime;

    use super::*;

    #[test]
    fn the_names_are_those_that_users_know() {
        let wanted = Wanted::read(" ces chi-tra  nonsense script-latn chi_sim ");
        let codes: Vec<_> = wanted.known.iter().map(|one| one.code).collect();
        assert_eq!(codes, ["ces", "chi_tra", "script/Latin", "chi_sim"]);
        assert_eq!(wanted.unknown, ["nonsense"]);
    }

    #[test]
    fn the_list_is_complete() {
        for language in all() {
            assert!(language.size > 100_000, "{}", language.name);
            assert_eq!(language.checksum.len(), 64, "{}", language.name);
            assert!(!language.name.contains(['_', '/']), "{}", language.name);
        }
        for in_image in ["deu", "eng", "fra", "ita", "osd", "spa"] {
            assert!(all().any(|language| language.code == in_image));
        }
    }

    #[test]
    fn only_old_parts_are_removed() {
        let folder = tempfile::tempdir().unwrap();
        let make = |name: &str, hours: u64| {
            let file = File::create(folder.path().join(name)).unwrap();
            let changed = SystemTime::now() - Duration::from_secs(hours * 60 * 60);
            file.set_modified(changed).unwrap();
        };
        make(".part-old", 25);
        make(".part-young", 1);
        make("pol.traineddata", 25);
        remove_old_parts(folder.path());
        let mut left: Vec<_> = fs::read_dir(folder.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        left.sort();
        assert_eq!(left, [".part-young", "pol.traineddata"]);
        remove_old_parts(&folder.path().join("missing"));
    }

    const CONTENT: &str = "data of a language";

    /// A server that answers with 503 for some time, and its number of answers.
    fn server(failures: usize) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/file", listener.local_addr().unwrap());
        let answers = Arc::new(AtomicUsize::new(0));
        let count = answers.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let request = BufReader::new(&stream).lines().map(Result::unwrap);
                assert!(request.take_while(|line| !line.is_empty()).count() > 1);
                let state = match count.fetch_add(1, Ordering::SeqCst) {
                    before if before < failures => "503 Service Unavailable",
                    _ => "200 OK",
                };
                let length = CONTENT.len();
                write!(
                    stream,
                    "HTTP/1.1 {state}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{CONTENT}"
                )
                .unwrap();
            }
        });
        (address, answers)
    }

    fn get_from(address: &str, file: &Path, limit: Duration) -> anyhow::Result<()> {
        let language = Language {
            name: "test",
            code: "test",
            size: CONTENT.len() as u64,
            checksum: "e3b062acd819165f61484c9fc0a1091b1007b8213384b76af95e29d00c6f1e87",
        };
        let tries = Tries {
            protocols: "=http",
            first_pause: Duration::from_millis(5),
            limit,
        };
        get(&language, address, file, &tries)
    }

    #[test]
    fn a_short_failure_of_the_network_stops_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("test.traineddata");
        let (address, answers) = server(5);
        get_from(&address, &file, Duration::from_secs(60)).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), CONTENT);
        assert_eq!(answers.load(Ordering::SeqCst), 6);
    }

    #[test]
    fn a_long_failure_ends_with_its_reason() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("test.traineddata");
        let (address, answers) = server(usize::MAX);
        let error = get_from(&address, &file, Duration::from_millis(50)).unwrap_err();
        assert!(error.to_string().contains("503"), "{error}");
        assert!(answers.load(Ordering::SeqCst) > 1);
        // Also no part of it.
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
    }

    #[test]
    fn the_reason_of_curl_is_not_its_advice() {
        let messages = "curl: (6) first try\ncurl: (60) SSL certificate problem\n\
                        More details here: https://curl.se\n\nhow to fix it\n";
        assert_eq!(reason(messages), "curl: (60) SSL certificate problem");
        assert_eq!(reason("other\n"), "other");
        assert_eq!(reason(""), "curl gives no reason");
    }

    #[test]
    fn a_missing_language_has_advice() {
        let advice = |code: &str| advice(&[code.to_owned()]);
        assert!(advice("chi_tra").contains("add chi-tra to PAPERLESS_OCR_LANGUAGES"));
        assert!(advice("my_own").contains("mount"));
    }
}
