//! The parts of the Language Server Protocol the editor speaks.
//!
//! The protocol is big; the editor only needs a slice of it. Everything that
//! is not in this file is simply not understood: a message the editor does
//! not know is answered with an empty result, and the server carries on.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// A place in a document: a line and a column.
///
/// The column counts **UTF-16 code units**, which is what the protocol says
/// unless the server asks for another encoding. A character outside the
/// basic plane counts as two.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    pub line: u32,
    pub character: u32,
}

impl Position {
    pub fn new(line: u32, character: u32) -> Self {
        Position { line, character }
    }
}

/// A range in a document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Range {
    pub start: Position,
    pub end: Position,
}

/// One edit of the text of a document.
///
/// The server answers a formatting request with a list of these: each one
/// replaces a range with a text, and the whole list is one change of the
/// document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextEdit {
    /// The part of the document that is replaced.
    pub range: Range,
    /// The text that takes its place.
    #[serde(rename = "newText")]
    pub new_text: String,
}

/// The changes of a rename: the edits of every file that changes.
///
/// The protocol has two ways of saying it, and a server may use either:
/// `changes` is a map from the URI of a file to its edits, `documentChanges`
/// is a list of the files that change. A server that says both says the same
/// thing twice.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkspaceEdit {
    /// The edits of each file, by its URI.
    pub changes: std::collections::BTreeMap<String, Vec<TextEdit>>,
    /// The edits of each file, one entry per file.
    pub document_changes: Vec<TextDocumentEdit>,
    /// The changes that are about files rather than about text: renaming a
    /// file, making one, removing one.
    ///
    /// The editor does not do them yet, and a change that leaves a file
    /// behind is worse than no change at all, so they are kept here to be
    /// refused instead of being half-applied.
    pub resource_operations: Vec<String>,
}

impl WorkspaceEdit {
    /// The edits of one file.
    ///
    /// The list wins when both are there: a server that says both says the
    /// same thing twice, and the list is the newer of the two.
    pub fn edits_of(&self, uri: &str) -> Vec<TextEdit> {
        if let Some(change) = self
            .document_changes
            .iter()
            .find(|change| change.text_document.uri == uri)
        {
            return change.edits.clone();
        }
        self.changes.get(uri).cloned().unwrap_or_default()
    }

    /// The files that change, in a fixed order.
    pub fn files(&self) -> Vec<String> {
        let mut files: Vec<String> = self.changes.keys().cloned().collect();
        for change in &self.document_changes {
            if !files.contains(&change.text_document.uri) {
                files.push(change.text_document.uri.clone());
            }
        }
        files
    }

    /// Whether the change touches no file at all.
    pub fn is_empty(&self) -> bool {
        self.files().is_empty()
    }
}

impl<'de> Deserialize<'de> for WorkspaceEdit {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = serde_json::Value::deserialize(deserializer)?;
        read_workspace_edit(value).map_err(serde::de::Error::custom)
    }
}

/// Reads the answer of a request that changes files.
///
/// The two shapes of the answer are understood, and a change that is about a
/// file rather than about text is kept aside: the editor does not do those
/// yet, and a change that leaves a file behind is worse than no change.
pub fn read_workspace_edit(value: serde_json::Value) -> Result<WorkspaceEdit, String> {
    let mut edit = WorkspaceEdit::default();
    if value.is_null() {
        return Ok(edit);
    }
    let Some(object) = value.as_object() else {
        return Err("the server answered with a change that could not be read".to_owned());
    };

    if let Some(changes) = object.get("changes") {
        edit.changes =
            serde_json::from_value(changes.clone()).map_err(|error| {
                format!("the server answered with changes that could not be read: {error}")
            })?;
    }
    if let Some(document_changes) = object.get("documentChanges") {
        let entries = document_changes
            .as_array()
            .ok_or_else(|| "the document changes are not a list".to_owned())?;
        for entry in entries {
            if let Some(kind) = entry.get("kind").and_then(|kind| kind.as_str()) {
                // A change that is about a file rather than about text.
                edit.resource_operations.push(kind.to_owned());
                continue;
            }
            let document = entry
                .get("textDocument")
                .ok_or_else(|| "a change of the rename has no document".to_owned())?;
            let uri = document
                .get("uri")
                .and_then(|uri| uri.as_str())
                .ok_or_else(|| "a change of the rename has no file".to_owned())?;
            let version = document
                .get("version")
                .and_then(|version| version.as_i64())
                .unwrap_or(0);
            let edits = match entry.get("edits") {
                Some(edits) => {
                    serde_json::from_value::<Vec<TextEdit>>(edits.clone()).map_err(|error| {
                        format!("the server answered with edits that could not be read: {error}")
                    })?
                }
                None => Vec::new(),
            };
            edit.document_changes.push(TextDocumentEdit {
                text_document: VersionedTextDocumentIdentifier {
                    uri: uri.to_owned(),
                    version,
                },
                edits,
            });
        }
    }
    Ok(edit)
}

