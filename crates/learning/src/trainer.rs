//! The training in a process of its own, with a limit for its memory.
//!
//! The server gives it the texts in small portions, asks it to go on until all labels are
//! learned, and gets the model in parts. So the server can stop between two questions, and
//! this process needs neither the database nor a file.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use depaper_child::{Error, Limits, Result, Worker, work};
use depaper_search::Language;
use serde::{Deserialize, Serialize};

use crate::{Example, Label, Learner, Training, Tuning};

/// The task of the child process, see [`depaper_child::CHILD_PROCESS`].
pub const TASK: &str = "learning";
/// The name in messages.
const NAME: &str = "the training of the automatic matching";
/// How long the process works for one answer.
const STEP: Duration = Duration::from_millis(200);
/// The size of a part of the model.
const PART: usize = 512 * 1024;

#[derive(Serialize, Deserialize)]
enum Question<'a> {
    Begin {
        language: Option<&'a str>,
        labels: Vec<Label>,
    },
    Read(Vec<Example>),
    GoOn,
    /// The part of the model that begins at this byte.
    Part(usize),
}

/// The side of the server.
#[derive(Debug)]
pub struct Trainer {
    worker: Worker,
}

impl Trainer {
    /// `own` is a program that calls [`child_process`]. `memory` is in bytes.
    ///
    /// # Errors
    ///
    /// If the process does not work.
    pub fn start(
        own: &Path,
        memory: u64,
        language: Option<Language>,
        labels: Vec<Label>,
    ) -> Result<Self> {
        let limits = Limits {
            memory,
            seconds: 60,
            wait: Duration::from_mins(10),
        };
        let mut trainer = Self {
            worker: Worker::start(own, TASK, NAME, limits)?,
        };
        trainer.ask(&Question::Begin {
            language: language.map(Language::name),
            labels,
        })?;
        Ok(trainer)
    }

    /// Gives it some documents to read. A few hundred at once are a good number.
    ///
    /// # Errors
    ///
    /// If the process does not work.
    pub fn read(&mut self, examples: Vec<Example>) -> Result<()> {
        self.ask(&Question::Read(examples)).map(|_| ())
    }

    /// Learns for a fraction of a second. The result is the number of labels that are left.
    /// This is for the time after the last document.
    ///
    /// # Errors
    ///
    /// If the process does not work, such as when it needs more memory than it may have.
    pub fn go_on(&mut self) -> Result<Option<u32>> {
        let answer = self.ask(&Question::GoOn)?;
        Ok(answer.first_chunk().map(|left| u32::from_le_bytes(*left)))
    }

    /// The model in the form for [`crate::Model::read`], when nothing is left to learn.
    ///
    /// # Errors
    ///
    /// If the process does not work.
    pub fn finish(mut self) -> Result<Vec<u8>> {
        let mut model = Vec::new();
        loop {
            let part = self.ask(&Question::Part(model.len()))?;
            if part.is_empty() {
                return Ok(model);
            }
            model.extend(part);
        }
    }

    fn ask(&mut self, question: &Question<'_>) -> Result<Vec<u8>> {
        let question = serde_json::to_vec(question).map_err(|error| Error::Answer {
            program: NAME.into(),
            reason: error.to_string(),
        })?;
        self.worker.ask(&question)
    }
}

enum State {
    New,
    Reading(Box<Learner>),
    Learning(Box<Training>),
    Finished(Vec<u8>),
}

/// The whole work of the child process, with the arguments behind the task.
pub fn child_process(arguments: impl IntoIterator<Item = OsString>) -> ExitCode {
    let mut state = State::New;
    work(arguments, move |question| {
        // Only the server asks, and it is the same program.
        let question = serde_json::from_slice(&question).expect("the server sends this form");
        let (next, answer) = std::mem::replace(&mut state, State::New).answer(question);
        state = next;
        answer
    })
}

impl State {
    fn answer(self, question: Question<'_>) -> (Self, Vec<u8>) {
        match (self, question) {
            (_, Question::Begin { language, labels }) => {
                let language = language.and_then(Language::named);
                let learner = Learner::new(language, labels, Tuning::default());
                (Self::Reading(Box::new(learner)), Vec::new())
            }
            (Self::Reading(mut learner), Question::Read(examples)) => {
                for example in &examples {
                    learner.read(example);
                }
                (Self::Reading(learner), Vec::new())
            }
            (Self::Reading(learner), Question::GoOn) => {
                Self::Learning(Box::new(learner.ready())).answer(Question::GoOn)
            }
            (Self::Learning(mut training), Question::GoOn) => {
                if training.go_on(STEP) {
                    let left = u32::try_from(training.left()).unwrap_or(u32::MAX);
                    (Self::Learning(training), left.to_le_bytes().to_vec())
                } else {
                    (Self::Finished(training.finish().write()), Vec::new())
                }
            }
            (Self::Finished(model), Question::Part(begin)) => {
                let rest = model.get(begin..).unwrap_or_default();
                let part = rest[..rest.len().min(PART)].to_vec();
                (Self::Finished(model), part)
            }
            (state, _) => (state, Vec::new()),
        }
    }
}
