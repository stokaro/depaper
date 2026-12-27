//! Templates in a process of their own.
//!
//! A template is a small program that a user writes, and one user must not slow
//! the server down for the others. Two limits protect it:
//!
//! - The template has a number of steps, see `template/budget.rs`. It gives the
//!   same result on a busy computer as on a fast one, so this limit decides
//!   whether a document gets its name.
//! - The process has limits of the operating system for its memory and its
//!   processor time. They are the emergency stop for everything that the steps
//!   do not count right.
//!
//! The process gets only the values that the template may see, and gives back a
//! name or the reason why there is none.

use std::borrow::Cow;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use depaper_child::{Error as ProcessError, Limits, Worker, work_with_stack};
use serde::{Deserialize, Serialize};

use crate::{Document, Error, Failure, Placeholders, name, needs_content, try_out, workflow};

/// The task of the child process, see [`depaper_child::CHILD_PROCESS`].
pub const TASK: &str = "file-names";

/// The memory for a template, in bytes. An ordinary one needs less than a
/// hundredth of it.
const MEMORY: u64 = 256 << 20;

/// The memory for calls inside calls, in bytes. The system counts all of it from
/// the start. The deepest template that the engine accepts needs a part of it.
const STACK: usize = 64 << 20;

/// So many bytes a process can take for each question. The text of a document
/// can be longer, and then the process gets more memory.
const QUESTION: usize = 4 << 20;

/// How often the process has the question in its memory: as it came, as a
/// document, and as values of the template.
const COPIES: u64 = 4;

/// The processor time for each template, in seconds. The number of steps is used
/// up much earlier.
const SECONDS: u64 = 5;

/// The time on the clock, for a process that hangs.
const WAIT: Duration = Duration::from_secs(60);

#[expect(
    clippy::large_enum_variant,
    reason = "there is only one at a time, and most of them are the large one"
)]
#[derive(Serialize, Deserialize)]
enum Question<'a> {
    Name {
        template: Cow<'a, str>,
        document: Cow<'a, Document>,
        removes_missing: bool,
    },
    TryOut {
        template: Cow<'a, str>,
    },
    /// The next two are for workflows.
    Text {
        template: Cow<'a, str>,
        placeholders: Cow<'a, Placeholders>,
    },
    Check {
        template: Cow<'a, str>,
    },
}

impl Question<'_> {
    fn template(&self) -> &str {
        match self {
            Self::Name { template, .. }
            | Self::TryOut { template }
            | Self::Text { template, .. }
            | Self::Check { template } => template,
        }
    }
}

/// Runs templates in a child process, one after the other. The start of the
/// process costs much more than an ordinary template, so use one runner for many
/// names. Each of them has limits of its own.
///
/// Everything here blocks the thread. The process ends with the runner, and with
/// the thread that asked first. So do not keep a runner for later.
#[derive(Debug)]
pub struct Runner {
    own: PathBuf,
    /// The process after its last answer, and the longest question for it.
    process: Option<(Worker, usize)>,
}

impl Runner {
    /// `own` is the program that calls [`child_process`] for [`TASK`]. The first
    /// question starts it.
    #[must_use]
    pub fn new(own: PathBuf) -> Self {
        Self { own, process: None }
    }

    /// The name that the template gives, with `/` between the folders and
    /// without an extension. The caller adds the rest, and then
    /// [`check_length`](crate::check_length) says whether it is short enough.
    ///
    /// # Errors
    ///
    /// If the template has a mistake or needs too much, or if the text is no
    /// name. [`Error::Process`] is the only one that is not the fault of the
    /// template.
    pub fn name(
        &mut self,
        template: &str,
        document: &Document,
        removes_missing: bool,
    ) -> Result<String, Error> {
        if document.content.is_none() && needs_content(template) {
            return Err(Failure::new("the text of the document is missing").into());
        }
        self.ask(&Question::Name {
            template: template.into(),
            document: Cow::Borrowed(document),
            removes_missing,
        })
    }

    /// Looks for a mistake in a template: in its form, or with an invented
    /// document that has a value everywhere. Nobody knows the custom fields here.
    /// So a template with one has to have the right form, and must not lead out of
    /// the folder.
    ///
    /// # Errors
    ///
    /// If a document like this one gets no name, or if the process does not run.
    pub fn try_out(&mut self, template: &str) -> Result<(), Error> {
        let template = template.into();
        self.ask(&Question::TryOut { template }).map(drop)
    }

    /// The text that a template of a workflow gives, for a title, a mail or a webhook. It
    /// can be empty. A value that is put in is no template, whatever it looks like.
    ///
    /// # Errors
    ///
    /// If the template has a mistake or needs too much. [`Error::Process`] is the only one
    /// that is not the fault of the template.
    pub fn text(&mut self, template: &str, placeholders: &Placeholders) -> Result<String, Error> {
        self.ask(&Question::Text {
            template: template.into(),
            placeholders: Cow::Borrowed(placeholders),
        })
    }