/// The edits of one file, with the version of the text they fit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextDocumentEdit {
    /// The file that changes, and the version of its text.
    #[serde(rename = "textDocument")]
    pub text_document: VersionedTextDocumentIdentifier,
    /// The edits of the file.
    #[serde(default)]
    pub edits: Vec<TextEdit>,
}

/// One thing the server offers to do about a place in the document.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CodeAction {
    /// The title of the action, as it is shown to the user.
    pub title: String,
    /// What kind of action it is: a quick fix, a refactoring, a source
    /// action.
    #[serde(default, rename = "kind")]
    pub kind: Option<String>,
    /// The changes the action makes, when it makes changes of its own.
    #[serde(default)]
    pub edit: Option<WorkspaceEdit>,
    /// The command the action runs, when it runs one.
    #[serde(default, deserialize_with = "read_command")]
    pub command: Option<ServerCommand>,
}

/// Reads the command of a code action.
///
/// The newer shape is an object with the name of the command and its
/// arguments; the older one is only the name. Both are understood.
fn read_command<'de, D>(deserializer: D) -> Result<Option<ServerCommand>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    if value.is_null() {
        return Ok(None);
    }
    if let Some(name) = value.as_str() {
        return Ok(Some(ServerCommand {
            title: String::new(),
            command: name.to_owned(),
            arguments: Vec::new(),
        }));
    }
    serde_json::from_value(value)
        .map(Some)
        .map_err(serde::de::Error::custom)
}

/// A command the server wants the client to run.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ServerCommand {
    /// The title of the command.
    #[serde(default)]
    pub title: String,
    /// The name of the command.
    pub command: String,
    /// The arguments of the command.
    #[serde(default)]
    pub arguments: Vec<serde_json::Value>,
}

/// How bad a diagnostic is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "u8", into = "u8")]
pub enum DiagnosticSeverity {
    Error,
    Warning,
    Information,
    Hint,
}

impl From<u8> for DiagnosticSeverity {
    fn from(value: u8) -> Self {
        match value {
            1 => DiagnosticSeverity::Error,
            2 => DiagnosticSeverity::Warning,
            3 => DiagnosticSeverity::Information,
            _ => DiagnosticSeverity::Hint,
        }
    }
}

impl From<DiagnosticSeverity> for u8 {
    fn from(value: DiagnosticSeverity) -> Self {
        match value {
            DiagnosticSeverity::Error => 1,
            DiagnosticSeverity::Warning => 2,
            DiagnosticSeverity::Information => 3,
            DiagnosticSeverity::Hint => 4,
        }
    }
}

/// Something the server found wrong, or worth saying.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub range: Range,
    #[serde(default)]
    pub severity: Option<DiagnosticSeverity>,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub source: Option<String>,
}

/// A document the server knows about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextDocumentIdentifier {
    pub uri: String,
}

/// A document the server knows about, with the version of its text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionedTextDocumentIdentifier {
    pub uri: String,
    pub version: i64,
}

/// A document that is opened in the editor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextDocumentItem {
    pub uri: String,
    pub language_id: String,
    pub version: i64,
    pub text: String,
}

/// A change to a document: the text of a range was replaced.
///
/// The range is optional. Without it, the whole document is replaced by the
/// text, which is what the protocol calls *full* synchronisation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextChange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<Range>,
    pub text: String,
}

impl TextChange {
    /// The text of a range was replaced by other text.
    pub fn in_range(range: Range, text: impl Into<String>) -> Self {
        TextChange {
            range: Some(range),
            text: text.into(),
        }
    }

