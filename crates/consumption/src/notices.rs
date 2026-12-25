//! The notifications of Linux about changes in folders.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs::File;
use std::io;
use std::mem::MaybeUninit;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use rustix::fs::inotify::{self, CreateFlags, ReadFlags, Reader, WatchFlags};
use rustix::io::Errno;
use tokio::io::Interest;
use tokio::io::unix::AsyncFd;
use tokio::time::{Instant, sleep_until};

/// A program that writes a large file gives a notification for each block. So
/// they are read only so often.
const PAUSE: Duration = Duration::from_millis(200);

const WATCHED: WatchFlags = WatchFlags::CREATE
    .union(WatchFlags::MODIFY)
    .union(WatchFlags::CLOSE_WRITE)
    .union(WatchFlags::MOVED_FROM)
    .union(WatchFlags::MOVED_TO)
    .union(WatchFlags::DELETE)
    .union(WatchFlags::DELETE_SELF)
    .union(WatchFlags::MOVE_SELF)
    .union(WatchFlags::ONLYDIR)
    .union(WatchFlags::EXCL_UNLINK);

/// Where something has happened. Only a look says what is there now.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Notice {
    /// Somebody writes to this file, or it is new.
    Changed(PathBuf),
    /// Nobody can say in another way that a file was away for a moment.
    Gone(PathBuf),
    /// Folders came or went, or notifications are lost.
    Folders,
}

pub(crate) struct Notices {
    queue: Arc<AsyncFd<OwnedFd>>,
    /// The watched folders by the numbers that the system gives them.
    folders: HashMap<i32, PathBuf>,
    next: Instant,
}

/// The folders that are going to be watched. A thread for blocking work makes
/// it.
pub(crate) struct Plan {
    queue: Arc<AsyncFd<OwnedFd>>,
    folders: HashMap<i32, PathBuf>,
    problem: Option<Errno>,
}

impl Notices {
    pub fn open() -> io::Result<Self> {
        let queue = inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC)?;
        #[expect(
            deprecated,
            reason = "the new function is unsafe, because some types can close or change their \
                      descriptor; an `OwnedFd` that nobody changes keeps it open"
        )]
        let queue = AsyncFd::with_interest(queue, Interest::READABLE)?;
        Ok(Self {
            queue: Arc::new(queue),
            folders: HashMap::new(),
            next: Instant::now(),
        })
    }

    pub fn plan(&self) -> Plan {
        Plan {
            queue: Arc::clone(&self.queue),
            folders: HashMap::new(),
            problem: None,
        }
    }

    /// Goes over to the folders of the plan. An error means that some of them
    /// are not watched.
    pub fn follow(&mut self, plan: Plan) -> io::Result<()> {
        for number in self.folders.keys() {
            if !plan.folders.contains_key(number) {
                // It is gone already if somebody has deleted the folder.
                let _ = inotify::remove_watch(self.queue.get_ref(), *number);
            }
        }
        self.folders = plan.folders;
        match plan.problem {
            Some(Errno::NOSPC) => Err(io::Error::other(
                "the limit for watched folders is reached; an administrator can raise it with \
                 fs.inotify.max_user_watches",
            )),
            Some(problem) => Err(problem.into()),
            None => Ok(()),
        }
    }

    /// Waits for the next notifications. Nothing is lost if the caller stops
    /// waiting.
    pub async fn next(&mut self) -> io::Result<Vec<Notice>> {
        loop {
            sleep_until(self.next).await;
            let mut ready = self.queue.readable().await?;
            let mut notices = Vec::new();
            let end = self.read(&mut notices);
            if end == Errno::AGAIN {
                ready.clear_ready();
            }
            self.next = Instant::now() + PAUSE;
            if !notices.is_empty() {
                return Ok(notices);
            }
            if ![Errno::AGAIN, Errno::INTR].contains(&end) {
                return Err(end.into());
            }
        }
    }

    /// Reads until there is nothing more, and returns the reason.
    fn read(&self, notices: &mut Vec<Notice>) -> Errno {
        let mut buffer = [MaybeUninit::uninit(); 1 << 14];
        let mut reader = Reader::new(self.queue.get_ref(), &mut buffer);
        loop {
            let event = match reader.next() {
                Ok(event) => event,
                Err(end) => return end,
            };
            let what = event.events();
            let is_about_folders = ReadFlags::QUEUE_OVERFLOW
                | ReadFlags::UNMOUNT
                | ReadFlags::DELETE_SELF
                | ReadFlags::MOVE_SELF
                | ReadFlags::ISDIR;
            let notice = if what.intersects(is_about_folders) {
                Notice::Folders
            } else if let (Some(folder), Some(name)) =
                (self.folders.get(&event.wd()), event.file_name())
            {
                let path = folder.join(OsStr::from_bytes(name.to_bytes()));
                match what.intersects(ReadFlags::DELETE | ReadFlags::MOVED_FROM) {
                    true => Notice::Gone(path),
                    false => Notice::Changed(path),
                }
            } else {
                // About a folder that is not watched any more.
                continue;
            };
            if notices.last() != Some(&notice) {
                notices.push(notice);
            }
        }
    }
}

impl Plan {
    /// `name` is below the root, which may be a link of the administrator.
    pub fn watch(&mut self, root: &Path, name: &Path) {
        if self.problem.is_some() {
            return;
        }
        let (path, flags) = match name.as_os_str().is_empty() {
            true => (root.into(), WATCHED),
            false => (root.join(name), WATCHED | WatchFlags::DONT_FOLLOW),
        };
        // If a part of the path becomes a link now, this gives hints about a
        // folder of somebody else, and the look at the files refuses them.
        match inotify::add_watch(self.queue.get_ref(), &path, flags) {
            Ok(number) => {
                self.folders.insert(number, name.into());
            }
            // The look at the folder says what is wrong with it. The system takes no
            // path of more than 4,096 bytes, and one such folder must not turn off
            // the others. The next look at everything finds its files.
            Err(
                Errno::NOENT | Errno::NOTDIR | Errno::LOOP | Errno::ACCESS | Errno::NAMETOOLONG,
            ) => {}
            Err(problem) => self.problem = Some(problem),
        }
    }
}

/// Whether the folder is on a network share, or on a file system that a program
/// provides. Then the system does not see what others change there.
pub(crate) fn is_silent(folder: &Path) -> bool {
    const SILENT: [u32; 9] = [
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
    let Ok(system) = File::open(folder).and_then(|folder| Ok(rustix::fs::fstatfs(folder)?)) else {
        return false;
    };
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::unnecessary_cast,
        reason = "the number has 32 bits, in a type that depends on the machine"
    )]
    SILENT.contains(&(system.f_type as u32))
}
