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

use crate::start::start;
use crate::{CHILD_PROCESS, RIGHTS};

/// The variables with the paths that a program may read begin like this. Arguments would
/// show the names of documents to everybody on the computer.
const READ: &str = "DEPAPER_READ_";

/// What a child process can still do after it has given up its rights.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rights {
    /// It reads files that it does not need.
    pub files: bool,
    /// It reads these folders, although others are closed. They are at a place with programs.
    pub folders: Vec<PathBuf>,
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
/// `foreign` is a file in another one, and `closed` are folders that no program needs. A
/// program may read what is in `read`.
///
/// # Errors
///
/// If the process does not start or gives no answer.
pub fn rights_left(
    own: &Path,
    folder: &Path,
    foreign: &Path,
    closed: &[&Path],
    read: &[PathBuf],
) -> io::Result<Rights> {
    let mut command = Command::new(own);
    command
        .args([CHILD_PROCESS, RIGHTS])
        .arg(foreign)
        .args(closed)
        .env_clear()
        .envs(variables(read))
        .current_dir(folder)
        .stdin(Stdio::null());
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let ended = start(command)?.wait_with_output()?;
    let said = String::from_utf8_lossy(&ended.stdout);
    let words: Vec<_> = said
        .split_whitespace()
        .map(|word| word == ALLOWED)
        .collect();
    match &*words {
        [network, files, folders @ ..]
            if ended.status.success() && folders.len() == closed.len() =>
        {
            let folders = closed.iter().zip(folders).filter(|(_, is_open)| **is_open);
            Ok(Rights {
                files: *files,
                folders: folders.map(|(folder, _)| folder.to_path_buf()).collect(),
                network: *network,
            })
        }
        _ => Err(io::Error::other(
            String::from_utf8_lossy(&ended.stderr).into_owned(),
        )),
    }
}

const ALLOWED: &str = "allowed";

