//! Child processes: how they start, what they may use, and how they end.
//!
//! Document readers run with an empty environment, with limits of the operating
//! system, and in a process group that ends with the call. No shell takes part.
//! It gives up its rights on the network and on other files, see [`rights_left`].
//!
//! A trusted import script uses [`run_script`] with the server's rights.
//! Other programs use one of two calls. [`run`] starts a program for one task, in a private
//! folder and without input. A [`Worker`] is Depaper itself. It answers
//! questions through its input and output, one after the other.
//!
//! A program that is about to start cannot set its own limits, and Rust has no
//! safe function that runs between `fork` and `exec`. So Depaper starts itself
//! first, sets the limits there, and then does the work or becomes the wanted
//! program.

mod error;
mod gate;
mod limited;
mod memory;
mod rights;
mod run;
mod script;
mod start;
mod stop;
mod worker;

pub use error::{Error, Result};
pub use gate::{Canceled, Gate, Places};
pub use limited::become_program;
pub use memory::memory;
pub use rights::{Rights, rights_left, try_rights};
pub use run::{Bounds, Call, Ended, plain, run};
pub use script::run_script;
pub use stop::Stop;
pub use worker::{Limits, Worker, work, work_with_stack};

/// The first argument of the program when Depaper starts itself as a child
/// process. The second one names the task. The arguments are not meant for
/// people.
pub const CHILD_PROCESS: &str = "child-process";
/// The task to become another program, see [`become_program`].
pub const LIMITED: &str = "limited";
/// The task to say which rights a child process gives up, see [`rights_left`].
pub const RIGHTS: &str = "rights";
/// The last message of a process that ended itself, because a library got no
/// memory.
pub const OUT_OF_MEMORY: &str = "a library got no memory";
