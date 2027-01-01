//! What a release needs before CI builds it. A person records two checks in the tagged
//! tree, and writes the notes for administrators.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use pulldown_cmark::{Event, Options, Parser, Tag};
use time::macros::format_description;
use time::{Date, OffsetDateTime};

use super::Result;

const SCREEN_READER: &str = "docs/accessibility.md";
const COPIES: &str = "docs/copy-check.md";
const NOTES: &str = "docs/releases";

/// The headings that the notes of a release must have, each with a text.
const HEADINGS: [&str; 3] = ["What changed", "What to do", "Known problems"];

/// Checks everything and names all that is missing. A tag such as `v0.1.0-test.1` is only
/// for a trial of the release itself. It needs no person, and it never becomes a release
/// that somebody sees.
pub(super) fn ready(root: &Path, tag: &str) -> Result<()> {
    let version = env!("CARGO_PKG_VERSION");
    if tag.strip_prefix('v') != Some(version) {
        return Err(format!("expected the workspace tag v{version}, got {tag}").into());
    }
    if is_trial(tag) {
        println!("{tag} is for a trial. Nobody has to record a check for it.");
        return Ok(());
    }
    let today = OffsetDateTime::now_utc().date();
    let read = |path: &str| {
        let text = std::fs::read_to_string(root.join(path));
        text.map_err(|error| format!("{path}: {error}").into())
    };
    let notes = format!("{NOTES}/{tag}.md");
    let results = [
        read(SCREEN_READER)
            .and_then(|page| named(SCREEN_READER, check(&page, tag, version, today))),
        read(COPIES).and_then(|page| named(COPIES, no_copies(root, &page, tag, &notes, today))),
        read(&notes).and_then(|page| named(&notes, has_notes(&page, tag))),
    ];
    let missing: Vec<_> = results
        .into_iter()
        .filter_map(|result: Result<()>| result.err().map(|error| error.to_string()))
        .collect();
    match missing.is_empty() {
        true => {
            println!("{tag} has both checks and its notes.");
            Ok(())
        }
        false => Err(missing.join("\n").into()),
    }
}

/// The names of the image for a new version, from the most exact one to `latest`. `others`
/// are the versions that are published already. Who follows a series must never go back to
/// an older version, and gets no version with changes that break something. So a name
/// moves only to the newest version of its series, and there is no name `0`: while the
/// first number is zero, each new second number may break something.
pub(super) fn image_tags(tag: &str, others: &[&str]) -> Result<Vec<String>> {
    let full = tag.strip_prefix('v').ok_or("a version tag begins with v")?;
    if let Some((version, rest)) = full.split_once('-') {
        // A version before a release is only for people who ask for it.
        let is_plain = |sign: u8| sign.is_ascii_alphanumeric() || sign == b'.' || sign == b'-';
        return match numbers(version) {
            Some(_) if !rest.is_empty() && rest.bytes().all(is_plain) => Ok(vec![full.into()]),
            _ => Err(format!("{tag} is no version").into()),
        };
    }
    let own = numbers(full).ok_or_else(|| format!("{tag} is no version"))?;
    let others = others
        .iter()
        .filter_map(|other| numbers(other.strip_prefix('v')?));
    let others: Vec<_> = others.filter(|other| *other != own).collect();
    let is_newest = |series: &[u64]| {
        let mut others = others.iter().filter(|other| other.starts_with(series));
        others.all(|other| *other < own)
    };
    let [major, minor, _] = own;
    let mut tags = vec![full.to_owned()];
    if is_newest(&[major, minor]) {
        tags.push(format!("{major}.{minor}"));
    }
    if major > 0 && is_newest(&[major]) {
        tags.push(major.to_string());
    }
    if is_newest(&[]) {
        tags.push("latest".into());
    }
    Ok(tags)
}

