//! The shapes of the Debug Adapter Protocol.
//!
//! Only the parts the editor needs are here: the breakpoints, the frames of
//! the stack, the groups of variables and the variables themselves. The rest
//! of the protocol is the adapter's business.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// A breakpoint as the adapter is told about it.
///
/// The line the program is to stop at, what has to be true for it to stop
/// there, and how many times the line has to be reached before it stops.
///
/// A breakpoint without a condition stops the program every time it comes to
/// that line. A breakpoint with a hit condition stops it the Nth time it comes
/// to that line.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct BreakpointRequest {
    /// The line the program is to stop at.
    pub line: u32,
    /// The condition that has to be true for the program to stop there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
    /// How many times the line has to be reached before the program stops there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hit_condition: Option<String>,
}

impl BreakpointRequest {
    /// A breakpoint that stops the program every time it comes to that line.
    pub fn every_time(line: u32) -> Self {
        BreakpointRequest {
            line,
            condition: None,
            hit_condition: None,
        }
    }
}

/// What the adapter is told when the program starts.
///
/// The adapter needs to know what to start and where to start it. Some
/// adapters want more than that: the fields that belong to the adapter alone
/// go into `extra`, and they are put into the request as they are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LaunchRequest {
    /// The program that is to be debugged.
    pub program: String,
    /// The arguments of the program.
    pub args: Vec<String>,
    /// The folder the program is started in.
    ///
    /// Without it the adapter decides, and the program may look for its own
    /// files somewhere else than where it is.
    pub cwd: Option<String>,
    /// The fields that belong to the adapter alone.
    pub extra: BTreeMap<String, Value>,
}

impl LaunchRequest {
    /// A request for one program.
    pub fn new(program: impl Into<String>) -> Self {
        LaunchRequest {
            program: program.into(),
            ..Default::default()
        }
    }

    /// Starts the program in a folder.
    pub fn in_folder(mut self, cwd: impl Into<String>) -> Self {
        self.cwd = Some(cwd.into());
        self
    }

    /// Adds a field that belongs to the adapter alone.
    ///
    /// The field is put into the request as it is: the editor does not know
    /// what every adapter wants, and it says what it wants.
    pub fn with(mut self, name: impl Into<String>, value: Value) -> Self {
        self.extra.insert(name.into(), value);
        self
    }

    /// The request as the adapter is to receive it.
    pub fn to_arguments(&self) -> Value {
        let mut arguments = json!({
            "program": self.program,
            "args": self.args,
            "stopOnEntry": false,
        });
        if let Some(cwd) = &self.cwd {
            arguments["cwd"] = json!(cwd);
        }
        for (name, value) in &self.extra {
            arguments[name] = value.clone();
        }
        arguments
    }
}

/// A file of the program that is being debugged.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    /// The path of the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The name of the file, when the path alone is not enough.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// A breakpoint the editor asks the adapter for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SourceBreakpoint {
    /// The line the program is to stop at.
    pub line: u32,
    /// The file the line is in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    /// The condition that has to be true for the program to stop here.
    ///
    /// A breakpoint without a condition stops the program every time it
    /// comes to that line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
    /// How many times the line has to be reached before the program stops here.
    ///
    /// `3` means that the program stops the third time it comes to that line.
    /// This is the adapter's business: the editor only says what the person
    /// asked for.
    #[serde(rename = "hitCondition", skip_serializing_if = "Option::is_none")]
    pub hit_condition: Option<String>,
}

/// A breakpoint the adapter says it has.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Breakpoint {
    /// The number the adapter gave the breakpoint.
    #[serde(default)]
    pub id: Option<i64>,
    /// Whether the breakpoint really is where it was asked to be.
    #[serde(default)]
    pub verified: bool,
    /// The line the breakpoint ended up on.
    #[serde(default)]
    pub line: Option<u32>,
    /// The file the breakpoint is in.
    #[serde(default)]
    pub source: Option<Source>,
    /// What the adapter says about it.
    #[serde(default)]
    pub message: Option<String>,
    /// How many times the breakpoint has been hit.
    ///
    /// The adapter says it only when it wants to; the editor counts the hits
    /// by itself when the adapter does not.
    #[serde(rename = "hitCount", default)]
    pub hit_count: Option<u64>,
}

/// One frame of the stack.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackFrame {
    /// The number the frames of the variables are asked for by.
    pub id: i64,
    /// The name of the function of the frame.
    #[serde(default)]
    pub name: String,
    /// The line the frame is on.
    #[serde(default)]
    pub line: Option<u32>,
    /// The column the frame is on.
    #[serde(default)]
    pub column: Option<u32>,
    /// The file the frame is in.
    #[serde(default)]
    pub source: Option<Source>,
}

