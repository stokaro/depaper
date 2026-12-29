//! Changes of the pages. Poppler reads the results, because qpdf made them.

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use depaper_processing::{
    ArchiveFile, ArchiveFiles, Error, FileError, InstallationError, PageChoice, Processing,
    Programs, Settings, Source, Stop,
};
use serde_json::Value;

use crate::access::{guarded, stand_in};
use crate::archive::pdf_of;
use crate::common::{PROCESSING, always, folder, processing, run, sample, see, settings};
use crate::damage::pages;
use crate::limits::{fill, on_the_small_disk};

const WORDS: [&str; 3] = ["Boathouse", "Sandwiches", "Storeroom"];

fn write(folder: &Path, name: &str, objects: &[String]) -> PathBuf {
    let file = folder.join(name);
    std::fs::write(&file, pdf_of(objects)).unwrap();
    file
}

fn three_pages(folder: &Path) -> PathBuf {
    write(folder, "three.pdf", &pages(&WORDS.map(Some)))
}

#[test]
fn a_two_sided_scan_interleaves_the_reversed_backs() {
    let folder = folder("pages-collated");
    let front = three_pages(&folder);
    let stop = Stop::new();
    let [one, three, five] = WORDS;
    let [two, four, six] = ["Cupboards", "Crosswalk", "Gardeners"];
    for (backs, all) in [
        (vec![six, four, two], vec![one, two, three, four, five, six]),
        (vec![four, two], vec![one, two, three, four, five]),
        (vec![two], vec![one, two, three, five]),
    ] {
        let sheets: Vec<_> = backs.into_iter().map(Some).collect();
        let back = write(&folder, "back.pdf", &pages(&sheets));
        let result = PROCESSING.collate(&front, &back, &stop).unwrap();
        let wanted: Vec<_> = all.into_iter().map(|word| (word, 0)).collect();
        assert_eq!(content(&result), expected(&wanted));
        if sheets.len() < WORDS.len() {
            assert!(matches!(
                PROCESSING.collate(&back, &front, &stop),
                Err(Error::File(FileError::ExtraBackPages { .. }))
            ));
        }
    }
}

/// A file with one page and one bookmark.
fn with_bookmark(folder: &Path, word: &str) -> PathBuf {
    let mut objects = pages(&[Some(word)]);
    let list = objects.len() + 1;
    objects[0] = format!("<</Type/Catalog/Pages 2 0 R/Outlines {list} 0 R>>");
    let entry = list + 1;
    objects.push(format!(
        "<</Type/Outlines/First {entry} 0 R/Last {entry} 0 R/Count 1>>"
    ));
    objects.push(format!(
        "<</Title({word})/Parent {list} 0 R/Dest[4 0 R/Fit]>>"
    ));
    write(folder, &format!("{word}-bookmark.pdf"), &objects)
}

/// A file with one page and one attached text, which always has the same name.
fn with_attachment(folder: &Path, word: &str) -> PathBuf {
    let place = folder.join(word);
    std::fs::create_dir_all(&place).unwrap();
    let text = place.join("notes.txt");
    std::fs::write(&text, word).unwrap();
    let plain = write(&place, "plain.pdf", &pages(&[Some(word)]));
    let file = folder.join(format!("{word}-attachment.pdf"));
    let paths = [&text, &plain, &file].map(|path| path.to_str().unwrap());
    let [text, plain, target] = paths;
    run("qpdf", &["--add-attachment", text, "--", plain, target]);
    file
}

/// One word and the turn of each page.
fn content(file: &Path) -> Vec<(String, u16)> {
    let answer = run("pdfinfo", &["-l", "-1", file.to_str().unwrap()]);
    let answer = String::from_utf8(answer).unwrap();
    let turns = answer.lines().filter_map(|line| {
        let mut words = line.split_whitespace();
        let is_turn = words.next() == Some("Page") && words.nth(1) == Some("rot:");
        is_turn.then(|| words.next().unwrap().parse().unwrap())
    });
    let pages = see(file).pages.into_iter();
    let words = pages.map(|page| {
        let mut words = page.words.into_iter().map(|word| word.text);
        words.find(|word| word.len() > 7).unwrap_or_default()
    });
    words.zip(turns).collect()
}

