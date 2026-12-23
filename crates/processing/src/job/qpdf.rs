//! qpdf, started as a separate program.

use std::path::Path;

use super::context::Context;
use crate::child::plain;
use crate::error::{Error, FileError, Result};

/// Rebuilds the structure of the file, without encryption. Returns what qpdf
/// had to guess or to leave out.
pub fn repair(context: &Context<'_>, input: &Path, output: &Path) -> Result<Vec<String>> {
    let arguments = [
        "--decrypt",
        "--object-streams=disable",
        "--decode-level=generalized",
        "--recompress-flate",
    ];
    run(context, &arguments, input, output)
}

/// Draws into the pages what stands above them: values of form fields, stamps
/// and marks. What a viewer does not show on the screen is left out.
pub fn flatten(context: &Context<'_>, input: &Path, output: &Path) -> Result<()> {
    let arguments = [
        "--decrypt",
        "--object-streams=disable",
        "--generate-appearances",
        "--flatten-annotations=screen",
    ];
    run(context, &arguments, input, output).map(drop)
}

/// Tells whether the file has a protection, also when PDFium cannot read it.
pub fn is_encrypted(context: &Context<'_>, input: &Path) -> Result<bool> {
    let input = context.as_pdf(input)?;
    let arguments = vec!["--is-encrypted".into(), input.into()];
    let program = &context.programs.qpdf;
    let ended = context.run("qpdf", program, arguments, Vec::new(), context.end)?;
    check_access(&ended.messages)?;
    match ended.code {
        0 => Ok(true),
        2 => Ok(false),
        code => Err(Error::answer("qpdf", format!("exit code {code}"))),
    }
}

/// qpdf ends with the same code if a file is damaged and if it cannot open one
/// of the files. Messages about the content begin with the name of the file.
fn check_access(messages: &str) -> Result<()> {
    let mut lines = messages.lines();
    let reason = lines.find_map(|line| line.strip_prefix("qpdf: open "));
    reason.map_or(Ok(()), |reason| {
        Err(Error::no_access("qpdf", plain(reason)))
    })
}

fn run(
    context: &Context<'_>,
    arguments: &[&str],
    input: &Path,
    output: &Path,
) -> Result<Vec<String>> {
    let arguments = arguments.iter().map(Into::into);
    let input = &*context.as_pdf(input)?;
    let files = [input, output].map(Into::into);
    let program = &context.programs.qpdf;
    let arguments = arguments.chain(files).collect();
    let ended = context.run("qpdf", program, arguments, Vec::new(), context.end)?;
    let file = input.to_string_lossy();
    let messages = ended.messages.lines().map(|line| {
        let line = line
            .trim_start_matches("WARNING: ")
            .trim_start_matches("qpdf: ");
        let line = line.replacen(file.as_ref(), "", 1);
        plain(line.trim_start_matches([':', ',', ' ']))
    });
    let mut messages: Vec<_> = messages.collect();
    match ended.code {
        0 => Ok(Vec::new()),
        3 => {
            // The last line only says that there were warnings.
            messages.pop();
            if messages.is_empty() {
                messages.push("no details".into());
            }
            Ok(messages)
        }
        2 if messages
            .iter()
            .any(|message| message.contains("invalid password")) =>
        {
            Err(FileError::NeedsPassword.into())
        }
        2 => {
            check_access(&ended.messages)?;
            let first = messages.first().map_or("no reason", String::as_str);
            Err(Error::damaged(format!("qpdf: {first}")))
        }
        code => Err(Error::answer("qpdf", format!("exit code {code}"))),
    }
}
