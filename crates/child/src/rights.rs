//! What a child process may still do. It reads the file of a stranger, so a fault in a
//! library must not reach another document, the settings or the network.
//!
//! The process gives up its rights itself, before it becomes the wanted program, and nobody
//! gets them back: not this program, and not the ones that it starts. Two parts of Linux do
//! it, and both need no root. Landlock is for files. seccomp refuses calls that open a
//! connection, and calls that Landlock does not know. A refused call gets an error, so a
//! library can go on where it can.
//!
//! On a kernel without them, or in a container that does not allow them, the work goes on.
//! [`rights_left`] says what works here.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use crate::{CHILD_PROCESS, RIGHTS};

/// The variables with the paths that a program may read begin like this. Arguments would
/// show the names of documents to everybody on the computer.
const READ: &str = "DEPAPER_READ_";

/// What a child process can still do after it has given up its rights.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rights {
    /// It reads files that it does not need.
    pub files: bool,
    /// It opens connections.
    pub network: bool,
}

pub(crate) fn variables(read: &[PathBuf]) -> impl Iterator<Item = (String, OsString)> {
    let paths = read.iter().enumerate();
    paths.map(|(number, path)| (format!("{READ}{number}"), path.into()))
}

/// The variables of this process that [`variables`] made.
pub(crate) fn own_variables() -> Vec<(OsString, PathBuf)> {
    let own = std::env::vars_os().filter(|(name, _)| {
        let name = name.to_str();
        name.is_some_and(|name| name.starts_with(READ))
    });
    own.map(|(name, path)| (name, path.into())).collect()
}

/// Asks a child process what it can do after it has given up its rights. `folder` is empty,
/// and `foreign` is a file in another one.
///
/// # Errors
///
/// If the process does not start or gives no answer.
pub fn rights_left(own: &Path, folder: &Path, foreign: &Path) -> io::Result<Rights> {
    let mut command = Command::new(own);
    command
        .args([CHILD_PROCESS, RIGHTS])
        .arg(foreign)
        .env_clear()
        .current_dir(folder)
        .stdin(Stdio::null());
    let ended = command.output()?;
    let said = String::from_utf8_lossy(&ended.stdout);
    let mut words = said.split_whitespace().map(|word| word == "allowed");
    match (ended.status.success(), words.next(), words.next()) {
        (true, Some(files), Some(network)) => Ok(Rights { files, network }),
        _ => Err(io::Error::other(
            String::from_utf8_lossy(&ended.stderr).into_owned(),
        )),
    }
}

