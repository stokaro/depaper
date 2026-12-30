//! The rules as a whole, with the process for expressions.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use depaper_matching::{Algorithm, Answer, Limit, Mistake, Reason, Rule, Rules, Runner, Stop};

const LETTER: &str = "alpha begins here. delta gamma then\nomega\nsigma over there. INV-2024. \
                      half-part under_score übung. Springf eld, Miss.";

/// The program of the tests is not optimized, so an expression needs much more time than on
/// a real server.
fn runner(limit: Limit) -> Runner {
    Runner::new(
        env!("CARGO_BIN_EXE_depaper-matching").into(),
        limit,
        Stop::new(),
    )
}

#[test]
fn the_first_mapping_of_a_label_decides_its_name() {
    let check = runner(Limit::new(Duration::from_secs(2)));
    let map = |text: &str, pairs: &[(&str, &str)]| {
        let pairs: Vec<_> = pairs
            .iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect();
        check.map_first(text, &pairs)
    };
    let rules = [
        (r"TAG:(?P<year>\d+)-(.+)", r"\2 \g<year> \g<2>"),
        ("Tag:.*", "other"),
    ];
    let name = map("tag:2022-May", &rules).unwrap();
    assert_eq!(name.as_deref(), Some("May 2022 May"));
    assert_eq!(map("XTAG:2022-may", &rules).unwrap(), None);
    assert_eq!(map("TAG:abc", &rules).unwrap().as_deref(), Some("other"));
    assert_eq!(
        map("ACME7", &[("ACME", "")]).unwrap().as_deref(),
        Some("ACME7")
    );
    assert_eq!(
        map("Hi", &[("hi()", r"\g<1>"), ("hi", "late")])
            .unwrap()
            .as_deref(),
        Some("")
    );
    assert!(map("TAG:abc", &[("tag:(.*)", r"\2")]).is_err());
    assert!(map("TAG:abc", &[("(", "")]).is_err());
    let check = runner(Limit::new(Duration::ZERO));
    assert!(
        check
            .map_first("ACME7", &[("ACME".to_owned(), String::new())])
            .is_err()
    );
}

fn rule(number: i32, pattern: &str, ignores_case: bool) -> Rule {
    Rule {
        algorithm: match number {
            1 => Algorithm::AnyWord,
            2 => Algorithm::AllWords,
            3 => Algorithm::ExactText,
            4 => Algorithm::Expression,
            _ => Algorithm::SimilarText,
        },
        pattern: pattern.into(),
        ignores_case,
    }
}

fn expressions(text: &str, patterns: &[&str], limit: Limit) -> Vec<Answer> {
    let rules = patterns.iter().map(|pattern| rule(4, pattern, true));
    let (answers, error) = Rules::new(rules).search(text, &runner(limit));
    assert!(error.is_none(), "{error:?}");
    answers
}

fn is_yes(answer: &Answer) -> bool {
    matches!(answer, Answer::Yes(_))
}

#[test]
fn a_zone_expression_covers_every_character_even_with_alternatives() {
    let check = runner(Limit::new(Duration::from_secs(2)));
    assert!(check.fits(r"\d+", "48213"));
    assert!(!check.fits(r"\d+", "Invoice number 48213"));
    assert!(check.fits("a|ab", "ab"));
    assert!(!check.fits("a|b", "ab"));
    assert!(check.fits("(?i)paid", "Paid"));
    assert!(!check.fits("paid", "Paid"));
    assert!(!check.fits("(?m)^paid$", "paid\nunpaid"));
    assert!(!check.fits("[", "anything"));
    let stopped = runner(Limit::new(Duration::ZERO));
    assert!(!stopped.fits(".*", "anything"));
}

