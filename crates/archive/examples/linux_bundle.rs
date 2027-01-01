//! Write a trial installation ZIP from the private staging folder prepared by
//! install/linux.sh. No archive data or site settings belong in that folder.

use std::{
    collections::BTreeSet,
    env,
    fs::{self, File},
    path::Path,
};

use arcforge_sdk::{EntryOptions, Job, ZipMethod, ZipOptions, ZipWriter};
use tempfile::NamedTempFile;

const REQUIRED: &[&str] = &[
    "program/depaper",
    "program/ptah",
    "program/libpdfium.so",
    "program/web/index.html",
    "program/web/licenses/packages.md",
    "program/web/licenses/commissioner-font.txt",
    "program/web/licenses/core-js.txt",
    "program/web/licenses/liberation-fonts.txt",
    "licenses/depaper.txt",
    "licenses/date-names.txt",
    "licenses/babel.txt",
    "licenses/font.txt",
    "licenses/rust.txt",
    "licenses/rust-library.html",
    "licenses/ptah/LICENSE",
    "licenses/ptah/modules.txt",
    "licenses/pdfium/LICENSE",
    "systemd/depaper.service",
    "systemd/depaper.socket",
    "install.sh",
    "files.txt",
    "versions.txt",
    "build.txt",
];

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if let [option, package, folder] = &args[..]
        && option == "--unpack"
    {
        return unpack(Path::new(package), Path::new(folder));
    }
    let [folder, output] = args.as_slice() else {
        return Err("expected staging folder and destination ZIP".into());
    };
    pack(Path::new(folder), Path::new(output))
}

// For the native installation test only. Its temporary parent is private.
fn unpack(package: &Path, folder: &Path) -> Result<()> {
    depaper_archive::unpack_export(package, folder, 2 << 30, Job::new())
        .map_err(|code| format!("cannot unpack the Linux package: {code:?}"))?;
    files(folder)?;
    let build = fs::read_to_string(folder.join("build.txt"))?;
    let platform = build
        .lines()
        .find_map(|line| line.strip_prefix("Platform "))
        .ok_or("missing Linux platform")?;
    check_size(platform, folder.join("program/depaper").metadata()?.len())
}

// For measured sizes and how to review an increase, see docs/linux.md.
fn program_limit(platform: &str) -> Result<u64> {
    match platform {
        "linux/amd64" => Ok(230 << 20),
        "linux/arm64" => Ok(219 << 20),
        _ => Err("unknown Linux platform".into()),
    }
}

fn check_size(platform: &str, bytes: u64) -> Result<()> {
    let limit = program_limit(platform)?;
    println!("{platform} Depaper executable: {bytes} bytes, limit {limit} bytes");
    if bytes > limit {
        return Err(format!("the installed program exceeds the size limit for {platform}").into());
    }
    Ok(())
}

// The image build has already checked each program file against its
// license. Require exactly that list here, including all site assets.
fn files(folder: &Path) -> Result<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    collect(folder, "", &mut names)?;
    for name in REQUIRED {
        if !names.contains(*name) || folder.join(name).metadata()?.len() == 0 {
            return Err(format!("missing or empty {name}").into());
        }
    }
    let mut expected = BTreeSet::new();
    let inventory = fs::read_to_string(folder.join("files.txt"))?;
    for line in inventory.lines() {
        let mut fields = line.split('\t');
        let Some(name) = fields.next().filter(|name| name.starts_with("program/")) else {
            return Err(format!("unexpected file record: {line}").into());
        };
        if !expected.insert(name)
            || fields.next().is_none_or(str::is_empty)
            || fields.next().is_none_or(str::is_empty)
            || fields.next().is_some()
        {
            return Err(format!("incomplete or repeated record for {name}").into());
        }
    }
    for name in &names {
        if name.starts_with("program/") {
            if !(name.starts_with("program/web/") || REQUIRED.contains(&name.as_str()))
                || !expected.remove(name.as_str())
            {
                return Err(format!("unexpected program file: {name}").into());
            }
        } else if !REQUIRED.contains(&name.as_str()) && !name.starts_with("licenses/pdfium/") {
            return Err(format!("unexpected file: {name}").into());
        }
    }
    if let Some(name) = expected.first() {
        return Err(format!("missing program file: {name}").into());
    }
    Ok(names)
}

