//! Compare current document texts. Only the explicit deletion step has write access.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{self, IsTerminal, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use anyhow::{bail, ensure};
use clap::Args;
use depaper_core::{Actor, Archive, Document, DocumentDetails, Page, Selection, Text};

use crate::commands::{Maintenance, Work};

/// List documents with nearly the same text, optionally moving the later ones to the trash
#[derive(Args)]
pub struct Fuzzy {
    /// Minimum similarity in percent
    #[arg(long, default_value_t = 85.0)]
    ratio: f64,
    /// Number of parallel comparisons
    #[arg(long, default_value_t = workers())]
    processes: usize,
    /// Move the document with the higher ID in each pair to the trash
    #[arg(long)]
    delete: bool,
    /// Do not ask for confirmation
    #[arg(long)]
    yes: bool,
    /// Show links instead of titles
    #[arg(long)]
    url: Option<String>,
    /// Do not report progress
    #[arg(long)]
    no_progress_bar: bool,
}

fn workers() -> usize {
    (thread::available_parallelism().map_or(1, usize::from) / 4).max(1)
}

struct Paper {
    id: i64,
    modified: i64,
    original: String,
    title: String,
    text: String,
    length: usize,
}

fn normalized(text: &str) -> String {
    let lower = text.to_lowercase();
    let plain: String = lower
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    plain.trim().to_owned()
}

async fn papers(archive: &Archive, deleting: bool) -> anyhow::Result<Vec<Paper>> {
    let mut papers = BTreeMap::new();
    for page in 1.. {
        let selection = Selection {
            filters: Vec::new(),
            order: vec![Document::BY_ID],
            page: Page::Number(page),
            page_size: 16,
            with_all_ids: false,
            is_top: false,
            sharing: Default::default(),
            details: DocumentDetails {
                text: Text::All,
                ..Default::default()
            },
        };
        let list = archive.list(&Actor::system(), selection).await?;
        for entry in list.objects {
            let document = entry.object;
            let text = normalized(&document.content);
            if !text.is_empty() {
                let length = text.chars().count();
                papers.insert(
                    document.id,
                    Paper {
                        id: document.id,
                        modified: document.modified_at,
                        title: document.title,
                        original: if deleting {
                            document.content
                        } else {
                            String::new()
                        },
                        text,
                        length,
                    },
                );
            }
        }
        if page == list.last_page {
            break;
        }
    }
    Ok(papers.into_values().collect())
}

/// One bit per character records where the length of the longest common
/// subsequence increases along a row. A block holds at most 64 different
/// letters, even when the input has a large alphabet.
fn common(short: &str, long: &str) -> usize {
    if short == long {
        return short.chars().count();
    }
    let mut blocks: Vec<HashMap<char, u64>> = Vec::new();
    for (i, c) in short.chars().enumerate() {
        if i % 64 == 0 {
            blocks.push(HashMap::new());
        }
        *blocks[i / 64].entry(c).or_default() |= 1 << (i % 64);
    }
    let mut row = vec![0_u64; blocks.len()];
    for c in long.chars() {
        let mut shift = 1;
        let mut borrow = false;
        for (bits, letters) in row.iter_mut().zip(&blocks) {
            let next = *bits | letters.get(&c).copied().unwrap_or_default();
            let start = (*bits << 1) | shift;
            shift = *bits >> 63;
            let (diff, first) = next.overflowing_sub(start);
            let (diff, second) = diff.overflowing_sub(u64::from(borrow));
            borrow = first || second;
            *bits = next & !diff;
        }
    }
    row.into_iter().map(|bits| bits.count_ones() as usize).sum()
}

struct Pair {
    a: usize,
    b: usize,
    score: f64,
}

fn compare(all: &[Paper], ratio: f64, processes: usize) -> anyhow::Result<Vec<Pair>> {
    let next = AtomicUsize::new(0);
    let work = || {
        let mut pairs = Vec::new();
        loop {
            let a = next.fetch_add(1, Ordering::Relaxed);
            if a >= all.len() {
                break;
            }
            for b in a + 1..all.len() {
                let (one, two) = (&all[a], &all[b]);
                let (short, long) = if one.length <= two.length {
                    (one, two)
                } else {
                    (two, one)
                };
                let percent = |n: usize| 200.0 * n as f64 / (short.length + long.length) as f64;
                if percent(short.length) < ratio {
                    continue;
                }
                let score = percent(common(&short.text, &long.text));
                if score >= ratio {
                    pairs.push(Pair { a, b, score });
                }
            }
        }
        pairs
    };
    thread::scope(|scope| {
        let mut threads = Vec::new();
        for _ in 0..processes
            .min(all.len())
            .min(thread::available_parallelism()?.get())
        {
            threads.push(thread::Builder::new().spawn_scoped(scope, work)?);
        }
        let mut pairs = Vec::new();
        for handle in threads {
            let Ok(found) = handle.join() else {
                bail!("a comparison failed")
            };
            pairs.extend(found);
        }
        pairs.sort_by(|x, y| {
            y.score
                .total_cmp(&x.score)
                .then((x.a, x.b).cmp(&(y.a, y.b)))
        });
        Ok(pairs)
    })
}