    /// Looks for a mistake in a template of a workflow: in its form, or a name of a
    /// variable, a filter or a test that does not exist. The template can still fail for a
    /// document, for example without a custom field that it asks for.
    ///
    /// # Errors
    ///
    /// If the template has such a mistake, or if the process does not run.
    pub fn check_text(&mut self, template: &str) -> Result<(), Error> {
        let template = template.into();
        self.ask(&Question::Check { template }).map(drop)
    }

    fn ask(&mut self, question: &Question) -> Result<String, Error> {
        if question.template().len() > crate::template::SOURCE {
            return Err(Failure::too_long().into());
        }
        let question = serde_json::to_vec(question).map_err(unreadable)?;
        let fits = |(_, longest): &(Worker, usize)| question.len() <= *longest;
        if let Some(mut process) = self.process.take_if(|process| fits(process)) {
            match process.0.ask(&question) {
                // Somebody has ended the process since its last answer.
                Err(ProcessError::Stopped { .. } | ProcessError::Killed { .. }) => {}
                answer => return self.read(process, answer),
            }
        }
        let longest = question.len().max(QUESTION);
        let mut process = (self.start(longest)?, longest);
        let mut answer = process.0.ask(&question);
        // Probably the memory of the computer was full. The limits of this process
        // are small, so the template is not the reason, and the next process can
        // live. It gets one try, because the server waits.
        if let Err(ProcessError::Killed { .. }) = answer {
            process = (self.start(longest)?, longest);
            answer = process.0.ask(&question);
        }
        self.read(process, answer)
    }

    fn start(&self, longest: usize) -> Result<Worker, ProcessError> {
        let limits = Limits {
            memory: MEMORY + STACK as u64 + COPIES * longest as u64,
            seconds: SECONDS,
            wait: WAIT,
        };
        Worker::start(&self.own, TASK, "the process for templates", limits)
    }

    /// Reads the answer, and keeps the process for the next question.
    fn read(
        &mut self,
        process: (Worker, usize),
        answer: Result<Vec<u8>, ProcessError>,
    ) -> Result<String, Error> {
        let answer = answer.map_err(|error| match error {
            // The limit of the process has the stack and the question too. The
            // documentation names what is left for the template.
            ProcessError::OutOfMemory { program, .. } => ProcessError::OutOfMemory {
                program,
                megabytes: MEMORY >> 20,
            },
            error => error,
        });
        match answer {
            Ok(answer) => {
                self.process = Some(process);
                serde_json::from_slice::<Result<_, _>>(&answer)
                    .map_err(|error| Failure::new(unreadable(error)))?
            }
            Err(
                error @ (ProcessError::TookTooLong { .. }
                | ProcessError::OutOfMemory { .. }
                | ProcessError::Stopped { .. }
                | ProcessError::Killed { .. }),
            ) => Err(Failure::too_much(format_args!(": {error}")).into()),
            // It did not start. After its start, a process without an answer has
            // met a mistake that this template shows.
            Err(error @ (ProcessError::NotStarted { .. } | ProcessError::Files { .. })) => {
                Err(error.into())
            }
            Err(error) => Err(Failure::new(error).into()),
        }
    }
}

fn unreadable(error: serde_json::Error) -> ProcessError {
    ProcessError::Answer {
        program: "the process for templates".into(),
        reason: error.to_string(),
    }
}

/// The whole work of the child process. `arguments` are those behind [`TASK`].
/// The program calls this function before it reads settings or opens files.
pub fn child_process(arguments: impl IntoIterator<Item = OsString>) -> ExitCode {
    work_with_stack(arguments, STACK, |question| answer(&question))
}

fn answer(question: &[u8]) -> Vec<u8> {
    let answer = match serde_json::from_slice(question) {
        Ok(Question::Name {
            template,
            document,
            removes_missing,
        }) => name(&template, &document, removes_missing),
        Ok(Question::TryOut { template }) => try_out(&template).map(|()| String::new()),
        Ok(Question::Text {
            template,
            placeholders,
        }) => workflow::text(&template, &placeholders).map_err(Error::from),
        Ok(Question::Check { template }) => workflow::check(&template)
            .map(|()| String::new())
            .map_err(Error::from),
        Err(error) => Err(Failure::new(format!("cannot read the question: {error}")).into()),
    };
    // A text and two kinds of reasons always have a form in JSON. An empty
    // answer is none, so the other side says that it cannot read it.
    serde_json::to_vec(&answer).unwrap_or_default()
}