    /// The whole document was replaced by other text.
    pub fn whole(text: impl Into<String>) -> Self {
        TextChange {
            range: None,
            text: text.into(),
        }
    }
}

/// How the server wants to be told about changes to a document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextDocumentSyncKind {
    /// The server does not want to be told about changes at all.
    #[default]
    None,
    /// The client sends the whole document after every change.
    Full,
    /// The client sends the range that changed.
    Incremental,
}

/// One entry of a completion list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompletionItem {
    pub label: String,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub kind: Option<i32>,
    #[serde(default)]
    pub insert_text: Option<String>,
    #[serde(default)]
    pub sort_text: Option<String>,
    #[serde(default)]
    pub filter_text: Option<String>,
}

impl CompletionItem {
    /// The text that goes into the document when the item is picked.
    pub fn insert_text(&self) -> &str {
        self.insert_text.as_deref().unwrap_or(&self.label)
    }

    /// The text the list is sorted and filtered by.
    pub fn filter_text(&self) -> &str {
        self.filter_text
            .as_deref()
            .or(self.sort_text.as_deref())
            .unwrap_or(&self.label)
    }
}

/// The answer to a completion request.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CompletionList {
    #[serde(default)]
    pub is_incomplete: bool,
    #[serde(default)]
    pub items: Vec<CompletionItem>,
}

/// The characters the server wants to hear about when a character is typed.
///
/// The server says which ones they are. The editor does not guess: a wrong
/// guess changes the text of the document for nothing, and the server is the
/// only one that knows what it wants to do with a character.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnTypeFormattingOptions {
    /// The first character the server wants to hear about.
    #[serde(default, rename = "firstTriggerCharacter")]
    pub first_trigger_character: Option<String>,
    /// The other characters the server wants to hear about.
    #[serde(default, rename = "moreTriggerCharacter")]
    pub more_trigger_characters: Vec<String>,
}

impl OnTypeFormattingOptions {
    /// Every character the server wants to hear about.
    pub fn triggers(&self) -> Vec<String> {
        let mut all = Vec::new();
        if let Some(first) = self.first_trigger_character.as_ref() {
            all.push(first.clone());
        }
        all.extend(self.more_trigger_characters.iter().cloned());
        all
    }
}

/// What the server says about renaming.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenameProviderOptions {
    /// Whether the server can say whether a place can be renamed.
    #[serde(default, rename = "prepareProvider")]
    pub prepare_provider: Option<bool>,
}

/// What the server says about renaming.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerCapabilities {
    /// Whether the server can complete code.
    #[serde(default, rename = "completionProvider")]
    pub completion_provider: Option<serde_json::Value>,
    /// How the server wants to be told about changes to a document.
    #[serde(
        default,
        rename = "textDocumentSync",
        deserialize_with = "read_sync_kind"
    )]
    pub text_document_sync: TextDocumentSyncKind,
    /// The characters the server wants to hear about when a character is typed.
    #[serde(default, rename = "documentOnTypeFormattingProvider")]
    pub document_on_type_formatting_provider: Option<OnTypeFormattingOptions>,
    /// What the server says about renaming.
    #[serde(
        default,
        rename = "renameProvider",
        deserialize_with = "read_rename_provider"
    )]
    pub rename_provider: Option<RenameProviderOptions>,
}

/// Reads what the server says about renaming.
///
/// The protocol has two ways of saying it: `true` — the server renames, and
/// nothing else — or an object that holds the options together. A server
/// that says only `true` cannot be asked whether a place can be renamed.
fn read_rename_provider<'de, D>(deserializer: D) -> Result<Option<RenameProviderOptions>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value {
        serde_json::Value::Bool(_) => Some(RenameProviderOptions::default()),
        serde_json::Value::Object(fields) => {
            serde_json::from_value(serde_json::Value::Object(fields)).ok()
        }
        _ => None,
    })
}

/// Reads the answer of a `prepareRename` request.
///
/// The protocol has three ways of saying it: a range, a range with the name
/// to put in the box, or **nothing at all** — which means the place cannot be
/// renamed. The range is what the editor wants; the name is a nicety.
pub fn read_prepare_rename(value: serde_json::Value) -> Option<Range> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::Object(fields) => {
            if let Some(range) = fields.get("range") {
                return serde_json::from_value(range.clone()).ok();
            }
            serde_json::from_value(serde_json::Value::Object(fields)).ok()
        }
        _ => None,
    }
}

