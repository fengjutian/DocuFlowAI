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

use std::collections::BTreeSet;
use std::env;
use std::path::{Path, PathBuf};

use codeweaver_editor_core::Editor;
use codeweaver_extension_host::protocol::ExtensionSpec;
use codeweaver_extensions::Installed;
use codeweaver_text::{Buffer, TextOffset};
use serde_json::Value;

use crate::extension_box::ExtensionItem;

pub use codeweaver_extension_host::{HostEvent, HostSession, LoadedExtension, Subject};

/// The methods that make the editor **do** something, rather than answer.
///
/// The ones that only ask are answered by [`answer_of`]; the ones that
/// change something are done by the window, because they touch the text of
/// the file that is open or the files on the disk.
pub fn is_a_change(method: &str) -> bool {
    matches!(
        method,
        "editor/replaceSelection"
            | "editor/setSelection"
            | "workspace/writeFile"
            | "workspace/editFile"
            | "view/setItems"
    )
}

/// One change of the text of a file, as an extension says it.
///
/// The places are counted the way the editor counts them: **the line and the
/// column both start at one**, and the column counts **characters**, not
/// bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextEdit {
    /// The line the change starts at, counted from one.
    pub start_line: usize,
    /// The column the change starts at, counted from one.
    pub start_column: usize,
    /// The line the change ends at, counted from one.
    pub end_line: usize,
    /// The column the change ends at, counted from one.
    pub end_column: usize,
    /// The text that goes there.
    pub text: String,
}

/// Reads the changes of a file out of what the host asked for.
///
/// A host that asks for something that is not a change is **refused with the
/// reason**: a host that waits for ever is a host the person has to restart.
pub fn edits_from(params: &Value) -> Result<Vec<TextEdit>, String> {
    let Some(items) = params.get("edits").and_then(Value::as_array) else {
        return Err("要改一个文件，得说清改哪儿：edits 不是一个列表".to_owned());
    };
    let mut edits = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let number = index + 1;
        let line = |key: &str| -> Result<usize, String> {
            item.get(key)
                .and_then(Value::as_u64)
                .map(|value| value as usize)
                .ok_or_else(|| format!("第 {number} 处改动没有 {key}"))
        };
        let text = item
            .get("text")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("第 {number} 处改动没有 text"));
        let start_line = line("startLine")?;
        let start_column = line("startColumn")?;
        let end_line = line("endLine")?;
        let end_column = line("endColumn")?;
        edits.push(TextEdit {
            start_line,
            start_column,
            end_line,
            end_column,
            text: text?.to_owned(),
        });
    }
    Ok(edits)
}

/// The changes as ranges of the text of the file.
///
/// The places are turned into offsets **against the text as it is now**: a
/// change that points outside the file is **refused with the reason**, the
/// same way `offset_of` refuses a line that is not there.
pub fn edits_of(
    buffer: &Buffer,
    edits: &[TextEdit],
) -> Result<Vec<(std::ops::Range<TextOffset>, String)>, String> {
    let mut changes = Vec::with_capacity(edits.len());
    for (index, edit) in edits.iter().enumerate() {
        let number = index + 1;
        let start = offset_of(buffer, edit.start_line, edit.start_column)
            .map_err(|reason| format!("第 {number} 处改动的起点：{reason}"))?;
        let end = offset_of(buffer, edit.end_line, edit.end_column)
            .map_err(|reason| format!("第 {number} 处改动的终点：{reason}"))?;
        if end < start {
            return Err(format!("第 {number} 处改动的终点在起点之前"));
        }
        changes.push((start..end, edit.text.clone()));
    }
    Ok(changes)
}

