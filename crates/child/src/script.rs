//! A local administrator can authorize import scripts. Unlike document
//! readers they need the server user's access, including the network.

use std::ffi::OsString;
use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use rustix::fs::{OFlags, fcntl_setfl};

use crate::run::{MOST_MESSAGES, Running};
use crate::{Ended, Error, Result, Stop};

/// Run a trusted executable in a private folder without a shell or arguments.
/// The caller supplies only the variables intended for this script and signals
/// the stop when the import loses its claim or reaches its time limit.
///
/// # Errors
///
/// The script could not start, was interrupted or wrote too much output.
pub fn run_script(
    program: &Path,
    folder: &Path,
    variables: &[(&str, OsString)],
    stop: &Stop,
) -> Result<Ended> {
    if stop.is_stopped() {
        return Err(Error::Canceled);
    }
    if !program.is_absolute() {
        return Err(Error::NotStarted {
            program: "import script".into(),
            reason: "expected an absolute path".into(),
        });
    }
    let child = Command::new(program)
        .env_clear()
        .envs(variables.iter().map(|(key, value)| (key, value)))
        .env("TMPDIR", folder)
        .current_dir(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .map_err(|error| Error::NotStarted {
            program: "import script".into(),
            reason: error.to_string(),
        })?;
    let mut child = Running::new(child, true);
    let (Some(mut out), Some(mut err)) = (child.child.stdout.take(), child.child.stderr.take())
    else {
        return Err(io::Error::other("a script pipe is missing").into());
    };
    fcntl_setfl(&out, OFlags::NONBLOCK).map_err(io::Error::from)?;
    fcntl_setfl(&err, OFlags::NONBLOCK).map_err(io::Error::from)?;
    let (mut output, mut messages) = (Vec::new(), Vec::new());
    loop {
        if stop.is_stopped() {
            return Err(Error::Canceled);
        }
        let done = child.has_ended()?;
        drain(&mut out, &mut output)?;
        drain(&mut err, &mut messages)?;
        if done {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let status = child.finish()?;
    let code = status.code().ok_or_else(|| Error::Stopped {
        program: "import script".into(),
        reason: status.to_string(),
    })?;
    Ok(Ended {
        code,
        output,
        messages: String::from_utf8_lossy(&messages).into_owned(),
    })
}

fn drain(pipe: &mut impl Read, bytes: &mut Vec<u8>) -> Result<()> {
    let mut buffer = [0; 8192];
    loop {
        match pipe.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(count) if (bytes.len() + count) as u64 <= MOST_MESSAGES => {
                bytes.extend_from_slice(&buffer[..count]);
            }
            Ok(_) => {
                return Err(Error::Answer {
                    program: "import script".into(),
                    reason: "more than 64 KiB on one output stream".into(),
                });
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(()),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::{Error, Stop};

    fn executable(folder: &Path, text: &str) -> std::path::PathBuf {
        let path = folder.join("import script");
        fs::write(&path, format!("#!/bin/sh\nset -eu\n{text}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    }

    #[test]
    fn one_program_gets_only_the_given_environment_and_no_arguments() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        let script = executable(
            folder,
            r#"
test "$#" = 0
test -z "${CARGO_MANIFEST_DIR+x}"
test -z "${HOME+x}"
test "$TMPDIR" = "$PWD"
printf '%s' "$DOCUMENT_ORIGINAL_FILENAME"
printf '%s\n' 'check the label' >&2
exit 3"#,
        );
        let name = "a; touch x.pdf";
        let result = run_script(
            &script,
            folder,
            &[("DOCUMENT_ORIGINAL_FILENAME", name.into())],
            &Stop::default(),
        )
        .unwrap();
        assert_eq!(result.code, 3);
        assert_eq!(result.output, name.as_bytes());
        assert_eq!(result.messages.trim(), "check the label");
        assert!(!folder.join("x.pdf").exists());
    }

    #[test]
    fn the_output_limit_applies_to_both_pipes() {
        let dir = tempfile::tempdir().unwrap();
        for output in ["", ">&2"] {
            let path = executable(dir.path(), &format!("head -c 70000 /dev/zero {output}"));
            let result = run_script(&path, dir.path(), &[], &Stop::default());
            assert!(matches!(result, Err(Error::Answer { .. })), "{result:?}");
        }
    }

    #[test]
    fn cancellation_also_ends_a_child_of_the_script() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        let path = executable(folder, "(sleep 1; touch late) &\ntouch started\nwait");
        let stop = Stop::default();
        std::thread::scope(|scope| {
            let running = scope.spawn(|| run_script(&path, folder, &[], &stop));
            let started = Instant::now();
            while !folder.join("started").exists() {
                assert!(started.elapsed() < Duration::from_secs(5));
                std::thread::sleep(Duration::from_millis(5));
            }
            stop.stop();
            assert!(matches!(running.join().unwrap(), Err(Error::Canceled)));
        });
        std::thread::sleep(Duration::from_millis(1100));
        assert!(!folder.join("late").exists());
    }
}
