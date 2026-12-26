use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;

use rustix::fs::Stat;

/// Tells whether a file is still the one that Depaper saw before. Another
/// program or a user can put another one with the same name there at any time.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Identity(String);

impl Identity {
    /// The number of the device is not in it, because it can be another one
    /// after a restart.
    pub fn of(file: &Metadata) -> Self {
        let (size, number) = (file.size(), file.ino());
        let (seconds, nanoseconds) = (file.mtime(), file.mtime_nsec());
        Self(format!("{number}-{size}-{seconds}.{nanoseconds:09}"))
    }

    /// The same for a file in an open folder.
    pub(crate) fn of_stat(file: &Stat) -> Self {
        let (size, number) = (file.st_size, file.st_ino);
        let (seconds, nanoseconds) = (file.st_mtime, file.st_mtime_nsec);
        Self(format!("{number}-{size}-{seconds}.{nanoseconds:09}"))
    }

    /// Whether the file has no content.
    pub fn is_empty(&self) -> bool {
        let text = self.size_and_time();
        text.is_some_and(|text| text.starts_with("0-"))
    }

    /// The part that does not depend on the file system.
    pub fn size_and_time(&self) -> Option<&str> {
        self.0.split_once('-').map(|(_, rest)| rest)
    }

    /// The parts: the number of the file, its size and the time of its last
    /// change.
    fn parts(&self) -> Option<(&str, &str, &str)> {
        let (number, rest) = self.0.split_once('-')?;
        let (size, time) = rest.split_once('-')?;
        Some((number, size, time))
    }

    /// Whether a file with this identity can have the content of the other one.
    pub fn has_size_of(&self, other: &Self) -> bool {
        let size = |identity: &Self| identity.parts().map(|(_, size, _)| size.to_owned());
        size(self) == size(other)
    }

    /// The same file after a change of its name, when nobody knows its number and its
    /// time yet. It is equal to no file, so the content has to decide.
    pub fn only_size(&self) -> Self {
        let size = self.parts().map_or("", |(_, size, _)| size);
        Self(format!("-{size}-"))
    }

    /// Whether this is certainly not the other file with a new time or a new
    /// content. The number alone says nothing: some network shares give a file
    /// another one now and then.
    pub fn is_put_beside(&self, other: &Self) -> bool {
        match (self.parts(), other.parts()) {
            (Some((number, _, time)), Some((other_number, _, other_time))) => {
                let is_known = ![number, other_number].contains(&"");
                is_known && number != other_number && time != other_time
            }
            _ => false,
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn from_text(text: &str) -> Self {
        Self(text.into())
    }
}