#[test]
fn rules_find_their_documents() {
    let cases = [
        (1, "alpha beta", true, true),
        (1, "alphas", true, false),
        (1, "\"delta   gamma\" zulu", true, true),
        (1, "\"omega sigma\"", true, true),
        (1, "part", true, true),
        (1, "under", true, false),
        (1, "Übung", true, true),
        (1, "ALPHA", false, false),
        (2, "alpha omega", true, true),
        (2, "alpha nothere", true, false),
        (3, "delta gamma", true, true),
        (3, "omega sigma", true, false),
        (3, "elta gamma", true, false),
        (3, " Miss. ", true, true),
        (4, "^alpha", true, true),
        (4, "^omega", true, false),
        (4, "omega.sigma", true, false),
        (4, r"inv-\d{4}", true, true),
        (4, "ALPHA", false, false),
        (5, "Springfield, Miss.", true, true),
        (5, "Springfield, Mich.", true, false),
        (5, "ALPHA BEGINS", false, false),
        // Nothing to look for.
        (1, "", true, false),
        (1, "\" \"", true, false),
        (2, " ", true, false),
        (2, "\" \"", true, false),
        (3, " ", true, false),
        (4, "", true, false),
        (5, "", true, false),
        (5, "...", true, false),
    ];
    let rules = Rules::new(cases.map(|(number, pattern, case, _)| rule(number, pattern, case)));
    let runner = runner(Limit::new(Duration::from_secs(1)));
    let answers = rules.search(LETTER, &runner).0;
    for ((number, pattern, _, expected), answer) in cases.iter().zip(&answers) {
        assert_eq!(is_yes(answer), *expected, "{number} {pattern:?}");
        assert!(
            is_yes(answer) || *answer == Answer::No,
            "{pattern:?} {answer:?}"
        );
    }
    assert_eq!(answers[0], Answer::Yes(Reason::Word("alpha".into())));
    // The same rules are good for the next text.
    let answers = rules.search("nothing of it", &runner).0;
    assert!(
        answers.iter().all(|answer| *answer == Answer::No),
        "{answers:?}"
    );
    assert!(
        rules
            .search("", &runner)
            .0
            .iter()
            .all(|answer| *answer == Answer::No)
    );
}

#[test]
fn a_slow_expression_does_not_hold_up_the_others() {
    let text = "a".repeat(60) + "! INV-2024";
    let patterns = [
        r"((a+)+)\2$",
        "(",
        r"INV-\d+",
        r"((a+)+)\2$",
        r"(?<=INV-)\d+",
        "(a+)+$",
    ];
    let limit = Limit::new(Duration::from_secs(1));
    let start = Instant::now();
    let answers = expressions(&text, &patterns, limit);
    let time = start.elapsed();
    assert_eq!([&answers[0], &answers[3]], [&Answer::TooLong; 2]);
    assert_eq!(
        answers[1],
        Answer::Mistake(Mistake::NotClosed { what: '(' })
    );
    assert!(is_yes(&answers[2]) && is_yes(&answers[4]), "{answers:?}");
    assert_eq!(answers[5], Answer::No);
    assert!(time < Duration::from_secs(20), "{time:?}");
}

/// The last expression has only the remainder of the shared CPU budget.
/// A timeout from the child cannot say that it exceeded its own allowance.
#[test]
fn a_short_shared_budget_does_not_blame_one_expression() {
    let limit = Limit {
        for_all: Duration::from_millis(200),
        ..Limit::new(Duration::from_secs(10))
    };
    let text = "a".repeat(60) + "! INV-2024";
    let answers = expressions(&text, &[r"((a+)+)\2$", r"((a+)+)\2$", r"INV-\d+"], limit);
    assert!(is_yes(&answers[2]), "{answers:?}");
    assert_eq!(&answers[..2], &[Answer::NotTried, Answer::NotTried]);
}

#[test]
fn all_expressions_together_have_a_limit() {
    let text = "a".repeat(60) + "! INV-2024";
    let mut patterns = vec![r"((a+)+)\2$"; 20];
    patterns.push(r"INV-\d+");
    patterns.push(r"(?<=INV-)\d+");
    let limit = Limit {
        for_each: Duration::from_millis(500),
        for_all: Duration::from_millis(2750),
        ..Limit::new(Duration::ZERO)
    };
    let answers = expressions(&text, &patterns, limit);
    let count = |wanted: Answer| answers.iter().filter(|answer| **answer == wanted).count();
    // The one that cannot need long was the first.
    assert!(is_yes(&answers[20]), "{answers:?}");
    // How many are possible depends on the time that the first ones took.
    let too_long = count(Answer::TooLong);
    assert!((4..=6).contains(&too_long), "{answers:?}");
    assert_eq!(count(Answer::NotTried), 21 - too_long);
}