/// The place of a caret, in the way a person says it: the line and the
/// column, both counted from one.
///
/// The column counts **characters**, not bytes: a line of Chinese has one
/// column per character, and the person who reads it does not know about
/// bytes.
pub fn offset_of(buffer: &Buffer, line: usize, column: usize) -> Result<TextOffset, String> {
    let lines = buffer.line_count();
    if line == 0 {
        return Err("行号从 1 起算".to_owned());
    }
    if line > lines {
        return Err(format!("这个文件只有 {lines} 行，没有第 {line} 行"));
    }
    let range = buffer.line_range(line - 1);
    let text = buffer.line_text(line - 1);
    let characters = text.chars().count();
    if column == 0 {
        return Err("列号从 1 起算".to_owned());
    }
    if column > characters + 1 {
        return Err(format!(
            "第 {line} 行只有 {characters} 个字，没有第 {column} 列"
        ));
    }
    // The column is a place between the characters: the first column is
    // before the first character, the last one is after the last.
    let bytes: usize = text
        .chars()
        .take(column - 1)
        .map(char::len_utf8)
        .sum();
    Ok(TextOffset(range.start.0 + bytes))
}

/// Replaces the selection of the file that is open with `text`.
///
/// The change is **one transaction**: the user undoes the whole thing with
/// one undo. There is no selection? Then the text goes in at the caret.
pub fn replace_selection(editor: &mut Editor, text: &str) -> Result<(), String> {
    editor
        .insert(text)
        .map_err(|error| format!("文本写不进去：{error}"))
}

/// Moves the caret to the line and the column.
pub fn set_selection(editor: &mut Editor, line: usize, column: usize) -> Result<(), String> {
    let offset = offset_of(editor.buffer(), line, column)?;
    editor.select_range(offset, offset);
    Ok(())
}

/// What the editor can answer when the host asks.
///
/// The host asks the editor for the things the editor knows and the host
/// cannot: the roots of the workspace, the text of a file, the file that is
/// open now. This is what the editor has to answer with, and nothing else.
pub struct Answers<'a> {
    /// The roots of the workspace.
    pub roots: &'a [PathBuf],
    /// Reads a file: its text, or why it cannot be read.
    pub read: &'a dyn Fn(&Path) -> Result<String, String>,
    /// The file that is open now, with its text, when there is one.
    pub active: Option<(&'a Path, &'a str)>,
}

/// The answer of the editor to a question of the host.
///
/// A question that cannot be answered is **refused with the reason**: a host
/// that waits for ever is a host the person has to restart. A file that
/// cannot be read is **not** an empty file — the extension has to be able to
/// tell the two apart.
pub fn answer_of(answers: &Answers<'_>, method: &str, params: &Value) -> Result<Value, String> {
    match method {
        "workspace/workspaceFolders" => {
            let folders: Vec<String> = answers
                .roots
                .iter()
                .map(|root| root.display().to_string())
                .collect();
            Ok(serde_json::json!({ "folders": folders }))
        }
        "workspace/readFile" => {
            let path = params
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let text = (answers.read)(Path::new(path))?;
            Ok(serde_json::json!({ "path": path, "text": text }))
        }
        "editor/activeFile" => match answers.active {
            Some((path, text)) => Ok(serde_json::json!({
                "path": path.display().to_string(),
                "text": text,
            })),
            None => Ok(Value::Null),
        },
        other => Err(format!("编辑器没有这个方法：{other}")),
    }
}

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

/// One view an extension adds to the side bar.
///
/// A view is a piece of the side bar that belongs to the extension: the
/// extension puts its own rows in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionView {
    /// The id of the view: `publisher.name.something`.
    pub id: String,
    /// The name the person reads above it.
    pub name: String,
    /// The id of the extension it belongs to.
    pub extension_id: String,
    /// The name of the extension it belongs to.
    pub extension: String,
}

/// The views the extensions add, and what was refused.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Views {
    /// The views, in the order they are shown.
    pub views: Vec<ExtensionView>,
    /// What was refused, one line per mistake.
    pub refusals: Vec<String>,
}

