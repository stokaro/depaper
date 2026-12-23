use std::path::Path;

use rustix::fs::statvfs;

use crate::Error;

/// The bytes that this process can still write in the file system of a folder.
/// Other programs use the same space, so it is only an estimate.
pub fn free_space(folder: &Path) -> Result<u64, Error> {
    let found = statvfs(folder).map_err(|errno| Error::at(folder, errno))?;
    Ok(found.f_bavail.saturating_mul(found.f_frsize))
}
