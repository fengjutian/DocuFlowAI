//! The messages of the extension host.
//!
//! The editor and the host are two processes that talk in **JSON-RPC 2.0**,
//! one message per line:
//!
//! ```text
//! {"jsonrpc":"2.0","id":1,"method":"initialize","params":{...}}
//! {"jsonrpc":"2.0","id":1,"result":{"ok":true}}
//! {"jsonrpc":"2.0","method":"log","params":{"level":"info","message":"..."}}
//! ```
//!
//! A line is one message: the message ends at the newline, so a message that
//! holds a newline inside a string is escaped by the serializer and no reader
//! has to count bytes. That is the whole framing — the host is a program a
//! person writes, and a reader of lines is something every language has.
//!
//! The editor asks for three things in the first version: `initialize`,
//! `executeCommand` and `shutdown`. The host says three things: the answer to
//! a request, `log` lines, and `showMessage`.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The version of JSON-RPC this file speaks.
pub const JSON_RPC: &str = "2.0";
/// The method the editor calls first.
pub const INITIALIZE: &str = "initialize";
/// The method that asks the host to load an extension.
pub const ACTIVATE: &str = "activate";
/// The method that runs a command of an extension.
pub const EXECUTE_COMMAND: &str = "executeCommand";
/// The method the host uses to ask the editor for the roots of the workspace.
pub const WORKSPACE_FOLDERS: &str = "workspace/workspaceFolders";
/// The method the host uses to ask the editor to read a file.
pub const READ_FILE: &str = "workspace/readFile";
/// The method the host uses to ask the editor which file is open now.
pub const ACTIVE_FILE: &str = "editor/activeFile";
/// The method the host uses to make the editor replace the selection.
pub const REPLACE_SELECTION: &str = "editor/replaceSelection";
/// The method the host uses to make the editor move the caret.
pub const SET_SELECTION: &str = "editor/setSelection";
/// The method the host uses to make the editor write a file.
pub const WRITE_FILE: &str = "workspace/writeFile";
/// The method the host uses to make the editor change the text of a file.
///
/// It is the one that changes **another** file: the file that is open is
/// changed by `REPLACE_SELECTION`, and a file that is not open is changed by
/// `WRITE_FILE`.
pub const EDIT_FILE: &str = "workspace/editFile";
/// The method the host uses to put rows into a view of the side bar.
///
/// The rows are the whole content of the view: a call replaces what was
/// there, it does not add to it.
pub const SET_VIEW_ITEMS: &str = "view/setItems";
/// The method that asks the host to stop.
pub const SHUTDOWN: &str = "shutdown";
/// The notification the host sends for its own log.
pub const LOG: &str = "log";
/// The notification the host sends to show a message to the person.
pub const SHOW_MESSAGE: &str = "showMessage";

/// A message that goes from one process to the other.
///
/// The order of the variants matters: the message is read without knowing
/// which kind it is, and the first kind that fits wins. A **request** comes
/// first, because an answer (`id` and `result`) would also fit a request
/// whose `result` is optional — and the question would be lost.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Message {
    /// A question: from the editor to the host, or from the host to the
    /// editor.
    Request(Request),
    /// An answer to a request.
    Response(Response),
    /// A notification: a message that is not answered.
    Notification(Notification),
}

/// A question, in either direction.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Request {
    /// Always `2.0`.
    pub jsonrpc: String,
    /// The number the answer carries back.
    pub id: u64,
    /// What is asked.
    pub method: String,
    /// What is asked with.
    #[serde(default)]
    pub params: Value,
}

/// The answer of the host.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Response {
    /// Always `2.0`.
    pub jsonrpc: String,
    /// The number of the request it answers.
    pub id: u64,
    /// What the host says, when it worked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    /// Why it did not work, when it did not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

/// What went wrong with a request.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RpcError {
    /// The kind of mistake: `-32601` is "no such method".
    pub code: i64,
    /// What a person reads.
    pub message: String,
}

/// A message that is not answered.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Notification {
    /// Always `2.0`.
    pub jsonrpc: String,
    /// What happened.
    pub method: String,
    /// What happened with.
    #[serde(default)]
    pub params: Value,
}

/// Builds a request.
pub fn request(id: u64, method: &str, params: Value) -> Request {
    Request {
        jsonrpc: JSON_RPC.to_owned(),
        id,
        method: method.to_owned(),
        params,
    }
}

/// Builds a notification.
pub fn notification(method: &str, params: Value) -> Notification {
    Notification {
        jsonrpc: JSON_RPC.to_owned(),
        method: method.to_owned(),
        params,
    }
}

/// What the editor tells the host about one extension.
///
/// Each extension names its id, the folder it lives in, and the program it
/// runs — the host loads `main` from `folder`. An extension without a program
/// is not sent: there is nothing for the host to load.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionSpec {
    /// The id of the extension: `publisher.name`.
    pub id: String,
    /// The folder it lives in.
    pub folder: String,
    /// The program it runs, relative to the folder.
    pub main: String,
    /// What makes the editor start it.
    pub activation: Vec<String>,
}

