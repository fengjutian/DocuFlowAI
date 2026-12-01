//! The shape of the window, remembered from one run to the next.
//!
//! The editor used to start empty every time: the files a person had open,
//! the columns they were in and the one they were reading were gone with the
//! window. This module is the file where that shape is kept:
//!
//! ```json
//! {
//!   "workspace": "C:\\work\\project.code-workspace",
//!   "files": [
//!     { "path": "C:\\work\\project\\src\\main.rs", "caret": 1834, "scroll": 42 },
//!     { "path": "C:\\work\\notes.md", "caret": 0, "scroll": 0 }
//!   ],
//!   "columns": [
//!     { "tabs": [0], "front": 0 },
//!     { "tabs": [1], "front": 0 }
//!   ],
//!   "active": 1
//! }
//! ```
//!
//! The files are the paths on disk, in the order of the tab strip; a column
//! names its tabs by their place in that list. What the person was reading is
//! the tab in front of the active column, and inside a file it is the caret
//! (in bytes) and the first line that was on screen.
//!
//! A file may be written as a bare path instead of an object: that is what
//! the first version of the file did, and a session written by it is still
//! read — only without the place inside the files.
//!
//! The module knows nothing about the window: it reads and writes a shape and
//! says what is wrong with it. Opening the files, and putting them in their
//! columns, is the window's job.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::panes::{Axis, Shape};

/// The name of the file the shape is remembered in.
pub const FILE_NAME: &str = "session.json";

/// One column of the window: the tabs it shows and the one in front.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Column {
    /// The tabs of the column, as places in `Session::files`.
    pub tabs: Vec<usize>,
    /// Which of them is in front, as a place in `tabs`.
    pub front: usize,
}

/// One file that was open, and the place in it the person was reading.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenFile {
    /// The path on disk.
    pub path: String,
    /// The caret, in bytes from the start of the file, when it was known.
    pub caret: Option<u64>,
    /// The first line that was on screen, counted from zero, when it was
    /// known.
    pub scroll: Option<u64>,
}

impl OpenFile {
    /// A file with no place remembered.
    pub fn new(path: impl Into<String>) -> Self {
        OpenFile {
            path: path.into(),
            caret: None,
            scroll: None,
        }
    }
}

impl From<&str> for OpenFile {
    fn from(path: &str) -> Self {
        OpenFile::new(path)
    }
}

impl From<String> for OpenFile {
    fn from(path: String) -> Self {
        OpenFile {
            path,
            caret: None,
            scroll: None,
        }
    }
}

/// The shape of the window: what was open, and how it was laid out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Session {
    /// The workspace file that was open, when one was.
    pub workspace: Option<String>,
    /// The files that were open, in the order of the tab strip.
    pub files: Vec<OpenFile>,
    /// The columns of the window, from left to right.
    pub columns: Vec<Column>,
    /// Which column had the keyboard.
    pub active: usize,
    /// How the columns were divided: which one was beside which, and which one
    /// was under which.
    ///
    /// It is `None` when the file says nothing about it — the first version
    /// of the file did not write it. Such a window is put back as a row of
    /// columns.
    pub shape: Option<Shape>,
}

impl Session {
    /// Whether there is nothing worth remembering.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.workspace.is_none()
    }
}

/// What the file says, and what was wrong with it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Loaded {
    /// The shape the file asks for.
    pub session: Session,
    /// What could not be read, one line per mistake.
    pub errors: Vec<String>,
}

/// The place the file of the user lives in.
///
/// It sits next to the settings of the user: Windows keeps both under
/// `%APPDATA%`, the other systems under the folder the environment names. A
/// machine that names none of them has no session, which is not an error.
pub fn user_path() -> Option<PathBuf> {
    if let Some(base) = std::env::var_os("APPDATA") {
        return Some(PathBuf::from(base).join("CodeWeaver").join(FILE_NAME));
    }
    if let Some(base) = std::env::var_os("XDG_CONFIG_HOME") {
        return Some(PathBuf::from(base).join("CodeWeaver").join(FILE_NAME));
    }
    std::env::var_os("HOME").map(|home| {
        PathBuf::from(home)
            .join(".config")
            .join("CodeWeaver")
            .join(FILE_NAME)
    })
}

