//! The client for the Language Server Protocol.
//!
//! The client owns one child process — the language server. Requests are
//! written to its stdin, and a background thread reads its stdout, decoding
//! frames and dispatching them:
//!
//! - a response resolves the request that is waiting for it;
//! - `textDocument/publishDiagnostics` becomes an [`LspEvent::Diagnostics`];
//! - a request from the server is answered with an empty result, so the
//!   server carries on.
//!
//! The editor's event loop never blocks on the server: it drains
//! [`Client::drain_events`] once per frame, and the handshake happens in the
//! background too, so a server that takes a second to start does not freeze
//! the window.

pub mod framing;
pub mod positions;
pub mod protocol;

use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    thread::JoinHandle,
};

use serde_json::{Value, json};

use crate::{
    framing::{FrameReader, serialize},
    protocol::{
        CodeAction, CompletionList, Diagnostic, Position, Range, ServerCommand, TextChange,
        TextDocumentIdentifier, TextDocumentItem, TextDocumentSyncKind, TextEdit,
        VersionedTextDocumentIdentifier, WorkspaceEdit,
    },
};

/// The version of the protocol the editor speaks.
pub const PROTOCOL_VERSION: &str = "2025-06-18";

/// Something went wrong while talking to the server.
#[derive(Debug, thiserror::Error)]
pub enum LspError {
    #[error("could not start the language server: {0}")]
    Spawn(#[source] std::io::Error),
    #[error("could not write to the language server: {0}")]
    Write(#[source] std::io::Error),
    #[error("the language server closed its output")]
    Closed,
    #[error("the language server reported an error: {message}")]
    Remote { code: i64, message: String },
    #[error("the language server sent a malformed message: {0}")]
    Protocol(String),
}

/// What the server says, in the editor's own words.
#[derive(Clone, Debug, PartialEq)]
pub enum LspEvent {
    /// The server found things to say about a document.
    Diagnostics {
        uri: String,
        diagnostics: Vec<Diagnostic>,
    },
    /// The server said something.
    Message { text: String },
    /// The server went away.
    Disconnected { reason: String },
}

/// How to start the language server.
#[derive(Clone, Debug)]
pub struct ServerConfig {
    /// The program to run.
    pub program: String,
    /// Its arguments.
    pub args: Vec<String>,
}

impl ServerConfig {
    pub fn new(program: impl Into<String>, args: Vec<String>) -> Self {
        ServerConfig {
            program: program.into(),
            args,
        }
    }
}

/// A request that is waiting for its answer.
enum Pending {
    /// The answer goes back to the caller that asked for it.
    Answer(Sender<Result<Value, LspError>>),
    /// A completion is not a JSON-RPC result but a list of items, so it has
    /// its own way in.
    Completion(Sender<CompletionList>),
    /// A formatting answer is a list of edits, and it has to be told apart
    /// from the answers of the other requests.
    Formatting(Sender<Result<Vec<TextEdit>, LspError>>),
    /// A rename answer says which files change, so it has its own way in.
    Rename(Sender<Result<WorkspaceEdit, LspError>>),
    /// The answer of an on-type formatting: a list of edits, like the answer of
    /// a formatting request.
    OnTypeFormatting(Sender<Result<Vec<TextEdit>, LspError>>),
    /// The answer of a prepare-rename: the range that can be renamed, or
    /// nothing at all when the place cannot be renamed.
    PrepareRename(Sender<Result<Option<Range>, LspError>>),
    /// The code actions the server offers, and the commands that go with them.
    CodeActions(Sender<Result<Vec<CodeAction>, LspError>>),
    /// The answer of a command the editor ran for the server.
    Command(Sender<Result<Value, LspError>>),
}

/// The document that was opened before the handshake was done.
///
/// The server has not seen the document yet, so the text that is kept here
/// is the text it gets when the handshake ends.
struct Waiting {
    uri: String,
    language_id: String,
    version: i64,
    text: String,
}

/// What the server says it can do.
///
/// The server says this in its answer to the handshake. The window asks
/// about it before it asks the server to do anything: a server that cannot
/// do a thing should not be troubled with it.
#[derive(Clone, Debug)]
struct Abilities {
    /// How the server wants to be told about changes.
    sync_kind: TextDocumentSyncKind,
    /// The characters the server wants to hear about when a character is typed.
    on_type_triggers: Vec<String>,
    /// Whether the server can say whether a place can be renamed.
    prepare_rename: bool,
}

impl Default for Abilities {
    fn default() -> Self {
        Abilities {
            sync_kind: TextDocumentSyncKind::Full,
            on_type_triggers: Vec::new(),
            prepare_rename: false,
        }
    }
}

/// A connection to a language server.
pub struct Client {
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    next_id: Arc<Mutex<i64>>,
    pending: Arc<Mutex<HashMap<i64, Pending>>>,
    events: Receiver<LspEvent>,
    completions: Receiver<CompletionList>,
    /// Where the answer of a completion goes.
    completion_sender: Sender<CompletionList>,
    responses: Receiver<Result<Value, LspError>>,
    /// Where the answer of an ordinary request goes.
    response_sender: Sender<Result<Value, LspError>>,
    formattings: Receiver<Result<Vec<TextEdit>, LspError>>,
    /// Where the answer of a formatting request goes.
    formatting_sender: Sender<Result<Vec<TextEdit>, LspError>>,
    renames: Receiver<Result<WorkspaceEdit, LspError>>,
    /// Where the answer of a rename request goes.
    rename_sender: Sender<Result<WorkspaceEdit, LspError>>,
    on_type_formattings: Receiver<Result<Vec<TextEdit>, LspError>>,
    /// Where the answer of an on-type formatting request goes.
    on_type_formatting_sender: Sender<Result<Vec<TextEdit>, LspError>>,
    prepare_renames: Receiver<Result<Option<Range>, LspError>>,
    /// Where the answer of a prepare-rename request goes.
    prepare_rename_sender: Sender<Result<Option<Range>, LspError>>,
    code_actions: Receiver<Result<Vec<CodeAction>, LspError>>,
    /// Where the answers of the code action requests go.
    code_action_sender: Sender<Result<Vec<CodeAction>, LspError>>,
    commands: Receiver<Result<Value, LspError>>,
    /// Where the answers of the commands go.
    command_sender: Sender<Result<Value, LspError>>,
    running: Arc<AtomicBool>,
    /// Whether the handshake is done.
    ready: Arc<AtomicBool>,
    /// What the server said it can do when it was greeted.
    abilities: Arc<Mutex<Abilities>>,
    /// The document that was opened before the handshake was done.
    waiting: Arc<Mutex<Option<Waiting>>>,
    /// The last lines the server wrote to its error output.
    errors: Arc<Mutex<Vec<String>>>,
    reader: Option<JoinHandle<()>>,
    child: Option<Child>,
}

impl Client {
    /// Starts the language server.
    ///
    /// The handshake runs in the background, so this returns as soon as the
    /// process is up. A document that is opened before the handshake is done
    /// is sent as soon as it is.
    pub fn start(config: &ServerConfig, root: &Path) -> Result<Self, LspError> {
        let mut command = Command::new(&config.program);
        command
            .args(&config.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = command.spawn().map_err(LspError::Spawn)?;
        let stdin = Arc::new(Mutex::new(Some(
            child.stdin.take().expect("stdin was piped"),
        )));
        let stdout = child.stdout.take().expect("stdout was piped");
        let stderr = child.stderr.take().expect("stderr was piped");

        let (event_sender, events) = channel();
        let (completion_sender, completions) = channel();
        let (response_sender, responses) = channel();
        let (formatting_sender, formattings) = channel();
        let (rename_sender, renames) = channel();
        let (on_type_formatting_sender, on_type_formattings) = channel();
        let (prepare_rename_sender, prepare_renames) = channel();
        let (code_action_sender, code_actions) = channel();
        let (command_sender, commands) = channel();
        let client_completions = completion_sender.clone();
        let client_responses = response_sender.clone();
        let client_formattings = formatting_sender.clone();
        let client_renames = rename_sender.clone();
        let client_on_type_formattings = on_type_formatting_sender.clone();
        let client_prepare_renames = prepare_rename_sender.clone();
        let client_code_actions = code_action_sender.clone();
        let client_commands = command_sender.clone();
        let pending: Arc<Mutex<HashMap<i64, Pending>>> = Arc::new(Mutex::new(HashMap::new()));
        let next_id = Arc::new(Mutex::new(1));
        let running = Arc::new(AtomicBool::new(true));
        let ready = Arc::new(AtomicBool::new(false));
        let waiting: Arc<Mutex<Option<Waiting>>> = Arc::new(Mutex::new(None));
        let abilities: Arc<Mutex<Abilities>> = Arc::new(Mutex::new(Abilities::default()));

        // The server writes what it thinks about the program to its error
        // output. Nobody is watching it, but when the server dies that text
        // says why, so it is kept.
        let errors = Arc::new(Mutex::new(Vec::new()));
        std::thread::spawn({
            let errors = Arc::clone(&errors);
            move || read_errors(stderr, errors)
        });
        let reader = {
            let pending = Arc::clone(&pending);
            let running = Arc::clone(&running);
            let stdin = Arc::clone(&stdin);
            let errors = Arc::clone(&errors);
            std::thread::spawn(move || {
                read_loop(stdout, stdin, pending, event_sender, running, errors)
            })
        };

        // The handshake runs in its own thread: a server that needs a second
        // to start must not hold the window.
        std::thread::spawn({
            let stdin = Arc::clone(&stdin);
            let pending = Arc::clone(&pending);
            let next_id = Arc::clone(&next_id);
            let ready = Arc::clone(&ready);
            let waiting = Arc::clone(&waiting);
            let abilities = Arc::clone(&abilities);
            let root = root.to_path_buf();
            move || {
                handshake(
                    &stdin, &pending, &next_id, &ready, &waiting, &abilities, &root,
                )
            }
        });

        Ok(Client {
            stdin,
            next_id,
            pending,
            events,
            completions,
            completion_sender: client_completions,
            responses,
            response_sender: client_responses,
            formattings,
            formatting_sender: client_formattings,
            renames,
            rename_sender: client_renames,
            on_type_formattings,
            on_type_formatting_sender: client_on_type_formattings,
            prepare_renames,
            prepare_rename_sender: client_prepare_renames,
            code_actions,
            code_action_sender: client_code_actions,
            commands,
            command_sender: client_commands,
            running,
            ready,
            abilities,
            waiting,
            errors,
            reader: Some(reader),
            child: Some(child),
        })
    }

    /// The last lines the server wrote to its error output.
    ///
    /// A server that does not start says why on its error output, and this
    /// is where that text is.
    pub fn stderr_tail(&self) -> String {
        let errors = self.errors.lock().expect("the error lock is not poisoned");
        errors.join("\n")
    }

    /// Whether the server has finished its handshake.
    pub fn is_ready(&self) -> bool {
        self.ready.load(Ordering::SeqCst)
    }

    /// Whether the server is still there.
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    /// How the server wants to be told about changes.
    pub fn sync_kind(&self) -> TextDocumentSyncKind {
        self.abilities
            .lock()
            .expect("the abilities lock is not poisoned")
            .sync_kind
    }

    /// Tells the server that a document was opened.
    pub fn did_open(
        &self,
        uri: &str,
        language_id: &str,
        version: i64,
        text: &str,
    ) -> Result<(), LspError> {
        if !self.is_ready() {
            // The handshake is not done yet; the document goes as soon as it
            // is, with the text it has then.
            let mut waiting = self
                .waiting
                .lock()
                .expect("the waiting lock is not poisoned");
            *waiting = Some(Waiting {
                uri: uri.to_owned(),
                language_id: language_id.to_owned(),
                version,
                text: text.to_owned(),
            });
            return Ok(());
        }
        self.notify(
            "textDocument/didOpen",
            json!({
                "textDocument": TextDocumentItem {
                    uri: uri.to_owned(),
                    language_id: language_id.to_owned(),
                    version,
                    text: text.to_owned(),
                },
            }),
        )
    }

    /// Tells the server that a document changed.
    ///
    /// `text` is the whole text of the document, and `changes` says what
    /// changed in it. A server that wants the whole document after every
    /// change gets `text`; a server that wants the range gets `changes`.
    pub fn did_change(
        &self,
        uri: &str,
        version: i64,
        text: &str,
        changes: &[TextChange],
    ) -> Result<(), LspError> {
        if !self.is_ready() {
            // The server has not seen the document yet, so it gets the whole
            // text when the handshake ends. The ranges of the changes are of
            // no use here: there is no text to put them in.
            let mut waiting = self
                .waiting
                .lock()
                .expect("the waiting lock is not poisoned");
            if let Some(document) = waiting.as_mut() {
                document.version = version;
                document.text = text.to_owned();
            }
            return Ok(());
        }

        let changes = match self.sync_kind() {
            // The server wants the ranges that changed. The caller worked
            // them out; when it could not, it sent the whole document.
            TextDocumentSyncKind::Incremental => changes.to_vec(),
            // The server wants the whole document, or did not say what it
            // wants: the whole document is right in both cases, because a
            // change without a range replaces the document.
            _ => vec![TextChange::whole(text)],
        };
        self.notify(
            "textDocument/didChange",
            json!({
                "textDocument": VersionedTextDocumentIdentifier {
                    uri: uri.to_owned(),
                    version,
                },
                "contentChanges": changes,
            }),
        )
    }

    /// Tells the server that a document was closed.
    pub fn did_close(&self, uri: &str) -> Result<(), LspError> {
        self.notify(
            "textDocument/didClose",
            json!({
                "textDocument": TextDocumentIdentifier { uri: uri.to_owned() },
            }),
        )
    }

    /// Asks the server what could come next at a place in the document.
    ///
    /// The answer arrives later: it is in [`Client::drain_completions`].
    pub fn request_completion(&self, uri: &str, position: Position) -> Result<(), LspError> {
        let id = self.next_id();
        self.pending
            .lock()
            .expect("the pending lock is not poisoned")
            .insert(id, Pending::Completion(self.completion_sender.clone()));

        let message = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "textDocument/completion",
            "params": {
                "textDocument": TextDocumentIdentifier { uri: uri.to_owned() },
                "position": position,
            },
        });
        self.write(&message)
    }

    /// Asks the server to format the document.
    ///
    /// The answer arrives later: it is in [`Client::drain_formattings`].
    pub fn request_formatting(
        &self,
        uri: &str,
        tab_size: u32,
        insert_spaces: bool,
    ) -> Result<(), LspError> {
        self.request_format(uri, tab_size, insert_spaces, None)
    }

    pub fn request_range_formatting(
        &self,
        uri: &str,
        range: protocol::Range,
        tab_size: u32,
        insert_spaces: bool,
    ) -> Result<(), LspError> {
        self.request_format(uri, tab_size, insert_spaces, Some(range))
    }

    fn request_format(
        &self,
        uri: &str,
        tab_size: u32,
        insert_spaces: bool,
        range: Option<protocol::Range>,
    ) -> Result<(), LspError> {
        let id = self.next_id();
        self.pending
            .lock()
            .expect("the pending lock is not poisoned")
            .insert(id, Pending::Formatting(self.formatting_sender.clone()));

        let mut message = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "textDocument/formatting",
            "params": {
                "textDocument": TextDocumentIdentifier { uri: uri.to_owned() },
                "options": {
                    "tabSize": tab_size,
                    "insertSpaces": insert_spaces,
                },
            },
        });
        if let Some(range) = range {
            message["method"] = json!("textDocument/rangeFormatting");
            message["params"]["range"] = json!(range);
        }
        self.write(&message)
    }

    /// Asks the server to rename the thing at a place in the document.
    ///
    /// The answer arrives later: it is in [`Client::drain_renames`].
    pub fn request_rename(
        &self,
        uri: &str,
        position: Position,
        new_name: &str,
    ) -> Result<(), LspError> {
        let id = self.next_id();
        self.pending
            .lock()
            .expect("the pending lock is not poisoned")
            .insert(id, Pending::Rename(self.rename_sender.clone()));

        let message = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "textDocument/rename",
            "params": {
                "textDocument": TextDocumentIdentifier { uri: uri.to_owned() },
                "position": position,
                "newName": new_name,
            },
        });
        self.write(&message)
    }

    /// Asks the server to format the line after a character was typed.
    ///
    /// The answer arrives later: it is in [`Client::drain_on_type_formattings`].
    pub fn request_on_type_formatting(
        &self,
        uri: &str,
        position: Position,
        ch: &str,
        tab_size: u32,
        insert_spaces: bool,
    ) -> Result<(), LspError> {
        let id = self.next_id();
        self.pending
            .lock()
            .expect("the pending lock is not poisoned")
            .insert(id, Pending::OnTypeFormatting(self.on_type_formatting_sender.clone()));

        let message = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "textDocument/onTypeFormatting",
            "params": {
                "textDocument": TextDocumentIdentifier { uri: uri.to_owned() },
                "position": position,
                "ch": ch,
                "options": {
                    "tabSize": tab_size,
                    "insertSpaces": insert_spaces,
                },
            },
        });
        self.write(&message)
    }

    /// Asks the server whether the place of the caret can be renamed.
    ///
    /// The answer arrives later: it is in [`Client::drain_prepare_renames`].
    pub fn request_prepare_rename(&self, uri: &str, position: Position) -> Result<(), LspError> {
        let id = self.next_id();
        self.pending
            .lock()
            .expect("the pending lock is not poisoned")
            .insert(id, Pending::PrepareRename(self.prepare_rename_sender.clone()));

        let message = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "textDocument/prepareRename",
            "params": {
                "textDocument": TextDocumentIdentifier { uri: uri.to_owned() },
                "position": position,
            },
        });
        self.write(&message)
    }

    /// Asks the server what it offers to do about a place in the document.
    ///
    /// The answer arrives later: it is in [`Client::drain_code_actions`].
    pub fn request_code_action(
        &self,
        uri: &str,
        range: Range,
        diagnostics: &[Diagnostic],
    ) -> Result<(), LspError> {
        let id = self.next_id();
        self.pending
            .lock()
            .expect("the pending lock is not poisoned")
            .insert(id, Pending::CodeActions(self.code_action_sender.clone()));

        let message = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "textDocument/codeAction",
            "params": {
                "textDocument": TextDocumentIdentifier { uri: uri.to_owned() },
                "range": range,
                "context": { "diagnostics": diagnostics },
            },
        });
        self.write(&message)
    }

    /// Runs a command for the server.
    ///
    /// The answer arrives later: it is in [`Client::drain_commands`].
    pub fn execute_command(
        &self,
        name: &str,
        arguments: Vec<Value>,
    ) -> Result<(), LspError> {
        let id = self.next_id();
        self.pending
            .lock()
            .expect("the pending lock is not poisoned")
            .insert(id, Pending::Command(self.command_sender.clone()));

        let message = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "workspace/executeCommand",
            "params": {
                "command": name,
                "arguments": arguments,
            },
        });
        self.write(&message)
    }

    /// Asks the server something else.
    ///
    /// The answer arrives later: it is in [`Client::drain_responses`].
    pub fn request(&self, method: &str, params: Value) -> Result<(), LspError> {
        let id = self.next_id();
        self.pending
            .lock()
            .expect("the pending lock is not poisoned")
            .insert(id, Pending::Answer(self.response_sender.clone()));

        let message = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        self.write(&message)
    }

    /// Returns every event that arrived since the last call.
    pub fn drain_events(&self) -> Vec<LspEvent> {
        self.events.try_iter().collect()
    }

    /// Returns the completions that arrived since the last call.
    pub fn drain_completions(&self) -> Vec<CompletionList> {
        self.completions.try_iter().collect()
    }

    /// Returns the answers of the ordinary requests that arrived since the
    /// last call.
    ///
    /// The answers that came back as an error are left out: the caller asked
    /// for something, and there is nothing to show.
    pub fn drain_responses(&self) -> Vec<Value> {
        self.responses
            .try_iter()
            .filter_map(|answer| answer.ok())
            .collect()
    }

    /// Returns the answers of the formatting requests that arrived since the
    /// last call.
    pub fn drain_formattings(&self) -> Vec<Result<Vec<TextEdit>, LspError>> {
        self.formattings.try_iter().collect()
    }

    /// Returns the answers of the rename requests that arrived since the last
    /// call.
    pub fn drain_renames(&self) -> Vec<Result<WorkspaceEdit, LspError>> {
        self.renames.try_iter().collect()
    }

    /// Returns the answers of the on-type formatting requests that arrived
    /// since the last call.
    pub fn drain_on_type_formattings(&self) -> Vec<Result<Vec<TextEdit>, LspError>> {
        self.on_type_formattings.try_iter().collect()
    }

    /// Returns the answers of the prepare-rename requests that arrived since
    /// the last call.
    pub fn drain_prepare_renames(&self) -> Vec<Result<Option<Range>, LspError>> {
        self.prepare_renames.try_iter().collect()
    }

    /// The characters the server wants to hear about when a character is typed.
    ///
    /// The list is empty when the server does not do this: the editor then
    /// does not ask it at all.
    pub fn on_type_triggers(&self) -> Vec<String> {
        self.abilities
            .lock()
            .expect("the abilities lock is not poisoned")
            .on_type_triggers
            .clone()
    }

    /// Whether the server can say whether a place can be renamed.
    pub fn supports_prepare_rename(&self) -> bool {
        self.abilities
            .lock()
            .expect("the abilities lock is not poisoned")
            .prepare_rename
    }

    /// Returns the answers of the code action requests that arrived since the
    /// last call.
    pub fn drain_code_actions(&self) -> Vec<Result<Vec<CodeAction>, LspError>> {
        self.code_actions.try_iter().collect()
    }

    /// Returns the answers of the commands that arrived since the last call.
    pub fn drain_commands(&self) -> Vec<Result<Value, LspError>> {
        self.commands.try_iter().collect()
    }

    /// The next id of a request.
    fn next_id(&self) -> i64 {
        let mut next = self
            .next_id
            .lock()
            .expect("the request id lock is not poisoned");
        let id = *next;
        *next += 1;
        id
    }

    /// Sends a notification.
    fn notify(&self, method: &str, params: Value) -> Result<(), LspError> {
        let message = json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params,
        });
        self.write(&message)
    }

    fn write(&self, message: &Value) -> Result<(), LspError> {
        write_frame(&self.stdin, message)
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        // Closing stdin lets the server shut down on its own.
        if let Ok(mut guard) = self.stdin.lock() {
            guard.take();
        }
        if let Some(child) = self.child.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

/// Says hello to the server and waits for its answer.
fn handshake(
    stdin: &Arc<Mutex<Option<ChildStdin>>>,
    pending: &Arc<Mutex<HashMap<i64, Pending>>>,
    next_id: &Arc<Mutex<i64>>,
    ready: &Arc<AtomicBool>,
    waiting: &Arc<Mutex<Option<Waiting>>>,
    abilities: &Arc<Mutex<Abilities>>,
    root: &Path,
) {
    let id = {
        let mut next = next_id.lock().expect("the request id lock is not poisoned");
        let id = *next;
        *next += 1;
        id
    };
    let (sender, receiver) = channel();
    pending
        .lock()
        .expect("the pending lock is not poisoned")
        .insert(id, Pending::Answer(sender));

    let root_uri = crate::protocol::file_uri(root);
    let message = json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "initialize",
        "params": {
            "processId": std::process::id(),
            "clientInfo": { "name": "CodeWeaver" },
            "rootUri": root_uri,
            "capabilities": {
                "textDocument": {
                    "publishDiagnostics": { "relatedInformation": true },
                    "completion": { "completionItem": { "snippetSupport": false } }
                },
                "workspace": { "workspaceFolders": true }
            }
        },
    });
    if write_frame(stdin, &message).is_err() {
        return;
    }

    // The answer comes back through the reader thread, which resolves the
    // request.
    let Ok(Ok(answer)) = receiver.recv() else {
        return;
    };

    // The server says how it wants to be told about changes, and what it can
    // do: the characters it wants to hear about when a character is typed,
    // and whether it can say whether a place can be renamed.
    if let Ok(result) = serde_json::from_value::<crate::protocol::InitializeResult>(answer) {
        let mut abilities = abilities
            .lock()
            .expect("the abilities lock is not poisoned");
        abilities.sync_kind = result.capabilities.text_document_sync;
        if let Some(options) = result.capabilities.document_on_type_formatting_provider {
            abilities.on_type_triggers = options.triggers();
        }
        if let Some(options) = result.capabilities.rename_provider {
            abilities.prepare_rename = options.prepare_provider.unwrap_or(false);
        }
    }

    let _ = write_frame(
        stdin,
        &json!({
            "jsonrpc": "2.0",
            "method": "initialized",
            "params": {
                "workspaceFolders": [{
                    "uri": root_uri,
                    "name": root.file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_else(|| root.to_string_lossy().to_string()),
                }],
            },
        }),
    );
    ready.store(true, Ordering::SeqCst);

    // A document that was opened before the handshake was done goes now, with
    // the text it has then: the server has not seen any text before.
    let document = waiting
        .lock()
        .expect("the waiting lock is not poisoned")
        .take();
    if let Some(document) = document {
        let _ = write_frame(
            stdin,
            &json!({
                "jsonrpc": "2.0",
                "method": "textDocument/didOpen",
                "params": {
                    "textDocument": TextDocumentItem {
                        uri: document.uri,
                        language_id: document.language_id,
                        version: document.version,
                        text: document.text,
                    },
                },
            }),
        );
    }
}

