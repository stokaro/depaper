//! Read a bounded passphrase for either backup command.

use anyhow::{Context, bail};
use depaper_core::Secret;
use std::{io::Read, os::unix::fs::OpenOptionsExt, path::Path};

/// Reject both a file reached through a link and a link that cleanup
/// would remove. A second hard link could be anywhere in the target.
pub(crate) fn outside(path: &Path, target: &Path) -> anyhow::Result<()> {
    use std::os::unix::fs::MetadataExt;
    let target = target
        .canonicalize()
        .context("cannot find the export folder")?;
    let absolute = std::path::absolute(path)?;
    let parent = absolute
        .parent()
        .context("passphrase file has no parent")?
        .canonicalize()?;
    if parent.starts_with(&target)
        || absolute.canonicalize()?.starts_with(&target)
        || absolute.metadata()?.nlink() != 1
    {
        bail!(
            "keep the passphrase in a separate file outside the export folder, without hard links"
        );
    }
    Ok(())
}

pub(crate) fn from_file(path: &Path) -> anyhow::Result<Secret> {
    const LIMIT: u64 = 64 << 10;
    let file = std::fs::File::options()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32)
        .open(path)
        .context("cannot open the passphrase file")?;
    let mut text = String::new();
    if !file.metadata()?.is_file()
        || file
            .take(LIMIT + 1)
            .read_to_string(&mut text)
            .context("cannot read the passphrase file as UTF-8")?
            > LIMIT as usize
    {
        bail!("the passphrase needs a regular file of at most 64 KiB");
    }
    if text.ends_with('\n') {
        text.pop();
        if text.ends_with('\r') {
            text.pop();
        }
    }
    Ok(Secret::new(text))
}
