//! The host of the extensions, as the window sees it.
//!
//! An extension is a program of its own. The editor does not run it: it
//! starts a **host** — a program of its own — and the host runs the
//! extensions. The conversation is JSON-RPC, one message per line, and it
//! lives in the crate `codeweaver-extension-host`.
//!
//! This component is the **session** of that conversation, plus the
//! **ownership of the commands**: which command belongs to which extension,
//! and which of them can be run at all.
//!
//! It knows nothing about a window. It says what the host said, and the
//! window decides where that goes: a message for the person goes to the
//! status bar, a line of the host's log goes to the developer panel. That
//! split is what makes the rules of this file testable without a screen.
//!
//! The rules it holds:
//!
//! * **A command belongs to its extension.** The group of the command in the
//!   palette is the name of the extension, not one of the editor's own.
//! * **An extension that is switched off has no commands.** It is not given
//!   to the host either.
//! * **An extension without a program has commands, but they cannot run.**
//!   They are listed, and pressing one says why, rather than doing nothing.
//! * **The host is asked to load an extension before its command runs.** The
//!   loading is the host's business — only it knows which file to load — so
//!   the editor asks for it and waits for the answer.

use std::collections::{BTreeMap, BTreeSet};
use std::env;

use codeweaver_extension_host::protocol::{self, ExtensionSpec, Message};
use codeweaver_extension_host::{Client, HostError};
use codeweaver_extensions::Installed;
use serde_json::Value;

/// One command an extension adds to the editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionCommand {
    /// The id of the command: `publisher.name.something`.
    pub id: String,
    /// The name the person reads in the command palette.
    pub title: String,
    /// The name of the extension it belongs to: the group in the palette.
    pub extension: String,
    /// The id of the extension it belongs to.
    pub extension_id: String,
    /// Whether the extension has a program that can run the command.
    pub runnable: bool,
}

/// The commands of the extensions that are switched on.
///
/// An extension that is off has no commands at all: it is not in the list, so
/// its commands are not in the command table either. An extension without a
/// program **is** in the list, marked as one that cannot run — a command that
/// is not there cannot be pressed and explained either.
pub fn commands_of(extensions: &[Installed]) -> Vec<ExtensionCommand> {
    let mut commands = Vec::new();
    for installed in extensions.iter().filter(|one| one.enabled) {
        let extension_id = installed.manifest.id();
        let runnable = installed.manifest.main.is_some();
        for contribution in &installed.manifest.commands {
            commands.push(ExtensionCommand {
                id: contribution.command.clone(),
                title: contribution.title.clone(),
                extension: installed.manifest.display_name.clone(),
                extension_id: extension_id.clone(),
                runnable,
            });
        }
    }
    commands
}

/// The program of the host, and its arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostProgram {
    /// The program that is started.
    pub program: String,
    /// The arguments it is started with.
    pub args: Vec<String>,
}

