//! Where the extensions are, and which of them are on.
//!
//! An extension lives in a folder of its own, with an `extension.json` in it.
//! The folders the editor looks in are two: the folder of the user
//! (`%APPDATA%\CodeWeaver\extensions`) and the folder of the project
//! (`<root>\.codeweaver\extensions`). The project is looked at after the user,
//! so an extension that both of them have is known by its project copy.
//!
//! A folder that is not there is not a mistake: a person who never installed
//! an extension has no folder of extensions. A folder that has an
//! `extension.json` that cannot be read **is** a mistake, and it is said: an
//! extension that is silently missing is an extension the person cannot fix.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::manifest::{self, Manifest};

/// The name of the file that makes a folder an extension.
pub const FILE_NAME: &str = "extension.json";

/// One extension that was found on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    /// The folder the extension is in.
    pub folder: PathBuf,
    /// What it says about itself.
    pub manifest: Manifest,
    /// Whether the editor is to use it.
    pub enabled: bool,
}

/// What was found, and what was wrong.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Discovery {
    /// The extensions, in the order their folders were read.
    pub extensions: Vec<Installed>,
    /// What could not be read, one line per mistake.
    pub errors: Vec<String>,
}

/// The folder the extensions of the user live in.
pub fn user_folder() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(base.join("CodeWeaver").join("extensions"))
}

/// The folder the extensions of a project live in.
pub fn project_folder(root: &Path) -> PathBuf {
    root.join(".codeweaver").join("extensions")
}

/// Reads the extensions of the folders that are given.
///
/// A folder that is not there is skipped; a folder whose `extension.json` is
/// not there is skipped as well — a folder of an extension is known by its
/// manifest. A manifest that cannot be read is named, and the folder it is in
/// is left out.
pub fn discover(folders: &[PathBuf], disabled: &BTreeSet<String>) -> Discovery {
    let mut discovery = Discovery::default();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for folder in folders {
        let entries = match std::fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                discovery
                    .errors
                    .push(format!("{} 读不出来：{error}", folder.display()));
                continue;
            }
        };
        let mut children: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        children.sort();
        for child in children {
            let path = child.join(FILE_NAME);
            if !path.is_file() {
                // A folder without a manifest is not an extension; it is not
                // the editor's business to complain about it.
                continue;
            }
            let loaded = manifest::read(&path);
            let Some(manifest) = loaded.manifest else {
                discovery.errors.extend(loaded.errors);
                continue;
            };
            let id = manifest.id();
            if !seen.insert(id.clone()) {
                discovery.errors.push(format!(
                    "扩展 {id} 装了两份（{}），只用了先读到的那一份",
                    child.display()
                ));
                continue;
            }
            let enabled = !disabled.contains(&id);
            discovery.extensions.push(Installed {
                folder: child,
                manifest,
                enabled,
            });
        }
    }
    discovery
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::scratch_dir;

    fn an_extension(folder: &Path, name: &str, version: &str) {
        std::fs::create_dir_all(folder).expect("the folder is made");
        std::fs::write(
            folder.join(FILE_NAME),
            format!(
                r#"{{ "name": "{name}", "version": "{version}", "engines": {{ "codeweaver": ">=0.10.0" }} }}"#
            ),
        )
        .expect("the manifest is written");
    }

    #[test]
    fn the_extensions_of_a_folder_are_found() {
        let folder = scratch_dir("extensions-find");
        an_extension(&folder.join("one"), "one", "1.0.0");
        an_extension(&folder.join("two"), "two", "2.0.0");

        let discovery = discover(&[folder], &BTreeSet::new());
        assert!(discovery.errors.is_empty(), "got {:?}", discovery.errors);
        assert_eq!(discovery.extensions.len(), 2);
        assert_eq!(discovery.extensions[0].manifest.name, "one");
        assert!(discovery.extensions[0].enabled);
        assert!(discovery.extensions[0].folder.ends_with("one"));
    }

    #[test]
    fn an_extension_that_is_switched_off_is_known_to_be_off() {
        let folder = scratch_dir("extensions-off");
        an_extension(&folder.join("one"), "one", "1.0.0");
        let mut disabled = BTreeSet::new();
        disabled.insert("one".to_owned());

        let discovery = discover(&[folder], &disabled);
        assert_eq!(discovery.extensions.len(), 1);
        assert!(!discovery.extensions[0].enabled);
    }

    #[test]
    fn a_folder_without_a_manifest_is_not_an_extension() {
        let folder = scratch_dir("extensions-empty");
        std::fs::create_dir_all(folder.join("not-an-extension")).expect("the folder is made");

        let discovery = discover(&[folder], &BTreeSet::new());
        assert!(discovery.extensions.is_empty());
        assert!(discovery.errors.is_empty(), "got {:?}", discovery.errors);
    }

    #[test]
    fn a_manifest_that_cannot_be_read_is_named() {
        let folder = scratch_dir("extensions-broken");
        let child = folder.join("broken");
        std::fs::create_dir_all(&child).expect("the folder is made");
        std::fs::write(child.join(FILE_NAME), "{ not json").expect("the file is written");

        let discovery = discover(&[folder], &BTreeSet::new());
        assert!(discovery.extensions.is_empty());
        assert!(
            discovery
                .errors
                .iter()
                .any(|error| error.contains("读不出来")),
            "got {:?}",
            discovery.errors
        );
    }

    #[test]
    fn the_same_extension_in_two_folders_is_read_once() {
        let user = scratch_dir("extensions-duplicate-user");
        an_extension(&user.join("one"), "one", "1.0.0");
        let project = scratch_dir("extensions-duplicate-project");
        an_extension(&project.join("one"), "one", "1.2.0");

        let discovery = discover(&[user, project], &BTreeSet::new());
        assert_eq!(discovery.extensions.len(), 1);
        assert_eq!(
            discovery.extensions[0].manifest.version, "1.0.0",
            "the first folder wins"
        );
        assert!(
            discovery.errors.iter().any(|error| error.contains("两份")),
            "got {:?}",
            discovery.errors
        );
    }

    #[test]
    fn a_folder_that_is_not_there_is_skipped() {
        let folder = scratch_dir("extensions-missing").join("no-such-folder");
        let discovery = discover(&[folder], &BTreeSet::new());
        assert!(discovery.extensions.is_empty());
        assert!(discovery.errors.is_empty(), "got {:?}", discovery.errors);
    }

    #[test]
    fn the_project_folder_is_inside_the_project() {
        let root = Path::new("C:/work/project");
        assert_eq!(
            project_folder(root),
            PathBuf::from("C:/work/project/.codeweaver/extensions")
        );
    }
}