/// The answer to the `initialize` request.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct InitializeResult {
    #[serde(default)]
    pub capabilities: ServerCapabilities,
}

/// Reads how the server wants to be told about changes.
///
/// The capability is either the kind itself or an object that holds it
/// together with the other things the server wants to be told.
fn read_sync_kind<'de, D>(deserializer: D) -> Result<TextDocumentSyncKind, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    let kind = match &value {
        serde_json::Value::Number(number) => number.as_i64(),
        serde_json::Value::Object(fields) => {
            fields.get("change").and_then(|change| change.as_i64())
        }
        _ => None,
    };
    Ok(match kind {
        Some(1) => TextDocumentSyncKind::Full,
        Some(2) => TextDocumentSyncKind::Incremental,
        _ => TextDocumentSyncKind::None,
    })
}

/// The path of a file, as the protocol writes it.
///
/// The protocol uses a `file://` URI: on Windows the drive letter follows the
/// host name (`file:///C:/Users/...`), and the characters that are not allowed
/// in a URI are written as `%XX`.
pub fn file_uri(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut uri = String::from("file://");
    if !text.starts_with('/') {
        // A drive letter: the path is absolute, but it does not start with a
        // slash, and the URI needs one.
        uri.push('/');
    }
    uri.push_str(&encode_uri(&text));
    uri
}

/// The path of the file a `file://` URI stands for.
pub fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    // The host is empty for a local file; a host that is not empty is a
    // remote file, which the editor does not open.
    if !rest.starts_with('/') {
        return None;
    }
    // The path begins with the root: `file:///work/main.rs` is the path
    // `/work/main.rs`. A Windows path begins with a drive letter, which the
    // URI writes after the root slash: `file:///C:/code`. That slash is not
    // part of the path.
    let rest = match rest.strip_prefix('/') {
        Some(rest) if is_drive_letter(rest) => rest,
        _ => rest,
    };

    let mut bytes: Vec<u8> = Vec::with_capacity(rest.len());
    let mut chars = rest.chars().peekable();
    while let Some(character) = chars.next() {
        if character == '%' {
            let hex: String = chars.by_ref().take(2).collect();
            if let Ok(byte) = u8::from_str_radix(&hex, 16) {
                bytes.push(byte);
                continue;
            }
            // Not an escape after all: the percent sign belongs to the path.
            bytes.push(b'%');
            bytes.extend(hex.as_bytes());
            continue;
        }
        let mut encoded = [0u8; 4];
        bytes.extend(character.encode_utf8(&mut encoded).as_bytes());
    }
    let text = String::from_utf8(bytes).ok()?;
    Some(PathBuf::from(text))
}

