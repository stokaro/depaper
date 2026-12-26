//! Tries rules with a text, as the server does it. This is for the tests and for
//! measurements, and not a part of Depaper.
//!
//! The rules come from the standard input, one in each line: the number of the algorithm in
//! the API, `i` or `-` for the case, and the pattern.

use std::io::{self, BufRead};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use depaper_child::CHILD_PROCESS;
use depaper_matching::{Algorithm, Answer, Limit, Rule, Rules, Runner, Stop, TASK, child_process};

fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1).peekable();
    if arguments.next_if(|first| first == CHILD_PROCESS).is_some() {
        return match arguments.next() {
            Some(task) if task == TASK => child_process(arguments),
            _ => ExitCode::from(2),
        };
    }
    let text = arguments
        .next()
        .and_then(|path| std::fs::read_to_string(path).ok());
    let rules: Option<Vec<_>> = io::stdin()
        .lock()
        .lines()
        .map(|line| read(&line.ok()?))
        .collect();
    let (Some(text), Some(rules), Ok(own)) = (text, rules, std::env::current_exe()) else {
        eprintln!("usage: depaper-matching <file with the text> < <file with the rules>");
        return ExitCode::from(2);
    };
    let patterns: Vec<_> = rules.iter().map(|rule| rule.pattern.clone()).collect();
    let runner = Runner::new(own, Limit::new(Duration::from_millis(100)), Stop::new());
    let start = Instant::now();
    let rules = Rules::new(rules);
    let prepared = start.elapsed();
    let (answers, error) = rules.search(&text, &runner);
    for (pattern, answer) in patterns.iter().zip(answers) {
        match answer {
            Answer::No => {}
            Answer::Yes(reason) => println!("yes: {reason}"),
            other => println!("{pattern:?}: {other:?}"),
        }
    }
    if let Some(error) = error {
        println!("no answer: {error}");
    }
    println!("prepared in {prepared:.1?}, all in {:.1?}", start.elapsed());
    ExitCode::SUCCESS
}

fn read(line: &str) -> Option<Rule> {
    let (algorithm, rest) = line.split_once(' ')?;
    let (case, pattern) = rest.split_once(' ')?;
    let algorithm = match algorithm {
        "1" => Algorithm::AnyWord,
        "2" => Algorithm::AllWords,
        "3" => Algorithm::ExactText,
        "4" => Algorithm::Expression,
        "5" => Algorithm::SimilarText,
        _ => return None,
    };
    Some(Rule {
        algorithm,
        pattern: pattern.into(),
        ignores_case: case == "i",
    })
}
