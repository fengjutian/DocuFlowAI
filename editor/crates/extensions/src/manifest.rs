//! What an extension says about itself: `extension.json`.
//!
//! An extension is a folder with a file in it that names the extension and
//! says what it adds to the editor:
//!
//! ```json
//! {
//!   "name": "rust-tools",
//!   "displayName": "Rust Tools",
//!   "version": "1.2.0",
//!   "publisher": "codeweaver",
//!   "description": "A few commands for Rust projects",
//!   "engines": { "codeweaver": ">=0.10.0" },
//!   "main": "./main.js",
//!   "activationEvents": ["onCommand:rust-tools.format"],
//!   "contributes": {
//!     "commands": [
//!       { "command": "rust-tools.format", "title": "格式化 Rust 工程" }
//!     ]
//!   }
//! }
//! ```
//!
//! The file is read **strictly**: a manifest that is missing a name, a
//! version or the engine it is written for is not an extension that half
//! works — it is a manifest that says what is wrong with it. The errors are
//! kept one per line so that the whole list can be shown to the person who
//! wrote it, instead of the first one only.

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::Value;

/// One command an extension adds to the editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contribution {
    /// The id of the command: `publisher.name.something`.
    pub command: String,
    /// The name the person reads in the command palette.
    pub title: String,
}

/// One view an extension adds to the side bar.
///
/// A view is a piece of the side bar that belongs to the extension: the
/// extension puts its own rows in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewContribution {
    /// The id of the view: `publisher.name.something`.
    pub id: String,
    /// The name the person reads above it.
    pub name: String,
}

/// The name of the container the views go into.
///
/// The shape of the manifest is the one VS Code uses — a table of
/// "container → views" — but the editor has one side bar, so there is one
/// container. A view in a container that is not there is a mistake in the
/// manifest, and it is said out loud.
pub const SIDEBAR_CONTAINER: &str = "sidebar";

/// What an extension says about itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    /// The name of the extension inside its publisher: `rust-tools`.
    pub name: String,
    /// The name the person reads: `Rust Tools`.
    pub display_name: String,
    /// The version, as `major.minor.patch`.
    pub version: String,
    /// Who wrote it, when the file says.
    pub publisher: Option<String>,
    /// What it is for, when the file says.
    pub description: Option<String>,
    /// The program that runs it, when it has one.
    ///
    /// An extension without a program only contributes commands on paper; it
    /// is read, listed, and says that it cannot be started yet.
    pub main: Option<String>,
    /// The engine of the editor it is written for: `>=0.10.0`.
    pub engines: String,
    /// What makes the editor start it.
    pub activation: Vec<String>,
    /// The commands it adds.
    pub commands: Vec<Contribution>,
    /// The views it adds to the side bar.
    pub views: Vec<ViewContribution>,
}

impl Manifest {
    /// The identity of the extension: `publisher.name`, or the name alone.
    pub fn id(&self) -> String {
        match &self.publisher {
            Some(publisher) => format!("{publisher}.{}", self.name),
            None => self.name.clone(),
        }
    }

    /// The line the extensions list shows: the name and the version.
    pub fn label(&self) -> String {
        format!("{} {}", self.display_name, self.version)
    }
}

/// What the file says, and what was wrong with it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Loaded {
    /// The manifest, when the file was whole enough to read.
    pub manifest: Option<Manifest>,
    /// What could not be read, one line per mistake.
    pub errors: Vec<String>,
}