fn expected(pages: &[(&str, u16)]) -> Vec<(String, u16)> {
    let pages = pages.iter();
    pages
        .map(|(word, turn)| ((*word).to_owned(), *turn))
        .collect()
}

fn attached(folder: &Path, file: &Path) -> Vec<String> {
    let file = file.to_str().unwrap();
    let list = String::from_utf8(run("pdfdetach", &["-list", file])).unwrap();
    let names = list.lines().filter_map(|line| line.split_once(": "));
    let texts = names.map(|(number, name)| {
        assert_eq!(name, "notes.txt");
        let target = folder.join("detached");
        let target = target.to_str().unwrap();
        run("pdfdetach", &["-save", number, "-o", target, file]);
        std::fs::read_to_string(target).unwrap()
    });
    texts.collect()
}

fn bookmarks(file: &Path) -> Vec<String> {
    let answer = run(
        "qpdf",
        &["--json", "--json-key=outlines", file.to_str().unwrap()],
    );
    let answer: Value = serde_json::from_slice(&answer).unwrap();
    let list = answer["outlines"].as_array().unwrap().iter();
    list.map(|entry| entry["title"].as_str().unwrap().to_owned())
        .collect()
}

fn choice(page: u32, turn: i32) -> PageChoice {
    PageChoice { page, turn }
}

#[test]
fn turns_add_up_and_a_turn_back_is_the_first_state() {
    let folder = folder("pages-turned");
    let mut objects = pages(&WORDS.map(Some));
    assert!(objects[4].contains("/Type/Page/"));
    objects[4] = objects[4].replace("/Type/Page/", "/Type/Page/Rotate 90/");
    let file = write(&folder, "mixed.pdf", &objects);
    let before = expected(&[(WORDS[0], 0), (WORDS[1], 90), (WORDS[2], 0)]);
    assert_eq!(content(&file), before);
    let turned = PROCESSING.turn_pages(&file, 90, &Stop::new()).unwrap();
    let after = expected(&[(WORDS[0], 90), (WORDS[1], 180), (WORDS[2], 90)]);
    assert_eq!(content(&turned), after);
    let back = PROCESSING.turn_pages(&turned, -90, &Stop::new()).unwrap();
    assert_eq!(content(&back), before);
    let same = PROCESSING.turn_pages(&file, 720, &Stop::new()).unwrap();
    assert_eq!(content(&same), before);
}

#[test]
fn pages_come_in_the_wanted_order_with_their_own_turns() {
    let folder = folder("pages-chosen");
    let file = three_pages(&folder);
    let choose = |pages: &[PageChoice]| PROCESSING.choose_pages(&file, pages, &Stop::new());
    let chosen = choose(&[choice(3, 0), choice(1, 0)]).unwrap();
    assert_eq!(content(&chosen), expected(&[(WORDS[2], 0), (WORDS[0], 0)]));
    // A page twice, and each time with another turn.
    let chosen = choose(&[choice(2, 90), choice(1, -90), choice(2, 0), choice(2, 180)]);
    let turned = [
        (WORDS[1], 90),
        (WORDS[0], 270),
        (WORDS[1], 0),
        (WORDS[1], 180),
    ];
    assert_eq!(content(&chosen.unwrap()), expected(&turned));
    let missing = choose(&[choice(4, 0)]);
    assert!(matches!(missing, Err(Error::File(_))), "{missing:?}");
    // A command line would be too long for these.
    let many: Vec<_> = (0..40_000)
        .map(|number| choice(number % 3 + 1, 90))
        .collect();
    let many = choose(&many).unwrap();
    let answer = run("pdfinfo", &[many.to_str().unwrap()]);
    let answer = String::from_utf8(answer).unwrap();
    let count = answer.lines().find_map(|line| line.strip_prefix("Pages:"));
    assert_eq!(count.map(str::trim), Some("40000"));
}

