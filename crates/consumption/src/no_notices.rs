//! Only Linux has the notifications. Other systems are for development, and
//! there the watcher looks at the folder now and then.

use std::io;
use std::path::{Path, PathBuf};

/// See the module for Linux.
#[allow(dead_code, reason = "only Linux tells the watcher about files")]
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Notice {
    Changed(PathBuf),
    Gone(PathBuf),
    Folders,
}

pub(crate) struct Notices;

pub(crate) struct Plan;

impl Notices {
    pub fn open() -> io::Result<Self> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn plan(&self) -> Plan {
        Plan
    }

    #[allow(
        clippy::unused_self,
        clippy::needless_pass_by_value,
        reason = "as on Linux"
    )]
    pub fn follow(&mut self, _: Plan) -> io::Result<()> {
        Ok(())
    }

    pub async fn next(&mut self) -> io::Result<Vec<Notice>> {
        std::future::pending().await
    }
}

impl Plan {
    pub fn watch(&mut self, _: &Path, _: &Path) {}
}

pub(crate) fn is_silent(_: &Path) -> bool {
    false
}
