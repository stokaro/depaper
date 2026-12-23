//! qpdf, started as a separate program.

use std::path::Path;
use std::process::Command;

use crate::{Error, Result, fail};

/// Rebuilds the structure of the file, without encryption. Returns what qpdf
/// had to guess or to leave out.
pub fn repair(input: &Path, output: &Path) -> Result<Vec<String>> {
    run(
        &[
            "--decrypt",
            "--object-streams=disable",
            "--decode-level=generalized",
            "--recompress-flate",
        ],
        input,
        output,
    )
}

/// Draws into the pages what stands above them: values of form fields, stamps
/// and marks. What a viewer does not show on the screen is left out.
pub fn flatten(input: &Path, output: &Path) -> Result<()> {
    let arguments = [
        "--object-streams=disable",
        "--generate-appearances",
        "--flatten-annotations=screen",
    ];
    run(&arguments, input, output).map(drop)
}

pub fn is_encrypted(input: &Path) -> Result<bool> {
    let mut command = Command::new("qpdf");
    let output = command.arg("--is-encrypted").arg(input).output();
    Ok(output.map_err(not_started)?.status.success())
}

fn run(arguments: &[&str], input: &Path, output: &Path) -> Result<Vec<String>> {
    let result = Command::new("qpdf")
        .args(arguments)
        .args([input, output])
        .output()
        .map_err(not_started)?;
    let messages = String::from_utf8_lossy(&result.stderr);
    let file = input.to_string_lossy();
    let messages = messages.lines().map(|line| {
        let line = line.trim_start_matches("WARNING: ");
        let line = line.strip_prefix(file.as_ref()).unwrap_or(line);
        line.trim_start_matches([':', ' ']).to_owned()
    });
    let messages: Vec<_> = messages.collect();
    match result.status.code() {
        Some(0) => Ok(Vec::new()),
        // The last line only says that there were warnings.
        Some(3) => Ok(messages[..messages.len().saturating_sub(1)].to_vec()),
        Some(2)
            if messages
                .iter()
                .any(|line| line.contains("invalid password")) =>
        {
            Err(fail("the file needs a password"))
        }
        Some(2) => {
            let first = messages.first().map_or("no reason", String::as_str);
            Err(format!("qpdf could not repair the file: {first}").into())
        }
        // A program without one of its libraries ends with 127, and one that
        // was stopped has no code. Neither says anything about the file.
        _ => Err(not_started(result.status)),
    }
}

fn not_started(reason: impl std::fmt::Display) -> Error {
    format!("qpdf did not run: {reason}").into()
}