/// The views the extensions that are switched on add to the side bar.
///
/// Three rules, and every one of them is said out loud:
///
/// * **An extension that is off has no view.** It is not in the list, so the
///   side bar does not show it.
/// * **An extension without a program has no view.** Nothing could put rows
///   in it, and a view that is always empty is worse than no view at all.
/// * **A view id belongs to one extension.** The one that comes first wins,
///   and the other one is told why it did not get one.
pub fn views_of(extensions: &[Installed]) -> Views {
    let mut views = Views::default();
    let mut taken: BTreeSet<String> = BTreeSet::new();
    for installed in extensions.iter().filter(|one| one.enabled) {
        let extension_id = installed.manifest.id();
        let extension = installed.manifest.display_name.clone();
        if installed.manifest.main.is_none() {
            for view in &installed.manifest.views {
                views.refusals.push(format!(
                    "扩展 {extension} 的视图 {} 没有程序，放不出东西来",
                    view.id
                ));
            }
            continue;
        }
        for view in &installed.manifest.views {
            if !taken.insert(view.id.clone()) {
                views.refusals.push(format!(
                    "扩展 {extension} 的视图 {} 跟别人的重了，没装上",
                    view.id
                ));
                continue;
            }
            views.views.push(ExtensionView {
                id: view.id.clone(),
                name: view.name.clone(),
                extension_id: extension_id.clone(),
                extension: extension.clone(),
            });
        }
    }
    views
}

/// One button an extension puts in the title bar of a view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuButton {
    /// The id of the view whose title bar the button is in.
    pub view: String,
    /// The text of the button: the title of the command it runs.
    pub title: String,
    /// The command the button runs.
    pub command: String,
    /// The id of the extension it belongs to.
    pub extension_id: String,
}

/// The buttons the extensions add, and what was refused.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MenuButtons {
    /// The buttons, in the order they are shown.
    pub buttons: Vec<MenuButton>,
    /// What was refused, one line per mistake.
    pub refusals: Vec<String>,
}

/// The buttons the extensions put in the title bars of their views.
///
/// Three rules, and every one of them is said out loud:
///
/// * **An extension that is off has no buttons.** It is not in the list, so
///   its buttons are not in the title bar.
/// * **A command that is not the extension's own is refused.** A button that
///   runs somebody else's command is a button the person cannot account for.
/// * **A view that is not the extension's own is refused.** An extension does
///   not put buttons on somebody else's view.
pub fn menu_buttons_of(extensions: &[Installed]) -> MenuButtons {
    let mut buttons = MenuButtons::default();
    for installed in extensions.iter().filter(|one| one.enabled) {
        let extension_id = installed.manifest.id();
        let extension = installed.manifest.display_name.clone();
        for entry in &installed.manifest.menus {
            let Some(command) = installed
                .manifest
                .commands
                .iter()
                .find(|command| command.command == entry.command)
            else {
                buttons.refusals.push(format!(
                    "扩展 {extension} 的菜单项要跑命令 {}，那不是它的命令",
                    entry.command
                ));
                continue;
            };
            if !installed
                .manifest
                .views
                .iter()
                .any(|view| view.id == entry.view)
            {
                buttons.refusals.push(format!(
                    "扩展 {extension} 的菜单项要挂在视图 {} 上，那不是它的视图",
                    entry.view
                ));
                continue;
            }
            buttons.buttons.push(MenuButton {
                view: entry.view.clone(),
                title: command.title.clone(),
                command: entry.command.clone(),
                extension_id: extension_id.clone(),
            });
        }
    }
    buttons
}

/// One row of a view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewItem {
    /// What the row says.
    pub title: String,
    /// What is written on the right of it.
    pub detail: String,
    /// The command that runs when the row is clicked.
    pub command: Option<String>,
}

/// Reads the view the host wants to fill out of what it asked for.
pub fn view_id_from(params: &Value) -> Result<String, String> {
    let view = params
        .get("view")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|view| !view.is_empty())
        .ok_or_else(|| "要往视图里放东西，得说清是哪个视图：view 不是它的 id".to_owned())?;
    Ok(view.to_owned())
}