/// Reads frames from the server until it closes its output.
fn read_loop(
    stdout: std::process::ChildStdout,
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    pending: Arc<Mutex<HashMap<i64, Pending>>>,
    events: Sender<LspEvent>,
    running: Arc<AtomicBool>,
    errors: Arc<Mutex<Vec<String>>>,
) {
    let mut reader = BufReader::new(stdout);
    let mut frames = FrameReader::new();
    let mut chunk = [0u8; 8192];

    loop {
        let read = match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => read,
            Err(_) => break,
        };
        for frame in frames.push(&chunk[..read]) {
            dispatch(&frame, &stdin, &pending, &events);
        }
    }

    running.store(false, Ordering::SeqCst);
    // Fail every request that is still waiting, so callers do not hang.
    let mut pending = pending.lock().expect("the pending lock is not poisoned");
    for (_, entry) in pending.drain() {
        match entry {
            Pending::Answer(sender) => {
                let _ = sender.send(Err(LspError::Closed));
            }
            Pending::Formatting(sender) => {
                let _ = sender.send(Err(LspError::Closed));
            }
            Pending::Rename(sender) => {
                let _ = sender.send(Err(LspError::Closed));
            }
            Pending::OnTypeFormatting(sender) => {
                let _ = sender.send(Err(LspError::Closed));
            }
            Pending::PrepareRename(sender) => {
                let _ = sender.send(Err(LspError::Closed));
            }
            Pending::CodeActions(sender) => {
                let _ = sender.send(Err(LspError::Closed));
            }
            Pending::Command(sender) => {
                let _ = sender.send(Err(LspError::Closed));
            }
            Pending::Completion(_) => {}
        }
    }
    let reason = {
        let errors = errors.lock().expect("the error lock is not poisoned");
        let tail = errors.join("\n");
        if tail.is_empty() {
            "the language server closed its output".to_owned()
        } else {
            format!("the language server closed its output:\n{tail}")
        }
    };
    let _ = events.send(LspEvent::Disconnected { reason });
}

