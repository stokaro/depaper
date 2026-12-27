//! The folders of Depaper itself. The consumption folder must not lead there,
//! because Depaper deletes what it has imported.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::bail;
use depaper_config::Settings;
use depaper_consumption::Choice;
use depaper_core::IMPORT_AREA;
use depaper_storage::{ARCHIVE_MARKER, Apart, Folder, MEDIA_LOCK, OwnFolder};

/// A folder of Depaper.
struct Own {
    setting: &'static str,
    folder: OwnFolder,
}

fn all(settings: &Settings) -> Vec<Own> {
    let folders = &settings.directories;
    let own = |setting, path: &Path, is_closed| Own {
        setting,
        folder: OwnFolder {
            path: path.into(),
            is_closed,
        },
    };
    let (data, media) = ("PAPERLESS_DATA_DIR", "PAPERLESS_MEDIA_ROOT");
    let mut all = vec![
        own(media, &folders.media, false),
        own(media, &folders.media.join("documents"), true),
        own(data, &folders.data, false),
        own(data, &folders.data.join(IMPORT_AREA), true),
        own("PAPERLESS_SCRATCH_DIR", &folders.scratch, false),
        own("PAPERLESS_LOGGING_DIR", &settings.log_files.folder, true),
    ];
    all.extend(Folder::ALL.map(|one| own(media, &folders.media.join(one.path()), true)));
    if let Some(trash) = &folders.trash {
        let mut names = folders.needed.iter().filter(|(_, path)| path == trash);
        let name = names.find(|(name, _)| name.contains("TRASH"));
        let name = name.map_or("PAPERLESS_TRASH_DIR", |(name, _)| *name);
        all.push(own(name, trash, true));
    }
    all
}

/// For everybody who takes files from a folder of a user. No path shows a mount.
pub fn apart(settings: &Settings) -> Arc<Apart> {
    let own = all(settings).into_iter().map(|own| own.folder);
    Arc::new(Apart::new(own.collect()))
}

/// Fails if the watcher could reach a file of the archive. `source` says who has
/// named `folder`.
pub fn check(
    settings: &Settings,
    choice: &Choice,
    source: &str,
    folder: &Path,
) -> anyhow::Result<()> {
    let real = resolved(folder);
    for Own {
        setting,
        folder: own,
    } in all(settings)
    {
        let own_real = resolved(&own.path);
        let is_inside = real == own_real || own.is_closed && real.starts_with(&own_real);
        let is_above = own_real
            .strip_prefix(&real)
            .is_ok_and(|below| choice.leads_to(below));
        if !is_inside && !is_above {
            continue;
        }
        let path = &own.path;
        let or = match is_inside {
            true => "",
            false => ", or turn PAPERLESS_CONSUMER_RECURSIVE off",
        };
        bail!(
            "{source} names the folder {folder:?}, and from there Depaper would take files of \
             its own folder {path:?} ({setting}) for new documents and delete them; name a \
             folder that is only for new documents{or}"
        );
    }
    if let Some((media, file)) = archive_around(&real) {
        bail!(
            "{source} names the folder {folder:?}, and {media:?} belongs to an archive, because it \
             has the file {file}; Depaper would delete the documents of this archive after their \
             import; copy them to another folder, and name that one"
        );
    }
    Ok(())
}

/// Fails if an export into this folder would harm the files of Depaper or of a user. With
/// `deletes`, everything else in the folder goes, so nothing of value may be in it or above it.
pub fn check_export(settings: &Settings, target: &Path, deletes: bool) -> anyhow::Result<()> {
    let real = resolved(target);
    let is_in = |own: &Path| real.starts_with(own);
    let has = |own: &Path| own.starts_with(&real);
    for Own {
        setting,
        folder: own,
    } in all(settings)
    {
        let path = &own.path;
        let own_real = resolved(path);
        if real == own_real || own.is_closed && is_in(&own_real) {
            bail!(
                "{target:?} is a place for files of Depaper itself: {path:?} ({setting}); name \
                 another folder for the export"
            );
        }
        if deletes && (is_in(&own_real) || has(&own_real)) {
            bail!(
                "--delete would delete files of Depaper itself, because {target:?} and {path:?} \
                 ({setting}) are in one another; name a folder that has only the export"
            );
        }
    }
    let consumption = &settings.directories.consumption;
    let consumption_real = resolved(consumption);
    let is_consumed =
        real == consumption_real || settings.consumption.is_recursive && is_in(&consumption_real);
    if is_consumed || deletes && (is_in(&consumption_real) || has(&consumption_real)) {
        bail!(
            "{target:?} and the folder for new documents {consumption:?} \
             (PAPERLESS_CONSUMPTION_DIR) are in one another, so documents would be lost or \
             imported again; name another folder for the export"
        );
    }
    if let Some((media, file)) = archive_around(&real) {
        bail!(
            "{target:?} belongs to the archive in {media:?}, because it has the file {file}; name \
             another folder for the export"
        );
    }
    Ok(())
}

