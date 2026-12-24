use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;

/// Tells whether a file is still the one that Depaper saw before. Another
/// program or a user can put another one with the same name there at any time.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Identity(String);

impl Identity {
    /// The number of the device is not in it, because it can be another one
    /// after a restart.
    pub fn of(file: &Metadata) -> Self {
        let (size, number) = (file.size(), file.ino());
        let (seconds, nanoseconds) = (file.mtime(), file.mtime_nsec());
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

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn from_text(text: &str) -> Self {
        Self(text.into())
    }
}