impl HostProgram {
    /// Reads the host program from the environment.
    ///
    /// `CODEWEAVER_EXTENSION_HOST` names the program and
    /// `CODEWEAVER_EXTENSION_HOST_ARGS` holds its arguments, separated by
    /// spaces. Without the first one there is no host: the editor says so
    /// when a command is pressed.
    pub fn from_env() -> Option<Self> {
        let program = env::var("CODEWEAVER_EXTENSION_HOST").ok()?;
        let args = env::var("CODEWEAVER_EXTENSION_HOST_ARGS")
            .unwrap_or_default()
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        Some(HostProgram { program, args })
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
    /// The extensions the host was told about.
    ///
    /// They are kept so that a command can be run later without the window
    /// having to hand the folder over again.
    extensions: Vec<Installed>,
}

impl HostSession {
    /// Starts the host and says hello to it.
    ///
    /// The extensions that are switched on **and** have a program are named
    /// in the handshake; the rest are not, because there is nothing for the
    /// host to load.
    pub fn start(
        program: &str,
        args: &[String],
        extensions: &[Installed],
        editor_version: &str,
    ) -> Result<HostSession, HostError> {
        let mut client = Client::start(program, args)?;
        let specs: Vec<ExtensionSpec> = extensions
            .iter()
            .filter(|installed| installed.enabled)
            .filter_map(|installed| {
                let main = installed.manifest.main.clone()?;
                Some(ExtensionSpec {
                    id: installed.manifest.id(),
                    folder: installed.folder.display().to_string(),
                    main,
                    activation: installed.manifest.activation.clone(),
                })
            })
            .collect();
        let id = client.request(
            protocol::INITIALIZE,
            protocol::initialize_params(editor_version, &specs),
        )?;
        let mut waiting = BTreeMap::new();
        waiting.insert(id, Subject::Handshake);
        Ok(HostSession {
            client,
            waiting,
            activated: BTreeSet::new(),
            activating: BTreeMap::new(),
            queued: BTreeMap::new(),
            extensions: extensions.to_vec(),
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
    /// asked to load it, and the command waits for the answer. The command
    /// of an extension without a program is **refused out loud**: there is no
    /// program that could run it.
    pub fn run_command(&mut self, command: &ExtensionCommand) -> Result<(), String> {
        if !command.runnable {
            return Err(format!(
                "扩展 {} 没有程序，命令 {} 跑不了",
                command.extension, command.id
            ));
        }
        let (folder, main) = match self.installed_of(&command.extension_id) {
            Some(installed) => (
                installed.folder.display().to_string(),
                installed.manifest.main.clone().unwrap_or_default(),
            ),
            None => return Err(format!("扩展 {} 不见了", command.extension)),
        };
        if self.activated.contains(&command.extension_id) {
            self.send_execute(&command.id)?;
            return Ok(());
        }
        if self.activating.contains_key(&command.extension_id) {
            // The host is loading it right now: the command waits.
            self.queued
                .entry(command.extension_id.clone())
                .or_default()
                .push(command.id.clone());
            return Ok(());
        }
        let id = self.client.request(
            protocol::ACTIVATE,
            protocol::activate_params(&command.extension_id, &folder, &main),
        )?;
        self.activating.insert(command.extension_id.clone(), id);
        self.waiting.insert(id, Subject::Activate(command.extension_id.clone()));
        self.queued
            .entry(command.extension_id.clone())
            .or_default()
            .push(command.id.clone());
        Ok(())
    }

    /// The extension with that id, among the ones that were given to the
    /// host.
    fn installed_of(&self, id: &str) -> Option<&Installed> {
        self.extensions
            .iter()
            .find(|one| one.manifest.id() == id)
    }

    /// Asks the host to run a command.
    fn send_execute(&mut self, command: &str) -> Result<(), String> {
        let id = self
            .client
            .request(protocol::EXECUTE_COMMAND, protocol::execute_params(command, Value::Null))
            .map_err(|error| format!("命令 {command} 发不出去：{error}"))?;
        self.waiting.insert(id, Subject::Command(command.to_owned()));
        Ok(())
    }

    /// Takes what the host has said since the last time.
    ///
    /// The host talks on a thread of its own, so the window collects its
    /// words once per frame.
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
    fn run_the_queued(&mut self, extension: &str, error: Option<&str>, events: &mut Vec<HostEvent>) {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use codeweaver_extensions::Manifest;
    use std::path::PathBuf;

    /// An extension as the discovery found it.
    fn an_extension(name: &str, with_main: bool, enabled: bool) -> Installed {
        Installed {
            folder: PathBuf::from(format!("C:/ext/{name}")),
            manifest: Manifest {
                name: name.to_owned(),
                display_name: format!("Extension {name}"),
                version: "1.0.0".to_owned(),
                publisher: Some("codeweaver".to_owned()),
                description: None,
                main: with_main.then(|| "./main.js".to_owned()),
                engines: ">=0.10.0".to_owned(),
                activation: vec![format!("onCommand:{name}.go")],
                commands: vec![codeweaver_extensions::Contribution {
                    command: format!("{name}.go"),
                    title: format!("Run {name}"),
                }],
            },
            enabled,
        }
    }

    #[test]
    fn the_commands_of_an_extension_are_the_commands_of_the_editor() {
        let commands = commands_of(&[an_extension("one", true, true)]);
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].id, "one.go");
        assert_eq!(commands[0].title, "Run one");
    }

    #[test]
    fn the_group_of_the_command_is_the_name_of_the_extension() {
        let commands = commands_of(&[an_extension("one", true, true)]);
        assert_eq!(commands[0].extension, "Extension one");
        assert_eq!(commands[0].extension_id, "codeweaver.one");
    }

    #[test]
    fn an_extension_that_is_switched_off_has_no_commands() {
        let commands = commands_of(&[an_extension("one", true, false)]);
        assert!(commands.is_empty(), "got {commands:?}");
    }

    #[test]
    fn an_extension_without_a_program_has_commands_that_cannot_run() {
        let commands = commands_of(&[an_extension("one", false, true)]);
        assert_eq!(commands.len(), 1);
        assert!(!commands[0].runnable, "there is no program to run it");
    }

    #[test]
    fn the_commands_of_several_extensions_keep_their_own_group() {
        let commands = commands_of(&[an_extension("one", true, true), an_extension("two", true, true)]);
        assert_eq!(commands.len(), 2);
        assert_eq!(commands[0].extension, "Extension one");
        assert_eq!(commands[1].extension, "Extension two");
    }

    #[test]
    fn a_host_that_is_not_there_cannot_be_started() {
        let error = match HostSession::start("this-program-is-not-there-at-all", &[], &[], "0.10.0") {
            Ok(_) => panic!("there is no such program"),
            Err(error) => error,
        };
        assert!(matches!(error, HostError::Spawn(_)), "got {error:?}");
    }
}
