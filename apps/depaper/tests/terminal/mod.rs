//! Somebody who types the answers to the questions of a command.

use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};

/// A command in a terminal. `script` is a part of macOS and of the usual Linux
/// distributions.
pub struct Terminal {
    process: Child,
    shown: String,
}

impl Terminal {
    pub fn start(command: &Command) -> Self {
        let mut script = Command::new("script");
        let program = command.get_program().to_str().unwrap();
        let arguments = command
            .get_args()
            .map(|argument| argument.to_str().unwrap());
        if cfg!(target_os = "macos") {
            script.args(["-q", "/dev/null", program]).args(arguments);
        } else {
            let line = [program].into_iter().chain(arguments).collect::<Vec<_>>();
            script.args(["-qec", &line.join(" "), "/dev/null"]);
        }
        for (name, value) in command.get_envs() {
            if let Some(value) = value {
                script.env(name, value);
            }
        }
        let script = script.stdin(Stdio::piped()).stdout(Stdio::piped());
        Self {
            process: script.spawn().unwrap(),
            shown: String::new(),
        }
    }

    /// Waits for a question while another client can change the archive.
    pub fn wait_for(&mut self, question: &str) {
        let output = self.process.stdout.as_mut().unwrap();
        let mut byte = [0];
        let mut rest = String::new();
        while !rest.contains(question) {
            assert_eq!(
                output.read(&mut byte).unwrap(),
                1,
                "{question}: {}{rest}",
                self.shown
            );
            rest.push(byte[0].into());
        }
        self.shown += &rest;
    }

    /// Waits for a question, and answers it.
    pub fn answer(&mut self, question: &str, answer: &str) {
        self.wait_for(question);
        // The program turns the echo off right after the question.
        std::thread::sleep(std::time::Duration::from_millis(300));
        let input = self.process.stdin.as_mut().unwrap();
        writeln!(input, "{answer}").unwrap();
    }

    pub fn end(mut self) -> (bool, String) {
        let output = self.process.stdout.as_mut().unwrap();
        let mut rest = Vec::new();
        output.read_to_end(&mut rest).unwrap();
        let shown = self.shown + &String::from_utf8_lossy(&rest);
        (self.process.wait().unwrap().success(), shown)
    }
}
