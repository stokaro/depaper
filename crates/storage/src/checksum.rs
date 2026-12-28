use std::io::{self, ErrorKind, Read, Write};

use sha2::{Digest, Sha256};

const BUFFER: usize = 128 * 1024;

/// What a file contains.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredFile {
    /// 64 lowercase hexadecimal characters, as in the database.
    pub sha256: String,
    pub size: u64,
}

impl StoredFile {
    /// Hash the same bytes as the private copy, even if the source changes.
    pub fn copy_from(source: &mut impl Read, target: &mut impl Write) -> io::Result<Self> {
        copy(source, target).map_err(|error| match error {
            CopyError::Read(error) | CopyError::Write(error) => error,
        })
    }
}

pub(crate) enum CopyError {
    Read(io::Error),
    Write(io::Error),
}

/// Copies everything and calculates the checksum of the bytes on the way. The
/// use of memory does not depend on the size.
pub(crate) fn copy(
    source: &mut impl Read,
    target: &mut impl Write,
) -> Result<StoredFile, CopyError> {
    let mut buffer = vec![0; BUFFER];
    let mut hash = Sha256::new();
    let mut size = 0;
    loop {
        let count = match source.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(CopyError::Read(error)),
        };
        let bytes = &buffer[..count];
        target.write_all(bytes).map_err(CopyError::Write)?;
        hash.update(bytes);
        size += count as u64;
    }
    let sha256 = hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok(StoredFile { sha256, size })
}
