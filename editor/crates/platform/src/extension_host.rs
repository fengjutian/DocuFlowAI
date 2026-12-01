//! The extensions of the editor: their commands, and the host that runs them.
//!
//! An extension is a program of its own. The editor does not run it: it
//! starts a **host** — a program of its own — and the host runs the
//! extensions. The conversation is JSON-RPC, one message per line, and it
//! lives in the crate `codeweaver-extension-host`; the session of that
//! conversation lives there too.
//!
//! What is left here is the part that is about the editor: **which command
//! belongs to which extension**, and **which of them can be run at all**.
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

use std::env;

use codeweaver_extension_host::protocol::ExtensionSpec;
use codeweaver_extensions::Installed;

pub use codeweaver_extension_host::{HostEvent, HostSession, LoadedExtension, Subject};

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

/// The extensions the host is told about.
///
/// An extension that is off is not told about, and neither is one without a
/// program: there is nothing for the host to load.
pub fn specs_of(extensions: &[Installed]) -> Vec<ExtensionSpec> {
    extensions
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
        .collect()
}

/// The extension a command belongs to, in the shape the host wants.
pub fn loaded_of(extensions: &[Installed], extension_id: &str) -> Option<LoadedExtension> {
    let installed = extensions
        .iter()
        .find(|one| one.manifest.id() == extension_id)?;
    let main = installed.manifest.main.clone()?;
    Some(LoadedExtension {
        id: installed.manifest.id(),
        folder: installed.folder.display().to_string(),
        main,
    })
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

#[cfg(test)]
mod tests {
    use super::*;
    use codeweaver_extensions::{Contribution, Manifest};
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
                commands: vec![Contribution {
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
        let commands = commands_of(&[
            an_extension("one", true, true),
            an_extension("two", true, true),
        ]);
        assert_eq!(commands.len(), 2);
        assert_eq!(commands[0].extension, "Extension one");
        assert_eq!(commands[1].extension, "Extension two");
    }

    #[test]
    fn an_extension_without_a_program_is_not_given_to_the_host() {
        let specs = specs_of(&[an_extension("one", false, true)]);
        assert!(specs.is_empty(), "got {specs:?}");
    }

    #[test]
    fn an_extension_that_is_switched_off_is_not_given_to_the_host() {
        let specs = specs_of(&[an_extension("one", true, false)]);
        assert!(specs.is_empty(), "got {specs:?}");
    }

    #[test]
    fn the_host_is_told_where_the_program_of_an_extension_is() {
        let specs = specs_of(&[an_extension("one", true, true)]);
        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].id, "codeweaver.one");
        assert_eq!(specs[0].folder, "C:/ext/one");
        assert_eq!(specs[0].main, "./main.js");
        assert_eq!(specs[0].activation, ["onCommand:one.go"]);
    }

    #[test]
    fn the_extension_a_command_belongs_to_is_named_with_its_folder() {
        let extensions = [an_extension("one", true, true)];
        let loaded = loaded_of(&extensions, "codeweaver.one").expect("the extension is there");
        assert_eq!(loaded.id, "codeweaver.one");
        assert_eq!(loaded.folder, "C:/ext/one");
        assert_eq!(loaded.main, "./main.js");
    }

    #[test]
    fn an_extension_without_a_program_has_nothing_to_load() {
        let extensions = [an_extension("one", false, true)];
        assert!(loaded_of(&extensions, "codeweaver.one").is_none());
    }

    #[test]
    fn an_extension_that_is_not_there_has_nothing_to_load() {
        assert!(loaded_of(&[], "codeweaver.one").is_none());
    }
}