/// Reads the shape from the text of a file.
///
/// A line that is wrong does not take the rest of the file with it: the parts
/// that can be read are read, and what was wrong is named one line at a time.
pub fn parse(text: &str) -> Loaded {
    let mut errors = Vec::new();
    let value: Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(error) => {
            return Loaded {
                session: Session::default(),
                errors: vec![format!("会话文件读不出来：{error}")],
            };
        }
    };
    let Some(object) = value.as_object() else {
        return Loaded {
            session: Session::default(),
            errors: vec!["会话文件要是一个对象：{ \"files\": [...], ... }".to_owned()],
        };
    };

    let workspace = match object.get("workspace") {
        None | Some(Value::Null) => None,
        Some(Value::String(path)) if !path.is_empty() => Some(path.clone()),
        Some(Value::String(_)) => None,
        Some(_) => {
            errors.push("workspace 不是一个路径字符串，没有用上".to_owned());
            None
        }
    };

    let mut files: Vec<OpenFile> = Vec::new();
    match object.get("files") {
        None => {}
        Some(Value::Array(items)) => {
            for (index, item) in items.iter().enumerate() {
                let number = index + 1;
                let (path, caret, scroll) = match item {
                    Value::String(path) => (Some(path.as_str()), None, None),
                    Value::Object(entry) => {
                        let path = entry.get("path").and_then(Value::as_str);
                        let caret = number_in(entry, "caret", number, &mut errors);
                        let scroll = number_in(entry, "scroll", number, &mut errors);
                        (path, caret, scroll)
                    }
                    _ => (None, None, None),
                };
                let Some(path) = path.filter(|path| !path.is_empty()) else {
                    errors.push(format!("第 {number} 个文件不是一个路径"));
                    continue;
                };
                if files.iter().any(|kept| kept.path == path) {
                    errors.push(format!("第 {number} 个文件 {path} 写了两次，只记一次"));
                    continue;
                }
                files.push(OpenFile {
                    path: path.to_owned(),
                    caret,
                    scroll,
                });
            }
        }
        Some(_) => errors.push("files 不是一个列表".to_owned()),
    }

    let mut columns: Vec<Column> = Vec::new();
    match object.get("columns") {
        None => {}
        Some(Value::Array(items)) => {
            for (number, item) in items.iter().enumerate() {
                let Some(entry) = item.as_object() else {
                    errors.push(format!("第 {} 栏不是一个对象", number + 1));
                    continue;
                };
                let mut tabs: Vec<usize> = Vec::new();
                match entry.get("tabs") {
                    Some(Value::Array(places)) => {
                        for (place, value) in places.iter().enumerate() {
                            let Some(index) = value.as_u64().map(|index| index as usize) else {
                                errors.push(format!(
                                    "第 {} 栏里的第 {} 个标签不是一个数字",
                                    number + 1,
                                    place + 1
                                ));
                                continue;
                            };
                            if index >= files.len() {
                                errors.push(format!(
                                    "第 {} 栏里的第 {} 个标签指到了一个不存在的文件",
                                    number + 1,
                                    place + 1
                                ));
                                continue;
                            }
                            if tabs.contains(&index)
                                || columns.iter().any(|column| column.tabs.contains(&index))
                            {
                                errors.push(format!(
                                    "第 {} 栏里的第 {} 个标签是重复的",
                                    number + 1,
                                    place + 1
                                ));
                                continue;
                            }
                            tabs.push(index);
                        }
                    }
                    _ => errors.push(format!("第 {} 栏没有 tabs 列表", number + 1)),
                }
                if tabs.is_empty() {
                    // A column that shows nothing is not a column.
                    continue;
                }
                let front = match entry.get("front") {
                    None => 0,
                    Some(value) => match value.as_u64() {
                        Some(front) if (front as usize) < tabs.len() => front as usize,
                        _ => {
                            errors.push(format!(
                                "第 {} 栏的 front 指到了一个不存在的标签，改成第一个",
                                number + 1
                            ));
                            0
                        }
                    },
                };
                columns.push(Column { tabs, front });
            }
        }
        Some(_) => errors.push("columns 不是一个列表".to_owned()),
    }

    // A file that is open is in some column: a file written without columns
    // is one column with everything in it, not a window with nothing on
    // screen.
    if columns.is_empty() && !files.is_empty() {
        columns.push(Column {
            tabs: (0..files.len()).collect(),
            front: 0,
        });
    }

    // The shape of the columns: which one is beside which, and which one is
    // under which. A file that says nothing about it is put back as a row of
    // columns — that is the shape every window can show.
    let shape = match object.get("shape") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let mut leaves = 0;
            match shape_of(value, &mut leaves, &mut errors) {
                Some(shape) if leaves == columns.len() => Some(shape),
                Some(_) => {
                    errors.push(format!(
                        "分栏的形状说 {leaves} 栏，文件里却是 {} 栏，按一排放",
                        columns.len()
                    ));
                    None
                }
                None => None,
            }
        }
    };

    let active = match object.get("active") {
        None => 0,
        Some(value) => match value.as_u64() {
            Some(index) => index as usize,
            None => {
                errors.push("active 不是一个数字，改成第一栏".to_owned());
                0
            }
        },
    };
    let active = if columns.is_empty() {
        0
    } else if active >= columns.len() {
        errors.push(format!(
            "active 指到了不存在的第 {} 栏，改成第一栏",
            active + 1
        ));
        0
    } else {
        active
    };

    Loaded {
        session: Session {
            workspace,
            files,
            columns,
            active,
            shape,
        },
        errors,
    }
}