/// The folder of any archive, if this is a place for its documents, and the file
/// that says so.
fn archive_around(folder: &Path) -> Option<(&Path, &str)> {
    folder.ancestors().find_map(|place| {
        let below = folder.strip_prefix(place).unwrap_or(folder);
        let is_of_documents = below == Path::new("") || below.starts_with("documents");
        let file = match is_of_documents && place.join(MEDIA_LOCK).exists() {
            true => MEDIA_LOCK,
            false => ARCHIVE_MARKER,
        };
        place.join(file).exists().then_some((place, file))
    })
}

/// The path without links. The last parts of it can be missing.
fn resolved(path: &Path) -> PathBuf {
    for place in path.ancestors() {
        if let Ok(real) = place.canonicalize() {
            let missing = path.strip_prefix(place).unwrap_or(Path::new(""));
            return match missing.as_os_str().is_empty() {
                true => real,
                false => real.join(missing),
            };
        }
    }
    path.into()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use depaper_config::{Environment, Files};

    use super::*;

    /// The folders `media`, `data`, `scratch` and `trash` in a new place, and the
    /// answer for one of the names there.
    struct Place {
        root: tempfile::TempDir,
        settings: Settings,
    }

    impl Place {
        fn new() -> Self {
            let root = tempfile::tempdir().unwrap();
            let at = |name: &str| root.path().join(name).display().to_string();
            for name in ["media/documents/originals/2024", "data", "scratch", "trash"] {
                fs::create_dir_all(at(name)).unwrap();
            }
            let variables = [
                ("PAPERLESS_MEDIA_ROOT", at("media")),
                ("PAPERLESS_DATA_DIR", at("data")),
                ("PAPERLESS_SCRATCH_DIR", at("scratch")),
                ("PAPERLESS_EMPTY_TRASH_DIR", at("trash")),
            ];
            let variables = variables.map(|(name, value)| (name.into(), value.into()));
            let settings = Environment::new(variables).load(Files::None).usable;
            Self { root, settings }
        }

        fn check(&self, folder: &str, is_recursive: bool) -> Result<(), String> {
            let choice = Choice::new(["pdf"], &[], &["private".into()], is_recursive).unwrap();
            let folder = self.root.path().join(folder);
            let checked = check(&self.settings, &choice, "TEST_DIR", &folder);
            checked.map_err(|error| error.to_string())
        }
    }

    #[test]
    fn no_folder_of_the_archive_is_for_new_documents() {
        let place = Place::new();
        let at = |name: &str| place.root.path().join(name);
        symlink("media/documents/originals", at("link")).unwrap();
        symlink("media", at("old-media")).unwrap();
        for (folder, setting) in [
            ("media", "PAPERLESS_MEDIA_ROOT"),
            ("media/documents", "PAPERLESS_MEDIA_ROOT"),
            ("media/documents/originals/2024", "PAPERLESS_MEDIA_ROOT"),
            ("media/documents/new", "PAPERLESS_MEDIA_ROOT"),
            ("media/logo", "PAPERLESS_MEDIA_ROOT"),
            ("link", "PAPERLESS_MEDIA_ROOT"),
            ("link/2024", "PAPERLESS_MEDIA_ROOT"),
            ("old-media/documents/archive", "PAPERLESS_MEDIA_ROOT"),
            ("trash/../media", "PAPERLESS_MEDIA_ROOT"),
            ("data", "PAPERLESS_DATA_DIR"),
            ("data/depaper-imports", "PAPERLESS_DATA_DIR"),
            ("scratch", "PAPERLESS_SCRATCH_DIR"),
            ("data/log", "PAPERLESS_LOGGING_DIR"),
            ("trash", "PAPERLESS_EMPTY_TRASH_DIR"),
            ("trash/2024", "PAPERLESS_EMPTY_TRASH_DIR"),
        ] {
            for is_recursive in [false, true] {
                let error = place.check(folder, is_recursive).unwrap_err();
                assert!(error.contains(setting), "{folder}: {error}");
                assert!(error.contains("TEST_DIR"), "{folder}: {error}");
            }
        }
    }

    #[test]
    fn a_folder_beside_or_above_the_archive_can_be_right() {
        let place = Place::new();
        for folder in ["consume", "media/consume", "data/consume", "scratch/new"] {
            for is_recursive in [false, true] {
                assert_eq!(place.check(folder, is_recursive), Ok(()), "{folder}");
            }
        }
        // Without the folders below, nothing leads to the archive.
        assert_eq!(place.check("", false), Ok(()));
        let error = place.check("", true).unwrap_err();
        assert!(error.contains("PAPERLESS_CONSUMER_RECURSIVE"), "{error}");
    }

    #[test]
    fn an_export_needs_a_place_of_its_own() {
        let place = Place::new();
        let at = |name: &str| place.root.path().join(name);
        fs::create_dir_all(at("consume/export")).unwrap();
        symlink("media/documents/originals", at("link")).unwrap();
        let mut settings = place.settings.clone();
        settings.directories.consumption = at("consume");
        let mut refuses = |folder: &str, is_recursive, deletes| {
            settings.consumption.is_recursive = is_recursive;
            check_export(&settings, &at(folder), deletes).is_err()
        };
        for never in [
            "media",
            "media/documents",
            "media/documents/originals/2024",
            "link",
            "trash/2024",
            "data",
            "consume",
        ] {
            assert!(refuses(never, false, false), "{never}");
        }
        for only_without_deletion in ["", "media/export", "data/export", "consume/export"] {
            assert!(
                !refuses(only_without_deletion, false, false),
                "{only_without_deletion}"
            );
            assert!(
                refuses(only_without_deletion, false, true),
                "{only_without_deletion}"
            );
        }
        assert!(refuses("consume/export", true, false));
        assert!(!refuses("export", true, true));
    }

    #[test]
    fn an_ignored_folder_leads_nowhere() {
        let mut place = Place::new();
        let root = place.root.path().join("private");
        let folders = &mut place.settings.directories;
        (folders.media, folders.data) = (root.join("media"), root.join("data"));
        (folders.scratch, folders.trash) = (root.join("scratch"), None);
        place.settings.log_files.folder = root.join("data/log");
        assert_eq!(place.check("", true), Ok(()));
        assert!(place.check("private", true).is_err());
    }

    #[test]
    fn the_media_folder_of_another_installation_is_known_by_its_file() {
        let place = Place::new();
        let other = place.root.path().join("other");
        fs::create_dir_all(other.join("documents/originals")).unwrap();
        assert_eq!(place.check("other", false), Ok(()));
        fs::write(other.join(MEDIA_LOCK), "").unwrap();
        for folder in ["other", "other/documents", "other/documents/originals"] {
            let error = place.check(folder, false).unwrap_err();
            assert!(error.contains(MEDIA_LOCK), "{folder}: {error}");
        }
        assert_eq!(place.check("other/consume", true), Ok(()));

        // A mount of its documents from another computer.
        let mounted = place.root.path().join("mount");
        fs::create_dir_all(mounted.join("originals/2024")).unwrap();
        assert_eq!(place.check("mount/originals", true), Ok(()));
        fs::write(mounted.join(ARCHIVE_MARKER), "").unwrap();
        for folder in ["mount", "mount/originals", "mount/originals/2024"] {
            let error = place.check(folder, true).unwrap_err();
            assert!(error.contains(ARCHIVE_MARKER), "{folder}: {error}");
        }
    }
}