fn collect(root: &Path, prefix: &str, names: &mut BTreeSet<String>) -> Result<()> {
    for entry in fs::read_dir(root.join(prefix))? {
        let entry = entry?;
        let leaf = entry
            .file_name()
            .into_string()
            .map_err(|_| "a file name is not UTF-8")?;
        if leaf.contains('\\') || leaf.contains(char::is_control) {
            return Err("invalid installation file name".into());
        }
        let name = format!("{prefix}{leaf}");
        let kind = entry.file_type()?;
        if kind.is_dir() {
            collect(root, &format!("{name}/"), names)?;
        } else if kind.is_file() {
            names.insert(name);
        } else {
            return Err(format!("expected a regular file: {name}").into());
        }
    }
    Ok(())
}

fn pack(folder: &Path, output: &Path) -> Result<()> {
    let names = files(folder)?;
    let parent = output.parent().ok_or("missing output folder")?;
    let draft = NamedTempFile::new_in(parent)?;
    let job = Job::new();
    let mut writer = ZipWriter::new(draft.reopen()?, &ZipOptions::default(), &job)?;
    let mut list = Vec::new();
    for name in names {
        let mode = match name.as_str() {
            "program/depaper" | "program/ptah" | "install.sh" => 0o755,
            _ => 0o644,
        };
        let options = EntryOptions::default()
            .with_method(ZipMethod::Deflate)
            .with_unix_mode(mode);
        writer.add(&name, File::open(folder.join(&name))?, &options)?;
        list.extend_from_slice(name.as_bytes());
        list.push(0);
    }
    writer.finish()?.0.sync_all()?;
    depaper_archive::verify_export(draft.path(), folder, &list[..], job)
        .map_err(|code| format!("the Linux package failed verification: {code:?}"))?;
    draft.persist_noclobber(output)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn fixture(folder: &Path) {
        let paths = [
            "program/depaper",
            "program/ptah",
            "program/libpdfium.so",
            "program/web/index.html",
            "program/web/assets/index.js",
            "program/web/licenses/packages.md",
        ];
        for name in paths.iter().chain(REQUIRED) {
            let path = folder.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, name).unwrap();
        }
        fs::write(folder.join("build.txt"), "Platform linux/amd64\n").unwrap();
        let inventory = paths
            .iter()
            .chain(REQUIRED)
            .filter(|name| name.starts_with("program/"))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|name| format!("{name}\tpart 1\tMIT\n"))
            .collect::<String>();
        fs::write(folder.join("files.txt"), inventory).unwrap();
    }

    #[test]
    fn both_native_jobs_notice_a_larger_program() {
        for platform in ["linux/amd64", "linux/arm64"] {
            let limit = program_limit(platform).unwrap();
            assert!(check_size(platform, limit).is_ok());
            assert!(check_size(platform, limit + 1).is_err());
        }
        assert!(check_size("linux/other", 1).is_err());
    }

    #[test]
    fn a_bundle_needs_every_file_and_a_fresh_destination() {
        let source = tempfile::tempdir().unwrap();
        let folder = source.path();
        fixture(folder);
        let target = tempfile::tempdir().unwrap();
        let zip = target.path().join("linux.zip");
        for name in [
            "program/ptah",
            "program/web/assets/index.js",
            "licenses/pdfium/LICENSE",
            "systemd/depaper.socket",
            "install.sh",
        ] {
            fs::remove_file(folder.join(name)).unwrap();
            assert!(pack(folder, &zip).is_err(), "{name}");
            assert!(!zip.exists());
            fixture(folder);
        }
        fs::write(folder.join("paperless.conf"), "private").unwrap();
        assert!(pack(folder, &zip).is_err());
        fs::remove_file(folder.join("paperless.conf")).unwrap();
        pack(folder, &zip).unwrap();
        let restored = target.path().join("restored");
        unpack(&zip, &restored).unwrap();
        assert!(unpack(&zip, &restored).is_err());
        let occupied = target.path().join("existing");
        fs::create_dir(&occupied).unwrap();
        assert!(unpack(&zip, &occupied).is_err());
        assert_eq!(fs::read_dir(occupied).unwrap().count(), 0);
        assert_eq!(
            fs::read(restored.join("program/ptah")).unwrap(),
            b"program/ptah"
        );
        fs::write(&zip, b"earlier").unwrap();
        assert!(pack(folder, &zip).is_err());
        assert_eq!(fs::read(&zip).unwrap(), b"earlier");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_never_brings_in_another_file() {
        let source = tempfile::tempdir().unwrap();
        fixture(source.path());
        let target = tempfile::tempdir().unwrap();
        let program = source.path().join("program/depaper");
        fs::remove_file(&program).unwrap();
        std::os::unix::fs::symlink("ptah", program).unwrap();
        assert!(pack(source.path(), &target.path().join("linux.zip")).is_err());
    }
}