/// Reads the shape of the columns, and counts the columns it says.
///
/// The count is counted while reading, because the shape is the only place
/// that says how many columns the window had: the columns themselves are
/// listed one under the other, and a shape that says another number does not
/// fit them.
fn shape_of(value: &Value, leaves: &mut usize, errors: &mut Vec<String>) -> Option<Shape> {
    let entry = value.as_object()?;
    match entry.get("kind").and_then(Value::as_str) {
        Some("leaf") => {
            *leaves += 1;
            Some(Shape::leaf())
        }
        Some("split") => {
            let axis = match entry.get("axis").and_then(Value::as_str) {
                Some("side") => Axis::Side,
                Some("stacked") => Axis::Stacked,
                _ => {
                    errors.push("分栏的形状里 axis 不是 side 也不是 stacked，没有用上".to_owned());
                    return None;
                }
            };
            let Some(first) = entry.get("first") else {
                errors.push("分栏的形状里少了一半，没有用上".to_owned());
                return None;
            };
            let Some(second) = entry.get("second") else {
                errors.push("分栏的形状里少了一半，没有用上".to_owned());
                return None;
            };
            let first = shape_of(first, leaves, errors)?;
            let second = shape_of(second, leaves, errors)?;
            Some(Shape::Split {
                axis,
                first: Box::new(first),
                second: Box::new(second),
            })
        }
        _ => {
            errors.push("分栏的形状说得不对，没有用上".to_owned());
            None
        }
    }
}

/// The shape of the columns, as the file writes it.
fn shape_to_json(shape: &Shape) -> Value {
    match shape {
        Shape::Leaf => json!({ "kind": "leaf" }),
        Shape::Split { axis, first, second } => json!({
            "kind": "split",
            "axis": match axis {
                Axis::Side => "side",
                Axis::Stacked => "stacked",
            },
            "first": shape_to_json(first),
            "second": shape_to_json(second),
        }),
    }
}

/// Reads one of the numbers of a file: its caret or its first line.
///
/// A number that is missing or null means "not known" — the first version of
/// the file did not write them. A value that is there and is not a number is
/// **named**, and the place is left as not known.
fn number_in(
    entry: &serde_json::Map<String, Value>,
    key: &str,
    number: usize,
    errors: &mut Vec<String>,
) -> Option<u64> {
    match entry.get(key) {
        None | Some(Value::Null) => None,
        Some(value) => match value.as_u64() {
            Some(value) => Some(value),
            None => {
                errors.push(format!(
                    "第 {number} 个文件的 {key} 不是一个数字，没有用上"
                ));
                None
            }
        },
    }
}