/// The preparation depends on the computer and not on the text.
#[test]
fn the_preparation_of_an_expression_is_no_part_of_its_time() {
    let limit = Limit {
        for_each: Duration::from_millis(100),
        for_all: Duration::from_secs(30),
        ..Limit::new(Duration::ZERO)
    };
    let begin = Instant::now();
    let answers = expressions(&"x".repeat(201), &[r"\w{200}(?!\w)"], limit);
    assert!(
        is_yes(&answers[0]),
        "{answers:?} after {:?}",
        begin.elapsed()
    );
}

#[test]
fn all_similar_texts_together_have_a_limit() {
    let text = "abcabacbcacb".repeat(20_000);
    let slow = "abccbabacabbcacbab".repeat(10);
    let mut rules = vec![rule(5, &slow, true); 20];
    rules.push(rule(1, "abcabacbcacb", true));
    rules.push(rule(5, "xyzxyzxyzxyzxyz", true));
    let limit = Limit {
        for_similar: Duration::from_millis(500),
        ..Limit::new(Duration::from_secs(1))
    };
    let (answers, error) = Rules::new(rules).search(&text, &runner(limit));
    assert!(error.is_none());
    assert_eq!(answers[19], Answer::NotTried);
    assert_eq!(answers[21], Answer::No);
    // Rules with words need no time, and always have their answer.
    assert_eq!(answers[20], Answer::No);
}

/// Each open way needs memory, and the process has little of it.
#[test]
fn an_expression_with_much_memory_ends_alone() {
    let text = "ab".repeat(1_000_000) + "! INV-2024";
    let limit = Limit::new(Duration::from_secs(10));
    let answers = expressions(
        &text,
        &[r"(?:(a)(?=b)|(b))*?\1$", r"INV-\d+", r"(?<=INV-)\d+"],
        limit,
    );
    assert!(!is_yes(&answers[0]), "{:?}", answers[0]);
    assert!(is_yes(&answers[1]) && is_yes(&answers[2]), "{answers:?}");
}

/// A folder with a program that writes down its processes, and ends the next ones at once if
/// a file says so. The links need no new program, which could still be open for writing.
fn mortal_program() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    let script = std::env::current_dir().unwrap().join("tests/mortal.sh");
    symlink(script, folder.path().join("mortal")).unwrap();
    let program = env!("CARGO_BIN_EXE_depaper-matching");
    symlink(program, folder.path().join("program")).unwrap();
    folder
}

fn processes(folder: &Path) -> Vec<String> {
    let list = fs::read_to_string(folder.join("processes")).unwrap_or_default();
    list.lines().map(str::to_owned).collect()
}

/// Somebody waits for the answer. The clock counts then, and not the time of the processor.
#[test]
fn the_clock_ends_all_rules_together() {
    let slow = rule(4, r"((a+)+)\2$", true);
    let similar = rule(5, &"abccbabacabbcacbab".repeat(10), true);
    let limit = Limit::new(Duration::from_secs(10)).within(Duration::from_millis(1500));
    for (rule, text) in [
        (slow, format!("INV-7 {}!", "a".repeat(60))),
        (similar, "abcabacbcacb".repeat(20_000) + " INV-7"),
    ] {
        let mut rules = vec![rule; 50];
        rules.push(self::rule(1, "inv-7", true));
        let start = Instant::now();
        let (answers, error) = Rules::new(rules).search(&text, &runner(limit));
        let time = start.elapsed();
        assert!(error.is_none(), "{error:?}");
        assert!(time < Duration::from_secs(8), "{time:?}");
        // One rule alone would take longer. It did not have its whole time, so nobody says
        // that it is slow.
        assert_eq!(answers[49], Answer::NotTried);
        assert!(!answers.contains(&Answer::TooLong), "{answers:?}");
        // Words need no time.
        assert!(is_yes(&answers[50]));
    }
}

