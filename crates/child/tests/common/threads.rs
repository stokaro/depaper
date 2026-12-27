//! What the threads of child processes may still do. Each program that is a child process
//! has a test with this: a fault in one thread can use all others, because they share their
//! memory.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// What the system says about a process or a thread, for example its parent.
fn field(folder: &Path, name: &str) -> Option<u32> {
    let status = fs::read_to_string(folder.join("status")).ok()?;
    let mut lines = status.lines();
    let line = lines.find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))?;
    line.trim().parse().ok()
}

fn numbers_in(folder: &Path) -> Vec<(u32, PathBuf)> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let numbers = entries.filter_map(|entry| {
        let number = entry.file_name().to_str()?.parse().ok()?;
        Some((number, entry.path()))
    });
    numbers.collect()
}

/// Looks at the child processes of the test and at the programs that these have started, as
/// far as they have more than one thread. Each thread must have more filters for calls than
/// the test itself, and the same number as the others: Docker gives one to every process, so
/// only the number tells something. Returns the largest number of threads.
pub fn check_threads_of_child_processes() -> usize {
    const FILTERS: &str = "Seccomp_filters";
    let own = field(Path::new("/proc/self"), FILTERS).expect("the kernel is too old");
    let processes = numbers_in(Path::new("/proc"));
    let programs = processes.iter().filter_map(|(process, folder)| {
        let program = fs::read_to_string(folder.join("cmdline")).ok()?;
        Some((*process, (field(folder, "PPid")?, program)))
    });
    let programs: BTreeMap<_, _> = programs.collect();
    let is_child_process = |process: &u32| {
        let next = |process: &u32| programs.get(process).map(|(parent, _)| *parent);
        let line: Vec<_> = std::iter::successors(Some(*process), next)
            .take_while(|process| *process != std::process::id())
            .collect();
        // Without the test above it, the line goes up to the first process, which has none.
        let is_below = line.last().and_then(next) == Some(std::process::id());
        let mut line = line.iter().filter_map(|process| programs.get(process));
        is_below && line.any(|(_, program)| program.split('\0').nth(1) == Some("child-process"))
    };
    let mut most = 0;
    for (process, folder) in &processes {
        if !is_child_process(process) {
            continue;
        }
        let threads = numbers_in(&folder.join("task"));
        let filters = threads
            .iter()
            .filter_map(|(_, thread)| field(thread, FILTERS));
        let filters: Vec<_> = filters.collect();
        if filters.len() > 1 {
            let are_same = filters
                .iter()
                .all(|number| *number == filters[0] && *number > own);
            let program = &programs[process].1;
            assert!(are_same, "{filters:?} and {own} in the test: {program:?}");
            most = most.max(filters.len());
        }
    }
    most
}
