//! What each step of the work in the child process needs.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::child::{Bounds, Call, Ended, Stop, run};
use crate::error::{Error, Result};
use crate::programs::Programs;
use crate::rules::Reading;
use crate::settings::{Output, Settings};

pub struct Context<'a> {
    pub programs: &'a Programs,
    /// Private to this process. Somebody else removes it.
    pub folder: &'a Path,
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
            folder: self.folder,
            bounds: self.bounds,
            end: end.min(self.end),
            threads: 1,
            leads_group: false,
        };
        run(call, &Stop::new())
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.folder.join(name)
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