/// Reads the shape from a file.
///
/// A file that is not there is not a mistake: it is the first run, and the
/// editor starts the way it always did.
pub fn read(path: &Path) -> Loaded {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Loaded::default();
        }
        Err(error) => {
            return Loaded {
                session: Session::default(),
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

/// Writes the shape into a file.
pub fn write(path: &Path, session: &Session) -> Result<(), String> {
    let columns: Vec<Value> = session
        .columns
        .iter()
        .map(|column| {
            json!({
                "tabs": column.tabs,
                "front": column.front,
            })
        })
        .collect();
    let files: Vec<Value> = session
        .files
        .iter()
        .map(|file| {
            json!({
                "path": file.path,
                "caret": file.caret,
                "scroll": file.scroll,
            })
        })
        .collect();
    let value = json!({
        "workspace": session.workspace,
        "files": files,
        "columns": columns,
        "active": session.active,
        "shape": session.shape.as_ref().map(shape_to_json),
    });
    let mut text = serde_json::to_string_pretty(&value)
        .map_err(|error| format!("会话文件写不出来：{error}"))?;
    text.push('\n');
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)
            .map_err(|error| format!("{} 建不出来：{error}", folder.display()))?;
    }
    fs::write(path, text).map_err(|error| format!("{} 写不进去：{error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::scratch_dir;

    #[test]
    fn the_shape_of_the_window_is_read_from_the_file() {
        let loaded = parse(
            r#"{
                "workspace": "C:\\work\\project.code-workspace",
                "files": ["C:\\work\\a.rs", "C:\\work\\b.md"],
                "columns": [
                    { "tabs": [0], "front": 0 },
                    { "tabs": [1], "front": 0 }
                ],
                "active": 1
            }"#,
        );
        assert!(loaded.errors.is_empty(), "got {:?}", loaded.errors);
        assert_eq!(
            loaded.session.workspace.as_deref(),
            Some("C:\\work\\project.code-workspace")
        );
        assert_eq!(loaded.session.files.len(), 2);
        assert_eq!(loaded.session.columns.len(), 2);
        assert_eq!(loaded.session.columns[1].tabs, vec![1]);
        assert_eq!(loaded.session.active, 1);
    }

    #[test]
    fn a_file_that_is_open_without_columns_is_one_column() {
        let loaded = parse(r#"{ "files": ["a.rs", "b.md"] }"#);
        assert!(loaded.errors.is_empty(), "got {:?}", loaded.errors);
        assert_eq!(loaded.session.columns.len(), 1);
        assert_eq!(loaded.session.columns[0].tabs, vec![0, 1]);
        assert_eq!(loaded.session.columns[0].front, 0);
    }

    #[test]
    fn a_file_that_is_not_json_says_so() {
        let loaded = parse("this is not json");
        assert!(loaded.session.is_empty());
        assert!(loaded.errors[0].contains("读不出来"), "got {:?}", loaded.errors);
    }

    #[test]
    fn a_file_that_is_not_an_object_says_what_it_should_be() {
        let loaded = parse(r#"["a.rs"]"#);
        assert!(loaded.errors[0].contains("对象"), "got {:?}", loaded.errors);
    }

    #[test]
    fn files_that_are_not_a_list_are_named() {
        let loaded = parse(r#"{ "files": "a.rs" }"#);
        assert!(loaded.session.files.is_empty());
        assert!(
            loaded.errors[0].contains("files 不是一个列表"),
            "got {:?}",
            loaded.errors
        );
    }

    #[test]
    fn a_column_that_points_past_the_files_is_named() {
        let loaded = parse(
            r#"{ "files": ["a.rs"], "columns": [{ "tabs": [0, 3], "front": 0 }] }"#,
        );
        assert_eq!(loaded.session.columns[0].tabs, vec![0]);
        assert!(
            loaded.errors.iter().any(|error| error.contains("不存在的文件")),
            "got {:?}",
            loaded.errors
        );
    }

    #[test]
    fn a_front_that_points_past_its_column_is_made_the_first() {
        let loaded = parse(
            r#"{ "files": ["a.rs", "b.rs"], "columns": [{ "tabs": [0, 1], "front": 9 }] }"#,
        );
        assert_eq!(loaded.session.columns[0].front, 0);
        assert!(
            loaded.errors.iter().any(|error| error.contains("front")),
            "got {:?}",
            loaded.errors
        );
    }

    #[test]
    fn a_column_that_shows_nothing_is_not_a_column() {
        let loaded = parse(
            r#"{ "files": ["a.rs"], "columns": [{ "tabs": [], "front": 0 }, { "tabs": [0], "front": 0 }] }"#,
        );
        assert_eq!(loaded.session.columns.len(), 1);
        assert_eq!(loaded.session.columns[0].tabs, vec![0]);
    }

    #[test]
    fn the_active_column_stays_inside_the_columns_that_are_there() {
        let loaded = parse(
            r#"{ "files": ["a.rs"], "columns": [{ "tabs": [0] }], "active": 4 }"#,
        );
        assert_eq!(loaded.session.active, 0);
        assert!(
            loaded.errors.iter().any(|error| error.contains("active")),
            "got {:?}",
            loaded.errors
        );
    }

    #[test]
    fn a_file_that_is_written_twice_is_named() {
        let loaded = parse(r#"{ "files": ["a.rs", "a.rs"] }"#);
        assert_eq!(loaded.session.files.len(), 1);
        assert_eq!(loaded.session.files[0].path, "a.rs");
        assert!(
            loaded.errors.iter().any(|error| error.contains("两次")),
            "got {:?}",
            loaded.errors
        );
    }

    #[test]
    fn a_file_may_be_written_as_a_bare_path() {
        // The first version of the file wrote the paths as strings. A session
        // written by it is still read, without the place inside the files.
        let loaded = parse(r#"{ "files": ["a.rs"] }"#);
        assert!(loaded.errors.is_empty(), "got {:?}", loaded.errors);
        assert_eq!(loaded.session.files[0].path, "a.rs");
        assert_eq!(loaded.session.files[0].caret, None);
        assert_eq!(loaded.session.files[0].scroll, None);
    }

    #[test]
    fn the_place_inside_a_file_is_read_when_it_is_there() {
        let loaded = parse(
            r#"{ "files": [{ "path": "a.rs", "caret": 42, "scroll": 7 }] }"#,
        );
        assert!(loaded.errors.is_empty(), "got {:?}", loaded.errors);
        assert_eq!(loaded.session.files[0].caret, Some(42));
        assert_eq!(loaded.session.files[0].scroll, Some(7));
    }

    #[test]
    fn a_place_that_is_not_a_number_is_named_and_left_out() {
        let loaded = parse(
            r#"{ "files": [{ "path": "a.rs", "caret": "here" }] }"#,
        );
        assert_eq!(loaded.session.files[0].caret, None);
        assert_eq!(loaded.session.files[0].scroll, None);
        assert!(
            loaded.errors.iter().any(|error| error.contains("caret")),
            "got {:?}",
            loaded.errors
        );
    }

    #[test]
    fn a_session_that_was_written_can_be_read_again() {
        let folder = scratch_dir("session-roundtrip");
        let path = folder.join(FILE_NAME);
        let session = Session {
            workspace: Some("C:\\work\\project.code-workspace".to_owned()),
            files: vec![
                OpenFile {
                    path: "C:\\work\\a.rs".to_owned(),
                    caret: Some(1834),
                    scroll: Some(42),
                },
                OpenFile::new("C:\\work\\b.md"),
            ],
            columns: vec![
                Column {
                    tabs: vec![0],
                    front: 0,
                },
                Column {
                    tabs: vec![1],
                    front: 0,
                },
            ],
            active: 1,
            shape: None,
        };
        write(&path, &session).expect("the session is written");
        let loaded = read(&path);
        assert!(loaded.errors.is_empty(), "got {:?}", loaded.errors);
        assert_eq!(loaded.session, session);
    }

    #[test]
    fn a_file_that_is_not_there_reads_as_an_empty_session() {
        let path = scratch_dir("session-missing").join(FILE_NAME);
        let loaded = read(&path);
        assert!(loaded.session.is_empty());
        assert!(loaded.errors.is_empty(), "got {:?}", loaded.errors);
    }

    #[test]
    fn an_empty_session_is_known_to_be_empty() {
        assert!(Session::default().is_empty());
        let session = Session {
            files: vec![OpenFile::new("a.rs")],
            ..Session::default()
        };
        assert!(!session.is_empty());
    }

    #[test]
    fn the_shape_of_the_columns_is_read_from_the_file() {
        // Two columns side by side, the second one divided downwards: three
        // columns in all.
        let loaded = parse(
            r#"{
                "files": ["a.rs", "b.rs", "c.rs"],
                "columns": [
                    { "tabs": [0], "front": 0 },
                    { "tabs": [1], "front": 0 },
                    { "tabs": [2], "front": 0 }
                ],
                "active": 2,
                "shape": {
                    "kind": "split",
                    "axis": "side",
                    "first": {
                        "kind": "split",
                        "axis": "stacked",
                        "first": { "kind": "leaf" },
                        "second": { "kind": "leaf" }
                    },
                    "second": { "kind": "leaf" }
                }
            }"#,
        );
        assert!(loaded.errors.is_empty(), "got {:?}", loaded.errors);
        let shape = loaded.session.shape.as_ref().expect("the shape is read");
        assert_eq!(shape.leaves(), 3);
        assert!(shape.has_stacked(), "the window is divided downwards");
    }

    #[test]
    fn a_session_that_says_nothing_about_the_shape_is_read_as_a_row() {
        let loaded = parse(r#"{ "files": ["a.rs", "b.rs"], "columns": [{ "tabs": [0] }, { "tabs": [1] }] }"#);
        assert!(loaded.errors.is_empty(), "got {:?}", loaded.errors);
        assert!(loaded.session.shape.is_none(), "there is no shape to use");
    }

    #[test]
    fn a_shape_that_does_not_fit_the_columns_is_named() {
        // The shape says three columns, the file says two.
        let loaded = parse(
            r#"{
                "files": ["a.rs", "b.rs"],
                "columns": [{ "tabs": [0] }, { "tabs": [1] }],
                "shape": {
                    "kind": "split",
                    "axis": "side",
                    "first": {
                        "kind": "split",
                        "axis": "side",
                        "first": { "kind": "leaf" },
                        "second": { "kind": "leaf" }
                    },
                    "second": { "kind": "leaf" }
                }
            }"#,
        );
        assert!(loaded.session.shape.is_none(), "the shape is not used");
        assert!(
            loaded.errors.iter().any(|error| error.contains("栏")),
            "got {:?}",
            loaded.errors
        );
    }

    #[test]
    fn a_shape_that_is_said_wrong_is_named() {
        let loaded = parse(
            r#"{
                "files": ["a.rs"],
                "columns": [{ "tabs": [0] }],
                "shape": { "kind": "split", "axis": "side" }
            }"#,
        );
        assert!(loaded.session.shape.is_none(), "the shape is not used");
        assert!(
            loaded.errors.iter().any(|error| error.contains("一半")),
            "got {:?}",
            loaded.errors
        );
    }

    #[test]
    fn the_shape_of_the_columns_is_written_and_read_again() {
        let folder = scratch_dir("session-shape");
        let path = folder.join(FILE_NAME);
        let shape = Shape::of_leaves(2)
            .split_at(1, Axis::Stacked)
            .expect("the second column is divided downwards");
        let session = Session {
            workspace: None,
            files: vec![
                OpenFile::new("a.rs"),
                OpenFile::new("b.rs"),
                OpenFile::new("c.rs"),
            ],
            columns: vec![
                Column {
                    tabs: vec![0],
                    front: 0,
                },
                Column {
                    tabs: vec![1],
                    front: 0,
                },
                Column {
                    tabs: vec![2],
                    front: 0,
                },
            ],
            active: 1,
            shape: Some(shape),
        };
        write(&path, &session).expect("the session is written");
        let loaded = read(&path);
        assert!(loaded.errors.is_empty(), "got {:?}", loaded.errors);
        let shape = loaded.session.shape.as_ref().expect("the shape is read");
        assert_eq!(shape.leaves(), 3);
        assert!(shape.has_stacked(), "the window is divided downwards");
    }
}