/// Keeps the last lines the server wrote to its error output.
fn read_errors(mut stderr: std::process::ChildStderr, errors: Arc<Mutex<Vec<String>>>) {
    let reader = BufReader::new(&mut stderr);
    for line in reader.lines().map_while(Result::ok) {
        let mut errors = errors.lock().expect("the error lock is not poisoned");
        errors.push(line);
        if errors.len() > 40 {
            errors.remove(0);
        }
    }
}

/// Handles one decoded frame.
fn dispatch(
    frame: &str,
    stdin: &Arc<Mutex<Option<ChildStdin>>>,
    pending: &Arc<Mutex<HashMap<i64, Pending>>>,
    events: &Sender<LspEvent>,
) {
    let Ok(message) = serde_json::from_str::<Value>(frame) else {
        let _ = events.send(LspEvent::Disconnected {
            reason: format!("the language server sent a malformed message: {frame}"),
        });
        return;
    };

    let id = message.get("id").and_then(|id| id.as_i64());
    let method = message.get("method").and_then(|method| method.as_str());

    match (id, method) {
        // A response to one of our requests.
        (Some(id), None) => {
            let entry = pending
                .lock()
                .expect("the pending lock is not poisoned")
                .remove(&id);
            let Some(entry) = entry else {
                return;
            };
            let outcome = if let Some(error) = message.get("error") {
                Err(LspError::Remote {
                    code: error
                        .get("code")
                        .and_then(|code| code.as_i64())
                        .unwrap_or(0),
                    message: error
                        .get("message")
                        .and_then(|message| message.as_str())
                        .unwrap_or("unknown error")
                        .to_owned(),
                })
            } else {
                Ok(message.get("result").cloned().unwrap_or(Value::Null))
            };
            // A completion is not a JSON-RPC result but a list of items, so
            // it goes into its own way in.
            match entry {
                Pending::Completion(completion) => {
                    if let Ok(value) = outcome {
                        let _ = completion.send(completion_list(value));
                    }
                }
                Pending::Formatting(sender) => {
                    let _ = sender.send(outcome.and_then(text_edits));
                }
                Pending::Rename(sender) => {
                    let _ = sender.send(outcome.and_then(workspace_edit));
                }
                Pending::OnTypeFormatting(sender) => {
                    let _ = sender.send(outcome.and_then(text_edits));
                }
                Pending::PrepareRename(sender) => {
                    let _ = sender.send(outcome.map(crate::protocol::read_prepare_rename));
                }
                Pending::CodeActions(sender) => {
                    let _ = sender.send(outcome.and_then(code_actions));
                }
                Pending::Command(sender) => {
                    let _ = sender.send(outcome);
                }
                Pending::Answer(sender) => {
                    let _ = sender.send(outcome);
                }
            }
        }
        // A request from the server. It gets an empty answer, so that the
        // server carries on with what it was doing.
        (Some(id), Some(_)) => {
            let answer = json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": [],
            });
            let _ = write_frame(stdin, &answer);
        }
        // A notification.
        (None, Some(method)) => {
            if method == "textDocument/publishDiagnostics" {
                let Some(params) = message.get("params") else {
                    return;
                };
                let Some(uri) = params.get("uri").and_then(|uri| uri.as_str()) else {
                    return;
                };
                let diagnostics = params
                    .get("diagnostics")
                    .and_then(|items| serde_json::from_value(items.clone()).ok())
                    .unwrap_or_default();
                let _ = events.send(LspEvent::Diagnostics {
                    uri: uri.to_owned(),
                    diagnostics,
                });
            } else if method == "window/showMessage" {
                let text = message
                    .get("params")
                    .and_then(|params| params.get("message"))
                    .and_then(|message| message.as_str())
                    .unwrap_or_default();
                let _ = events.send(LspEvent::Message {
                    text: text.to_owned(),
                });
            }
        }
        (None, None) => {}
    }
}

