//! The session: the conversation the editor has with one host.
//!
//! The host is a program of its own. The editor starts it, says hello, asks
//! it to load an extension, and asks it to run a command. The answers come
//! back on a thread of their own, so the window collects them once per
//! frame — the same way the answers of the language server and of the agent
//! are collected.
//!
//! This module is that conversation, and nothing else: it says what the host
//! said, and the window decides where that goes. A message for the person
//! goes to the status bar, a line of the host's log goes to the developer
//! panel. That split is what keeps the rules of this file testable without a
//! screen.
//!
//! The rules it holds:
//!
//! * **An extension is loaded before its command runs.** The loading is the
//!   host's business — only it knows which file to load — so the editor asks
//!   for it and waits for the answer. A command that waits for an extension
//!   that never comes is told why, instead of waiting for ever.
//! * **The host may ask the editor something.** The conversation goes both
//!   ways: the host asks for the roots of the workspace, for the text of a
//!   file, and the editor answers — the answer carries the number of the
//!   question, so that it finds its own question.
//! * **A host that is gone is said out loud.** A program the editor started
//!   is a program the editor is responsible for.
//! * **A line that is not a message is not dropped.** A host that talks
//!   nonsense is a host the person has to fix.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::protocol::{self, ExtensionSpec, Message};
use crate::{Client, HostError};

/// The extension a command belongs to: what the host needs to load it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedExtension {
    /// The id of the extension: `publisher.name`.
    pub id: String,
    /// The folder it lives in.
    pub folder: String,
    /// The program it runs, relative to the folder.
    pub main: String,
}

impl LoadedExtension {
    /// The extension with that id, folder and program.
    pub fn new(id: &str, folder: &str, main: &str) -> Self {
        LoadedExtension {
            id: id.to_owned(),
            folder: folder.to_owned(),
            main: main.to_owned(),
        }
    }
}

/// What a request to the host was for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Subject {
    /// The handshake that opens the conversation.
    Handshake,
    /// Loading an extension, named by its id.
    Activate(String),
    /// Running a command, named by its id.
    Command(String),
}

/// What the host said.
#[derive(Clone, Debug, PartialEq)]
pub enum HostEvent {
    /// A message for the person: it goes to the status bar.
    Message(String),
    /// A line of the host's own log: it goes to the developer panel.
    Log(String),
    /// The answer to a request.
    Answer {
        /// What the request was for.
        subject: Subject,
        /// What the host said, when it worked.
        result: Option<Value>,
        /// Why it did not work, when it did not.
        error: Option<String>,
    },
    /// A question of the host that the editor has to answer.
    ///
    /// The number is the one the question carries: the answer carries it
    /// back, so that the host knows which question is answered.
    Asked {
        /// The number of the question.
        id: u64,
        /// What is asked.
        method: String,
        /// What is asked with.
        params: Value,
    },
    /// The host said something that is not a message.
    Broken(String),
    /// The host is gone.
    Gone,
}

/// The host, running.
pub struct HostSession {
    /// The conversation itself.
    client: Client,
    /// The requests that are waiting for an answer.
    waiting: BTreeMap<u64, Subject>,
    /// The extensions the host has loaded.
    activated: BTreeSet<String>,
    /// The extensions the host is loading right now, and the request that
    /// asks for it.
    activating: BTreeMap<String, u64>,
    /// The commands that wait for their extension to be loaded.
    queued: BTreeMap<String, Vec<String>>,
}

impl HostSession {
    /// Starts the host and says hello to it.
    ///
    /// The extensions that are named are the ones that are switched on
    /// **and** have a program: an extension without a program is not named,
    /// because there is nothing for the host to load.
    pub fn start(
        program: &str,
        args: &[String],
        extensions: &[ExtensionSpec],
        editor_version: &str,
    ) -> Result<HostSession, HostError> {
        let mut client = Client::start(program, args)?;
        let id = client.request(
            protocol::INITIALIZE,
            protocol::initialize_params(editor_version, extensions),
        )?;
        let mut waiting = BTreeMap::new();
        waiting.insert(id, Subject::Handshake);
        Ok(HostSession {
            client,
            waiting,
            activated: BTreeSet::new(),
            activating: BTreeMap::new(),
            queued: BTreeMap::new(),
        })
    }

    /// Whether the host has said hello.
    pub fn is_ready(&self) -> bool {
        !self
            .waiting
            .values()
            .any(|subject| matches!(subject, Subject::Handshake))
    }

    /// Runs a command of an extension.
    ///
    /// The extension is loaded first when it is not loaded yet: the host is
    /// asked to load it, and the command waits for the answer.
    pub fn run_command(
        &mut self,
        command: &str,
        extension: &LoadedExtension,
    ) -> Result<(), String> {
        if self.activated.contains(&extension.id) {
            self.send_execute(command)?;
            return Ok(());
        }
        if self.activating.contains_key(&extension.id) {
            // The host is loading it right now: the command waits for it.
            self.queued
                .entry(extension.id.clone())
                .or_default()
                .push(command.to_owned());
            return Ok(());
        }
        let id = self
            .client
            .request(
                protocol::ACTIVATE,
                protocol::activate_params(&extension.id, &extension.folder, &extension.main),
            )
            .map_err(|error| format!("扩展 {} 加载不了：{error}", extension.id))?;
        self.activating.insert(extension.id.clone(), id);
        self.waiting.insert(id, Subject::Activate(extension.id.clone()));
        self.queued
            .entry(extension.id.clone())
            .or_default()
            .push(command.to_owned());
        Ok(())
    }