/// Exactly three numbers, as semantic versioning writes them.
fn numbers(version: &str) -> Option<[u64; 3]> {
    let parts: Vec<_> = version
        .split('.')
        .map(|part| {
            part.parse()
                .ok()
                .filter(|number: &u64| number.to_string() == part)
        })
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// Whether the tag has the part `-test.` and a number behind the version.
fn is_trial(tag: &str) -> bool {
    let number = tag.split_once("-test.").map(|(_, number)| number);
    number.is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

fn named(path: &str, result: Result<()>) -> Result<()> {
    result.map_err(|error| format!("{path}: {error}").into())
}

/// The last check for copies must be about this tree. Between the checked commit and the
/// tag, only the records of the checks and the notes may change.
fn no_copies(root: &Path, page: &str, tag: &str, notes: &str, today: Date) -> Result<()> {
    let commit = checked_commit(page, tag, today)?;
    let output = Command::new("git")
        .current_dir(root)
        .args(["diff", "--name-only", &commit, "HEAD", "--"])
        .output()?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        return Err(format!("cannot compare with {commit}: {}", reason.trim()).into());
    }
    let changed = String::from_utf8(output.stdout)?;
    let records = BTreeSet::from([SCREEN_READER, COPIES, notes]);
    let others: Vec<_> = changed
        .lines()
        .filter(|file| !records.contains(file))
        .collect();
    match others[..] {
        [] => Ok(()),
        [first, ..] => Err(format!(
            "the check for {tag} was about {commit}, and {} other files have changed since then, \
             for example {first}",
            others.len()
        )
        .into()),
    }
}

/// Reads the last row for this version in the table at the end of the page.
fn checked_commit(page: &str, tag: &str, today: Date) -> Result<String> {
    let mut table = records(page, "## Results")?.lines();
    if table.next() != Some("| Date | Version | Commit | Compared with | Result |") {
        return Err("unexpected results table heading".into());
    }
    table.next();
    let mut last = None;
    for line in table {
        let row: Vec<_> = line.split('|').map(str::trim).collect();
        let ["", when, release, commit, reference, result, ""] = row.as_slice() else {
            return Err("expected five cells in each result".into());
        };
        if *release != tag {
            continue;
        }
        let date = Date::parse(when, format_description!("[year]-[month]-[day]"))?;
        if date > today || reference.is_empty() {
            return Err(format!("incomplete result for {tag}").into());
        }
        if commit.len() != 40 || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("the result for {tag} needs the whole name of the commit").into());
        }
        last = Some((commit.to_string(), *result));
    }
    match last {
        Some((commit, "No copies")) => Ok(commit),
        Some(_) => Err(format!("the last check for copies for {tag} found some").into()),
        None => Err(format!("no check for copies recorded for {tag}").into()),
    }
}

/// An administrator has to find the same three parts in each release.
fn has_notes(page: &str, tag: &str) -> Result<()> {
    if page.lines().next() != Some(&format!("# Depaper {tag}")) {
        return Err(format!("the first line must be \"# Depaper {tag}\"").into());
    }
    for heading in HEADINGS {
        let text = page.split("\n## ").skip(1).find_map(|part| {
            let (title, text) = part.split_once('\n')?;
            (title.trim() == heading).then_some(text)
        });
        if text.is_none_or(|text| text.trim().is_empty()) {
            return Err(format!("the part \"{heading}\" is missing or empty").into());
        }
    }
    Ok(())
}

// Only accept the results table at the end of the guide. Examples in comments,
// quoted text and code blocks do not count. A blank line between records would
// split the table and could hide the last result.
fn records<'a>(page: &'a str, title: &str) -> Result<&'a str> {
    let mut section = false;
    let mut depth = 0;
    for (event, range) in Parser::new_ext(page, Options::ENABLE_TABLES).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                if depth == 0 {
                    match tag {
                        Tag::Heading { .. } => section = page[range].trim() == title,
                        Tag::Table(_) if section => {
                            if !page[range.end..].trim().is_empty() {
                                return Err(
                                    "keep all results in one table at the end of the guide".into(),
                                );
                            }
                            return Ok(&page[range]);
                        }
                        _ => {}
                    }
                }
                depth += 1;
            }
            Event::End(_) => depth -= 1,
            _ => {}
        }
    }
    Err(format!("missing results table under {title:?}").into())
}