impl StackFrame {
    /// The name of the file the frame is in, when the adapter says it.
    ///
    /// The path of the file is long and says nothing that the name does not
    /// say: only the last part of it is of use in a panel.
    pub fn file_name(&self) -> Option<&str> {
        let source = self.source.as_ref()?;
        if let Some(path) = source.path.as_deref() {
            // The path may be a path of Windows or one of another system.
            let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
            if !name.is_empty() {
                return Some(name);
            }
        }
        source.name.as_deref().filter(|name| !name.is_empty())
    }

    /// The frame in one line, the way the panel shows it.
    ///
    /// The line says the function, the file and the line of the program: the
    /// three things that say where the program is.
    pub fn line(&self) -> String {
        let name = if self.name.is_empty() {
            "?"
        } else {
            self.name.as_str()
        };
        match (self.file_name(), self.line) {
            (Some(file), Some(line)) => format!("{name}() at {file}:{line}"),
            (Some(file), None) => format!("{name}() at {file}"),
            (None, Some(line)) => format!("{name}() at line {line}"),
            (None, None) => format!("{name}()"),
        }
    }
}

/// A group of variables.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scope {
    /// The name of the group.
    pub name: String,
    /// The number the variables of the group are asked for by.
    ///
    /// The protocol writes the number as `variablesReference`: without that
    /// name the number is read as zero, and the editor asks the adapter for
    /// the variables of a group that does not exist.
    #[serde(rename = "variablesReference", default)]
    pub variables_reference: i64,
    /// Whether the variables of the group are expensive to ask for.
    #[serde(default)]
    pub expensive: bool,
}

/// One variable of a frame.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Variable {
    /// The name of the variable.
    pub name: String,
    /// The value of the variable, as the adapter says it.
    #[serde(default)]
    pub value: String,
    /// The type of the variable, when the adapter says it.
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub type_: Option<String>,
    /// The number the children of the variable are asked for by.
    #[serde(rename = "variablesReference", default)]
    pub variables_reference: i64,
}

/// The answer of the adapter to an expression that was written.
///
/// The adapter is the one that knows the language of the program: the
/// expression `count + 1` means what it means there, not here.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvaluateResult {
    /// What the expression is worth, as the adapter says it.
    #[serde(default)]
    pub result: String,
    /// The type of the value, when the adapter says it.
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub type_: Option<String>,
    /// The number the children of the value are asked for by.
    #[serde(rename = "variablesReference", default)]
    pub variables_reference: i64,
}

impl EvaluateResult {
    /// The value in one line, the way the panel shows it.
    pub fn line(&self, expression: &str) -> String {
        match self.type_.as_ref() {
            Some(kind) => format!("{expression}: {kind} = {}", self.result),
            None => format!("{expression} = {}", self.result),
        }
    }
}

impl Variable {
    /// The variable in one line, the way the panel shows it.
    pub fn line(&self) -> String {
        match self.type_.as_ref() {
            Some(kind) => format!("{}: {} = {}", self.name, kind, self.value),
            None => format!("{} = {}", self.name, self.value),
        }
    }
}

/// One completion the adapter offers for the debug console.
///
/// The names that are in scope are the adapter's business: it is the one that
/// knows the language of the program.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompletionItem {
    /// The name of the thing that is offered.
    pub label: String,
    /// The text to put into the line, when the adapter says something else
    /// than the name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// What kind of thing it is: `function`, `field`, `class`, `keyword`.
    ///
    /// The protocol writes the kind under the name `type`, and `type` is a
    /// word Rust gives to something else: the field is called `kind` here and
    /// is written out under the name of the protocol.
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Where the word that is to be replaced begins, counted from the start of
    /// the text that was asked about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<u32>,
    /// How long the word that is to be replaced is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<u32>,
}

impl CompletionItem {
    /// The text that goes into the line when the item is picked.
    ///
    /// Most adapters say nothing but the name, and then the name is what goes
    /// in.
    pub fn insert_text(&self) -> &str {
        self.text.as_deref().unwrap_or(self.label.as_str())
    }