impl ExtensionSpec {
    /// An extension that is loaded when one of its commands is run.
    pub fn new(id: &str, folder: &str, main: &str) -> Self {
        ExtensionSpec {
            id: id.to_owned(),
            folder: folder.to_owned(),
            main: main.to_owned(),
            activation: Vec::new(),
        }
    }
}

/// What the editor tells the host when it starts it.
///
/// The extensions that are named are the ones that are switched on **and**
/// have a program: an extension without a program is not sent, because there
/// is nothing for the host to load.
pub fn initialize_params(editor_version: &str, extensions: &[ExtensionSpec]) -> Value {
    let extensions: Vec<Value> = extensions
        .iter()
        .map(|extension| {
            json!({
                "id": extension.id,
                "folder": extension.folder,
                "main": extension.main,
                "activationEvents": extension.activation,
            })
        })
        .collect();
    json!({
        "editor": "codeweaver",
        "editorVersion": editor_version,
        "extensions": extensions,
    })
}

/// What the editor tells the host to load.
pub fn activate_params(id: &str, folder: &str, main: &str) -> Value {
    json!({ "id": id, "folder": folder, "main": main })
}

/// What the editor tells the host to run.
pub fn execute_params(command: &str, args: Value) -> Value {
    json!({ "command": command, "args": args })
}

/// Reads one line of the host as a message.
///
/// A line that is not a message says why: the editor shows the line and the
/// reason rather than dropping it, because a host that talks nonsense is a
/// host the person has to fix.
///
/// A **request** from the host is a question the editor has to answer: the
/// host asks the editor for the roots of the workspace, for the text of a
/// file, for the file that is open now. The editor answers with the number
/// the request carries, so that the answer finds its question.
pub fn parse_line(line: &str) -> Result<Message, String> {
    let value: Value =
        serde_json::from_str(line).map_err(|error| format!("不是 JSON：{error}"))?;
    let object = value
        .as_object()
        .ok_or_else(|| "不是 JSON 对象".to_owned())?;
    if object.get("jsonrpc").and_then(Value::as_str) != Some(JSON_RPC) {
        return Err("不是 JSON-RPC 2.0 的消息".to_owned());
    }
    if object.contains_key("method") {
        if object.contains_key("id") {
            // A question of the host: the editor has to answer it.
            return serde_json::from_value::<Request>(value)
                .map(Message::Request)
                .map_err(|error| format!("请求读不出来：{error}"));
        }
        return serde_json::from_value::<Notification>(value)
            .map(Message::Notification)
            .map_err(|error| format!("通知读不出来：{error}"));
    }
    if object.contains_key("id") {
        return serde_json::from_value::<Response>(value)
            .map(Message::Response)
            .map_err(|error| format!("回答读不出来：{error}"));
    }
    Err("既不是回答也不是通知".to_owned())
}

/// The answer of the editor to a question of the host.
pub fn response(id: u64, result: Value) -> Response {
    Response {
        jsonrpc: JSON_RPC.to_owned(),
        id,
        result: Some(result),
        error: None,
    }
}

/// The answer of the editor that says the question could not be answered.
pub fn refusal(id: u64, code: i64, message: &str) -> Response {
    Response {
        jsonrpc: JSON_RPC.to_owned(),
        id,
        result: None,
        error: Some(RpcError {
            code,
            message: message.to_owned(),
        }),
    }
}

