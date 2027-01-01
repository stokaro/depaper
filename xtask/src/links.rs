//! Asks other sites whether the pages behind the links of the documentation still exist.
//! A weekly job runs this, and no pull request, because a foreign server can be away at any
//! time. `tests/documentation.rs` checks the links inside of the repository.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use pulldown_cmark::{Event, Options, Parser, Tag};

use super::Result;

/// The links that the check leaves out, each with its reason.
const ACCEPTED: &str = "xtask/accepted-links.txt";

/// Folders with pages of the documentation. Of the folders in the second list, only the files
/// directly in them count: the others belong to installed packages and builds.
const FOLDERS: [&str; 6] = [
    "docs",
    "crates",
    "install",
    "screenshots",
    "trials",
    "xtask",
];
const TOP: [&str; 2] = ["", "web"];

/// How often a link is tried, and how long the check waits before it tries all failed ones
/// again. Most failures are gone by then.
struct Patience {
    rounds: u32,
    pause: Duration,
    /// Between two requests, so that no site takes the check for an attack.
    between: Duration,
}

const PATIENCE: Patience = Patience {
    rounds: 3,
    pause: Duration::from_mins(3),
    between: Duration::from_millis(700),
};

pub(super) fn check(root: &Path) -> Result<()> {
    let report = ask_all(root, &PATIENCE)?;
    println!("{}", report.text());
    if report.broken.is_empty() && report.unused.is_empty() {
        return Ok(());
    }
    Err(format!("repair these links, or write a line with the reason into {ACCEPTED}").into())
}

/// Each external address, with the places that link to it.
type Links = BTreeMap<String, BTreeSet<String>>;

struct Report {
    checked: usize,
    left_out: usize,
    /// The address, what came instead of the page, and the places.
    broken: Vec<(String, String, String)>,
    /// Sites that only said that they got too many requests. They treat the computers of CI
    /// like that, and it says nothing about the page.
    busy: Vec<String>,
    /// Exceptions that fit no link anymore.
    unused: Vec<String>,
}

impl Report {
    fn text(&self) -> String {
        let Self {
            checked, left_out, ..
        } = self;
        let mut text = format!(
            "## External links\n\n{checked} checked, {} broken, {left_out} left out by {ACCEPTED}.\n",
            self.broken.len()
        );
        if !self.broken.is_empty() {
            text += "\n| Address | Answer | Places |\n| --- | --- | --- |\n";
        }
        for (address, answer, places) in &self.broken {
            text += &format!("| {address} | {answer} | {places} |\n");
        }
        for address in &self.busy {
            text += &format!("\n{address} gets too many requests, so nobody knows about it.\n");
        }
        for address in &self.unused {
            text += &format!("\nNo page links to the exception {address} anymore.\n");
        }
        text
    }
}

fn ask_all(root: &Path, patience: &Patience) -> Result<Report> {
    let links = links(root)?;
    let accepted = accepted(&fs::read_to_string(root.join(ACCEPTED))?)?;
    let is_accepted = |address: &String| accepted.iter().any(|start| address.starts_with(start));
    let unused = accepted.iter().filter(|start| {
        let start: &str = start;
        !links.keys().any(|address| address.starts_with(start))
    });
    let unused = unused.cloned().collect();
    let mut waiting: Vec<_> = links.keys().filter(|one| !is_accepted(one)).collect();
    let checked = waiting.len();
    let mut answers = BTreeMap::new();
    for round in 0..patience.rounds {
        if round > 0 && !waiting.is_empty() {
            std::thread::sleep(patience.pause);
        }
        let mut failed = Vec::new();
        for address in waiting {
            if let Err(answer) = ask(address)? {
                answers.insert(address, answer);
                failed.push(address);
            }
            std::thread::sleep(patience.between);
        }
        waiting = failed;
    }
    let (busy, broken): (Vec<_>, Vec<_>) = waiting
        .into_iter()
        .partition(|address| answers[*address] == TOO_MANY);
    let broken = broken.into_iter().map(|address| {
        let places: Vec<_> = links[address].iter().map(String::as_str).collect();
        (address.clone(), answers[address].clone(), places.join(", "))
    });
    Ok(Report {
        checked,
        left_out: links.len() - checked,
        broken: broken.collect(),
        busy: busy.into_iter().cloned().collect(),
        unused,
    })
}

/// The answer of a site that limits the requests of one address.
const TOO_MANY: &str = "HTTP 429";

/// The inner error says what came instead of the page.
fn ask(address: &str) -> Result<std::result::Result<(), String>> {
    let output = Command::new("curl")
        .args(["--silent", "--show-error", "--location", "--max-time", "40"])
        .args([
            "--user-agent",
            "depaper-link-check",
            "--output",
            "/dev/null",
        ])
        // Some sites have no answer for a program that takes everything.
        .args(["--header", "Accept: text/html,*/*;q=0.8"])
        .args(["--write-out", "%{http_code}", "--", address])
        .output()
        .map_err(|error| format!("curl does not start: {error}"))?;
    let status = String::from_utf8_lossy(&output.stdout).into_owned();
    if output.status.success() && status.starts_with('2') {
        return Ok(Ok(()));
    }
    let error = String::from_utf8_lossy(&output.stderr);
    Ok(Err(match error.trim() {
        "" => format!("HTTP {status}"),
        error => error.replace(['|', '\n'], " "),
    }))
}