/// The tests need any password. It is new each time, and shorter than 32 bytes:
/// the old encryption of 128 bits ignores the rest.
fn any_password() -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    format!("{:09} Bücher $(x) \"'\\", now.unwrap().subsec_nanos())
}

fn protect(file: &Path, user: &str, owner: &str, bits: &str) -> PathBuf {
    let protected = file.with_extension(format!("{bits}.pdf"));
    let (from, to) = (file.to_str().unwrap(), protected.to_str().unwrap());
    let mut arguments = vec!["--encrypt", user, owner, bits];
    if bits == "128" {
        arguments.push("--use-aes=y");
    }
    arguments.extend(["--", from, to]);
    run("qpdf", &arguments);
    protected
}

#[test]
fn a_password_goes_away_only_with_the_right_one() {
    let folder = folder("pages-password");
    let file = three_pages(&folder);
    let (user, owner) = (any_password(), any_password());
    let open =
        |file: &Path, password: &str| PROCESSING.without_password(file, password, &Stop::new());
    let is_wrong = |file: &Path, password: &str| {
        let error = open(file, password).unwrap_err();
        assert!(
            matches!(error, Error::File(FileError::WrongPassword)),
            "{error}"
        );
        assert!(!error.to_string().contains(password), "{}", file.display());
    };
    let all = expected(&WORDS.map(|word| (word, 0)));
    for bits in ["128", "256"] {
        let protected = protect(&file, &user, &owner, bits);
        for password in [&user, &owner] {
            let plain = open(&protected, password)
                .unwrap()
                .expect("it had a password");
            assert_eq!(content(&plain), all);
            assert_eq!(open(&plain, password).unwrap().map(|_| ()), None);
        }
        is_wrong(&protected, &any_password());
        is_wrong(&protected, &format!("{user}\n"));
        is_wrong(&protected, &user.repeat(100));
    }
    // Everybody can read this one, and only the owner may change it.
    let restricted = protect(&file, "", &owner, "256");
    let plain = open(&restricted, &owner)
        .unwrap()
        .expect("it had a password");
    assert_eq!(content(&plain), all);
    let damaged = folder.join("damaged.pdf");
    std::fs::write(&damaged, "%PDF-1.7\nno objects").unwrap();
    let error = open(&damaged, &user).unwrap_err();
    assert!(
        matches!(error, Error::File(FileError::Damaged { .. })),
        "{error}"
    );
}

/// Everybody on the computer can read the arguments of all processes, and a child process
/// can do it too.
#[cfg(target_os = "linux")]
#[test]
fn the_password_is_in_no_argument() {
    let folder = folder("pages-arguments");
    let password = any_password();
    let protected = protect(&three_pages(&folder), &password, &password, "256");
    let open = |wanted: &str| {
        let list = folder.join("wanted");
        std::fs::write(&list, wanted).unwrap();
        let script = format!(
            r#"arguments=$(cat /proc/[0-9]*/cmdline 2>/dev/null | tr '\0' ' ')
case "$arguments$(env)" in *"$(cat '{}')"*) echo found >&2; exit 5 ;; esac
exec "$REAL" "$@""#,
            list.display()
        );
        let qpdf = stand_in(&folder, "qpdf", &Programs::find().qpdf, &script);
        let watched = processing(|programs, _| {
            programs.qpdf = qpdf;
            programs.others = vec![list];
        });
        watched.without_password(&protected, &password, &Stop::new())
    };
    assert!(open(&password).unwrap().is_some());
    // The script finds what is there.
    let error = open("--password-file=-").unwrap_err();
    assert!(error.to_string().contains('5'), "{error}");
}