/// Five rules that need the same process, with a slow one before them.
fn with_five_good_ones() -> Rules {
    let good = [
        "(?=INV)",
        "(?<=INV-)",
        "(?=omega)",
        "(?!x)gamma",
        "(?=begins)",
    ];
    let patterns = [r"((a+)+)\2$"].into_iter().chain(good);
    Rules::new(patterns.map(|pattern| rule(4, pattern, true)))
}

#[test]
fn a_process_that_dies_takes_only_its_expression_with_it() {
    let folder = mortal_program();
    let limit = Limit::new(Duration::from_mins(1));
    let runner = Runner::new(folder.path().join("mortal"), limit, Stop::new());
    let text = "a".repeat(60) + "!\n" + LETTER;
    let search = std::thread::spawn(move || with_five_good_ones().search(&text, &runner));
    while processes(folder.path()).is_empty() {
        std::thread::sleep(Duration::from_millis(10));
    }
    // It has the text by now, and searches.
    std::thread::sleep(Duration::from_secs(3));
    let process = &processes(folder.path())[0];
    let killed = Command::new("kill").args(["-9", process]).status().unwrap();
    assert!(killed.success());
    let (answers, error) = search.join().unwrap();
    assert!(error.is_none(), "{error:?}");
    assert!(matches!(&answers[0], Answer::Stopped(_)), "{answers:?}");
    assert!(answers[1..].iter().all(is_yes), "{answers:?}");
    assert_eq!(processes(folder.path()).len(), 2);
}

#[test]
fn a_process_that_dies_before_it_has_the_text_is_replaced() {
    let folder = mortal_program();
    let limit = Limit::new(Duration::from_mins(1));
    let runner = Runner::new(folder.path().join("mortal"), limit, Stop::new());
    let rules = Rules::new([rule(4, "(?=INV)", true), rule(4, "(?!x)gamma", true)]);
    // The text does not fit into a pipe, so the process dies while it gets it.
    let text = "x ".repeat(1_000_000) + LETTER;
    for (deaths, has_answers) in [(1, true), (2, true), (3, false)] {
        fs::write(folder.path().join("deaths"), "x\n".repeat(deaths)).unwrap();
        let before = processes(folder.path()).len();
        let (answers, error) = rules.search(&text, &runner);
        assert_eq!(error.is_none(), has_answers, "{error:?}");
        let expected = |answer| match has_answers {
            true => is_yes(answer),
            false => *answer == Answer::NotTried,
        };
        assert!(answers.iter().all(expected), "{answers:?}");
        let started = processes(folder.path()).len() - before;
        assert_eq!(started, deaths + usize::from(has_answers));
    }
}

#[test]
fn a_missing_process_leaves_the_other_rules() {
    let runner = Runner::new(
        "/no/such/program".into(),
        Limit::new(Duration::from_secs(1)),
        Stop::new(),
    );
    let rules = Rules::new([rule(1, "alpha", true), rule(4, "alpha", true)]);
    let (answers, error) = rules.search(LETTER, &runner);
    assert!(is_yes(&answers[0]) && error.is_some());
    assert_eq!(answers[1], Answer::NotTried);
}

#[test]
fn nothing_slow_begins_after_a_stop() {
    let stop = Stop::new();
    let runner = Runner::new(
        env!("CARGO_BIN_EXE_depaper-matching").into(),
        Limit::new(Duration::from_secs(1)),
        stop.clone(),
    );
    let rules = Rules::new([1, 4, 5].map(|number| rule(number, "alpha", true)));
    assert!(rules.search(LETTER, &runner).0.iter().all(is_yes));
    stop.stop();
    let (answers, error) = rules.search(LETTER, &runner);
    assert!(is_yes(&answers[0]) && error.is_none());
    assert_eq!(answers[1..], [Answer::NotTried, Answer::NotTried]);
}