/// Writes a frame to the server.
fn write_frame(stdin: &Arc<Mutex<Option<ChildStdin>>>, message: &Value) -> Result<(), LspError> {
    let text =
        serde_json::to_string(message).map_err(|error| LspError::Protocol(error.to_string()))?;
    let mut guard = stdin.lock().expect("the stdin lock is not poisoned");
    let stdin = guard.as_mut().ok_or(LspError::Closed)?;
    stdin
        .write_all(&serialize(&text))
        .and_then(|()| stdin.flush())
        .map_err(LspError::Write)
}

/// The answer of a completion request, in the editor's own shape.
///
/// The server may answer with a list or with an array of items.
fn completion_list(value: Value) -> CompletionList {
    if let Some(items) = value.get("items").and_then(|items| items.as_array()) {
        return CompletionList {
            is_incomplete: value
                .get("isIncomplete")
                .and_then(|value| value.as_bool())
                .unwrap_or(false),
            items: items
                .iter()
                .filter_map(|item| serde_json::from_value(item.clone()).ok())
                .collect(),
        };
    }
    CompletionList {
        is_incomplete: false,
        items: serde_json::from_value(value).unwrap_or_default(),
    }
}

/// The answer of a formatting request, in the editor's own shape.
///
/// The server answers with a list of edits, or with nothing at all when the
/// document is already the way the server would lay it out. An answer that
/// cannot be read is an error, not an empty list: a file that was not
/// formatted and a file that was formatted into nothing are two different
/// things.
fn text_edits(value: Value) -> Result<Vec<TextEdit>, LspError> {
    if value.is_null() {
        return Ok(Vec::new());
    }
    serde_json::from_value(value).map_err(|error| LspError::Protocol(format!(
        "the server answered with edits that could not be read: {error}"
    )))
}