/// Reads the rows of a view out of what the host asked for.
///
/// A host that asks for something that is not a row is **refused with the
/// reason**: a host that waits for ever is a host the person has to restart.
pub fn view_items_from(params: &Value) -> Result<Vec<ViewItem>, String> {
    let Some(items) = params.get("items").and_then(Value::as_array) else {
        return Err("要往视图里放东西，得说清放什么：items 不是一个列表".to_owned());
    };
    let mut rows = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let number = index + 1;
        let Some(entry) = item.as_object() else {
            return Err(format!("第 {number} 行不是一个东西"));
        };
        let Some(title) = entry
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|title| !title.is_empty())
        else {
            return Err(format!("第 {number} 行没有 title"));
        };
        let detail = entry
            .get("detail")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let command = entry
            .get("command")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|command| !command.is_empty())
            .map(str::to_owned);
        rows.push(ViewItem {
            title: title.to_owned(),
            detail,
            command,
        });
    }
    Ok(rows)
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

/// Installs the extension in `source` into the extensions folder.
///
/// The extensions that are installed already are known: an extension whose
/// **id** is the same is not installed a second time — the id is what an
/// extension is, and the folder it lives in may be written in any way.
pub fn install_into(
    source: &Path,
    folder: &Path,
    known: &[Installed],
) -> Result<Installed, String> {
    codeweaver_extensions::install(source, folder, known)
}

/// Takes an extension away.
///
/// Only an extension that is in the extensions folder of the user may go: an
/// extension of the project is the person's own source, and deleting it would
/// be a surprise.
pub fn remove_from(installed: &Installed, user_folder: &Path) -> Result<(), String> {
    codeweaver_extensions::uninstall(installed, user_folder)
}

