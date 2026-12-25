//! qpdf, started as a separate program.
//!
//! `pages.rs` starts it too, without a child process of Depaper in between.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::{Duration, Instant};

use super::context::Context;
use crate::child::{Ended, plain};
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
    write(context, &arguments, input, output)
}

/// The same without a new file, for a question that only explains something.
/// qpdf unpacks each content to find its mistakes. To pack it again would take
/// most of the time.
pub fn look(context: &Context<'_>, input: &Path) -> Result<Vec<String>> {
    let arguments = [
        "--decrypt",
        "--decode-level=generalized",
        "--compress-streams=n",
    ];
    let nowhere = Path::new("/dev/null");
    run(
        context,
        &arguments,
        input,
        nowhere,
        end_of_question(context),
    )
}

/// How many pages the tree of the pages has. PDFium only reads the number that
/// the file says.
pub fn page_count(context: &Context<'_>, input: &Path) -> Result<usize> {
    let input = context.as_pdf(input)?;
    let arguments = vec![SHOW_PAGES.into(), input.into()];
    let program = &context.programs.qpdf;
    let end = end_of_question(context);
    let ended = context.run("qpdf", program, arguments, Vec::new(), end)?;
    match ended.code {
        0 | 3 => Ok(shown_pages(&ended)),
        code => Err(Error::answer("qpdf", format!("exit code {code}"))),
    }
}

/// The question for [`shown_pages`].
pub const SHOW_PAGES: &str = "--show-pages";

/// The number of pages in the answer. The other question of qpdf about it only
/// gives the number that the file says.
pub fn shown_pages(ended: &Ended) -> usize {
    let lines = ended.output.split(|byte| *byte == b'\n');
    lines.filter(|line| line.starts_with(b"page ")).count()
}

