//! Which extensions are switched off, remembered in a file.
//!
//! The editor does not write into the folder of an extension to remember
//! that it is off: the folder belongs to the extension, and an extension that
//! is deleted and installed again is a new copy of it. The switch is kept
//! apart, in the folder of the user:
//!
//! ```json
//! { "disabled": ["codeweaver.rust-tools"] }
//! ```
//!
//! An extension that is not named in it is on.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

/// The name of the file the switches are kept in.
pub const FILE_NAME: &str = "extensions.json";

/// The extensions that are switched off.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Store {
    /// The ids of the extensions that are off.
    pub disabled: BTreeSet<String>,
}

impl Store {
    /// Switches an extension off, and says whether that changed anything.
    pub fn disable(&mut self, id: &str) -> bool {
        self.disabled.insert(id.to_owned())
    }

    /// Switches an extension on, and says whether that changed anything.
    pub fn enable(&mut self, id: &str) -> bool {
        self.disabled.remove(id)
    }

    /// Whether the extension is off.
    pub fn is_disabled(&self, id: &str) -> bool {
        self.disabled.contains(id)
    }
}

/// What the file says, and what was wrong with it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Loaded {
    /// The switches the file asks for.
    pub store: Store,
    /// What could not be read, one line per mistake.
    pub errors: Vec<String>,
}

/// The place the file of the user lives in.
pub fn user_path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(base.join("CodeWeaver").join(FILE_NAME))
}

/// Reads the switches from the text of a file.
pub fn parse(text: &str) -> Loaded {
    let value: Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(error) => {
            return Loaded {
                store: Store::default(),
                errors: vec![format!("扩展设置读不出来：{error}")],
            };
        }
    };
    let Some(object) = value.as_object() else {
        return Loaded {
            store: Store::default(),
            errors: vec!["扩展设置要是一个对象：{ \"disabled\": [...] }".to_owned()],
        };
    };
    let mut loaded = Loaded::default();
    match object.get("disabled") {
        None | Some(Value::Null) => {}
        Some(Value::Array(items)) => {
            for (index, item) in items.iter().enumerate() {
                match item.as_str() {
                    Some(id) if !id.trim().is_empty() => {
                        loaded.store.disabled.insert(id.to_owned());
                    }
                    _ => loaded
                        .errors
                        .push(format!("第 {} 个关掉的扩展不是一个名字", index + 1)),
                }
            }
        }
        Some(_) => loaded
            .errors
            .push("扩展设置的 disabled 不是一个列表".to_owned()),
    }
    loaded
}

/// Reads the switches from a file.
///
/// A file that is not there is not a mistake: every extension is on.
pub fn read(path: &Path) -> Loaded {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Loaded::default(),
        Err(error) => {
            return Loaded {
                store: Store::default(),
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

/// Writes the switches into a file.
pub fn write(path: &Path, store: &Store) -> Result<(), String> {
    let disabled: Vec<&String> = store.disabled.iter().collect();
    let text = serde_json::to_string_pretty(&json!({ "disabled": disabled }))
        .map_err(|error| format!("扩展设置写不出来：{error}"))?
        + "\n";
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)
            .map_err(|error| format!("{} 建不出来：{error}", folder.display()))?;
    }
    std::fs::write(path, text).map_err(|error| format!("{} 写不进去：{error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::scratch_dir;

    #[test]
    fn the_switch_that_is_written_is_read_again() {
        let folder = scratch_dir("extensions-store");
        let path = folder.join(FILE_NAME);
        let mut store = Store::default();
        store.disable("codeweaver.rust-tools");
        store.disable("one");

        write(&path, &store).expect("the file is written");
        let loaded = read(&path);
        assert!(loaded.errors.is_empty(), "got {:?}", loaded.errors);
        assert!(loaded.store.is_disabled("codeweaver.rust-tools"));
        assert!(loaded.store.is_disabled("one"));
        assert!(!loaded.store.is_disabled("two"));
    }

    #[test]
    fn a_file_that_is_not_there_means_everything_is_on() {
        let path = scratch_dir("extensions-store-missing").join(FILE_NAME);
        let loaded = read(&path);
        assert!(loaded.store.disabled.is_empty());
        assert!(loaded.errors.is_empty(), "got {:?}", loaded.errors);
    }

    #[test]
    fn an_entry_that_is_not_a_name_is_named() {
        let loaded = parse(r#"{ "disabled": ["one", 3] }"#);
        assert!(loaded.store.is_disabled("one"));
        assert!(
            loaded.errors.iter().any(|error| error.contains("第 2 个")),
            "got {:?}",
            loaded.errors
        );
    }

    #[test]
    fn a_file_that_is_not_json_says_so() {
        let loaded = parse("{ not json");
        assert!(loaded.errors[0].contains("读不出来"));
    }

    #[test]
    fn switching_off_and_on_says_whether_it_changed() {
        let mut store = Store::default();
        assert!(store.disable("one"));
        assert!(!store.disable("one"));
        assert!(store.enable("one"));
        assert!(!store.enable("one"));
        assert!(!store.is_disabled("one"));
    }
}