/// One line has the beginning of an address and the reason.
fn accepted(text: &str) -> Result<Vec<String>> {
    let lines = text.lines().map(str::trim);
    let lines = lines.filter(|line| !line.is_empty() && !line.starts_with('#'));
    let accepted = lines.map(|line| match line.split_once(' ') {
        Some((address, reason)) if is_external(address) && !reason.trim().is_empty() => {
            Ok(address.to_owned())
        }
        _ => Err(format!("{ACCEPTED}: write an address and a reason: {line}").into()),
    });
    accepted.collect()
}

fn is_external(address: &str) -> bool {
    address.starts_with("https://") || address.starts_with("http://")
}

fn links(root: &Path) -> Result<Links> {
    let mut pages = Vec::new();
    for folder in TOP {
        collect(&root.join(folder), false, &mut pages)?;
    }
    for folder in FOLDERS {
        collect(&root.join(folder), true, &mut pages)?;
    }
    let mut links = Links::new();
    for page in pages {
        let text = fs::read_to_string(&page)?;
        let name = page.strip_prefix(root)?.display();
        let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
        for (event, range) in Parser::new_ext(&text, options).into_offset_iter() {
            let Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) = event
            else {
                continue;
            };
            // The fragment never reaches the server.
            let address = dest_url.split('#').next().unwrap_or_default();
            if is_external(address) {
                let line = 1 + text[..range.start].matches('\n').count();
                let places = links.entry(address.to_owned()).or_default();
                places.insert(format!("{name}:{line}"));
            }
        }
    }
    Ok(links)
}

fn collect(folder: &Path, with_subfolders: bool, pages: &mut Vec<PathBuf>) -> Result<()> {
    if !folder.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let (kind, path) = (entry.file_type()?, entry.path());
        if kind.is_dir() && with_subfolders {
            collect(&path, true, pages)?;
        } else if kind.is_file() && path.extension().is_some_and(|extension| extension == "md") {
            pages.push(path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    use super::*;

    /// Answers each path with its status. `/second` works only at the second request.
    fn site() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let mut seen = BTreeSet::new();
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let request = lines.next().unwrap().unwrap();
                let path = request.split(' ').nth(1).unwrap().to_owned();
                while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
                let status = match path.as_str() {
                    "/page" => "200 OK",
                    "/second" if !seen.insert(path.clone()) => "200 OK",
                    "/second" => "503 Service Unavailable",
                    "/busy" => "429 Too Many Requests",
                    _ => "404 Not Found",
                };
                let answer = format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\n\r\n");
                stream.write_all(answer.as_bytes()).unwrap();
            }
        });
        address
    }

    #[test]
    fn only_a_page_that_stays_away_is_broken() {
        let site = site();
        let folder = std::env::temp_dir().join(format!("depaper-links-{}", std::process::id()));
        for name in ["docs/deep", "web/node_modules", "xtask"] {
            fs::create_dir_all(folder.join(name)).unwrap();
        }
        let write = |name: &str, text: &str| fs::write(folder.join(name), text).unwrap();
        write(
            "docs/deep/page.md",
            &format!("[a]({site}/page#part) [b]({site}/second)\n\n`[c]({site}/code)` [d](e.md)"),
        );
        write(
            "README.md",
            &format!("<{site}/gone> <{site}/busy>\n\n[x]({site}/private/1)"),
        );
        write("web/node_modules/other.md", &format!("[c]({site}/other)"));
        write(
            ACCEPTED,
            &format!("# Why\n\n{site}/private/ needs an account\n{site}/old was there once\n"),
        );
        let patience = Patience {
            rounds: 2,
            pause: Duration::ZERO,
            between: Duration::ZERO,
        };
        let report = ask_all(&folder, &patience).unwrap();
        fs::remove_dir_all(folder).unwrap();
        let gone = (
            format!("{site}/gone"),
            "HTTP 404".into(),
            "README.md:1".into(),
        );
        assert_eq!(report.broken, [gone]);
        // Nobody can say whether this page is there.
        assert_eq!(report.busy, [format!("{site}/busy")]);
        assert!(report.text().contains("/busy gets too many requests"));
        assert_eq!((report.checked, report.left_out), (4, 1));
        assert_eq!(report.unused, [format!("{site}/old")]);
        assert!(report.text().contains("4 checked, 1 broken, 1 left out"));
    }

    #[test]
    fn an_exception_needs_a_reason() {
        assert!(accepted("https://example.org/").is_err());
        assert!(accepted("example.org is away").is_err());
        assert_eq!(accepted("https://a.b/ why").unwrap(), ["https://a.b/"]);
    }
}
