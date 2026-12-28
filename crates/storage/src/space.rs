//! The space in the file system of a folder.

use std::path::Path;

use rustix::fs::{Access, StatVfsMountFlags, access, statvfs};

use crate::Error;

/// Other programs use the same space, so the numbers are only an estimate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Space {
    pub total: u64,
    /// The bytes that this process can still write.
    pub free: u64,
    /// Whether this process may create files in the folder.
    pub is_writable: bool,
}

/// Asks the system. On a network share that is away, this can take hours.
pub fn space(folder: &Path) -> Result<Space, Error> {
    let found = statvfs(folder).map_err(|errno| Error::at(folder, errno))?;
    let bytes = |blocks: u64| blocks.saturating_mul(found.f_frsize);
    let has_no_files_left = found.f_files > 0 && found.f_favail == 0;
    let is_read_only = found.f_flag.contains(StatVfsMountFlags::RDONLY);
    Ok(Space {
        total: bytes(found.f_blocks),
        free: match has_no_files_left {
            true => 0,
            false => bytes(found.f_bavail),
        },
        is_writable: !is_read_only && access(folder, Access::WRITE_OK | Access::EXEC_OK).is_ok(),
    })
}

/// The bytes that this process can still write in the file system of a folder.
pub fn free_space(folder: &Path) -> Result<u64, Error> {
    Ok(space(folder)?.free)
}