/// The work of a child process with the task [`RIGHTS`]: it gives up its rights, and says
/// what it cannot do any more.
pub fn try_rights(mut arguments: impl Iterator<Item = OsString>) -> ExitCode {
    let Some(foreign) = arguments.next() else {
        eprintln!("the file for the test is missing");
        return ExitCode::from(2);
    };
    let given_up = std::env::current_dir().and_then(|folder| give_up(Some(&folder), &[]));
    if let Err(error) = given_up {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    let word = |is_refused| if is_refused { "refused" } else { "allowed" };
    let files = std::fs::File::open(foreign).is_err();
    let network = std::net::UdpSocket::bind("127.0.0.1:0").is_err();
    println!("{} {}", word(files), word(network));
    ExitCode::SUCCESS
}

/// The process writes only into `folder`, and starts nothing from there. It reads the
/// programs and the data of the system, and `read`.
///
/// # Errors
///
/// The system knows these rights, and did not take them away. A system that does not know
/// them is no error.
#[cfg(target_os = "linux")]
pub(crate) fn give_up(folder: Option<&Path>, read: &[PathBuf]) -> io::Result<()> {
    linux::give_up_files(landlock::ABI::V10, folder, read).map_err(io::Error::other)?;
    linux::refuse_calls()
}

/// Only Linux has these parts, and other systems are for development.
#[cfg(not(target_os = "linux"))]
#[allow(clippy::unnecessary_wraps, reason = "as on Linux")]
pub(crate) fn give_up(_: Option<&Path>, _: &[PathBuf]) -> io::Result<()> {
    Ok(())
}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::BTreeMap;
    use std::io;
    use std::path::{Path, PathBuf};

    use landlock::{
        ABI, Access, AccessFs, AccessNet, BitFlags, RestrictionStatus, Ruleset, RulesetAttr,
        RulesetCreatedAttr, RulesetError, Scope, path_beneath_rules,
    };
    use seccompiler::{BpfProgram, SeccompAction, SeccompFilter, TargetArch};

    /// Programs and libraries. `/usr` as a whole has the documents of the image.
    const PROGRAMS: &[&str] = &[
        "/bin",
        "/gnu/store",
        "/lib",
        "/lib32",
        "/lib64",
        "/nix/store",
        "/opt",
        "/sbin",
        "/usr/bin",
        "/usr/lib",
        "/usr/lib32",
        "/usr/lib64",
        "/usr/libexec",
        "/usr/local/bin",
        "/usr/local/lib",
        "/usr/local/lib64",
        "/usr/local/libexec",
        "/usr/local/sbin",
        "/usr/sbin",
    ];

    /// What programs of the system read. A process sees the memory and the variables of
    /// other ones in `/proc` only with rights that Landlock takes away.
    const DATA: &[&str] = &[
        "/dev/random",
        "/dev/urandom",
        "/dev/zero",
        "/etc/alternatives",
        "/etc/fonts",
        // Without the right to read it, the loader of musl finds no library at all.
        "/etc/ld-musl-aarch64.path",
        "/etc/ld-musl-x86_64.path",
        "/etc/ld.so.cache",
        "/etc/ld.so.conf",
        "/etc/ld.so.conf.d",
        "/etc/localtime",
        "/etc/magic",
        "/etc/magic.mime",
        "/etc/timezone",
        "/proc",
        "/sys/devices/system/cpu",
        "/sys/fs/cgroup",
        "/usr/local/share",
        "/usr/share",
        "/var/cache/fontconfig",
    ];

    const NOWHERE: &str = "/dev/null";

    /// `abi` is the newest version of Landlock that this program knows. An older kernel
    /// leaves out what it does not know.
    pub fn give_up_files(
        abi: ABI,
        folder: Option<&Path>,
        read: &[PathBuf],
    ) -> Result<RestrictionStatus, RulesetError> {
        let look = AccessFs::ReadFile | AccessFs::ReadDir;
        // No link to another place: the server reads the results. No program: nobody made
        // it for this work.
        let change = AccessFs::WriteFile
            | AccessFs::Truncate
            | AccessFs::MakeReg
            | AccessFs::MakeDir
            | AccessFs::RemoveFile
            | AccessFs::RemoveDir
            | AccessFs::Refer;
        let known = |rights: BitFlags<AccessFs>| rights & AccessFs::from_all(abi);
        let mut rules = Ruleset::default().handle_access(AccessFs::from_all(abi))?;
        let network = AccessNet::from_all(abi);
        if !network.is_empty() {
            rules = rules.handle_access(network)?;
        }
        let scopes = Scope::from_all(abi);
        if !scopes.is_empty() {
            rules = rules.scope(scopes)?;
        }
        // Some of the places in `read` are programs too.
        rules
            .create()?
            .add_rules(path_beneath_rules(
                PROGRAMS,
                known(look | AccessFs::Execute),
            ))?
            .add_rules(path_beneath_rules(read, known(look | AccessFs::Execute)))?
            .add_rules(path_beneath_rules(DATA, known(look)))?
            .add_rules(path_beneath_rules(
                [NOWHERE],
                known(look | AccessFs::WriteFile),
            ))?
            .add_rules(path_beneath_rules(folder, known(look | change)))?
            .restrict_self()
    }

    /// Calls that no program for documents needs. The first ones reach other computers and
    /// processes. The others change a file by its path, and Landlock does not ask for a
    /// right then, or only on a newer kernel.
    ///
    /// The other way, a list of what is allowed, would break with the next version of a
    /// library.
    fn refused() -> Vec<i64> {
        // They have the same number on each kind of processor.
        const SETXATTRAT: i64 = 463;
        const REMOVEXATTRAT: i64 = 466;
        const FILE_SETATTR: i64 = 469;
        const FCHMODAT2: i64 = 452;
        let calls = vec![
            libc::SYS_socket,
            libc::SYS_io_uring_setup,
            libc::SYS_ptrace,
            libc::SYS_process_vm_readv,
            libc::SYS_process_vm_writev,
            libc::SYS_pidfd_getfd,
            libc::SYS_truncate,
            libc::SYS_fchmodat,
            libc::SYS_fchownat,
            libc::SYS_utimensat,
            libc::SYS_setxattr,
            libc::SYS_lsetxattr,
            libc::SYS_removexattr,
            libc::SYS_lremovexattr,
            FCHMODAT2,
            SETXATTRAT,
            REMOVEXATTRAT,
            FILE_SETATTR,
        ];
        #[cfg(target_arch = "x86_64")]
        let calls = {
            /// The same calls for programs with short addresses.
            const X32: i64 = 0x4000_0000;
            let old = [
                libc::SYS_chmod,
                libc::SYS_chown,
                libc::SYS_lchown,
                libc::SYS_utime,
                libc::SYS_utimes,
                libc::SYS_futimesat,
            ];
            let calls = calls.into_iter().chain(old);
            calls.flat_map(|call| [call, call | X32]).collect()
        };
        calls
    }

    pub fn refuse_calls() -> io::Result<()> {
        // The library has rules for the usual processors only.
        let Ok(processor) = TargetArch::try_from(std::env::consts::ARCH) else {
            return Ok(());
        };
        let calls = refused().into_iter().map(|call| (call, Vec::new()));
        let answer = SeccompAction::Errno(libc::EPERM.cast_unsigned());
        let calls: BTreeMap<_, _> = calls.collect();
        let filter = SeccompFilter::new(calls, SeccompAction::Allow, answer, processor);
        let program = filter.and_then(BpfProgram::try_from);
        let applied = seccompiler::apply_filter(&program.map_err(io::Error::other)?);
        match applied {
            // The kernel has no such filters.
            Err(seccompiler::Error::Seccomp(error))
                if matches!(error.raw_os_error(), Some(libc::ENOSYS | libc::EINVAL)) =>
            {
                Ok(())
            }
            applied => applied.map_err(io::Error::other),
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::fs;
    use std::io::ErrorKind::PermissionDenied;
    use std::net::{TcpListener, TcpStream, UdpSocket};
    use std::os::unix::fs::{PermissionsExt, chown, symlink};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::time::SystemTime;

    use landlock::{ABI, RulesetStatus};

    use super::*;

    /// Only the thread of the test gives up its rights.
    fn in_thread<T: Send>(work: impl FnOnce() -> T + Send) -> T {
        std::thread::scope(|scope| scope.spawn(work).join().unwrap())
    }

    fn knows_landlock() -> bool {
        let status = in_thread(|| linux::give_up_files(ABI::V1, None, &[]).unwrap());
        let knows = status.ruleset != RulesetStatus::NotEnforced;
        if !knows {
            eprintln!("this kernel has no Landlock, so its part is not tested");
        }
        knows
    }

    /// The folder of the process, a document that it may read, and one of somebody else.
    struct Place {
        folder: tempfile::TempDir,
    }

    impl Place {
        fn new() -> Self {
            let folder = tempfile::tempdir().unwrap();
            let place = Self { folder };
            for name in ["own", "document", "other"] {
                fs::create_dir(place.path(name)).unwrap();
            }
            for name in ["own/a", "document/a", "other/a", "other/b"] {
                fs::write(place.path(name), name).unwrap();
            }
            place
        }

        fn path(&self, name: &str) -> PathBuf {
            self.folder.path().join(name)
        }

        fn read(&self) -> [PathBuf; 1] {
            [self.path("document/a")]
        }
    }

    /// Everything that a process may not do with files.
    fn assert_files_are_closed(place: &Place) {
        let path = |name: &str| place.path(name);
        let refused = |what: &str, result: io::Result<()>| {
            let error = result.expect_err(what);
            // A link to another folder has an error of its own.
            let is_refusal = error.kind() == PermissionDenied || error.raw_os_error() == Some(18);
            assert!(is_refusal, "{what}: {error}");
        };
        refused("read", fs::read(path("other/a")).map(drop));
        refused("list", fs::read_dir(path("other")).map(drop));
        refused("list the root", fs::read_dir("/").map(drop));
        refused("settings", fs::read("/etc/passwd").map(drop));
        refused("write", fs::write(path("other/a"), "x"));
        refused("write the document", fs::write(path("document/a"), "x"));
        refused("create", fs::write(path("other/c"), "x"));
        refused("remove", fs::remove_file(path("other/b")));
        refused("rename", fs::rename(path("own/a"), path("other/c")));
        refused("take", fs::rename(path("other/a"), path("own/c")));
        refused("link", fs::hard_link(path("other/a"), path("own/c")));
        refused(
            "link the document",
            fs::hard_link(path("document/a"), path("own/c")),
        );
        refused("point", symlink(path("other/a"), path("own/c")));
        let script = path("own/script");
        fs::write(&script, "#!/bin/sh\n").unwrap();
        refused("start", Command::new(&script).status().map(drop));
        let parent = format!("/proc/{}/environ", std::os::unix::process::parent_id());
        refused("variables", fs::read(parent).map(drop));

        assert_eq!(
            fs::read_to_string(path("document/a")).unwrap(),
            "document/a"
        );
        fs::write(path("own/b"), "x").unwrap();
        fs::rename(path("own/b"), path("own/d")).unwrap();
        fs::remove_file(path("own/d")).unwrap();
        fs::write("/dev/null", "x").unwrap();
        assert!(Command::new("true").status().unwrap().success());
    }

    #[test]
    fn a_process_reaches_no_other_file() {
        if !knows_landlock() {
            return;
        }
        let place = Place::new();
        // The script of the test is made before, with the right to start it.
        fs::write(place.path("own/script"), "").unwrap();
        fs::set_permissions(place.path("own/script"), PermissionsExt::from_mode(0o755)).unwrap();
        // The second one is what the first kernel with Landlock does.
        for abi in [ABI::V10, ABI::V1] {
            in_thread(|| {
                linux::give_up_files(abi, Some(&place.path("own")), &place.read()).unwrap();
                assert_files_are_closed(&place);
                // A second process gives up its rights inside of the first one.
                linux::give_up_files(abi, Some(&place.path("own")), &place.read()).unwrap();
                assert_files_are_closed(&place);
            });
        }
        assert_eq!(
            fs::read_to_string(place.path("other/a")).unwrap(),
            "other/a"
        );
    }

    #[test]
    fn a_process_opens_no_connection_and_changes_no_file_by_its_path() {
        let place = Place::new();
        let own = place.path("own/a");
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = server.local_addr().unwrap();
        let local = place.path("other/socket");
        let _local = UnixListener::bind(&local).unwrap();
        in_thread(|| {
            linux::refuse_calls().unwrap();
            let refused = |what: &str, result: io::Result<()>| {
                let error = result.expect_err(what);
                assert_eq!(error.raw_os_error(), Some(libc::EPERM), "{what}: {error}");
            };
            refused("connect", TcpStream::connect(address).map(drop));
            refused("listen", TcpListener::bind("127.0.0.1:0").map(drop));
            refused("send", UdpSocket::bind("127.0.0.1:0").map(drop));
            refused("a local socket", UnixStream::connect(&local).map(drop));
            refused(
                "rights",
                fs::set_permissions(&own, PermissionsExt::from_mode(0o777)),
            );
            refused("owner", chown(&own, Some(1), None));
            // The program knows the file that it has opened.
            let file = fs::File::options().write(true).open(&own).unwrap();
            file.set_len(1).unwrap();
            file.set_permissions(PermissionsExt::from_mode(0o600))
                .unwrap();
            refused("time", file.set_modified(SystemTime::UNIX_EPOCH));
            // A program after this one has no more rights.
            let line = "chmod 777 \"$0\" 2>&1; echo \"$?\"";
            let ended = Command::new("sh")
                .args(["-c", line])
                .arg(&own)
                .output()
                .unwrap();
            let said = String::from_utf8(ended.stdout).unwrap();
            assert!(
                said.contains("not permitted") && said.ends_with("1\n"),
                "{said}"
            );
        });
        // The other threads go on as before.
        TcpStream::connect(address).unwrap();
        assert_eq!(fs::read(&own).unwrap(), b"o");
    }

    #[test]
    fn a_file_behind_a_link_can_be_read() {
        if !knows_landlock() {
            return;
        }
        let place = Place::new();
        symlink(place.path("other/a"), place.path("link")).unwrap();
        in_thread(|| {
            let read = [place.path("link"), place.path("missing")];
            linux::give_up_files(ABI::V10, Some(&place.path("own")), &read).unwrap();
            assert_eq!(fs::read_to_string(place.path("link")).unwrap(), "other/a");
            assert!(fs::read(place.path("other/b")).is_err());
        });
    }
}
