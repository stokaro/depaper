//! Names that systems, sync tools and storage servers use for themselves. Such a file can
//! appear in each folder at any time, and nobody misses it.

/// Files that systems and programs put into every folder.
pub const SYSTEM_FILES: [&str; 4] = [".DS_Store", ".DS_STORE", "desktop.ini", "Thumbs.db"];

/// macOS writes such a file beside each other one on a network share.
pub const COMPANION: &str = "._";

/// The folders that the watcher of the consumption folder leaves out too.
pub const SYSTEM_FOLDERS: [&str; 7] = [
    ".stfolder",
    ".stversions",
    ".localized",
    "@eaDir",
    ".Spotlight-V100",
    ".Trashes",
    "__MACOSX",
];

/// A disk or a storage server has them at its top.
const OF_DISKS: [&str; 2] = ["lost+found", "#recycle"];

/// Whether a file or a folder with this name is not from a user. `name` has no other folder.
pub fn is_of_the_system(name: &str) -> bool {
    let mut names = SYSTEM_FILES.iter().chain(&SYSTEM_FOLDERS).chain(&OF_DISKS);
    names.any(|own| *own == name) || name.starts_with(COMPANION)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_of_a_user_is_none_of_a_system() {
        for name in [
            ".DS_Store",
            "lost+found",
            "@eaDir",
            "#recycle",
            "._Rent.pdf",
        ] {
            assert!(is_of_the_system(name), "{name}");
        }
        for name in [
            "Rent.pdf",
            "ds_store",
            ".hidden",
            "recycle",
            "manifest.json",
        ] {
            assert!(!is_of_the_system(name), "{name}");
        }
    }
}
