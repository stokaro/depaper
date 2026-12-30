//! A release needs a human screen reader check recorded in the tagged tree.

use std::path::Path;

use pulldown_cmark::{Event, Options, Parser, Tag};
use time::macros::format_description;
use time::{Date, OffsetDateTime};

use super::Result;

pub(super) fn ready(root: &Path, tag: &str) -> Result<()> {
    let path = "docs/accessibility.md";
    let page = std::fs::read_to_string(root.join(path))?;
    let today = OffsetDateTime::now_utc().date();
    check(&page, tag, env!("CARGO_PKG_VERSION"), today)
        .map_err(|error| format!("{path}: {error}"))?;
    println!("Found a passing screen reader check for {tag}.");
    Ok(())
}

// Only accept the results table at the end of the guide. Examples in comments,
// quoted text and code blocks do not count. A blank line between records would
// split the table and could hide the last result.
fn records(page: &str) -> Result<&str> {
    let mut section = false;
    let mut depth = 0;
    for (event, range) in Parser::new_ext(page, Options::ENABLE_TABLES).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                if depth == 0 {
                    match tag {
                        Tag::Heading { .. } => {
                            section = page[range].trim() == "## Check by a person"
                        }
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
    Err("missing results table under 'Check by a person'".into())
}

fn check(page: &str, tag: &str, version: &str, today: Date) -> Result<()> {
    if tag.strip_prefix('v') != Some(version) {
        return Err(format!("expected the workspace tag v{version}, got {tag}").into());
    }
    let mut table = records(page)?.lines();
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