#[test]
fn a_security_profile_stops_no_change_of_pages() {
    let folder = folder("pages-profile");
    let guarded = guarded(&folder);
    let stop = Stop::new();
    let file = three_pages(&folder);
    let state = || {
        let metadata = file.metadata().unwrap();
        let changed = (metadata.ctime(), metadata.ctime_nsec());
        (changed, metadata.nlink(), std::fs::read(&file).unwrap())
    };
    let before = state();
    let all = expected(&WORDS.map(|word| (word, 90)));
    assert_eq!(content(&guarded.turn_pages(&file, 90, &stop).unwrap()), all);
    let chosen = guarded.choose_pages(&file, &[choice(3, 90), choice(1, 0)], &stop);
    let two = expected(&[(WORDS[2], 90), (WORDS[0], 0)]);
    assert_eq!(content(&chosen.unwrap()), two);
    let password = any_password();
    let protected = protect(&file, &password, &password, "256");
    let plain = guarded.without_password(&protected, &password, &stop);
    assert_eq!(content(&plain.unwrap().unwrap()).len(), 3);
    let merged = guarded.merge(&[file.clone(), file.clone()], &stop).unwrap();
    assert_eq!(content(&merged.file.unwrap()).len(), 6);
    assert!(state() == before, "the stored file has changed");
    assert_eq!(std::fs::read_dir(folder.join("work")).unwrap().count(), 0);
}

#[test]
fn a_call_that_qpdf_does_not_know_is_not_a_damaged_file() {
    let folder = folder("pages-unknown-call");
    let script = r#"exec "$REAL" --nonsense "$@""#;
    let qpdf = stand_in(&folder, "qpdf", &Programs::find().qpdf, script);
    let other = processing(|programs, _| programs.qpdf = qpdf);
    let error = other.turn_pages(&three_pages(&folder), 90, &Stop::new());
    let Err(Error::Installation(InstallationError::Answer { reason, .. })) = error else {
        panic!("{error:?}");
    };
    assert!(reason.contains("nonsense"), "{reason}");
}

#[test]
fn joined_files_keep_attached_files_and_the_first_bookmarks() {
    let folder = folder("pages-merged");
    let files = [
        with_attachment(&folder, "Lighthouse"),
        with_bookmark(&folder, "Harborside"),
        with_attachment(&folder, "Breakwater"),
        with_bookmark(&folder, "Fishermen"),
    ];
    let merged = PROCESSING.merge(&files, &Stop::new()).unwrap();
    let file = merged.file.expect("there are pages");
    let words = ["Lighthouse", "Harborside", "Breakwater", "Fishermen"];
    assert_eq!(content(&file), expected(&words.map(|word| (word, 0))));
    assert_eq!(bookmarks(&file), ["Harborside"]);
    assert_eq!(merged.without_bookmarks, [3]);
    let mut texts = attached(&folder, &file);
    texts.sort();
    assert_eq!(texts, ["Breakwater", "Lighthouse"]);
    assert!(merged.left_out.is_empty());
}

#[test]
fn a_file_that_cannot_be_joined_is_named() {
    let folder = folder("pages-left-out");
    let password = any_password();
    let good = three_pages(&folder);
    let protected = protect(&good, &password, &password, "256");
    let damaged = folder.join("damaged.pdf");
    std::fs::write(&damaged, "%PDF-1.7\nno objects").unwrap();
    let files = [protected.clone(), good, damaged.clone()];
    let merged = PROCESSING.merge(&files, &Stop::new()).unwrap();
    assert_eq!(content(&merged.file.unwrap()).len(), 3);
    let [
        (0, FileError::NeedsPassword),
        (2, FileError::Damaged { .. }),
    ] = &merged.left_out[..]
    else {
        panic!("{:?}", merged.left_out);
    };
    let merged = PROCESSING
        .merge(&[protected, damaged], &Stop::new())
        .unwrap();
    assert!(merged.file.is_none());
    assert_eq!(merged.left_out.len(), 2);
}