/// The work of a child process with the task [`RIGHTS`]: it gives up its rights, and says
/// for the network and for each path whether it can still use it.
pub fn try_rights(foreign: impl Iterator<Item = OsString>) -> ExitCode {
    let read: Vec<_> = own_variables().into_iter().map(|(_, path)| path).collect();
    let given_up = std::env::current_dir().and_then(|folder| give_up(Some(&folder), &read));
    if let Err(error) = given_up {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    let network = std::net::UdpSocket::bind("127.0.0.1:0").is_ok();
    // A folder can be opened too, and this needs the right to list it.
    let files = foreign.map(|path| std::fs::File::open(path).is_ok());
    let words = std::iter::once(network).chain(files);
    let words: Vec<_> = words
        .map(|is_open| if is_open { ALLOWED } else { "refused" })
        .collect();
    println!("{}", words.join(" "));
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
    match refuses_calls() {
        true => Ok(()),
        false => refuse_calls(),
    }
}

/// Only Linux has these parts, and other systems are for development.
#[cfg(not(target_os = "linux"))]
#[allow(clippy::unnecessary_wraps, reason = "as on Linux")]
pub(crate) fn give_up(_: Option<&Path>, _: &[PathBuf]) -> io::Result<()> {
    Ok(())
}

#[cfg(target_os = "linux")]
pub(crate) use linux::{refuse_calls, refuses_calls};

#[cfg(not(target_os = "linux"))]
#[allow(clippy::unnecessary_wraps, reason = "as on Linux")]
pub(crate) fn refuse_calls() -> io::Result<()> {
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn refuses_calls() -> bool {
    false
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
    use rustix::io::Errno;
    use rustix::process::{Resource, getpid, getrlimit, prlimit};
    use seccompiler::{
        BackendError, BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition,
        SeccompFilter, SeccompRule, TargetArch,
    };

    /// Programs and libraries. `/usr` as a whole has the documents of the image, and an
    /// installation without a container can have its documents below `/opt`.
    const PROGRAMS: &[&str] = &[
        "/bin",
        "/gnu/store",
        "/lib",
        "/lib32",
        "/lib64",
        "/nix/store",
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
    /// processes, or make memory that stays after the end of the process. The next ones
    /// take time away from another process of this user. The others change a file by its path, or change what everybody may do with it.
    /// For that, the right to read it is enough, so a program could close the original for
    /// the server. Landlock does not ask for a right for these calls, or only on a newer
    /// kernel.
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
            libc::SYS_socketpair,
            libc::SYS_io_uring_setup,
            libc::SYS_ptrace,
            libc::SYS_process_vm_readv,
            libc::SYS_process_vm_writev,
            libc::SYS_pidfd_getfd,
            libc::SYS_shmget,
            libc::SYS_msgget,
            libc::SYS_semget,
            libc::SYS_mq_open,
            libc::SYS_sched_setaffinity,
            libc::SYS_sched_setattr,
            libc::SYS_sched_setparam,
            libc::SYS_sched_setscheduler,
            libc::SYS_ioprio_set,
            libc::SYS_truncate,
            libc::SYS_fchmodat,
            libc::SYS_fchown,
            libc::SYS_fchownat,
            libc::SYS_utimensat,
            libc::SYS_setxattr,
            libc::SYS_lsetxattr,
            libc::SYS_fsetxattr,
            libc::SYS_removexattr,
            libc::SYS_lremovexattr,
            libc::SYS_fremovexattr,
            FCHMODAT2,
            SETXATTRAT,
            REMOVEXATTRAT,
            FILE_SETATTR,
        ];
        #[cfg(target_arch = "x86_64")]
        let calls = {
            /// `ptrace`, `process_vm_readv` and `process_vm_writev` have other numbers for
            /// programs with short addresses.
            const OTHERS: [i64; 3] = [X32 | 521, X32 | 539, X32 | 540];
            let old = [
                libc::SYS_chmod,
                libc::SYS_chown,
                libc::SYS_lchown,
                libc::SYS_utime,
                libc::SYS_utimes,
                libc::SYS_futimesat,
            ];
            let calls = calls.into_iter().chain(old);
            let calls = calls.flat_map(|call| [call, call | X32]);
            calls.chain(OTHERS).collect()
        };
        calls
    }

    /// The same calls for programs with short addresses. Not all kernels have them.
    #[cfg(target_arch = "x86_64")]
    const X32: i64 = 0x4000_0000;

    /// Calls that are refused if this argument, named by its position, is not this value.
    fn refused_unless() -> Vec<(i64, u8, u64)> {
        let calls = vec![
            // A process sets its own limits and its own priority. 0 is itself, and for the
            // priority, the first 0 is `PRIO_PROCESS` and not all processes of a user.
            (libc::SYS_prlimit64, 0, 0),
            (libc::SYS_setpriority, 0, 0),
            (libc::SYS_setpriority, 1, 0),
            (libc::SYS_fchmod, 1, OWN_FOLDER),
        ];
        #[cfg(target_arch = "x86_64")]
        let calls = {
            let calls = calls.into_iter();
            let both = |(call, place, value)| [(call, place, value), (call | X32, place, value)];
            calls.flat_map(both).collect()
        };
        calls
    }

    /// The mode of the folders that ArcForge makes for its work. It makes them with this
    /// mode, and then sets it once more.
    const OWN_FOLDER: u64 = 0o700;

    fn argument(
        place: u8,
        operator: SeccompCmpOp,
        value: u64,
    ) -> Result<SeccompRule, BackendError> {
        let length = SeccompCmpArgLen::Dword;
        SeccompRule::new(vec![SeccompCondition::new(place, length, operator, value)?])
    }

    /// Everything else is allowed.
    fn filter(
        calls: BTreeMap<i64, Vec<SeccompRule>>,
        error: u32,
        processor: TargetArch,
    ) -> Result<BpfProgram, BackendError> {
        let answer = SeccompAction::Errno(error);
        SeccompFilter::new(calls, SeccompAction::Allow, answer, processor)?.try_into()
    }

    /// The first program answers that a call has worked, and nothing happens. The second one
    /// refuses calls.
    fn filters(processor: TargetArch) -> Result<[BpfProgram; 2], BackendError> {
        let sets_same_mode = vec![argument(1, SeccompCmpOp::Eq, OWN_FOLDER)?];
        let done = BTreeMap::from([
            #[cfg(target_arch = "x86_64")]
            (libc::SYS_fchmod | X32, sets_same_mode.clone()),
            (libc::SYS_fchmod, sets_same_mode),
        ]);
        // Without a rule, a call is refused with all arguments. One rule of several is enough.
        let calls = refused().into_iter().map(|call| (call, Vec::new()));
        let mut calls: BTreeMap<_, _> = calls.collect();
        for (call, place, value) in refused_unless() {
            let differs = argument(place, SeccompCmpOp::Ne, value)?;
            calls.entry(call).or_default().push(differs);
        }
        Ok([
            filter(done, 0, processor)?,
            filter(calls, libc::EPERM.cast_unsigned(), processor)?,
        ])
    }

    /// Whether this thread has the filter already, from the thread or the process that
    /// started it.
    pub fn refuses_calls() -> bool {
        let limits = getrlimit(Resource::Core);
        // This sets what is there already. The filter does not know that the number of this
        // process is not another process.
        prlimit(Some(getpid()), Resource::Core, limits) == Err(Errno::PERM)
    }

    /// The filter holds for this thread, and for every thread and process that it starts.
    pub fn refuse_calls() -> io::Result<()> {
        // The library has rules for the usual processors only.
        let Ok(processor) = TargetArch::try_from(std::env::consts::ARCH) else {
            return Ok(());
        };
        for program in filters(processor).map_err(io::Error::other)? {
            match seccompiler::apply_filter(&program) {
                // The kernel has no such filters, or the container does not allow them.
                Err(seccompiler::Error::Seccomp(error))
                    if matches!(
                        error.raw_os_error(),
                        Some(libc::ENOSYS | libc::EINVAL | libc::EPERM | libc::EACCES)
                    ) =>
                {
                    return Ok(());
                }
                applied => applied.map_err(io::Error::other)?,
            }
        }
        Ok(())
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::fs;
    use std::io::ErrorKind::PermissionDenied;
    use std::net::{TcpListener, TcpStream, UdpSocket};
    use std::os::unix::fs::{PermissionsExt, chown, fchown, symlink};
    use std::os::unix::net::{UnixDatagram, UnixListener, UnixStream};
    use std::time::SystemTime;

    use landlock::{ABI, RulesetStatus};
    use rustix::process::Resource;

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
    fn a_process_opens_no_connection_and_changes_nothing_of_others() {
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
            refused("time", file.set_modified(SystemTime::UNIX_EPOCH));
            // For these, it is enough to read a file.
            let document = fs::File::open(place.path("document/a")).unwrap();
            let mode = || document.metadata().unwrap().permissions().mode();
            let before = mode();
            for mode in [0, 0o600, 0o644, 0o777] {
                let mode = PermissionsExt::from_mode(mode);
                refused("rights of a document", document.set_permissions(mode));
            }
            // This one says that it has worked, for the folders of ArcForge.
            let of_folder = PermissionsExt::from_mode(0o700);
            document.set_permissions(of_folder).unwrap();
            assert_eq!(mode(), before);
            refused("owner of a document", fchown(&document, Some(1), None));
            refused("a pair of sockets", UnixDatagram::pair().map(drop));
            // Its own limits are its own business, and the ones of the server are not.
            let limits = || rustix::process::getrlimit(Resource::Nofile);
            rustix::process::setrlimit(Resource::Nofile, limits()).unwrap();
            let server = rustix::process::getppid();
            let limits = rustix::process::prlimit(server, Resource::Nofile, limits());
            refused("limits of the server", limits.map(drop).map_err(Into::into));
            let priority = rustix::process::setpriority_process(server, 19);
            refused("priority of the server", priority.map_err(Into::into));
            // All processes of this user, also the ones that nobody has named.
            let priority = rustix::process::setpriority_user(rustix::process::Uid::ROOT, 19);
            refused("priority of a user", priority.map_err(Into::into));
            rustix::process::setpriority_process(None, 19).unwrap();
            // This memory would stay after the end of the program.
            let memory = Command::new("ipcmk").args(["-M", "1"]).output().unwrap();
            assert!(!memory.status.success(), "{memory:?}");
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
