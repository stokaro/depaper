use std::fs::Metadata;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

/// Tells a file from another one that has the same path later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileIdentity {
    device: u64,
    inode: u64,
}

impl FileIdentity {
    /// The file that is at this path now. This function must not open it: when
    /// a process closes a file, it loses all its locks on this file, also the
    /// ones that SQLite needs.
    pub async fn at(path: &Path) -> io::Result<Self> {
        Ok(Self::of(&tokio::fs::metadata(path).await?))
    }

    pub fn of(metadata: &Metadata) -> Self {
        Self {
            device: metadata.dev(),
            inode: metadata.ino(),
        }
    }
}