/// Runs qpdf, takes a part of the new file away, and says that all is well. qpdf
/// does the same on a full disk.
fn cutting(folder: &Path, name: &str, cut: &str) -> Processing {
    let script = format!(
        r#"case " $* " in *' --show-'*|*' --is-encrypted '*|*' --json '*) exec "$REAL" "$@" ;; esac
"$REAL" "$@"
code=$?
for file; do :; done
test -f "$file" || exit $code
size=$(($(wc -c < "$file")))
{cut}
exit $code"#
    );
    let qpdf = stand_in(folder, name, &Programs::find().qpdf, &script);
    processing(|programs, _| programs.qpdf = qpdf)
}

/// All operations that make a new file of these.
fn operations(
    processing: &Processing,
    file: &Path,
    protected: &Path,
    password: &str,
) -> [(&'static str, usize, Result<ArchiveFile, Error>); 4] {
    let stop = Stop::new();
    let plain = processing.without_password(protected, password, &stop);
    let merged = processing.merge(&[file.into(), file.into()], &stop);
    [
        ("turn", 3, processing.turn_pages(file, 90, &stop)),
        (
            "choose",
            2,
            processing.choose_pages(file, &[choice(3, 0), choice(1, 0)], &stop),
        ),
        ("password", 3, plain.map(|file| file.expect("it has one"))),
        (
            "merge",
            6,
            merged.map(|merged| merged.file.expect("there are pages")),
        ),
    ]
}

#[test]
fn a_file_of_qpdf_with_a_missing_part_is_no_result() {
    let folder = folder("pages-cut");
    let file = three_pages(&folder);
    let password = any_password();
    let protected = protect(&file, &password, &password, "256");
    // The second one has its table of objects in a stream.
    let packed = folder.join("packed.pdf");
    let paths = [&file, &packed].map(|path| path.to_str().unwrap());
    let arguments = ["--object-streams=generate", paths[0], paths[1]];
    run("qpdf", &arguments);
    let mut objects = pages(&WORDS.map(Some));
    objects[1] = objects[1].replace("/Count 3", "/Count 1");
    let miscounted = write(&folder, "miscounted.pdf", &objects);
    let never = |settings: &mut Settings| settings.archive_files = ArchiveFiles::Never;
    let without = |from: &str, to: &str| {
        format!(
            "head -c {from} \"$file\" > part; tail -c +{to} \"$file\" >> part\n\
             cat part > \"$file\""
        )
    };
    let cuts = [
        ("nothing", "true".to_owned()),
        ("last", "truncate -s -1 \"$file\"".into()),
        ("half", "truncate -s $((size / 2)) \"$file\"".into()),
        ("all", "truncate -s 0 \"$file\"".into()),
        ("middle", without("400", "501")),
        ("table", without("$((size - 180))", "$((size - 159))")),
    ];
    for (name, cut) in cuts {
        let cutting = cutting(&folder, name, &cut);
        for file in [&file, &packed] {
            for (operation, pages, result) in operations(&cutting, file, &protected, &password) {
                match result {
                    Ok(file) if name == "nothing" => assert_eq!(content(&file).len(), pages),
                    Err(Error::Installation(InstallationError::Answer { program, reason })) => {
                        assert_eq!(program, "qpdf");
                        assert!(reason.contains("no space left"), "{operation}: {reason}");
                    }
                    other => panic!("{name}, {operation}: {other:?}"),
                }
            }
        }
        // The import needs a new file for its archive file, and for a damaged one.
        // PDFium shows only one page of the last one, without the new file.
        let samples = ["named-greek.pdf", "damaged-end.pdf"].map(|name| sample(name).file.clone());
        let [greek, damaged] = samples;
        for (file, settings, pages) in [
            (&greek, settings(always), None),
            (&damaged, settings(always), None),
            (&miscounted, settings(always), Some(3)),
            (&miscounted, settings(never), Some(3)),
        ] {
            let processed = cutting.process(file, Source::Pdf, &settings, &Stop::new());
            match processed {
                Ok(processed) if name == "nothing" => {
                    assert!(pages.is_none() || processed.page_count == pages);
                }
                Err(Error::Installation(InstallationError::Answer { program, .. })) => {
                    assert_eq!(program, "qpdf");
                }
                other => panic!("{name}, import: {other:?}"),
            }
        }
    }
}

/// What a program prints is in the memory.
#[test]
fn a_program_that_prints_without_end_is_stopped() {
    let folder = folder("pages-endless");
    let file = three_pages(&folder);
    let qpdf = stand_in(&folder, "endless", &Programs::find().qpdf, "exec yes");
    let endless = processing(|programs, _| programs.qpdf = qpdf);
    let error = endless.turn_pages(&file, 90, &Stop::new()).unwrap_err();
    let Error::Installation(InstallationError::Answer { program, reason }) = &error else {
        panic!("{error:?}");
    };
    assert_eq!(
        (program.as_str(), reason.as_str()),
        ("qpdf", "it is too long")
    );
}

/// The two numbers of pages in a file do not have to be the same. A change of
/// the pages is no reason to refuse such a file.
#[test]
fn a_file_with_a_wrong_number_of_pages_can_be_turned() {
    let folder = folder("pages-miscounted");
    for (name, count) in [("more", "/Count 7"), ("none", "")] {
        let mut objects = pages(&WORDS.map(Some));
        assert!(objects[1].contains("/Count 3"), "{}", objects[1]);
        objects[1] = objects[1].replace("/Count 3", count);
        let file = write(&folder, &format!("{name}.pdf"), &objects);
        let turned = PROCESSING.turn_pages(&file, 90, &Stop::new());
        assert!(turned.is_ok(), "{name}: {turned:?}");
    }
}

/// The files are on another disk, as in most installations.
#[test]
#[ignore = "needs a small disk, set DEPAPER_SMALL_DISK"]
fn new_pages_on_a_full_disk_are_whole_or_there_are_none() {
    let (_alone, place) = on_the_small_disk();
    let folder = folder("pages-full-disk");
    // Three pages with 2 MB each, which nobody can press together.
    let mut objects: Vec<_> = pages(&WORDS.map(Some))
        .into_iter()
        .map(String::into_bytes)
        .collect();
    let mut state = 1_u32;
    let mut noise = || {
        std::iter::repeat_with(|| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        })
        .take(2 << 20)
        .collect::<Vec<_>>()
    };
    // The pages stand behind the catalog, their tree and the font.
    for page in 3..3 + WORDS.len() {
        let noise = noise();
        let head = format!("<</Length {}>>stream\n", noise.len());
        objects.push([head.into_bytes(), noise, b"\nendstream".to_vec()].concat());
        let entry = format!("<</Noise {} 0 R", objects.len());
        let rest = objects[page].strip_prefix(b"<<").expect("a dictionary");
        objects[page] = [entry.as_bytes(), rest].concat();
    }
    let file = folder.join("large.pdf");
    std::fs::write(&file, pdf_of(&objects)).unwrap();
    assert!(file.metadata().unwrap().len() > 6 << 20);
    let password = any_password();
    let protected = protect(&file, &password, &password, "256");
    let whole = operations(&PROCESSING, &file, &protected, &password);
    let whole = whole.map(|(_, _, file)| file.unwrap().metadata().unwrap().len());
    let small = processing(|_, limits| limits.folder = place.path().join("work"));
    let (mut failed, mut done) = (0, 0);
    for free in [0, 4, 100, 1000, 2500, 5000, 7000, 14_000] {
        fill(place.path(), free);
        let results = operations(&small, &file, &protected, &password);
        for ((name, pages, result), size) in results.into_iter().zip(whole) {
            match result {
                Ok(file) => {
                    done += 1;
                    assert_eq!(file.metadata().unwrap().len(), size, "{name}, {free} kB");
                    assert_eq!(content(&file).len(), pages);
                }
                Err(Error::Installation(error)) => {
                    failed += 1;
                    assert_eq!(error, InstallationError::NoSpace, "{name}, {free} kB");
                }
                Err(error) => panic!("{name}, {free} kB: {error:?}"),
            }
        }
    }
    assert!(failed >= 20 && done >= 4, "{failed} {done}");
}