/// The extensions that are installed, as the box that asks which one goes
/// shows them.
///
/// Whether one of them may be taken away is decided **here**: only an
/// extension that is in the extensions folder of the user may go. The one of
/// the project is the person's own source — it stays, and the box says so.
pub fn removable_of(extensions: &[Installed], user_folder: Option<&Path>) -> Vec<ExtensionItem> {
    extensions
        .iter()
        .map(|installed| ExtensionItem {
            id: installed.manifest.id(),
            name: installed.manifest.display_name.clone(),
            version: installed.manifest.version.clone(),
            folder: installed.folder.clone(),
            removable: user_folder
                .is_some_and(|folder| codeweaver_extensions::is_in(&installed.folder, folder)),
        })
        .collect()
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
    use codeweaver_extensions::{Contribution, Manifest, MenuContribution, ViewContribution};
    use std::path::PathBuf;

    /// An extension as the discovery found it.
    fn an_extension(name: &str, with_main: bool, enabled: bool) -> Installed {
        an_extension_with_views(name, with_main, enabled, Vec::new())
    }

    /// An extension that adds views to the side bar.
    fn an_extension_with_views(
        name: &str,
        with_main: bool,
        enabled: bool,
        views: Vec<(&str, &str)>,
    ) -> Installed {
        an_extension_with_menus(name, with_main, enabled, views, Vec::new())
    }

    /// An extension that adds views and menu entries to the editor.
    fn an_extension_with_menus(
        name: &str,
        with_main: bool,
        enabled: bool,
        views: Vec<(&str, &str)>,
        menus: Vec<(&str, &str)>,
    ) -> Installed {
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
                views: views
                    .into_iter()
                    .map(|(id, name)| ViewContribution {
                        id: id.to_owned(),
                        name: name.to_owned(),
                    })
                    .collect(),
                menus: menus
                    .into_iter()
                    .map(|(command, view)| MenuContribution {
                        command: command.to_owned(),
                        view: view.to_owned(),
                    })
                    .collect(),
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

    /// The answers the editor has when the host asks.
    fn answers<'a>(
        roots: &'a [PathBuf],
        read: &'a dyn Fn(&Path) -> Result<String, String>,
        active: Option<(&'a Path, &'a str)>,
    ) -> Answers<'a> {
        Answers {
            roots,
            read,
            active,
        }
    }

    /// A file that is there, and a reader that knows it.
    fn a_reader() -> impl Fn(&Path) -> Result<String, String> {
        |path: &Path| {
            if path.ends_with("notes.txt") {
                Ok("the notes of the check\n".to_owned())
            } else {
                Err(format!("读不了 {}：没有这个文件", path.display()))
            }
        }
    }

    #[test]
    fn the_roots_of_the_workspace_are_named_to_the_host() {
        let roots = vec![PathBuf::from("C:/work/one"), PathBuf::from("C:/work/two")];
        let read = a_reader();
        let answer = answer_of(
            &answers(&roots, &read, None),
            "workspace/workspaceFolders",
            &serde_json::json!({}),
        )
        .expect("the editor knows the roots");
        let folders = answer["folders"].as_array().expect("the folders are there");
        assert_eq!(folders.len(), 2);
        assert_eq!(folders[0], "C:/work/one");
        assert_eq!(folders[1], "C:/work/two");
    }

    #[test]
    fn a_file_of_the_workspace_is_read_for_the_host() {
        let roots: Vec<PathBuf> = Vec::new();
        let read = a_reader();
        let answer = answer_of(
            &answers(&roots, &read, None),
            "workspace/readFile",
            &serde_json::json!({ "path": "C:/work/notes.txt" }),
        )
        .expect("the file is read");
        assert_eq!(answer["path"], "C:/work/notes.txt");
        assert_eq!(answer["text"], "the notes of the check\n");
    }

    #[test]
    fn a_file_that_cannot_be_read_is_refused_and_not_made_empty() {
        let roots: Vec<PathBuf> = Vec::new();
        let read = a_reader();
        let said = answer_of(
            &answers(&roots, &read, None),
            "workspace/readFile",
            &serde_json::json!({ "path": "C:/work/nowhere.txt" }),
        )
        .expect_err("the file cannot be read");
        assert!(said.contains("读不了"), "got {said}");
    }

    #[test]
    fn the_file_that_is_open_now_is_named_to_the_host() {
        let roots: Vec<PathBuf> = Vec::new();
        let read = a_reader();
        let path = Path::new("C:/work/notes.txt");
        let answer = answer_of(
            &answers(&roots, &read, Some((path, "what is on the screen"))),
            "editor/activeFile",
            &serde_json::json!({}),
        )
        .expect("the editor knows the file");
        assert_eq!(answer["path"], "C:/work/notes.txt");
        assert_eq!(answer["text"], "what is on the screen");
    }

    #[test]
    fn no_file_is_open_and_the_host_is_told_so() {
        let roots: Vec<PathBuf> = Vec::new();
        let read = a_reader();
        let answer = answer_of(
            &answers(&roots, &read, None),
            "editor/activeFile",
            &serde_json::json!({}),
        )
        .expect("the editor answers");
        assert!(
            answer.is_null(),
            "there is no file: it is null, not an empty text: {answer}"
        );
    }

    #[test]
    fn a_method_the_editor_does_not_have_is_refused() {
        let roots: Vec<PathBuf> = Vec::new();
        let read = a_reader();
        let said = answer_of(
            &answers(&roots, &read, None),
            "workspace/writeFile",
            &serde_json::json!({}),
        )
        .expect_err("the editor has no such method");
        assert!(said.contains("没有这个方法"), "got {said}");
    }

    /// An editor with a text in it.
    fn an_editor(text: &str) -> Editor {
        Editor::new(text)
    }

    #[test]
    fn the_methods_that_change_something_are_told_apart_from_the_ones_that_ask() {
        assert!(is_a_change("editor/replaceSelection"));
        assert!(is_a_change("editor/setSelection"));
        assert!(is_a_change("workspace/writeFile"));
        assert!(is_a_change("workspace/editFile"));
        assert!(is_a_change("view/setItems"));
        assert!(!is_a_change("workspace/readFile"));
        assert!(!is_a_change("editor/activeFile"));
        assert!(!is_a_change("workspace/workspaceFolders"));
    }

    #[test]
    fn a_line_and_a_column_are_a_place_in_the_text() {
        let editor = an_editor("first\nsecond\nthird\n");
        let offset = offset_of(editor.buffer(), 2, 1).expect("the place is there");
        assert_eq!(offset.0, 6, "the start of the second line");
        let offset = offset_of(editor.buffer(), 2, 4).expect("the place is there");
        assert_eq!(offset.0, 9, "after 'sec'");
    }

    #[test]
    fn a_column_counts_characters_and_not_bytes() {
        // A line of Chinese: every character is three bytes, and the column
        // is the character, not the byte.
        let editor = an_editor("中文中文\n");
        let offset = offset_of(editor.buffer(), 1, 3).expect("the place is there");
        assert_eq!(offset.0, 6, "the third character is at six bytes");
    }

    #[test]
    fn the_last_column_of_a_line_is_after_its_last_character() {
        let editor = an_editor("abc\n");
        let offset = offset_of(editor.buffer(), 1, 4).expect("the place is there");
        assert_eq!(offset.0, 3, "after the last character");
    }

    #[test]
    fn a_line_that_is_not_there_is_named() {
        // A file that ends with a newline has an empty last line, and the
        // editor counts it: the line numbers on the left do the same.
        let editor = an_editor("one\ntwo\n");
        let said = offset_of(editor.buffer(), 9, 1).expect_err("there is no ninth line");
        assert!(said.contains("第 9 行"), "got {said}");
        assert!(said.contains("3 行"), "got {said}");
    }

    #[test]
    fn a_column_that_is_not_there_is_named() {
        let editor = an_editor("abc\n");
        let said = offset_of(editor.buffer(), 1, 9).expect_err("there is no ninth column");
        assert!(said.contains("第 9 列"), "got {said}");
    }

    #[test]
    fn a_line_or_a_column_of_zero_is_refused() {
        let editor = an_editor("abc\n");
        assert!(offset_of(editor.buffer(), 0, 1).is_err(), "the lines start at one");
        assert!(offset_of(editor.buffer(), 1, 0).is_err(), "the columns start at one");
    }

    #[test]
    fn the_selection_is_replaced_and_one_undo_takes_it_back() {
        let mut editor = an_editor("hello world\n");
        editor.select_range(TextOffset(0), TextOffset(5));
        replace_selection(&mut editor, "goodbye").expect("the text is replaced");
        assert_eq!(editor.text(), "goodbye world\n");

        // One undo takes the whole change back: it is one transaction.
        editor.undo().expect("the undo works");
        assert_eq!(editor.text(), "hello world\n");
    }

    #[test]
    fn the_text_goes_in_at_the_caret_when_there_is_no_selection() {
        let mut editor = an_editor("hello\n");
        editor.select_range(TextOffset(5), TextOffset(5));
        replace_selection(&mut editor, " world").expect("the text is put in");
        assert_eq!(editor.text(), "hello world\n");
    }

    #[test]
    fn the_caret_is_moved_to_the_line_and_the_column() {
        let mut editor = an_editor("first\nsecond\nthird\n");
        set_selection(&mut editor, 3, 2).expect("the caret moves");
        // The third line starts at thirteen: "first\n" is six bytes and
        // "second\n" is seven.
        assert_eq!(editor.caret().0, 14, "the second character of the third line");
    }

    #[test]
    fn the_caret_is_not_moved_when_the_place_is_not_there() {
        let mut editor = an_editor("first\nsecond\n");
        assert!(set_selection(&mut editor, 9, 1).is_err(), "there is no ninth line");
        assert_eq!(editor.caret().0, 0, "the caret stayed where it was");
    }

    /// A change of the text of a file, as an extension says it.
    fn a_change(start_line: usize, start_column: usize, end_line: usize, end_column: usize) -> TextEdit {
        TextEdit {
            start_line,
            start_column,
            end_line,
            end_column,
            text: "goodbye".to_owned(),
        }
    }

    #[test]
    fn the_changes_are_read_out_of_what_the_host_asked() {
        let edits = edits_from(&serde_json::json!({
            "edits": [
                { "startLine": 1, "startColumn": 1, "endLine": 1, "endColumn": 6, "text": "goodbye" }
            ]
        }))
        .expect("the change is read");
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].start_line, 1);
        assert_eq!(edits[0].start_column, 1);
        assert_eq!(edits[0].end_line, 1);
        assert_eq!(edits[0].end_column, 6);
        assert_eq!(edits[0].text, "goodbye");
    }

    #[test]
    fn something_that_is_not_a_change_is_refused_with_the_reason() {
        let said = edits_from(&serde_json::json!({ "edits": "no" }))
            .expect_err("it is not a list of changes");
        assert!(said.contains("edits"), "got {said}");

        let said = edits_from(&serde_json::json!({ "edits": [ { "startLine": 1 } ] }))
            .expect_err("the change does not say where it starts");
        assert!(said.contains("第 1 处"), "got {said}");
        assert!(said.contains("startColumn"), "got {said}");
    }

    #[test]
    fn a_place_is_turned_into_a_range_of_the_text() {
        let editor = an_editor("hello world\n");
        let changes = edits_of(editor.buffer(), &[a_change(1, 1, 1, 6)])
            .expect("the change fits in the file");
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].0, TextOffset(0)..TextOffset(5));
        assert_eq!(changes[0].1, "goodbye");
    }

    #[test]
    fn the_column_of_a_place_counts_characters_and_not_bytes() {
        let editor = an_editor("中文中文\n");
        let changes = edits_of(editor.buffer(), &[a_change(1, 3, 1, 4)])
            .expect("the change fits in the file");
        // The third character is at six bytes: every character of a Chinese
        // line is three bytes.
        assert_eq!(changes[0].0, TextOffset(6)..TextOffset(9));
    }

    #[test]
    fn a_place_that_is_outside_the_file_is_named() {
        let editor = an_editor("hello\n");
        let said = edits_of(editor.buffer(), &[a_change(9, 1, 9, 2)])
            .expect_err("there is no ninth line");
        assert!(said.contains("第 9 行"), "got {said}");
        assert!(said.contains("第 1 处"), "got {said}");
    }

    #[test]
    fn a_place_of_zero_is_refused() {
        let editor = an_editor("hello\n");
        let said = edits_of(editor.buffer(), &[a_change(0, 1, 0, 2)])
            .expect_err("the lines start at one");
        assert!(said.contains("从 1 起算"), "got {said}");
    }

    #[test]
    fn a_change_that_ends_before_it_starts_is_refused() {
        let editor = an_editor("hello\n");
        let said = edits_of(editor.buffer(), &[a_change(1, 4, 1, 2)])
            .expect_err("the end is before the start");
        assert!(said.contains("终点在起点之前"), "got {said}");
    }

    #[test]
    fn the_view_of_an_extension_is_a_section_of_the_side_bar() {
        let views = views_of(&[an_extension_with_views(
            "one",
            true,
            true,
            vec![("one.panel", "我的面板")],
        )]);
        assert_eq!(views.views.len(), 1);
        assert_eq!(views.views[0].id, "one.panel");
        assert_eq!(views.views[0].name, "我的面板");
        assert_eq!(views.views[0].extension_id, "codeweaver.one");
        assert_eq!(views.views[0].extension, "Extension one");
        assert!(views.refusals.is_empty(), "got {:?}", views.refusals);
    }

    #[test]
    fn an_extension_that_is_switched_off_has_no_view() {
        let views = views_of(&[an_extension_with_views(
            "one",
            true,
            false,
            vec![("one.panel", "我的面板")],
        )]);
        assert!(views.views.is_empty());
    }

    #[test]
    fn an_extension_without_a_program_has_no_view_and_says_so() {
        let views = views_of(&[an_extension_with_views(
            "one",
            false,
            true,
            vec![("one.panel", "我的面板")],
        )]);
        assert!(views.views.is_empty());
        assert!(
            views.refusals.iter().any(|refusal| refusal.contains("one.panel")),
            "got {:?}",
            views.refusals
        );
    }

    #[test]
    fn the_first_view_with_an_id_wins_and_the_other_one_is_told() {
        let views = views_of(&[
            an_extension_with_views("one", true, true, vec![("same.panel", "第一个")]),
            an_extension_with_views("two", true, true, vec![("same.panel", "第二个")]),
        ]);
        assert_eq!(views.views.len(), 1);
        assert_eq!(views.views[0].name, "第一个");
        assert!(
            views.refusals.iter().any(|refusal| refusal.contains("same.panel")),
            "got {:?}",
            views.refusals
        );
    }

    #[test]
    fn the_rows_of_a_view_are_read_out_of_what_the_host_asked() {
        let params = serde_json::json!({
            "view": "one.panel",
            "items": [
                { "title": "第一条", "detail": "说明", "command": "one.go" },
                { "title": "第二条" }
            ]
        });
        assert_eq!(
            view_id_from(&params).expect("the view is named"),
            "one.panel"
        );
        let rows = view_items_from(&params).expect("the rows are read");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title, "第一条");
        assert_eq!(rows[0].detail, "说明");
        assert_eq!(rows[0].command.as_deref(), Some("one.go"));
        assert_eq!(rows[1].title, "第二条");
        assert_eq!(rows[1].detail, "");
        assert_eq!(rows[1].command, None);
    }

    #[test]
    fn a_row_without_a_title_is_refused_with_the_reason() {
        let params = serde_json::json!({ "view": "one.panel", "items": [{ "detail": "说明" }] });
        let said = view_items_from(&params).expect_err("a row without a title is refused");
        assert!(said.contains("第 1 行"), "got {said}");
        assert!(said.contains("title"), "got {said}");
    }

    #[test]
    fn a_view_without_an_id_is_refused_with_the_reason() {
        let params = serde_json::json!({ "items": [] });
        let said = view_id_from(&params).expect_err("a view without an id is refused");
        assert!(said.contains("view"), "got {said}");
    }

    #[test]
    fn rows_that_are_not_rows_are_refused_with_the_reason() {
        let params = serde_json::json!({ "view": "one.panel", "items": "not a list" });
        let said = view_items_from(&params).expect_err("a list that is not a list is refused");
        assert!(said.contains("items"), "got {said}");
    }

    #[test]
    fn the_button_of_a_menu_entry_runs_the_command_and_says_its_title() {
        let buttons = menu_buttons_of(&[an_extension_with_menus(
            "one",
            true,
            true,
            vec![("one.panel", "我的面板")],
            vec![("one.go", "one.panel")],
        )]);
        assert_eq!(buttons.buttons.len(), 1);
        assert_eq!(buttons.buttons[0].view, "one.panel");
        assert_eq!(buttons.buttons[0].command, "one.go");
        // The button says the title of the command: one place says it.
        assert_eq!(buttons.buttons[0].title, "Run one");
        assert!(buttons.refusals.is_empty(), "got {:?}", buttons.refusals);
    }

    #[test]
    fn an_extension_that_is_switched_off_has_no_button() {
        let buttons = menu_buttons_of(&[an_extension_with_menus(
            "one",
            true,
            false,
            vec![("one.panel", "我的面板")],
            vec![("one.go", "one.panel")],
        )]);
        assert!(buttons.buttons.is_empty());
    }

    #[test]
    fn a_menu_entry_that_runs_a_command_of_another_one_is_refused() {
        let buttons = menu_buttons_of(&[an_extension_with_menus(
            "one",
            true,
            true,
            vec![("one.panel", "我的面板")],
            vec![("two.go", "one.panel")],
        )]);
        assert!(buttons.buttons.is_empty());
        assert!(
            buttons
                .refusals
                .iter()
                .any(|refusal| refusal.contains("two.go")),
            "got {:?}",
            buttons.refusals
        );
    }

    #[test]
    fn a_menu_entry_on_the_view_of_another_one_is_refused() {
        let buttons = menu_buttons_of(&[an_extension_with_menus(
            "one",
            true,
            true,
            vec![("one.panel", "我的面板")],
            vec![("one.go", "two.panel")],
        )]);
        assert!(buttons.buttons.is_empty());
        assert!(
            buttons
                .refusals
                .iter()
                .any(|refusal| refusal.contains("two.panel")),
            "got {:?}",
            buttons.refusals
        );
    }
}
