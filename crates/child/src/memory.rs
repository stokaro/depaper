//! How much memory there is.

use std::fs;

/// The memory in bytes that this program and its child processes can have together: that of
/// the computer, or the limit of the container if it is lower. Nothing if the system does
/// not say it.
pub fn memory() -> Option<u64> {
    let read = |path| fs::read_to_string(path).ok();
    // The second one is the older form. Without a limit, they have a word or a huge number.
    let limits = [
        "/sys/fs/cgroup/memory.max",
        "/sys/fs/cgroup/memory/memory.limit_in_bytes",
    ];
    let limits = limits.into_iter().filter_map(read);
    let limits = limits.filter_map(|limit| limit.trim().parse().ok());
    limits.chain(read("/proc/meminfo").and_then(total)).min()
}

/// Reads a line such as `MemTotal:       16384000 kB`.
fn total(text: String) -> Option<u64> {
    let line = text
        .lines()
        .find_map(|line| line.strip_prefix("MemTotal:"))?;
    let kilobytes: u64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
    kilobytes.checked_mul(1024)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_says_how_much_there_is() {
        let text = "MemFree: 12 kB\nMemTotal:        2000000 kB\n";
        assert_eq!(total(text.into()), Some(2_048_000_000));
        assert_eq!(total("MemFree: 12 kB\n".into()), None);
        if cfg!(target_os = "linux") {
            assert!(memory().unwrap() > 1 << 20);
        }
    }
}