/// Whether the text begins with a drive letter, like `C:`.
fn is_drive_letter(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// Writes the characters that a URI does not allow as `%XX`.
fn encode_uri(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            // A colon is allowed in a path: it is what a Windows drive
            // letter is made of.
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => {
                encoded.push(byte as char);
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_becomes_a_uri() {
        assert_eq!(
            file_uri(Path::new("C:/Users/ferris/main.rs")),
            "file:///C:/Users/ferris/main.rs"
        );
    }

    #[test]
    fn a_uri_becomes_a_path() {
        assert_eq!(
            uri_to_path("file:///C:/Users/ferris/main.rs"),
            Some(PathBuf::from("C:/Users/ferris/main.rs"))
        );
    }

    #[test]
    fn a_uri_with_spaces_becomes_a_path_with_spaces() {
        assert_eq!(
            uri_to_path("file:///C:/my%20code/main.rs"),
            Some(PathBuf::from("C:/my code/main.rs"))
        );
    }

    #[test]
    fn a_path_with_spaces_becomes_a_uri_with_escapes() {
        assert_eq!(
            file_uri(Path::new("C:/my code/main.rs")),
            "file:///C:/my%20code/main.rs"
        );
    }

    #[test]
    fn a_uri_that_is_not_a_file_is_refused() {
        assert_eq!(uri_to_path("https://example.com/main.rs"), None);
    }

    #[test]
    fn the_sync_kind_is_read_from_the_answer_of_the_server() {
        // The server may say the kind itself or hold it in an object with
        // the other things it wants to be told.
        let plain: InitializeResult =
            serde_json::from_str(r#"{"capabilities":{"textDocumentSync":2}}"#).unwrap();
        assert_eq!(
            plain.capabilities.text_document_sync,
            TextDocumentSyncKind::Incremental
        );

        let full: InitializeResult =
            serde_json::from_str(r#"{"capabilities":{"textDocumentSync":1}}"#).unwrap();
        assert_eq!(
            full.capabilities.text_document_sync,
            TextDocumentSyncKind::Full
        );

        let options: InitializeResult = serde_json::from_str(
            r#"{"capabilities":{"textDocumentSync":{"openClose":true,"change":2}}}"#,
        )
        .unwrap();
        assert_eq!(
            options.capabilities.text_document_sync,
            TextDocumentSyncKind::Incremental
        );

        // A server that says nothing is asked for the whole document.
        let quiet: InitializeResult = serde_json::from_str(r#"{"capabilities":{}}"#).unwrap();
        assert_eq!(
            quiet.capabilities.text_document_sync,
            TextDocumentSyncKind::None
        );
    }

    #[test]
    fn the_characters_the_server_wants_to_hear_about_are_read() {
        let result: InitializeResult = serde_json::from_str(
            r#"{"capabilities":{"documentOnTypeFormattingProvider":{
                "firstTriggerCharacter":"}",
                "moreTriggerCharacter":[";","\n"]
            }}}"#,
        )
        .unwrap();
        let options = result
            .capabilities
            .document_on_type_formatting_provider
            .expect("the server says what it wants to hear about");
        assert_eq!(options.triggers(), vec!["}", ";", "\n"]);
    }

    #[test]
    fn a_server_that_does_not_say_about_characters_has_no_triggers() {
        let result: InitializeResult =
            serde_json::from_str(r#"{"capabilities":{}}"#).unwrap();
        assert!(
            result
                .capabilities
                .document_on_type_formatting_provider
                .is_none(),
            "there is nothing to listen to"
        );
    }

    #[test]
    fn a_server_that_can_prepare_a_rename_says_so() {
        let result: InitializeResult = serde_json::from_str(
            r#"{"capabilities":{"renameProvider":{"prepareProvider":true}}}"#,
        )
        .unwrap();
        let provider = result
            .capabilities
            .rename_provider
            .expect("the server says what it does about renaming");
        assert_eq!(provider.prepare_provider, Some(true));
    }

    #[test]
    fn a_server_that_only_renames_cannot_prepare() {
        let result: InitializeResult =
            serde_json::from_str(r#"{"capabilities":{"renameProvider":true}}"#).unwrap();
        // The server said it renames, and nothing about preparing: the
        // editor falls back to what it can do by itself.
        assert!(
            result.capabilities.rename_provider.is_none()
                || result
                    .capabilities
                    .rename_provider
                    .as_ref()
                    .and_then(|provider| provider.prepare_provider)
                    .is_none(),
            "there is no preparing"
        );
    }

    #[test]
    fn a_range_is_the_answer_of_a_prepared_rename() {
        let range = read_prepare_rename(serde_json::json!({
            "start": { "line": 3, "character": 5 },
            "end": { "line": 3, "character": 9 },
        }));
        let range = range.expect("there is a range");
        assert_eq!(range.start, Position::new(3, 5));
        assert_eq!(range.end, Position::new(3, 9));
    }

    #[test]
    fn a_range_with_a_name_is_the_answer_of_a_prepared_rename() {
        let range = read_prepare_rename(serde_json::json!({
            "range": {
                "start": { "line": 1, "character": 2 },
                "end": { "line": 1, "character": 6 },
            },
            "placeholder": "name",
        }));
        let range = range.expect("there is a range");
        assert_eq!(range.start, Position::new(1, 2));
        assert_eq!(range.end, Position::new(1, 6));
    }

    #[test]
    fn nothing_means_the_place_cannot_be_renamed() {
        assert!(read_prepare_rename(serde_json::Value::Null).is_none());
        assert!(read_prepare_rename(serde_json::json!({})).is_none());
    }
}