    /// Asks the host to load an extension, without running anything of it.
    ///
    /// A **view** of an extension is filled by the extension itself: the
    /// editor asks for the extension to be loaded, and the extension puts its
    /// rows in the view. Loading an extension that is loaded already is not a
    /// mistake: the host is not asked twice.
    pub fn load(&mut self, extension: &LoadedExtension) -> Result<(), String> {
        if self.activated.contains(&extension.id) || self.activating.contains_key(&extension.id) {
            return Ok(());
        }
        let id = self
            .client
            .request(
                protocol::ACTIVATE,
                protocol::activate_params(&extension.id, &extension.folder, &extension.main),
            )
            .map_err(|error| format!("扩展 {} 加载不了：{error}", extension.id))?;
        self.activating.insert(extension.id.clone(), id);
        self.waiting.insert(id, Subject::Activate(extension.id.clone()));
        Ok(())
    }

    /// Asks the host to run a command.
    fn send_execute(&mut self, command: &str) -> Result<(), String> {
        let id = self
            .client
            .request(
                protocol::EXECUTE_COMMAND,
                protocol::execute_params(command, Value::Null),
            )
            .map_err(|error| format!("命令 {command} 发不出去：{error}"))?;
        self.waiting.insert(id, Subject::Command(command.to_owned()));
        Ok(())
    }

    /// Takes what the host has said since the last time.
    pub fn pump(&mut self) -> Vec<HostEvent> {
        let mut events = Vec::new();
        for message in self.client.drain() {
            match message {
                Ok(Message::Response(response)) => {
                    let Some(subject) = self.waiting.remove(&response.id) else {
                        // An answer to something that was not asked: the host
                        // is talking about a conversation of its own.
                        events.push(HostEvent::Broken(format!(
                            "宿主回答了一个没有问过的问题（{}）",
                            response.id
                        )));
                        continue;
                    };
                    let error = response
                        .error
                        .map(|error| format!("{}（{}）", error.message, error.code));
                    if let Subject::Activate(extension) = &subject {
                        self.activating.remove(extension);
                        if error.is_none() {
                            self.activated.insert(extension.clone());
                        }
                    }
                    events.push(HostEvent::Answer {
                        subject: subject.clone(),
                        result: response.result,
                        error: error.clone(),
                    });
                    if let Subject::Activate(extension) = &subject {
                        self.run_the_queued(extension, error.as_deref(), &mut events);
                    }
                }
                Ok(Message::Notification(notification)) => {
                    let Some(text) = protocol::text_of(&notification) else {
                        continue;
                    };
                    if notification.method == protocol::SHOW_MESSAGE {
                        events.push(HostEvent::Message(text));
                    } else {
                        events.push(HostEvent::Log(text));
                    }
                }
                Ok(Message::Request(request)) => {
                    // The host asks the editor something: the answer goes
                    // back with the number of the question, so that the host
                    // knows which question is answered.
                    events.push(HostEvent::Asked {
                        id: request.id,
                        method: request.method,
                        params: request.params,
                    });
                }
                Err(error) => events.push(HostEvent::Broken(error)),
            }
        }
        if !self.client.is_running() && !self.waiting.is_empty() {
            self.waiting.clear();
            self.activating.clear();
            self.queued.clear();
            events.push(HostEvent::Gone);
        }
        events
    }

    /// Runs the commands that waited for their extension to be loaded.
    ///
    /// When the loading failed, the commands are told why: a command that
    /// waits for an extension that never came must not wait for ever.
    fn run_the_queued(
        &mut self,
        extension: &str,
        error: Option<&str>,
        events: &mut Vec<HostEvent>,
    ) {
        let Some(commands) = self.queued.remove(extension) else {
            return;
        };
        for command in commands {
            match error {
                Some(error) => events.push(HostEvent::Answer {
                    subject: Subject::Command(command),
                    result: None,
                    error: Some(format!("扩展 {extension} 没有加载起来：{error}")),
                }),
                None => {
                    if let Err(error) = self.send_execute(&command) {
                        events.push(HostEvent::Answer {
                            subject: Subject::Command(command),
                            result: None,
                            error: Some(error),
                        });
                    }
                }
            }
        }
    }

    /// Asks the host to stop.
    pub fn shutdown(self) {
        self.client.shutdown();
    }

    /// Answers a question of the host.
    ///
    /// The number of the question is the number of the answer: the host may
    /// have more than one question waiting at the same time, and the answer
    /// has to find its own.
    pub fn answer(&mut self, id: u64, result: Value) -> Result<(), String> {
        self.client
            .answer(id, result)
            .map_err(|error| format!("答案发不出去：{error}"))
    }

    /// Answers a question of the host that cannot be answered.
    pub fn refuse(&mut self, id: u64, code: i64, message: &str) -> Result<(), String> {
        self.client
            .refuse(id, code, message)
            .map_err(|error| format!("回绝发不出去：{error}"))
    }
}