/// The work goes on without the answer, so there must be time left for it.
fn end_of_question(context: &Context<'_>) -> Instant {
    const LONGEST: Duration = Duration::from_secs(30);
    let now = Instant::now();
    now + LONGEST.min(context.end.saturating_duration_since(now) / 2)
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
    write(context, &arguments, input, output).map(drop)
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

/// An object of the file as qpdf writes it. `id` is a number or `trailer`.
///
/// These two work with a file of the archive under its own name. A second name in
/// the private folder would change what the system says about the file.
pub fn object(context: &Context<'_>, input: &Path, id: &str) -> Result<Vec<u8>> {
    show(context, input, id, None)
}

/// The content of an object, without its compression.
pub fn content(context: &Context<'_>, input: &Path, id: &str) -> Result<Vec<u8>> {
    show(context, input, id, Some("--filtered-stream-data"))
}

fn show(context: &Context<'_>, input: &Path, id: &str, how: Option<&str>) -> Result<Vec<u8>> {
    let mut arguments = vec![format!("--show-object={id}").into()];
    arguments.extend(how.map(Into::into));
    arguments.push(input.into());
    let program = &context.programs.qpdf;
    let ended = context.run("qpdf", program, arguments, Vec::new(), context.end)?;
    check_access(&ended.messages)?;
    match ended.code {
        0 | 3 => Ok(ended.output),
        2 => Err(Error::damaged("qpdf cannot read it")),
        code => Err(Error::answer("qpdf", format!("exit code {code}"))),
    }
}

/// qpdf ends with the same code if a file is damaged and if it cannot open one
/// of the files. Messages about the content begin with the name of the file.
pub fn check_access(messages: &str) -> Result<()> {
    let mut lines = messages.lines();
    let reason = lines.find_map(|line| line.strip_prefix("qpdf: open "));
    reason.map_or(Ok(()), |reason| {
        Err(Error::no_access("qpdf", plain(reason)))
    })
}

/// Every call that makes a new file comes through here.
fn write(
    context: &Context<'_>,
    arguments: &[&str],
    input: &Path,
    output: &Path,
) -> Result<Vec<String>> {
    let warnings = run(context, arguments, input, output, context.end)?;
    check_whole(output, context.folder)?;
    Ok(warnings)
}

/// qpdf does not always notice that the disk is full. Then it ends as if it had
/// written everything, and the file has only a part of the pages. A viewer
/// still opens such a file.
pub fn check_whole(file: &Path, folder: &Path) -> Result<()> {
    match is_whole(file)? {
        true => Ok(()),
        false => Err(Error::incomplete("qpdf", folder)),
    }
}

/// Whether nothing is missing in a file that qpdf has written.
///
/// At its end, a PDF says at which place its table of objects begins. qpdf counts
/// the bytes for that, also the ones that did not reach the disk. So if some are
/// missing, the table is not at this place, or it does not end where it should.
/// qpdf itself cannot answer this: it also has warnings about some files that are
/// complete.
fn is_whole(file: &Path) -> io::Result<bool> {
    const END: u64 = 64;
    /// The entries at the start of a table. They can have a text of the source.
    const START: u64 = 1 << 16;
    let mut file = File::open(file)?;
    let size = file.metadata()?.len();
    let mut read = |from: u64, to: u64| {
        let mut data = Vec::new();
        file.seek(SeekFrom::Start(from))?;
        let length = to.min(size).saturating_sub(from);
        (&mut file).take(length).read_to_end(&mut data)?;
        io::Result::Ok(data)
    };
    let end = read(size.saturating_sub(END), size)?;
    let Some(sign) = find(&end, b"startxref\n") else {
        return Ok(false);
    };
    let Some((table, b"\n%%EOF\n")) = number(&end[sign + 10..]) else {
        return Ok(false);
    };
    let table_end = size - (end.len() - sign) as u64;
    let start = read(table, table.saturating_add(START).min(table_end))?;
    // One line of 20 bytes for each object.
    if let Some(rows) = start.strip_prefix(b"xref\n0 ") {
        let Some((count, rows)) = number(rows) else {
            return Ok(false);
        };
        let header = (start.len() - rows.len() + 1) as u64;
        let trailer = header.checked_add(count.saturating_mul(20));
        let trailer = trailer.and_then(|length| table.checked_add(length));
        let Some(trailer) = trailer.filter(|trailer| *trailer < table_end) else {
            return Ok(false);
        };
        let trailer = read(trailer, table_end)?;
        return Ok(trailer.starts_with(b"trailer ") && trailer.ends_with(b">>\n"));
    }
    // Or a stream that says how long it is.
    let Some((_, b" 0 obj\n")) = number(&start).map(|(id, rest)| (id, &rest[..rest.len().min(7)]))
    else {
        return Ok(false);
    };
    let Some(content) = find(&start, b">>\nstream\n") else {
        return Ok(false);
    };
    let length = find(&start[..content], b"/Type /XRef /Length ")
        .and_then(|place| number(&start[place + 20..content]))
        .map(|(length, _)| length);
    let content = table + content as u64 + 10;
    let after = length.and_then(|length| content.checked_add(length));
    let Some(after) = after.filter(|after| *after < table_end) else {
        return Ok(false);
    };
    let after = read(after, table_end)?;
    Ok(after.trim_ascii() == b"endstream\nendobj")
}

fn find(data: &[u8], sign: &[u8]) -> Option<usize> {
    data.windows(sign.len()).position(|part| part == sign)
}

/// The number at the start, and what comes behind it.
fn number(data: &[u8]) -> Option<(u64, &[u8])> {
    let digits = data.iter().take_while(|byte| byte.is_ascii_digit()).count();
    let (digits, rest) = data.split_at(digits);
    Some((str::from_utf8(digits).ok()?.parse().ok()?, rest))
}

fn run(
    context: &Context<'_>,
    arguments: &[&str],
    input: &Path,
    output: &Path,
    end: Instant,
) -> Result<Vec<String>> {
    let arguments = arguments.iter().map(Into::into);
    let input = &*context.as_pdf(input)?;
    let files = [input, output].map(Into::into);
    let program = &context.programs.qpdf;
    let arguments = arguments.chain(files).collect();
    let ended = context.run("qpdf", program, arguments, Vec::new(), end)?;
    warnings(&ended, &input.to_string_lossy())
}

/// What qpdf had to guess or to leave out, or why it did not do its work.
/// `file` is the name of the input as qpdf got it. The messages do not need it.
pub fn warnings(ended: &Ended, file: &str) -> Result<Vec<String>> {
    let messages = ended.messages.lines().map(|line| {
        let line = line
            .trim_start_matches("WARNING: ")
            .trim_start_matches("qpdf: ");
        let line = line.replacen(file, "", 1);
        plain(line.trim_start_matches([':', ',', ' ']))
    });
    let mut messages: Vec<_> = messages.filter(|message| !message.is_empty()).collect();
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
        2 if ended.messages.contains("No space left on device") => Err(Error::no_space()),
        // It always says why, but there was no place for it.
        2 if messages.is_empty() => {
            const LOST: &str = "its message is lost, so there was probably no space left";
            Err(Error::answer("qpdf", LOST))
        }
        2 => {
            check_access(&ended.messages)?;
            let first = messages.first().map_or("no reason", String::as_str);
            // It did not look at the file.
            if ended.messages.lines().any(|line| line == "For help:") {
                return Err(Error::answer("qpdf", first));
            }
            Err(Error::damaged(format!("qpdf: {first}")))
        }
        code => Err(Error::answer("qpdf", format!("exit code {code}"))),
    }
}
