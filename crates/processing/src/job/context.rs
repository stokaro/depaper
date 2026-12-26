//! What each step of the work in the child process needs.

use std::ffi::OsString;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::child::{Bounds, Call, Ended, Stop, run};
use crate::error::{Error, Result};
use crate::processing::cannot_read;
use crate::programs::Programs;
use crate::rules::Reading;
use crate::settings::{Output, Settings};

pub struct Context<'a> {
    pub programs: &'a Programs,
    /// Private to this process. Somebody else removes it.
    pub folder: &'a Path,
    /// The file of the user under a name that ends in `.pdf`, only to read.
    pub named: Option<&'a Path>,
    /// What this process may read, for the programs that it starts.
    pub read: &'a [PathBuf],
    pub bounds: Bounds,
    pub end: Instant,
    /// PDFium failed at this file before, so drawings without an end are
    /// looked for.
    pub is_second_try: bool,
}

impl Context<'_> {
    /// Starts a program and waits for it. It ends with this process.
    pub fn run(
        &self,
        name: &str,
        program: &Path,
        arguments: Vec<OsString>,
        environment: Vec<(&'static str, OsString)>,
        end: Instant,
    ) -> Result<Ended> {
        let call = Call {
            name,
            own: &self.programs.own,
            program,
            arguments,
            environment,
            input: Vec::new(),
            folder: self.folder,
            read: self.read.to_vec(),
            bounds: self.bounds,
            end: end.min(self.end),
            threads: 1,
            leads_group: false,
        };
        Ok(run(call, &Stop::new())?)
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }

    /// Another name for a PDF. The system can have a profile for a program that
    /// allows only some names. The one of Ubuntu for qpdf allows files of the same
    /// user with names that end in `.pdf`, and an upload has no such name.
    ///
    /// The other name is a link from the server, in a folder that this process does
    /// not use. A link here would lead each program that writes into the own folder
    /// to the file of the user. If a link is not possible, this makes a copy.
    pub fn as_pdf(&self, input: &Path) -> Result<PathBuf> {
        if input.starts_with(self.folder) {
            return Ok(input.into());
        }
        if let Some(named) = self.named {
            return Ok(named.into());
        }
        let copy = self.file("original.pdf");
        if copy.exists() {
            return Ok(copy);
        }
        let mut input = File::open(input).map_err(|error| cannot_read(&error))?;
        let copied = std::io::copy(&mut input, &mut File::create(&copy)?);
        if let Err(error) = copied {
            // The next step would take a part for the whole file.
            let _ = std::fs::remove_file(&copy);
            return Err(error.into());
        }
        Ok(copy)
    }
}

/// The settings of a conversion with what follows from them.
pub struct Wishes<'a> {
    pub settings: &'a Settings,
    pub reading: Reading,
    /// Whether an archive file is wanted. Without it only the text counts.
    pub archive: bool,
}

impl Wishes<'_> {
    pub fn is_pdf_a(&self) -> bool {
        self.settings.output != Output::Pdf
    }
}

/// Does the work for several items at the same time, in the order of the list.
pub fn in_parallel<T: Sync, R: Send>(
    items: &[T],
    work: impl Fn(usize, &T) -> Result<R> + Sync,
) -> Result<Vec<R>> {
    std::thread::scope(|scope| {
        let work = &work;
        let start = |(index, item)| scope.spawn(move || work(index, item));
        let threads: Vec<_> = items.iter().enumerate().map(start).collect();
        let results = threads.into_iter().map(|thread| {
            let stopped = |_| Error::answer("Depaper", "a thread stopped");
            thread.join().map_err(stopped)?
        });
        results.collect()
    })
}
