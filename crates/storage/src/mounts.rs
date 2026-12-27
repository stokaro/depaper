//! Tells apart what is mounted at one place, now and later.

use std::fs::File;
use std::os::fd::AsFd;
use std::path::Path;

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::fstatfs;

const TABLE: &str = "/proc/self/mountinfo";

/// Tells when something was mounted or unmounted.
#[derive(Debug)]
pub(crate) struct MountTable(Option<File>);

impl Default for MountTable {
    fn default() -> Self {
        Self(File::open(TABLE).ok())
    }
}

impl MountTable {
    /// Whether this was since the last question. Linux says it once for each change. If
    /// nobody can read the table, as on another system, the answer is always yes.
    pub fn has_changed(&mut self) -> bool {
        let Some(table) = &self.0 else {
            return true;
        };
        let now = Timespec::default();
        let mut table = [PollFd::new(table, PollFlags::PRI)];
        poll(&mut table, Some(&now)).is_err() || !table[0].revents().is_empty()
    }

    /// An unbound socket has no events. A regular file can report POLLPRI on macOS.
    #[cfg(test)]
    pub fn that_is_quiet() -> Self {
        let socket = std::os::unix::net::UnixDatagram::unbound().unwrap();
        Self(Some(std::os::fd::OwnedFd::from(socket).into()))
    }

    /// The other side of this pipe is closed, and `poll` says it each time.
    #[cfg(test)]
    pub fn that_changes() -> Self {
        let (_, writer) = std::io::pipe().unwrap();
        Self(Some(std::os::fd::OwnedFd::from(writer).into()))
    }
}

/// Whether an open file or folder is on a network share, or on a file system that a
/// program provides. Then the system does not see what others change there, and the times
/// come from the clock of another computer. Only Linux can tell it.
pub fn is_remote(file: impl AsFd) -> bool {
    const REMOTE: [u32; 9] = [
        0x6969,      // NFS
        0x517b,      // SMB
        0xff53_4d42, // CIFS
        0xfe53_4d42, // SMB2
        0x0102_1997, // 9P
        0x00c3_6400, // Ceph
        0x5346_414f, // AFS
        0x786f_4256, // shared folders of VirtualBox
        0x6573_5546, // FUSE, with the shared folders of Docker Desktop
    ];
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::unnecessary_cast,
        reason = "the number has 32 bits, in a type that depends on the machine"
    )]
    fstatfs(file).is_ok_and(|system| REMOTE.contains(&(system.f_type as u32)))
}

/// The number of the mount that this path leads to now. Unlike every look at the path
/// itself, this comes back also when a network share hangs. While a thread hangs in a
/// mount, no other one gets its number. Links in the path are not followed, and not every
/// system can tell it.
pub fn mount_of(path: &Path) -> Option<u64> {
    mount_in(&std::fs::read(TABLE).ok()?, path)
}

/// `list` has one line for each mount, in the order in which they came.
fn mount_in(list: &[u8], path: &Path) -> Option<u64> {
    let mounts = list.split(|byte| *byte == b'\n').filter_map(|line| {
        let mut words = line.split(|byte| *byte == b' ');
        let number = str::from_utf8(words.next()?).ok()?.parse().ok()?;
        let place = unescaped(words.nth(3)?);
        path.starts_with(&place).then(|| (place.len(), number))
    });
    // The last one of several at one place hides the others.
    let nearest = mounts.max_by_key(|(length, _): &(usize, u64)| *length);
    nearest.map(|(_, number)| number)
}

/// The kernel writes a space and some other signs as `\040`.
fn unescaped(word: &[u8]) -> std::ffi::OsString {
    use std::os::unix::ffi::OsStringExt;

    let mut parts = word.split(|byte| *byte == b'\\');
    let mut path = parts.next().unwrap_or_default().to_vec();
    for part in parts {
        let digits = part.get(..3).and_then(|digits| str::from_utf8(digits).ok());
        let byte = digits.and_then(|digits| u8::from_str_radix(digits, 8).ok());
        path.extend(byte);
        path.extend(part.get(3..).unwrap_or_default());
    }
    std::ffi::OsString::from_vec(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_leads_to_the_last_mount_at_the_nearest_place() {
        let list = br"21 1 8:1 / / rw - ext4 /dev/sda1 rw
30 21 0:40 / /mnt/new\040papers rw shared:1 - cifs //nas/papers rw
31 21 8:1 /srv /mnt rw - ext4 /dev/sda1 rw
32 21 0:41 / /consume rw - nfs4 nas:/old rw
40 21 0:42 / /consume rw - nfs4 nas:/new rw
";
        for (path, number) in [
            ("/", 21),
            ("/consumed", 21),
            ("/mnt/new", 31),
            ("/mnt/new papers/2024", 30),
            ("/consume", 40),
            ("/consume/a", 40),
        ] {
            assert_eq!(mount_in(list, path.as_ref()), Some(number), "{path}");
        }
        assert_eq!(mount_in(b"", "/".as_ref()), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_table_has_the_number_of_an_open_folder() {
        use std::os::fd::AsRawFd;

        for path in ["/", "/proc", "/dev/shm"] {
            let folder = File::open(path).unwrap();
            let facts = format!("/proc/self/fdinfo/{}", folder.as_raw_fd());
            let facts = std::fs::read_to_string(facts).unwrap();
            let number = facts.lines().find_map(|line| line.strip_prefix("mnt_id:"));
            let number = number.unwrap().trim().parse().unwrap();
            assert_eq!(mount_of(path.as_ref()), Some(number), "{path}");
        }
    }

    #[test]
    fn a_table_says_whether_it_has_changed() {
        assert_eq!(
            MountTable::default().has_changed(),
            !cfg!(target_os = "linux")
        );
        assert!(!MountTable::that_is_quiet().has_changed());
        for mut table in [MountTable::that_changes(), MountTable(None)] {
            assert!(table.has_changed() && table.has_changed());
        }
    }
}