/// Reads a manifest from the text of a file.
pub fn parse(text: &str) -> Loaded {
    let mut errors = Vec::new();
    let value: Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(error) => {
            return Loaded {
                manifest: None,
                errors: vec![format!("extension.json 读不出来：{error}")],
            };
        }
    };
    let Some(object) = value.as_object() else {
        return Loaded {
            manifest: None,
            errors: vec!["extension.json 要是一个对象".to_owned()],
        };
    };

    let name = match text_of(object, "name").filter(|name| is_a_name(name)) {
        Some(name) => name,
        None => {
            errors.push(
                "extension.json 没有 name（或者名字里有大写、空格：只能用小写字母、数字、- _ .）"
                    .to_owned(),
            );
            String::new()
        }
    };

    let version = match text_of(object, "version").filter(|version| is_a_version(version)) {
        Some(version) => version,
        None => {
            errors.push(format!(
                "扩展 {name} 没有 version（或者不是「主.次.修订」这样的数字）"
            ));
            String::new()
        }
    };

    let engines = match object
        .get("engines")
        .and_then(Value::as_object)
        .and_then(|engines| engines.get("codeweaver"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|engine| !engine.is_empty())
    {
        Some(engines) => engines.to_owned(),
        None => {
            errors.push(format!(
                "扩展 {name} 没有写 engines.codeweaver：不知道它给哪个版本的编辑器写"
            ));
            String::new()
        }
    };

    let display_name = text_of(object, "displayName").unwrap_or_else(|| name.clone());
    let publisher = text_of(object, "publisher");
    let description = text_of(object, "description");

    let main = match object.get("main") {
        None | Some(Value::Null) => None,
        Some(Value::String(main)) if !main.trim().is_empty() => {
            if Path::new(main).is_absolute() {
                errors.push(format!(
                    "扩展 {name} 的 main 要是扩展文件夹里的相对路径，不是 {main}"
                ));
                None
            } else {
                Some(main.clone())
            }
        }
        Some(_) => {
            errors.push(format!("扩展 {name} 的 main 不是一个路径"));
            None
        }
    };

    let mut activation = Vec::new();
    match object.get("activationEvents") {
        None | Some(Value::Null) => {}
        Some(Value::Array(events)) => {
            for (index, event) in events.iter().enumerate() {
                match event.as_str() {
                    Some(event) if !event.trim().is_empty() => activation.push(event.to_owned()),
                    _ => errors.push(format!(
                        "扩展 {name} 的第 {} 个 activationEvents 不是一个字符串",
                        index + 1
                    )),
                }
            }
        }
        Some(_) => errors.push(format!("扩展 {name} 的 activationEvents 不是一个列表")),
    }

    let mut commands: Vec<Contribution> = Vec::new();
    let mut views: Vec<ViewContribution> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut seen_views: BTreeSet<String> = BTreeSet::new();
    if let Some(contributes) = object.get("contributes") {
        match contributes.as_object() {
            None => errors.push(format!("扩展 {name} 的 contributes 不是一个对象")),
            Some(contributes) => {
                match contributes.get("commands") {
                    None | Some(Value::Null) => {}
                    Some(Value::Array(items)) => {
                        for (index, item) in items.iter().enumerate() {
                            let number = index + 1;
                            let Some(entry) = item.as_object() else {
                                errors.push(format!(
                                    "扩展 {name} 的第 {number} 条 contributes.commands 不是一个对象"
                                ));
                                continue;
                            };
                            let command = entry.get("command").and_then(Value::as_str);
                            let title = entry.get("title").and_then(Value::as_str);
                            match (command, title) {
                                (Some(command), Some(title))
                                    if !command.trim().is_empty() && !title.trim().is_empty() =>
                                {
                                    if !seen.insert(command.to_owned()) {
                                        errors.push(format!(
                                            "扩展 {name} 把命令 {command} 写了两遍"
                                        ));
                                        continue;
                                    }
                                    commands.push(Contribution {
                                        command: command.to_owned(),
                                        title: title.to_owned(),
                                    });
                                }
                                _ => errors.push(format!(
                                    "扩展 {name} 的第 {number} 条命令要有 command 和 title"
                                )),
                            }
                        }
                    }
                    Some(_) => {
                        errors.push(format!("扩展 {name} 的 contributes.commands 不是一个列表"))
                    }
                }
                match contributes.get("views") {
                    None | Some(Value::Null) => {}
                    Some(Value::Object(containers)) => {
                        for (container, list) in containers {
                            if container != SIDEBAR_CONTAINER {
                                errors.push(format!(
                                    "扩展 {name} 把视图放进了不认识的容器 {container}：现在只有 {SIDEBAR_CONTAINER}"
                                ));
                                continue;
                            }
                            let Some(items) = list.as_array() else {
                                errors.push(format!(
                                    "扩展 {name} 的容器 {container} 里的视图不是一个列表"
                                ));
                                continue;
                            };
                            for (index, item) in items.iter().enumerate() {
                                let number = index + 1;
                                let Some(entry) = item.as_object() else {
                                    errors.push(format!(
                                        "扩展 {name} 的第 {number} 个视图不是一个对象"
                                    ));
                                    continue;
                                };
                                let id = entry.get("id").and_then(Value::as_str);
                                let view_name = entry.get("name").and_then(Value::as_str);
                                match (id, view_name) {
                                    (Some(id), Some(view_name))
                                        if !id.trim().is_empty()
                                            && !view_name.trim().is_empty() =>
                                    {
                                        if !seen_views.insert(id.to_owned()) {
                                            errors.push(format!(
                                                "扩展 {name} 把视图 {id} 写了两遍"
                                            ));
                                            continue;
                                        }
                                        views.push(ViewContribution {
                                            id: id.to_owned(),
                                            name: view_name.to_owned(),
                                        });
                                    }
                                    _ => errors.push(format!(
                                        "扩展 {name} 的第 {number} 个视图要有 id 和 name"
                                    )),
                                }
                            }
                        }
                    }
                    Some(_) => errors.push(format!("扩展 {name} 的 contributes.views 不是一个对象")),
                }
            }
        }
    }

    if !errors.is_empty() {
        return Loaded {
            manifest: None,
            errors,
        };
    }
    Loaded {
        manifest: Some(Manifest {
            name,
            display_name,
            version,
            publisher,
            description,
            main,
            engines,
            activation,
            commands,
            views,
        }),
        errors,
    }
}

