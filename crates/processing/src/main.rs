//! Processes documents from the command line, for tests and measurements. The
//! server does not use this program.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use depaper_processing::{
    CHILD_PROCESS, Limits, MailLayout, MailPages, Preview, Processing, Processor, Programs,
    Settings, Stop, child_process,
};
use jiff::tz::TimeZone;
use serde_json::{Map, Value, json};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const USAGE: &str = "\
Usage: depaper-processing <folder> <settings> <file>...

It writes text.txt, report.txt, result.json and archive.pdf, if there is one,
into a folder for each file. For an office file, office.pdf has its pages. The
settings are a JSON object with the fields of the type `Settings` that differ
from the defaults, for example
{\"mode\":\"Redo\",\"archive_files\":\"Always\"}.";

fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1).peekable();
    if arguments.next_if(|first| first == CHILD_PROCESS).is_some() {
        return child_process(arguments);
    }
    let arguments: Vec<_> = arguments.map(PathBuf::from).collect();
    let [folder, settings, files @ ..] = arguments.as_slice() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match run(folder, &settings.to_string_lossy(), files) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}

fn run(folder: &Path, settings: &str, files: &[PathBuf]) -> Result<bool> {
    let changed: Map<String, Value> = serde_json::from_str(settings)?;
    let mut settings = serde_json::to_value(Settings::default())?;
    let known = settings
        .as_object_mut()
        .ok_or("the settings have no fields")?;
    for (name, value) in changed {
        *known
            .get_mut(&name)
            .ok_or(format!("there is no setting {name}"))? = value;
    }
    let settings: Settings = serde_json::from_value(settings)?;
    let limits = Limits {
        at_once: std::thread::available_parallelism()?.get(),
        ..Limits::default()
    };
    let processing = Processing::new(Programs::find(), limits);
    let mut is_good = true;
    for file in files {
        let name = file.file_name().ok_or("a file has no name")?;
        let folder = folder.join(name);
        std::fs::create_dir_all(&folder)?;
        let start = std::time::Instant::now();
        let outcome = process(&processing, file, &folder, &settings);
        let seconds = start.elapsed().as_secs_f32();
        let mut result = outcome.unwrap_or_else(|error| {
            is_good = false;
            json!({ "error": error.to_string() })
        });
        result["seconds"] = json!(seconds);
        let state = result
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("done");
        println!("{} ({seconds:.1} s): {state}", file.display());
        std::fs::write(folder.join("result.json"), format!("{result:#}\n"))?;
    }
    Ok(is_good)
}

fn process(
    processing: &Processing,
    file: &Path,
    folder: &Path,
    settings: &Settings,
) -> Result<Value> {
    let stop = Stop::default();
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let identified = processing.identify(file, &name, true, &stop)?;
    let source = match identified.processor {
        Processor::Depaper(source) => source,
        // `Processing::process_office` has the same text, and its archive file.
        Processor::Office => {
            let office = processing.office(file, &identified.media_type, &stop)?;
            std::fs::write(folder.join("text.txt"), &office.text)?;
            std::fs::copy(&office.pdf, folder.join("office.pdf"))?;
            return Ok(json!({
                "media_type": identified.media_type,
                "created": office.created,
                "missing": office.missing,
            }));
        }
        Processor::Mail => depaper_processing::Source::Pdf,
    };
    let processed = if identified.processor == Processor::Mail {
        let pages = MailPages {
            layout: MailLayout::default(),
            zone: TimeZone::UTC,
        };
        processing.process_mail(file, &pages, settings, &stop)?
    } else {
        processing.process(file, source, settings, &stop)?
    };
    std::fs::write(folder.join("text.txt"), &processed.text)?;
    std::fs::write(folder.join("report.txt"), processed.report.to_string())?;
    let has_archive = processed.archive.is_some();
    if let Some(archive) = processed.archive {
        std::fs::copy(&archive, folder.join("archive.pdf"))?;
    }
    if source != depaper_processing::Source::Text {
        let preview = Preview {
            page: 0,
            width: 500,
            height: 5000,
            pixels: None,
        };
        // A file that needs a password has none.
        if let Ok(picture) = processing.picture(file, source, preview, &stop) {
            std::fs::File::create(folder.join("page-1.webp"))?.write_all(&picture.webp)?;
        }
    }
    Ok(json!({
        "media_type": identified.media_type,
        "page_count": processed.page_count,
        "has_archive": has_archive,
        "missing": processed.missing,
        "report": processed.report,
    }))
}