fn check(page: &str, tag: &str, version: &str, today: Date) -> Result<()> {
    if tag.strip_prefix('v') != Some(version) {
        return Err(format!("expected the workspace tag v{version}, got {tag}").into());
    }
    let mut table = records(page, "## Check by a person")?.lines();
    if table.next() != Some("| Date | Version | Person | Screen reader and browser | Result |") {
        return Err("unexpected results table heading".into());
    }
    table.next(); // The Markdown parser checked the separator.
    let mut last = None;
    for (index, line) in table.enumerate() {
        let row: Vec<_> = line.split('|').map(str::trim).collect();
        let ["", when, release, person, pair, result, ""] = row.as_slice() else {
            return Err(format!("expected five cells in result {}", index + 1).into());
        };
        // A decorated version could otherwise hide a failed retest.
        if !release.starts_with('v')
            || !release
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+'))
        {
            return Err(format!("use a plain tag in result {}", index + 1).into());
        }
        if *release != tag {
            continue;
        }
        let date = Date::parse(when, format_description!("[year]-[month]-[day]"))?;
        if date > today || last.is_some_and(|(previous, _)| date < previous) {
            return Err(format!("check the date and order of results for {tag}").into());
        }
        if !person.chars().any(char::is_alphabetic)
            || !person.chars().all(|c| {
                c.is_alphanumeric() || matches!(c, ' ' | '.' | '-' | '_' | '@' | '\'' | '’')
            })
            || matches!(
                person.to_ascii_lowercase().as_str(),
                "tbd" | "pending" | "n/a" | "unknown" | "none"
            )
            || !matches!(*pair, "NVDA with Firefox" | "VoiceOver with Safari")
            || !matches!(*result, "Passed" | "Failed")
        {
            return Err(format!("incomplete screen reader result for {tag}").into());
        }
        last = Some((date, *result));
    }
    match last {
        Some((_, "Passed")) => Ok(()),
        Some(_) => Err(format!("the last screen reader check for {tag} failed").into()),
        None => Err(format!("no screen reader check recorded for {tag}").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

    #[test]
    fn only_a_trial_needs_no_person() {
        for tag in ["v0.1.0-test.1", "v1.2.3-test.20"] {
            assert!(is_trial(tag), "{tag}");
        }
        for tag in [
            "v0.1.0",
            "v0.1.0-rc.1",
            "v0.1.0-test",
            "v0.1.0-test.",
            "v0.1.0-test.1a",
        ] {
            assert!(!is_trial(tag), "{tag}");
        }
    }

    #[test]
    fn a_name_of_the_image_never_goes_back() {
        let of = |tag: &str, others: &[&str]| image_tags(tag, others).unwrap().join(" ");
        assert_eq!(of("v0.1.0", &[]), "0.1.0 0.1 latest");
        assert_eq!(of("v1.2.3", &["v1.2.2", "v0.9.0"]), "1.2.3 1.2 1 latest");
        // A repair for an older series moves only the name of this series.
        assert_eq!(of("v1.1.9", &["v1.1.8", "v1.2.0"]), "1.1.9 1.1");
        assert_eq!(of("v1.9.1", &["v1.9.0", "v2.0.0"]), "1.9.1 1.9 1");
        assert_eq!(of("v1.2.9", &["v1.2.10"]), "1.2.9");
        // A second run for the same version, and one before a release.
        assert_eq!(of("v1.2.3", &["v1.2.3"]), "1.2.3 1.2 1 latest");
        assert_eq!(of("v1.3.0-test.1", &[]), "1.3.0-test.1");
        assert_eq!(
            of("v1.2.3", &["v1.3.0-test.1", "other"]),
            "1.2.3 1.2 1 latest"
        );
        for wrong in [
            "1.2.3",
            "v1.2",
            "v1.2.3.4",
            "v1.02.3",
            "v1.2.3-",
            "v1.2.3-a b",
            "vx",
        ] {
            assert!(image_tags(wrong, &[]).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_last_check_for_copies_counts() {
        let head = "## Results\n\n| Date | Version | Commit | Compared with | Result |\n\
                    | --- | --- | --- | --- | --- |\n";
        let row = |commit: &str, result: &str| {
            format!("| 2025-02-28 | v1.2.3 | {commit} | 3.6.3 | {result} |\n")
        };
        let of = |page: &str| checked_commit(page, "v1.2.3", date!(2025 - 03 - 01));
        let good = row(COMMIT, "No copies");
        assert_eq!(of(&format!("{head}{good}")).unwrap(), COMMIT);
        let bad = row(COMMIT, "2 copies");
        assert_eq!(of(&format!("{head}{bad}{good}")).unwrap(), COMMIT);
        for page in [
            head.to_owned(),
            format!("{head}{good}{bad}"),
            format!("{head}{}", row("0123456", "No copies")),
            format!("{head}{}", good.replace("v1.2.3", "v1.2.4")),
            format!("{head}{}", good.replace("2025-02-28", "2025-03-02")),
            good.clone(),
        ] {
            assert!(of(&page).is_err(), "{page}");
        }
    }

    #[test]
    fn the_notes_have_all_parts() {
        let page = "# Depaper v1.2.3\n\n## What changed\n\nA\n\n## What to do\n\nB\n\n\
                    ## Known problems\n\nNone.\n";
        has_notes(page, "v1.2.3").unwrap();
        for (old, new) in [
            ("v1.2.3", "v1.2.4"),
            ("What to do", "To do"),
            ("\nNone.\n", ""),
            ("\nA\n", ""),
        ] {
            assert!(
                has_notes(&page.replace(old, new), "v1.2.3").is_err(),
                "{old}"
            );
        }
    }

    const HEADER: &str = "## Check by a person

1. Open a document.

| Date | Version | Person | Screen reader and browser | Result |
| --- | --- | --- | --- | --- |
";
    const PASS: &str = "| 2025-02-28 | v1.2.3 | Taylor | NVDA with Firefox | Passed |\n";

    fn passes(page: &str) -> bool {
        check(page, "v1.2.3", "1.2.3", date!(2025 - 03 - 01)).is_ok()
    }

    #[test]
    fn only_a_record_for_the_workspace_version_counts() {
        let page = format!("{HEADER}{PASS}");
        assert!(passes(&page));
        assert!(passes(&page.replace("Taylor", "@j-smith")));
        assert!(passes(&page.replace("Taylor", "Jiří Černý")));
        assert!(passes(
            &page.replace("NVDA with Firefox", "VoiceOver with Safari")
        ));
        assert!(!passes(HEADER));
        for other in ["v1.2.30", "1.2.3", "v1.2.3-rc.1", "v1.2.2"] {
            assert!(!passes(&page.replace("v1.2.3", other)), "{other}");
            assert!(check(&page, other, "1.2.3", date!(2025 - 03 - 01)).is_err());
        }
    }

    #[test]
    fn incomplete_or_misplaced_records_cannot_clear_a_release() {
        let page = format!("{HEADER}{PASS}");
        for (old, new) in [
            ("Check by a person", "Example"),
            ("2025-02-28", "2025-02-29"),
            ("2025-02-28", "2025-03-02"),
            ("Taylor", " "),
            ("Taylor", "TBD"),
            ("Taylor", "N/A"),
            ("Taylor", "<!-- tester -->"),
            ("Taylor", "&nbsp;"),
            ("Taylor", "unknown"),
            ("Taylor", "[](tester)"),
            ("NVDA with Firefox", "VoiceOver with Firefox"),
            ("Passed", "Not passed"),
            ("Passed", "Passed | Failed"),
            ("Passed", "Pending"),
            ("Passed", "Failed"),
        ] {
            assert!(!passes(&page.replace(old, new)), "{old} -> {new}");
        }
        assert!(!passes(&format!("~~~\n{page}~~~")));
        assert!(!passes(&format!("<!--\n{page}-->")));
        assert!(!passes(&format!("{page}\n{PASS}")));
    }

    #[test]
    fn a_failure_needs_a_later_retest() {
        let failed = PASS.replace("Passed", "Failed");
        assert!(!passes(&format!("{HEADER}{PASS}{failed}")));
        let formatted = failed.replace("v1.2.3", "`v1.2.3`");
        assert!(!passes(&format!("{HEADER}{PASS}{formatted}")));
        assert!(!passes(&format!(
            "{HEADER}{PASS}{failed}{}",
            PASS.replace("v1.2.3", "v1.2.4")
        )));
        assert!(!passes(&format!(
            "{HEADER}{PASS}{failed}{}",
            PASS.replace("02-28", "02-27")
        )));
        assert!(passes(&format!("{HEADER}{failed}{PASS}")));
    }
}