fn confirmed() -> anyhow::Result<bool> {
    ensure!(
        io::stdin().is_terminal(),
        "Deletion requires a terminal or --yes"
    );
    print!("Move the documents in column B to the trash? [y/N] ");
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    Ok(matches!(
        answer.trim().to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}

impl Maintenance for Fuzzy {
    const NAME: &'static str = "document_fuzzy_match";

    async fn run(self, mut work: Work<'_>) -> anyhow::Result<()> {
        ensure!(
            (0.0..=100.0).contains(&self.ratio),
            "--ratio must be between 0 and 100"
        );
        ensure!(self.processes > 0, "--processes must be positive");
        if self.delete {
            eprintln!("Warning! This will move each document in column B to the trash.");
        }
        let archive = work.archive;
        let compare_all = async {
            let all = papers(archive, self.delete).await?;
            if !self.no_progress_bar {
                eprintln!("Comparing {} documents", all.len());
            }
            tokio::task::spawn_blocking(move || {
                let pairs = compare(&all, self.ratio, self.processes)?;
                Ok((all, pairs))
            })
            .await?
        };
        let (all, pairs) = work
            .unless_stopped(compare_all, "no documents were deleted")
            .await?;
        if pairs.is_empty() {
            println!("No matching pairs.");
            return Ok(());
        }
        let label = |paper: &Paper| match &self.url {
            Some(base) => format!(
                "{}/documents/{}/details",
                base.trim_end_matches('/'),
                paper.id
            ),
            None => format!(
                "#{} {}",
                paper.id,
                paper.title.replace(char::is_control, " ")
            ),
        };
        println!("No.\tA\tB\tSimilarity");
        for (n, pair) in pairs.iter().enumerate() {
            println!(
                "{}\t{}\t{}\t{:.1}%",
                n + 1,
                label(&all[pair.a]),
                label(&all[pair.b]),
                pair.score
            );
        }
        println!("{} pairs", pairs.len());
        if self.delete {
            if !self.yes {
                // A signal must be able to end the command even while the terminal waits for input.
                let (send, answer) = tokio::sync::oneshot::channel();
                thread::Builder::new().spawn(move || {
                    let _ = send.send(confirmed());
                })?;
                let agreed = work
                    .unless_stopped(async { answer.await? }, "no documents were deleted")
                    .await?;
                if !agreed {
                    return Ok(());
                }
            }
            let mut checked = BTreeMap::new();
            let mut remove = BTreeSet::new();
            for pair in pairs {
                for paper in [&all[pair.a], &all[pair.b]] {
                    checked.insert(paper.id, (paper.modified, paper.original.as_str()));
                }
                remove.insert(all[pair.b].id);
            }
            tokio::select! {
                biased;
                () = &mut work.stop => bail!("a signal ended the program, and no documents were deleted"),
                () = tokio::task::yield_now() => {}
            }
            ensure!(
                archive
                    .trash_compared(&Actor::system(), &checked, &remove)
                    .await?,
                "The documents changed during comparison. Nothing was deleted. Run the command again."
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_have_the_expected_percentages() {
        for (one, two, expected) in [
            ("Rent April 2026", "rent, april 2025!", "90.3"),
            ("kitten", "sitting", "61.5"),
            ("a_b-c", "a b c", "100.0"),
            ("one two", "two one", "42.9"),
            ("Übung", "übung", "100.0"),
        ] {
            let (one, two) = (normalized(one), normalized(two));
            let score = 200.0 * common(&one, &two) as f64
                / (one.chars().count() + two.chars().count()) as f64;
            assert_eq!(format!("{score:.1}"), expected);
        }
        assert_eq!(
            common(&"ю".repeat(132), &("x".repeat(65) + &"ю".repeat(130))),
            130
        );
    }
}