/// The answer of a request that changes files, in the editor's own shape.
///
/// The two shapes of the answer are read in the protocol module, so that the
/// renaming and the code actions are understood in the same way.
fn workspace_edit(value: Value) -> Result<WorkspaceEdit, LspError> {
    crate::protocol::read_workspace_edit(value).map_err(LspError::Protocol)
}

/// The answer of a code action request, in the editor's own shape.
///
/// The server answers with a list of actions. An older server answers with a
/// list of commands instead: a command with a title is an action that has no
/// edit of its own, and it is understood as one.
fn code_actions(value: Value) -> Result<Vec<CodeAction>, LspError> {
    if value.is_null() {
        return Ok(Vec::new());
    }
    let entries = value.as_array().ok_or_else(|| {
        LspError::Protocol("the server answered with code actions that could not be read".to_owned())
    })?;
    let mut actions = Vec::with_capacity(entries.len());
    for entry in entries {
        let action = match serde_json::from_value::<CodeAction>(entry.clone()) {
            Ok(action) => action,
            Err(_) => {
                // The older shape: a title and the name of a command.
                let command: ServerCommand = serde_json::from_value(entry.clone()).map_err(|error| {
                    LspError::Protocol(format!(
                        "the server answered with a code action that could not be read: {error}"
                    ))
                })?;
                CodeAction {
                    title: command.title.clone(),
                    kind: None,
                    edit: None,
                    command: Some(command),
                }
            }
        };
        actions.push(action);
    }
    Ok(actions)
}