/// Reads a manifest from a file.
pub fn read(path: &Path) -> Loaded {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            return Loaded {
                manifest: None,
                errors: vec![format!("{} 读不出来：{error}", path.display())],
            };
        }
    };
    let mut loaded = parse(&text);
    if !loaded.errors.is_empty() {
        let name = path.display().to_string();
        loaded.errors = loaded
            .errors
            .into_iter()
            .map(|error| format!("{name}：{error}"))
            .collect();
    }
    loaded
}

/// The text of one field, when it is a string that says something.
fn text_of(object: &serde_json::Map<String, Value>, key: &str) -> Option<String> {
    object
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

/// Whether the name is one an extension may have.
///
/// The name is used in the id of every command the extension adds, so it is
/// kept to what a command id can hold: small letters, digits, `-`, `_` and
/// `.` — the same shape VS Code asks for.
fn is_a_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().all(|character| {
            character.is_ascii_lowercase()
                || character.is_ascii_digit()
                || matches!(character, '-' | '_' | '.')
        })
}

/// Whether the version is written as `major.minor.patch`.
fn is_a_version(version: &str) -> bool {
    let parts: Vec<&str> = version.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.chars().all(|character| character.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_manifest() -> &'static str {
        r#"{
            "name": "rust-tools",
            "displayName": "Rust Tools",
            "version": "1.2.0",
            "publisher": "codeweaver",
            "engines": { "codeweaver": ">=0.10.0" },
            "main": "./main.js",
            "activationEvents": ["onCommand:rust-tools.format"],
            "contributes": {
                "commands": [
                    { "command": "rust-tools.format", "title": "格式化 Rust 工程" }
                ]
            }
        }"#
    }

    #[test]
    fn a_manifest_is_read_into_what_the_extension_says() {
        let loaded = parse(a_manifest());
        assert!(loaded.errors.is_empty(), "got {:?}", loaded.errors);
        let manifest = loaded.manifest.expect("the manifest is whole");
        assert_eq!(manifest.name, "rust-tools");
        assert_eq!(manifest.display_name, "Rust Tools");
        assert_eq!(manifest.version, "1.2.0");
        assert_eq!(manifest.id(), "codeweaver.rust-tools");
        assert_eq!(manifest.engines, ">=0.10.0");
        assert_eq!(manifest.main.as_deref(), Some("./main.js"));
        assert_eq!(manifest.activation, ["onCommand:rust-tools.format"]);
        assert_eq!(manifest.commands.len(), 1);
        assert_eq!(manifest.commands[0].title, "格式化 Rust 工程");
    }

    #[test]
    fn a_manifest_without_a_name_says_so() {
        let loaded = parse(r#"{ "version": "1.0.0", "engines": { "codeweaver": ">=0.10.0" } }"#);
        assert!(loaded.manifest.is_none());
        assert!(
            loaded.errors.iter().any(|error| error.contains("name")),
            "got {:?}",
            loaded.errors
        );
    }

    #[test]
    fn a_name_that_is_not_shaped_like_one_is_refused() {
        let loaded = parse(
            r#"{ "name": "Rust Tools", "version": "1.0.0", "engines": { "codeweaver": ">=0.10.0" } }"#,
        );
        assert!(loaded.manifest.is_none());
        assert!(loaded.errors.iter().any(|error| error.contains("name")));
    }

    #[test]
    fn a_version_that_is_not_three_numbers_is_refused() {
        let loaded = parse(
            r#"{ "name": "one", "version": "1.0", "engines": { "codeweaver": ">=0.10.0" } }"#,
        );
        assert!(loaded.manifest.is_none());
        assert!(loaded.errors.iter().any(|error| error.contains("version")));
    }

    #[test]
    fn a_manifest_without_an_engine_is_refused() {
        let loaded = parse(r#"{ "name": "one", "version": "1.0.0" }"#);
        assert!(loaded.manifest.is_none());
        assert!(
            loaded.errors.iter().any(|error| error.contains("engines.codeweaver")),
            "got {:?}",
            loaded.errors
        );
    }

    #[test]
    fn a_main_that_is_not_inside_the_folder_is_refused() {
        let loaded = parse(
            r#"{ "name": "one", "version": "1.0.0", "engines": { "codeweaver": ">=0.10.0" }, "main": "C:/somewhere/main.js" }"#,
        );
        assert!(loaded.manifest.is_none());
        assert!(loaded.errors.iter().any(|error| error.contains("相对路径")));
    }

    #[test]
    fn a_command_without_a_title_is_named_and_the_manifest_is_not_whole() {
        let loaded = parse(
            r#"{ "name": "one", "version": "1.0.0", "engines": { "codeweaver": ">=0.10.0" },
                 "contributes": { "commands": [{ "command": "one.go" }] } }"#,
        );
        assert!(loaded.manifest.is_none());
        assert!(loaded.errors.iter().any(|error| error.contains("command")));
    }

    #[test]
    fn the_same_command_twice_is_named() {
        let loaded = parse(
            r#"{ "name": "one", "version": "1.0.0", "engines": { "codeweaver": ">=0.10.0" },
                 "contributes": { "commands": [
                    { "command": "one.go", "title": "go" },
                    { "command": "one.go", "title": "go again" }
                 ] } }"#,
        );
        assert!(loaded.manifest.is_none(), "a manifest with a mistake is not used");
        assert!(loaded.errors.iter().any(|error| error.contains("两遍")));
    }

    #[test]
    fn an_extension_without_a_program_is_read() {
        // An extension that only says what it contributes is a manifest, not
        // a program: it is read and listed, and the editor says it cannot be
        // started yet.
        let loaded = parse(
            r#"{ "name": "one", "version": "1.0.0", "engines": { "codeweaver": ">=0.10.0" } }"#,
        );
        assert!(loaded.errors.is_empty(), "got {:?}", loaded.errors);
        assert!(loaded.manifest.expect("it is read").main.is_none());
    }

    #[test]
    fn a_file_that_is_not_json_says_so() {
        let loaded = parse("{ not json");
        assert!(loaded.manifest.is_none());
        assert!(loaded.errors[0].contains("读不出来"));
    }

    #[test]
    fn a_manifest_without_a_publisher_is_known_by_its_name() {
        let loaded = parse(
            r#"{ "name": "one", "version": "1.0.0", "engines": { "codeweaver": ">=0.10.0" } }"#,
        );
        assert_eq!(loaded.manifest.expect("it is read").id(), "one");
    }

    /// A manifest with one view in the side bar.
    fn a_manifest_with_a_view() -> &'static str {
        r#"{
            "name": "one", "version": "1.0.0", "engines": { "codeweaver": ">=0.10.0" },
            "contributes": {
                "views": { "sidebar": [ { "id": "one.panel", "name": "我的面板" } ] }
            }
        }"#
    }

    #[test]
    fn a_view_is_read_out_of_the_manifest() {
        let loaded = parse(a_manifest_with_a_view());
        assert!(loaded.errors.is_empty(), "got {:?}", loaded.errors);
        let manifest = loaded.manifest.expect("the manifest is whole");
        assert_eq!(manifest.views.len(), 1);
        assert_eq!(manifest.views[0].id, "one.panel");
        assert_eq!(manifest.views[0].name, "我的面板");
    }

    #[test]
    fn a_view_in_a_container_that_is_not_there_is_named() {
        let loaded = parse(
            r#"{ "name": "one", "version": "1.0.0", "engines": { "codeweaver": ">=0.10.0" },
                 "contributes": {
                    "views": { "nowhere": [ { "id": "one.panel", "name": "我的面板" } ] }
                 } }"#,
        );
        assert!(loaded.manifest.is_none());
        assert!(
            loaded.errors.iter().any(|error| error.contains("nowhere")),
            "got {:?}",
            loaded.errors
        );
    }

    #[test]
    fn a_view_without_a_name_is_named() {
        let loaded = parse(
            r#"{ "name": "one", "version": "1.0.0", "engines": { "codeweaver": ">=0.10.0" },
                 "contributes": {
                    "views": { "sidebar": [ { "id": "one.panel" } ] }
                 } }"#,
        );
        assert!(loaded.manifest.is_none());
        assert!(
            loaded.errors.iter().any(|error| error.contains("id 和 name")),
            "got {:?}",
            loaded.errors
        );
    }

    #[test]
    fn the_same_view_twice_is_named() {
        let loaded = parse(
            r#"{ "name": "one", "version": "1.0.0", "engines": { "codeweaver": ">=0.10.0" },
                 "contributes": {
                    "views": { "sidebar": [
                        { "id": "one.panel", "name": "一" },
                        { "id": "one.panel", "name": "二" }
                    ] }
                 } }"#,
        );
        assert!(loaded.manifest.is_none(), "a manifest with a mistake is not used");
        assert!(
            loaded.errors.iter().any(|error| error.contains("两遍")),
            "got {:?}",
            loaded.errors
        );
    }
}