    /// The word that is to be replaced: where it begins and how long it is.
    ///
    /// Nothing means the adapter did not say, and the editor has to work the
    /// word out itself.
    pub fn replaced_word(&self) -> Option<(u32, u32)> {
        match (self.start, self.length) {
            (Some(start), Some(length)) => Some((start, length)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_variable_is_read_with_its_type() {
        let variable: Variable = serde_json::from_str(
            r#"{"name":"count","value":"3","type":"i32","variablesReference":0}"#,
        )
        .expect("the variable is read");
        assert_eq!(variable.name, "count");
        assert_eq!(variable.value, "3");
        assert_eq!(variable.type_.as_deref(), Some("i32"));
        assert_eq!(variable.line(), "count: i32 = 3");
    }

    #[test]
    fn a_variable_without_a_type_still_says_something() {
        let variable: Variable =
            serde_json::from_str(r#"{"name":"name","value":"greeting"}"#)
                .expect("the variable is read");
        assert_eq!(variable.type_, None);
        assert_eq!(variable.line(), "name = greeting");
    }

    #[test]
    fn a_frame_is_read_with_its_file() {
        let frame: StackFrame = serde_json::from_str(
            r#"{"id":7,"name":"main","line":12,"column":3,"source":{"path":"C:/main.rs"}}"#,
        )
        .expect("the frame is read");
        assert_eq!(frame.id, 7);
        assert_eq!(frame.name, "main");
        assert_eq!(frame.line, Some(12));
        assert_eq!(
            frame.source.as_ref().and_then(|source| source.path.as_deref()),
            Some("C:/main.rs")
        );
    }

    #[test]
    fn a_frame_is_one_line_with_its_file() {
        let frame: StackFrame = serde_json::from_str(
            r#"{"id":7,"name":"main","line":12,"source":{"path":"C:/work/main.rs"}}"#,
        )
        .expect("the frame is read");
        assert_eq!(frame.file_name(), Some("main.rs"));
        assert_eq!(frame.line(), "main() at main.rs:12");
    }

    #[test]
    fn a_frame_of_windows_keeps_the_name_of_its_file() {
        let frame: StackFrame = serde_json::from_str(
            r#"{"id":8,"name":"helper","line":3,"source":{"path":"C:\\work\\helper.rs"}}"#,
        )
        .expect("the frame is read");
        assert_eq!(frame.file_name(), Some("helper.rs"));
        assert_eq!(frame.line(), "helper() at helper.rs:3");
    }

    #[test]
    fn a_frame_without_a_file_still_says_something() {
        let frame: StackFrame =
            serde_json::from_str(r#"{"id":9,"name":"setup","line":4}"#).expect("the frame is read");
        assert_eq!(frame.file_name(), None);
        assert_eq!(frame.line(), "setup() at line 4");
    }

    #[test]
    fn a_scope_is_read_with_its_number() {
        let scope: Scope = serde_json::from_str(
            r#"{"name":"Locals","variablesReference":10,"expensive":false}"#,
        )
        .expect("the scope is read");
        assert_eq!(scope.name, "Locals");
        assert_eq!(scope.variables_reference, 10);
    }

    #[test]
    fn a_breakpoint_that_was_verified_is_read() {
        let breakpoint: Breakpoint =
            serde_json::from_str(r#"{"id":3,"verified":true,"line":9}"#)
                .expect("the breakpoint is read");
        assert_eq!(breakpoint.id, Some(3));
        assert!(breakpoint.verified);
        assert_eq!(breakpoint.line, Some(9));
    }

    #[test]
    fn a_breakpoint_with_a_condition_says_it() {
        let breakpoint = SourceBreakpoint {
            line: 9,
            source: None,
            condition: Some("count > 3".to_owned()),
            hit_condition: None,
        };
        let json = serde_json::to_value(&breakpoint).expect("the breakpoint is written");
        assert_eq!(json["line"], 9);
        assert_eq!(json["condition"], "count > 3");
    }

    #[test]
    fn a_breakpoint_with_a_hit_condition_says_it() {
        let breakpoint = SourceBreakpoint {
            line: 9,
            source: None,
            condition: None,
            hit_condition: Some("3".to_owned()),
        };
        let json = serde_json::to_value(&breakpoint).expect("the breakpoint is written");
        assert_eq!(
            json["hitCondition"], "3",
            "the adapter reads the hit condition under its own name: {json}"
        );
    }

    #[test]
    fn a_breakpoint_without_a_condition_does_not_mention_one() {
        let breakpoint = SourceBreakpoint {
            line: 9,
            source: None,
            condition: None,
            hit_condition: None,
        };
        let json = serde_json::to_value(&breakpoint).expect("the breakpoint is written");
        assert!(
            json.get("condition").is_none(),
            "the adapter does not have to read a condition that is not there: {}",
            json
        );
        assert!(
            json.get("hitCondition").is_none(),
            "the adapter does not have to read a hit condition that is not there: {}",
            json
        );
    }

    #[test]
    fn a_breakpoint_that_was_hit_says_how_many_times() {
        let breakpoint: Breakpoint =
            serde_json::from_str(r#"{"id":3,"verified":true,"line":9,"hitCount":7}"#)
                .expect("the breakpoint is read");
        assert_eq!(breakpoint.hit_count, Some(7));
    }

    #[test]
    fn a_breakpoint_that_was_not_hit_does_not_say_a_count() {
        let breakpoint: Breakpoint =
            serde_json::from_str(r#"{"id":3,"verified":true,"line":9}"#)
                .expect("the breakpoint is read");
        assert_eq!(breakpoint.hit_count, None);
    }

    #[test]
    fn the_answer_to_an_expression_is_read() {
        let answer: EvaluateResult =
            serde_json::from_str(r#"{"result":"42","type":"i32","variablesReference":0}"#)
                .expect("the answer is read");
        assert_eq!(answer.result, "42");
        assert_eq!(answer.type_.as_deref(), Some("i32"));
        assert_eq!(answer.variables_reference, 0);
        assert_eq!(answer.line("count + 1"), "count + 1: i32 = 42");
    }

    #[test]
    fn an_answer_without_a_type_still_says_something() {
        let answer: EvaluateResult = serde_json::from_str(r#"{"result":"greeting"}"#)
            .expect("the answer is read");
        assert_eq!(answer.type_, None);
        assert_eq!(answer.line("name"), "name = greeting");
    }

    #[test]
    fn a_launch_says_what_to_start() {
        let request = LaunchRequest::new("C:\\work\\main.py");
        let arguments = request.to_arguments();
        assert_eq!(arguments["program"], "C:\\work\\main.py");
        assert_eq!(arguments["stopOnEntry"], false);
        assert!(
            arguments.get("cwd").is_none(),
            "the folder is only said when it is known: {arguments}"
        );
    }

    #[test]
    fn a_launch_says_the_folder_it_starts_in() {
        let request = LaunchRequest::new("main.py").in_folder("C:\\work");
        let arguments = request.to_arguments();
        assert_eq!(arguments["cwd"], "C:\\work");
    }

    #[test]
    fn a_launch_carries_the_fields_of_the_adapter() {
        let request = LaunchRequest::new("main.py")
            .with("justMyCode", json!(false))
            .with("python", json!("C:\\Python\\python.exe"));
        let arguments = request.to_arguments();
        assert_eq!(arguments["justMyCode"], false);
        assert_eq!(arguments["python"], "C:\\Python\\python.exe");
        // The fields of the editor are still there.
        assert_eq!(arguments["program"], "main.py");
    }

    #[test]
    fn a_launch_says_the_arguments_of_the_program() {
        let mut request = LaunchRequest::new("main.py");
        request.args = vec!["--fast".to_owned(), "in.txt".to_owned()];
        let arguments = request.to_arguments();
        assert_eq!(arguments["args"], json!(["--fast", "in.txt"]));
        assert_eq!(arguments["program"], "main.py", "the program is unchanged");
    }

    #[test]
    fn a_completion_is_read_with_its_kind_and_its_place() {
        let item: CompletionItem =
            serde_json::from_str(r#"{"label":"total","type":"field","start":0,"length":3}"#)
                .expect("the completion is read");
        assert_eq!(item.label, "total");
        assert_eq!(item.kind.as_deref(), Some("field"));
        assert_eq!(item.replaced_word(), Some((0, 3)));
        assert_eq!(item.insert_text(), "total");
    }

    #[test]
    fn a_completion_with_a_text_of_its_own_says_what_goes_in() {
        let item: CompletionItem =
            serde_json::from_str(r#"{"label":"total","text":"total()","type":"function"}"#)
                .expect("the completion is read");
        assert_eq!(item.insert_text(), "total()");
    }

    #[test]
    fn a_completion_that_says_nothing_about_the_word_leaves_it_to_the_editor() {
        let item: CompletionItem = serde_json::from_str(r#"{"label":"total"}"#)
            .expect("the completion is read");
        assert_eq!(item.start, None);
        assert_eq!(item.length, None);
        assert_eq!(
            item.replaced_word(),
            None,
            "the editor has to work the word out itself"
        );
    }
}
