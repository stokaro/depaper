//! Runs one template with an invented document, as the server does it. This is
//! for the tests and for measurements, and not a part of Depaper.

use std::ffi::OsString;
use std::process::ExitCode;
use std::time::Instant;

use depaper_child::CHILD_PROCESS;
use depaper_file_names::{Document, Runner, TASK, child_process};

fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1).peekable();
    if arguments.next_if(|first| first == CHILD_PROCESS).is_some() {
        return match arguments.next() {
            Some(task) if task == TASK => child_process(arguments),
            _ => ExitCode::from(2),
        };
    }
    let arguments: Vec<_> = arguments.map(OsString::into_string).collect();
    let (template, count) = match &arguments[..] {
        [Ok(template)] => (template, Some(1)),
        [Ok(template), Ok(count)] => (template, count.parse().ok()),
        _ => return usage(),
    };
    let (Some(count), Ok(own)) = (count, std::env::current_exe()) else {
        return usage();
    };
    let start = Instant::now();
    let (mut runner, document) = (Runner::new(own), Document::example());
    let mut last = None;
    for _ in 0..count {
        last = Some(runner.name(template, &document, false));
    }
    let time = start.elapsed();
    match last {
        Some(Ok(name)) => println!("{name}"),
        Some(Err(error)) => println!("no name: {error}"),
        None => {}
    }
    println!("{count} names in {time:.1?}");
    ExitCode::SUCCESS
}

fn usage() -> ExitCode {
    eprintln!("usage: depaper-file-names <template> [<how many times>]");
    ExitCode::from(2)
}
