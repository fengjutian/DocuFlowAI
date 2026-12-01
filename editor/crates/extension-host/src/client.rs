//! The process of the extension host.
//!
//! The host is a program of its own: the editor starts it, writes lines to
//! its input and reads lines from its output. Nothing of the host runs inside
//! the editor — that is the point: a host that crashes takes its own process
//! with it, not the window.
//!
//! The lines are [`crate::protocol`] messages. The reading happens on a
//! thread of its own, the way the language server and the debug adapter are
//! read: the window must not wait for a program it started.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::protocol::{self, Message};

/// How long the host is given to stop before it is killed.
const STOP_TIMEOUT: Duration = Duration::from_millis(300);

/// Something went wrong while talking to the host.
#[derive(Debug, thiserror::Error)]
pub enum HostError {
    #[error("could not start the extension host: {0}")]
    Spawn(#[source] std::io::Error),
    #[error("the extension host has no input or no output")]
    Pipes,
    #[error("could not write to the extension host: {0}")]
    Write(#[source] std::io::Error),
    #[error("the message could not be written: {0}")]
    Message(#[from] serde_json::Error),
}

/// The extension host, running.
pub struct Client {
    /// The process.
    child: Child,
    /// Where the messages go. It is closed when the client stops, which is
    /// the way a host is told that no more messages are coming.
    stdin: Option<ChildStdin>,
    /// What the host has said, one line at a time.
    lines: Receiver<Result<String, String>>,
    /// The number the next request gets.
    next_id: u64,
}

impl Client {
    /// Starts a host program.
    ///
    /// The host's own log (its error output) is not mixed into the messages:
    /// a host that writes a warning to its error output must not break the
    /// conversation on its output.
    pub fn start(program: &str, args: &[String]) -> Result<Client, HostError> {
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(HostError::Spawn)?;
        let stdin = child.stdin.take().ok_or(HostError::Pipes)?;
        let stdout = child.stdout.take().ok_or(HostError::Pipes)?;
        let (sender, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                match line {
                    Ok(line) => {
                        if sender.send(Ok(line)).is_err() {
                            break;
                        }
                    }
                    Err(error) => {
                        let _ = sender.send(Err(error.to_string()));
                        break;
                    }
                }
            }
        });
        Ok(Client {
            child,
            stdin: Some(stdin),
            lines,
            next_id: 1,
        })
    }

    /// Asks the host something, and returns the number the answer will carry.
    pub fn request(&mut self, method: &str, params: Value) -> Result<u64, HostError> {
        let id = self.next_id;
        self.next_id += 1;
        let request = protocol::request(id, method, params);
        self.write(&request)?;
        Ok(id)
    }

    /// Tells the host something that is not answered.
    pub fn notify(&mut self, method: &str, params: Value) -> Result<(), HostError> {
        let notification = protocol::notification(method, params);
        self.write(&notification)
    }

    /// Answers a question of the host.
    ///
    /// The number of the question is the number of the answer, so that the
    /// host knows which question is answered — the host may have more than
    /// one question waiting at the same time.
    pub fn answer(&mut self, id: u64, result: Value) -> Result<(), HostError> {
        let response = protocol::response(id, result);
        self.write(&response)
    }

    /// Answers a question of the host that cannot be answered.
    pub fn refuse(&mut self, id: u64, code: i64, message: &str) -> Result<(), HostError> {
        let response = protocol::refusal(id, code, message);
        self.write(&response)
    }

    /// Writes one message as one line.
    fn write<M: serde::Serialize>(&mut self, message: &M) -> Result<(), HostError> {
        let mut line = serde_json::to_string(message)?;
        line.push('\n');
        let stdin = self.stdin.as_mut().ok_or(HostError::Pipes)?;
        stdin.write_all(line.as_bytes()).map_err(HostError::Write)?;
        stdin.flush().map_err(HostError::Write)
    }

    /// Takes what the host has said since the last time, without waiting.
    ///
    /// A line that is not a message is kept as an error: a host that talks
    /// nonsense has to be seen, not dropped.
    pub fn drain(&mut self) -> Vec<Result<Message, String>> {
        let mut messages = Vec::new();
        loop {
            match self.lines.try_recv() {
                Ok(Ok(line)) => {
                    if line.trim().is_empty() {
                        continue;
                    }
                    messages.push(protocol::parse_line(&line));
                }
                Ok(Err(error)) => {
                    messages.push(Err(error));
                    break;
                }
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
            }
        }
        messages
    }

    /// Whether the host is still running.
    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Asks the host to stop, and waits for it a little.
    ///
    /// A host that does not stop is killed: a program the editor started is a
    /// program the editor is responsible for.
    pub fn shutdown(mut self) {
        let _ = self.request(protocol::SHUTDOWN, Value::Null);
        // Closing the input is the polite second half of "stop": a host
        // reading lines sees the end of its input.
        self.stdin = None;
        let deadline = Instant::now() + STOP_TIMEOUT;
        while Instant::now() < deadline {
            if !self.is_running() {
                let _ = self.child.wait();
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    /// Kills the host without asking.
    pub fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_is_not_there_cannot_be_started() {
        let error = match Client::start("this-program-is-not-there-at-all", &[]) {
            Ok(_) => panic!("there is no such program"),
            Err(error) => error,
        };
        assert!(matches!(error, HostError::Spawn(_)), "got {error:?}");
    }
}
