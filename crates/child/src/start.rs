//! The thread that starts the child processes of the server.
//!
//! For each new filter of calls, the kernel makes a program and tells all processors about
//! it. On a busy computer with many processors, this needs longer than all other rights
//! together. But a filter holds for a thread and for every process that this thread starts.
//! So one thread takes the filter once, and starts everything.

use std::io;
use std::process::{Child, Command};
use std::sync::LazyLock;
use std::sync::mpsc::{SendError, Sender, channel};

use crate::rights::{refuse_calls, refuses_calls};

type Request = (Command, Sender<io::Result<Child>>);

static STARTER: LazyLock<Option<Sender<Request>>> = LazyLock::new(|| {
    let (sender, requests) = channel::<Request>();
    let work = move || {
        // Without the filter, each child process tries to get it for itself.
        let _ = refuse_calls();
        for (mut command, answer) in requests {
            let _ = answer.send(command.spawn());
        }
    };
    let thread = std::thread::Builder::new().name("starter".into());
    thread.spawn(work).ok().map(|_| sender)
});

/// Starts a program that has the filter of [`refuse_calls`] already. This is only for the
/// child processes that read documents. Another program of the server, such as a script of
/// the user, can need the network, so it must not come from here.
///
/// # Errors
///
/// The program does not start.
pub(crate) fn start(mut command: Command) -> io::Result<Child> {
    // This process is a child process itself, so its programs get the filter from it.
    match refuses_calls() {
        true => command.spawn(),
        false => start_by(STARTER.as_ref(), command),
    }
}

/// Without the thread, a child process has no filter yet, and takes one itself before it
/// becomes the program.
fn start_by(starter: Option<&Sender<Request>>, mut command: Command) -> io::Result<Child> {
    let Some(starter) = starter else {
        return command.spawn();
    };
    let (sender, answer) = channel();
    if let Err(SendError((mut command, _))) = starter.send((command, sender)) {
        return command.spawn();
    }
    let ended = |_| {
        Err(io::Error::other(
            "the thread that starts programs has ended",
        ))
    };
    answer.recv().unwrap_or_else(ended)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::net::TcpListener;
    use std::process::Stdio;

    use super::*;

    /// A program that opens a connection.
    fn connect(server: &TcpListener) -> Command {
        let address = server.local_addr().unwrap();
        let mut command = Command::new("bash");
        let line = format!("exec 3<>/dev/tcp/127.0.0.1/{}", address.port());
        command.args(["-c", &line]).stderr(Stdio::null());
        command
    }

    fn succeeds(child: io::Result<Child>) -> bool {
        child.unwrap().wait().unwrap().success()
    }

    #[test]
    fn only_the_child_processes_for_documents_lose_the_network() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        assert!(!succeeds(start(connect(&server))));
        // This thread is free, and so are the programs that it starts itself.
        assert!(!refuses_calls());
        assert!(succeeds(connect(&server).spawn()));
        let other = std::thread::spawn(move || {
            assert!(succeeds(connect(&server).spawn()));
        });
        other.join().unwrap();
        // The programs of a child process have the same filter.
        std::thread::spawn(|| {
            refuse_calls().unwrap();
            assert!(refuses_calls());
            let mut command = Command::new("chmod");
            command.args(["600", "/dev/null"]).stderr(Stdio::null());
            assert!(!succeeds(start(command)));
        })
        .join()
        .unwrap();
    }

    #[test]
    fn a_program_starts_without_the_thread_too() {
        let (starter, requests) = channel();
        assert!(succeeds(start_by(None, Command::new("true"))));
        let first = std::thread::spawn(move || {
            // The thread ends while it has a request.
            drop(requests.recv().unwrap());
        });
        start_by(Some(&starter), Command::new("true")).unwrap_err();
        first.join().unwrap();
        assert!(succeeds(start_by(Some(&starter), Command::new("true"))));
    }
}