/// The text of the `message` of a `log` or `showMessage` notification.
///
/// A notification of another kind says nothing to a person, and returns
/// nothing.
pub fn text_of(notification: &Notification) -> Option<String> {
    if notification.method != LOG && notification.method != SHOW_MESSAGE {
        return None;
    }
    notification
        .params
        .get("message")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_one_line_of_json_and_can_be_read_again() {
        let request = request(7, EXECUTE_COMMAND, execute_params("one.go", json!([1, 2])));
        let line = serde_json::to_string(&request).expect("the request is written");
        assert!(!line.contains('\n'), "one message is one line");
        let body: Value = serde_json::from_str(&line).expect("it is JSON");
        assert_eq!(body["jsonrpc"], "2.0");
        assert_eq!(body["id"], 7);
        assert_eq!(body["method"], "executeCommand");
        assert_eq!(body["params"]["command"], "one.go");
    }

    #[test]
    fn an_answer_of_the_host_is_read() {
        let message = parse_line(r#"{"jsonrpc":"2.0","id":3,"result":{"ok":true}}"#)
            .expect("the answer is read");
        match message {
            Message::Response(response) => {
                assert_eq!(response.id, 3);
                assert_eq!(response.result, Some(json!({ "ok": true })));
                assert!(response.error.is_none());
            }
            other => panic!("expected an answer, got {other:?}"),
        }
    }

    #[test]
    fn an_error_of_the_host_is_read() {
        let message = parse_line(
            r#"{"jsonrpc":"2.0","id":4,"error":{"code":-32601,"message":"no such method"}}"#,
        )
        .expect("the error is read");
        match message {
            Message::Response(response) => {
                let error = response.error.expect("the error is there");
                assert_eq!(error.code, -32601);
                assert_eq!(error.message, "no such method");
            }
            other => panic!("expected an answer, got {other:?}"),
        }
    }

    #[test]
    fn a_notification_of_the_host_is_read() {
        let message = parse_line(
            r#"{"jsonrpc":"2.0","method":"log","params":{"level":"info","message":"hello"}}"#,
        )
        .expect("the notification is read");
        match message {
            Message::Notification(notification) => {
                assert_eq!(notification.method, LOG);
                assert_eq!(text_of(&notification).as_deref(), Some("hello"));
            }
            other => panic!("expected a notification, got {other:?}"),
        }
    }

    #[test]
    fn a_line_that_is_not_json_says_so() {
        let said = parse_line("this is not a message").expect_err("it is not a message");
        assert!(said.contains("JSON"), "got {said}");
    }

    #[test]
    fn a_line_that_is_not_jsonrpc_says_so() {
        let said = parse_line(r#"{"id":1,"result":null}"#).expect_err("there is no 2.0");
        assert!(said.contains("JSON-RPC"), "got {said}");
    }

    #[test]
    fn a_request_of_the_host_is_a_question_the_editor_has_to_answer() {
        let message = parse_line(
            r#"{"jsonrpc":"2.0","id":9,"method":"workspace/readFile","params":{"path":"a.txt"}}"#,
        )
        .expect("the request is read");
        match message {
            Message::Request(request) => {
                assert_eq!(request.id, 9);
                assert_eq!(request.method, "workspace/readFile");
                assert_eq!(request.params["path"], "a.txt");
            }
            other => panic!("expected a request, got {other:?}"),
        }
    }

    #[test]
    fn an_answer_of_the_editor_is_not_mistaken_for_a_question() {
        // The answer has no method, so it cannot be a question: the question
        // would be lost if the answer were read as one.
        let message = parse_line(r#"{"jsonrpc":"2.0","id":9,"result":{"text":"hi"}}"#)
            .expect("the answer is read");
        match message {
            Message::Response(response) => {
                assert_eq!(response.id, 9);
                assert_eq!(response.result, Some(json!({ "text": "hi" })));
            }
            other => panic!("expected an answer, got {other:?}"),
        }
    }

    #[test]
    fn the_answer_of_the_editor_is_written_as_one_line() {
        let line = serde_json::to_string(&response(4, json!({ "ok": true }))).expect("it is written");
        assert!(!line.contains('\n'), "one message is one line");
        let message = parse_line(&line).expect("it is read again");
        match message {
            Message::Response(response) => {
                assert_eq!(response.id, 4);
                assert_eq!(response.result, Some(json!({ "ok": true })));
            }
            other => panic!("expected an answer, got {other:?}"),
        }
    }

    #[test]
    fn a_refusal_of_the_editor_says_why() {
        let line = serde_json::to_string(&refusal(5, -32601, "没有这个方法"))
            .expect("it is written");
        let message = parse_line(&line).expect("it is read again");
        match message {
            Message::Response(response) => {
                let error = response.error.expect("the error is there");
                assert_eq!(error.code, -32601);
                assert_eq!(error.message, "没有这个方法");
            }
            other => panic!("expected an answer, got {other:?}"),
        }
    }

    #[test]
    fn the_initialization_names_the_extensions_and_their_programs() {
        let params = initialize_params(
            "0.9.0",
            &[ExtensionSpec::new(
                "codeweaver.one",
                "C:/ext/one",
                "./main.js",
            )],
        );
        assert_eq!(params["editor"], "codeweaver");
        assert_eq!(params["editorVersion"], "0.9.0");
        assert_eq!(params["extensions"][0]["id"], "codeweaver.one");
        assert_eq!(params["extensions"][0]["main"], "./main.js");
    }

    #[test]
    fn the_initialization_names_when_each_extension_wants_to_awake() {
        let mut extension = ExtensionSpec::new("one", "C:/ext/one", "./main.js");
        extension.activation = vec!["onCommand:one.go".to_owned()];
        let params = initialize_params("0.9.0", &[extension]);
        assert_eq!(
            params["extensions"][0]["activationEvents"][0],
            "onCommand:one.go"
        );
    }

    #[test]
    fn the_loading_of_an_extension_names_its_folder_and_program() {
        let params = activate_params("one", "C:/ext/one", "./main.js");
        assert_eq!(params["id"], "one");
        assert_eq!(params["folder"], "C:/ext/one");
        assert_eq!(params["main"], "./main.js");
    }

    #[test]
    fn a_notification_that_is_not_a_message_has_no_text() {
        let notification = notification("somethingElse", json!({"message": "hi"}));
        assert_eq!(text_of(&notification), None);
    }
}
