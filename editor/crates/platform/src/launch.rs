//! The configurations of the debugger: `.vscode/launch.json`.
//!
//! Debugging used to mean one thing: the file that is open, started as it is.
//! A program that needs an argument, a folder to run in, or a field of the
//! adapter of its own could not be started at all — the person had to run it
//! outside the editor.
//!
//! The file is the one VS Code uses, and its shape is the same:
//!
//! ```json
//! {
//!   "version": "0.2.0",
//!   "configurations": [
//!     {
//!       "name": "跑测试",
//!       "type": "python",
//!       "request": "launch",
//!       "program": "${file}",
//!       "args": ["--fast"],
//!       "cwd": "${workspaceFolder}"
//!     }
//!   ]
//! }
//! ```
//!
//! Only what a configuration says about **how the program is started** is read
//! here: its name, the program, the arguments, the folder. Everything else is
//! passed to the adapter as it is written, because only the adapter knows what
//! its own fields mean.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use codeweaver_dap::protocol::LaunchRequest;
use serde_json::Value;

/// The folder of the file, from the root of the project.
pub const FOLDER: &str = ".vscode";
/// The name of the file.
pub const FILE_NAME: &str = "launch.json";

/// One way of starting the program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Configuration {
    /// The name the person picks it by.
    pub name: String,
    /// The program, as it is written: it may hold `${file}`.
    pub program: String,
    /// The arguments of the program.
    pub args: Vec<String>,
    /// The folder the program is started in, as it is written.
    pub cwd: Option<String>,
    /// The fields that belong to the adapter alone.
    pub extra: BTreeMap<String, Value>,
}

impl Configuration {
    /// The request the adapter is sent for this configuration.
    ///
    /// `${file}` is the file that is open and `${workspaceFolder}` is the root
    /// of the project: a configuration is written once and used from whatever
    /// file of the project the person is in.
    pub fn request(&self, file: &Path, root: &Path) -> LaunchRequest {
        let mut request = LaunchRequest::new(resolve(&self.program, file, root));
        request.args = self
            .args
            .iter()
            .map(|argument| resolve(argument, file, root))
            .collect();
        request.cwd = self.cwd.as_ref().map(|cwd| resolve(cwd, file, root));
        for (name, value) in &self.extra {
            request.extra.insert(name.clone(), value.clone());
        }
        request
    }
}

/// What the file says, and what was wrong with it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Loaded {
    /// The configurations, in the order they are written.
    pub configurations: Vec<Configuration>,
    /// What could not be read, one line per mistake.
    pub errors: Vec<String>,
}

/// The place the file lives in, for a project rooted at `root`.
pub fn path_in(root: &Path) -> PathBuf {
    root.join(FOLDER).join(FILE_NAME)
}

/// Reads the configurations from the text of a file.
///
/// A configuration that cannot be read does not take the rest of the file with
/// it: the ones that are whole are kept, and the ones that are not are named.
pub fn parse(text: &str) -> Loaded {
    let mut loaded = Loaded::default();
    let value: Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(error) => {
            loaded.errors.push(format!("launch.json 读不出来：{error}"));
            return loaded;
        }
    };
    let Some(object) = value.as_object() else {
        loaded
            .errors
            .push("launch.json 要是一个对象：{ \"configurations\": [...] }".to_owned());
        return loaded;
    };
    let Some(entries) = object.get("configurations") else {
        loaded
            .errors
            .push("launch.json 里没有 configurations，没有可以启动的配置".to_owned());
        return loaded;
    };
    let Some(entries) = entries.as_array() else {
        loaded
            .errors
            .push("launch.json 的 configurations 不是一个列表".to_owned());
        return loaded;
    };
    for (index, entry) in entries.iter().enumerate() {
        let number = index + 1;
        let Some(configuration) = entry.as_object() else {
            loaded
                .errors
                .push(format!("第 {number} 个配置不是一个对象"));
            continue;
        };
        let name = configuration
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| !name.trim().is_empty());
        let Some(name) = name else {
            loaded
                .errors
                .push(format!("第 {number} 个配置没有 name，不知道怎么称呼它"));
            continue;
        };
        let program = configuration
            .get("program")
            .and_then(Value::as_str)
            .filter(|program| !program.trim().is_empty());
        let Some(program) = program else {
            loaded.errors.push(format!(
                "配置「{name}」没有 program，不知道要调试哪个程序"
            ));
            continue;
        };
        let mut args = Vec::new();
        match configuration.get("args") {
            None | Some(Value::Null) => {}
            Some(Value::Array(values)) => {
                for (place, value) in values.iter().enumerate() {
                    match value.as_str() {
                        Some(argument) => args.push(argument.to_owned()),
                        None => loaded.errors.push(format!(
                            "配置「{name}」的第 {} 个参数不是一个字符串",
                            place + 1
                        )),
                    }
                }
            }
            Some(_) => loaded
                .errors
                .push(format!("配置「{name}」的 args 不是一个列表")),
        }
        let cwd = match configuration.get("cwd") {
            None | Some(Value::Null) => None,
            Some(Value::String(cwd)) if !cwd.trim().is_empty() => Some(cwd.clone()),
            Some(_) => {
                loaded
                    .errors
                    .push(format!("配置「{name}」的 cwd 不是一个路径"));
                None
            }
        };
        // The fields the editor does not know belong to the adapter: they are
        // passed on as they are written.
        let mut extra = BTreeMap::new();
        for (key, value) in configuration {
            if !matches!(
                key.as_str(),
                "name" | "type" | "request" | "program" | "args" | "cwd" | "console"
            ) {
                extra.insert(key.clone(), value.clone());
            }
        }
        loaded.configurations.push(Configuration {
            name: name.to_owned(),
            program: program.to_owned(),
            args,
            cwd,
            extra,
        });
    }
    loaded
}

/// Reads the configurations of a project.
///
/// A project without the file is not a mistake: it has no configurations, and
/// the debugger starts the file that is open, the way it always did.
pub fn load(root: &Path) -> Option<Loaded> {
    let text = match std::fs::read_to_string(path_in(root)) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(error) => {
            return Some(Loaded {
                configurations: Vec::new(),
                errors: vec![format!("{} 读不出来：{error}", path_in(root).display())],
            });
        }
    };
    let mut loaded = parse(&text);
    if !loaded.errors.is_empty() {
        let name = path_in(root).display().to_string();
        loaded.errors = loaded
            .errors
            .into_iter()
            .map(|error| format!("{name}：{error}"))
            .collect();
    }
    Some(loaded)
}

/// The names of the configurations, for a person to read.
pub fn names(configurations: &[Configuration]) -> String {
    configurations
        .iter()
        .map(|configuration| configuration.name.clone())
        .collect::<Vec<String>>()
        .join("、")
}

/// Replaces the variables a configuration may hold.
///
/// `${file}` is the file that is open, `${workspaceFolder}` the root of the
/// project and `${fileDirname}` the folder of the open file. A variable the
/// editor does not know is left as it is written: it is better to show a
/// person what was not understood than to run something that was not asked
/// for.
pub fn resolve(text: &str, file: &Path, root: &Path) -> String {
    let folder = file.parent().unwrap_or(root);
    text.replace("${file}", &file.to_string_lossy())
        .replace("${workspaceFolder}", &root.to_string_lossy())
        .replace("${fileDirname}", &folder.to_string_lossy())
}

/// What the picker wants the window to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    /// Nothing.
    None,
    /// The picker is closed.
    Close,
    /// The configuration at that place in the list is to be started.
    Start(usize),
}

/// The list of the configurations, for a person to pick one by keyboard.
///
/// The names are read from top to bottom, the way the file writes them; the
/// program is written next to each name, so that two configurations that are
/// named alike are still told apart.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picker {
    /// The configurations that can be picked.
    configurations: Vec<Configuration>,
    /// Which of them is picked.
    selected: usize,
}

impl Picker {
    /// A picker over the configurations that were read.
    pub fn new(configurations: Vec<Configuration>) -> Self {
        Picker {
            configurations,
            selected: 0,
        }
    }

    /// The configurations the picker offers.
    pub fn configurations(&self) -> &[Configuration] {
        &self.configurations
    }

    /// Which configuration is picked.
    pub fn selected(&self) -> Option<&Configuration> {
        self.configurations.get(self.selected)
    }

    /// Which line of the list is picked.
    pub fn selected_index(&self) -> usize {
        self.selected
    }

    /// Moves the pick up or down.
    ///
    /// The list does not wrap around: the line below the last one is nowhere,
    /// and a list that jumps back to the top makes a person lose their place.
    pub fn move_selection(&mut self, delta: isize) {
        if self.configurations.is_empty() {
            return;
        }
        let last = self.configurations.len() as isize - 1;
        self.selected = (self.selected as isize + delta).clamp(0, last) as usize;
    }

    /// Gives a key to the picker.
    pub fn handle_key<T: AsRef<str>>(&mut self, key: &winit::keyboard::Key<T>) -> Pick {
        match key {
            winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape) => Pick::Close,
            winit::keyboard::Key::Named(winit::keyboard::NamedKey::Enter) => {
                if self.configurations.is_empty() {
                    Pick::Close
                } else {
                    Pick::Start(self.selected)
                }
            }
            winit::keyboard::Key::Named(winit::keyboard::NamedKey::ArrowUp) => {
                self.move_selection(-1);
                Pick::None
            }
            winit::keyboard::Key::Named(winit::keyboard::NamedKey::ArrowDown) => {
                self.move_selection(1);
                Pick::None
            }
            _ => Pick::None,
        }
    }
}

/// The width of the panel of the picker.
const WIDTH: f32 = 560.0;
/// The height of one line of the list.
const ROW_HEIGHT: f32 = 24.0;
/// How many lines are shown at once.
const VISIBLE: usize = 8;

/// Draws the picker over the middle of the window.
pub fn draw(
    scene: &mut codeweaver_render::FrameScene,
    viewport: codeweaver_render::Rect,
    size: codeweaver_render::Size,
    picker: &Picker,
    measurer: &mut dyn codeweaver_ui::TextMeasurer,
) {
    use codeweaver_render::{Color, Rect, TextFamily, TextStyle};

    let rows = picker.configurations.len().min(VISIBLE);
    let height = 46.0 + rows as f32 * ROW_HEIGHT + 30.0;
    let panel = Rect::new(
        (size.width - WIDTH) / 2.0,
        (size.height - height) / 3.0,
        WIDTH.min(size.width - 20.0),
        height,
    );
    scene.push_quad(viewport, Color::rgb(0.02, 0.03, 0.05), viewport);
    scene.push_quad(panel, Color::rgb(0.13, 0.15, 0.20), viewport);
    scene.push_quad(
        Rect::new(panel.origin.x, panel.origin.y, panel.size.width, 3.0),
        Color::rgb(0.30, 0.58, 0.96),
        viewport,
    );
    scene.push_text(
        "挑一个调试配置".to_owned(),
        Rect::new(panel.origin.x + 16.0, panel.origin.y + 10.0, panel.size.width - 32.0, 24.0),
        TextStyle {
            clip: viewport,
            color: Color::rgb(0.90, 0.92, 0.96),
            font_size: 15.0,
            line_height: 22.0,
            family: TextFamily::SansSerif,
        },
    );

    let start = picker.selected_index().saturating_sub(VISIBLE - 1);
    let mut y = panel.origin.y + 40.0;
    for (index, configuration) in picker
        .configurations()
        .iter()
        .enumerate()
        .skip(start)
        .take(VISIBLE)
    {
        let selected = index == picker.selected_index();
        if selected {
            scene.push_quad(
                Rect::new(panel.origin.x + 6.0, y - 2.0, panel.size.width - 12.0, ROW_HEIGHT),
                Color::rgb(0.18, 0.30, 0.52),
                viewport,
            );
        }
        let color = if selected {
            Color::rgb(0.95, 0.97, 1.00)
        } else {
            Color::rgb(0.62, 0.68, 0.78)
        };
        scene.push_text(
            configuration.name.clone(),
            Rect::new(panel.origin.x + 16.0, y, panel.size.width * 0.45, 20.0),
            TextStyle {
                clip: viewport,
                color,
                font_size: 13.0,
                line_height: 20.0,
                family: TextFamily::SansSerif,
            },
        );
        let program = &configuration.program;
        let width = measurer.measure(program, 11.0).width;
        scene.push_text(
            program.clone(),
            Rect::new(
                (panel.max_x() - 16.0 - width).max(panel.origin.x + 16.0),
                y + 2.0,
                width + 2.0,
                18.0,
            ),
            TextStyle {
                clip: viewport,
                color: Color::rgb(0.50, 0.55, 0.64),
                font_size: 11.0,
                line_height: 18.0,
                family: TextFamily::Monospace,
            },
        );
        y += ROW_HEIGHT;
    }

    let hint = "↑↓ 挑 · Enter 开始调试 · Esc 取消";
    let width = measurer.measure(hint, 11.0).width;
    scene.push_text(
        hint.to_owned(),
        Rect::new(
            (panel.max_x() - 16.0 - width).max(panel.origin.x + 16.0),
            panel.max_y() - 22.0,
            width + 2.0,
            16.0,
        ),
        TextStyle {
            clip: viewport,
            color: Color::rgb(0.50, 0.55, 0.64),
            font_size: 11.0,
            line_height: 16.0,
            family: TextFamily::SansSerif,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_configuration() -> Configuration {
        Configuration {
            name: "跑测试".to_owned(),
            program: "${file}".to_owned(),
            args: vec!["--fast".to_owned(), "${workspaceFolder}/data".to_owned()],
            cwd: Some("${workspaceFolder}".to_owned()),
            extra: BTreeMap::new(),
        }
    }

    #[test]
    fn the_configurations_of_a_file_are_read_in_order() {
        let loaded = parse(
            r#"{
                "version": "0.2.0",
                "configurations": [
                    { "name": "one", "type": "python", "request": "launch", "program": "a.py" },
                    { "name": "two", "program": "b.py", "args": ["--x"] }
                ]
            }"#,
        );
        assert!(loaded.errors.is_empty(), "got {:?}", loaded.errors);
        assert_eq!(loaded.configurations.len(), 2);
        assert_eq!(loaded.configurations[0].name, "one");
        assert_eq!(loaded.configurations[1].args, vec!["--x".to_owned()]);
    }

    #[test]
    fn a_configuration_without_a_name_or_a_program_is_named() {
        let loaded = parse(
            r#"{ "configurations": [
                { "program": "a.py" },
                { "name": "two" }
            ] }"#,
        );
        assert!(loaded.configurations.is_empty());
        assert_eq!(loaded.errors.len(), 2, "got {:?}", loaded.errors);
        assert!(loaded.errors[0].contains("name"), "got {:?}", loaded.errors);
        assert!(loaded.errors[1].contains("two"), "got {:?}", loaded.errors);
    }

    #[test]
    fn a_file_without_configurations_is_named() {
        let loaded = parse(r#"{ "version": "0.2.0" }"#);
        assert!(loaded.errors.iter().any(|error| error.contains("configurations")));
    }

    #[test]
    fn a_file_that_is_not_json_says_so() {
        let loaded = parse("not json");
        assert!(loaded.errors[0].contains("读不出来"));
    }

    #[test]
    fn an_argument_that_is_not_a_string_is_named() {
        let loaded = parse(
            r#"{ "configurations": [{ "name": "one", "program": "a.py", "args": ["--x", 3] }] }"#,
        );
        assert_eq!(loaded.configurations[0].args, vec!["--x".to_owned()]);
        assert!(loaded.errors.iter().any(|error| error.contains("参数")));
    }

    #[test]
    fn the_fields_of_the_adapter_are_kept_as_they_are() {
        let loaded = parse(
            r#"{ "configurations": [{ "name": "one", "program": "a.py", "justMyCode": false, "type": "python", "request": "launch" }] }"#,
        );
        let extra = &loaded.configurations[0].extra;
        assert_eq!(extra.get("justMyCode"), Some(&Value::Bool(false)));
        assert!(!extra.contains_key("type"), "type is not the adapter's");
        assert!(!extra.contains_key("request"));
    }

    #[test]
    fn the_variables_of_a_configuration_are_replaced() {
        let file = Path::new("C:/work/src/main.rs");
        let root = Path::new("C:/work");
        assert_eq!(resolve("${file}", file, root), "C:/work/src/main.rs");
        assert_eq!(resolve("${workspaceFolder}", file, root), "C:/work");
        assert_eq!(resolve("${fileDirname}", file, root), "C:/work/src");
        assert_eq!(
            resolve("--x=${workspaceFolder}/data", file, root),
            "--x=C:/work/data"
        );
        assert_eq!(resolve("${unknown}", file, root), "${unknown}");
    }

    #[test]
    fn the_request_of_a_configuration_has_its_program_arguments_and_folder() {
        let file = Path::new("C:/work/src/main.rs");
        let root = Path::new("C:/work");
        let request = a_configuration().request(file, root);
        assert_eq!(request.program, "C:/work/src/main.rs");
        assert_eq!(
            request.args,
            vec!["--fast".to_owned(), "C:/work/data".to_owned()]
        );
        assert_eq!(request.cwd.as_deref(), Some("C:/work"));
    }

    #[test]
    fn the_names_are_read_as_one_line() {
        let configurations = vec![a_configuration()];
        assert_eq!(names(&configurations), "跑测试");
    }

    fn named(key: winit::keyboard::NamedKey) -> winit::keyboard::Key<&'static str> {
        winit::keyboard::Key::Named(key)
    }

    fn a_picker() -> Picker {
        let mut second = a_configuration();
        second.name = "第二个".to_owned();
        Picker::new(vec![a_configuration(), second])
    }

    #[test]
    fn the_picker_starts_on_the_first_configuration_and_the_arrows_move() {
        let mut picker = a_picker();
        assert_eq!(
            picker.selected().map(|configuration| configuration.name.as_str()),
            Some("跑测试")
        );
        picker.handle_key(&named(winit::keyboard::NamedKey::ArrowDown));
        assert_eq!(
            picker.selected().map(|configuration| configuration.name.as_str()),
            Some("第二个")
        );
        // The list does not wrap around.
        picker.handle_key(&named(winit::keyboard::NamedKey::ArrowDown));
        assert_eq!(
            picker.selected().map(|configuration| configuration.name.as_str()),
            Some("第二个")
        );
        picker.handle_key(&named(winit::keyboard::NamedKey::ArrowUp));
        assert_eq!(
            picker.selected().map(|configuration| configuration.name.as_str()),
            Some("跑测试")
        );
    }

    #[test]
    fn enter_picks_the_configuration_that_is_on_screen() {
        let mut picker = a_picker();
        assert_eq!(
            picker.handle_key(&named(winit::keyboard::NamedKey::Enter)),
            Pick::Start(0)
        );
        picker.handle_key(&named(winit::keyboard::NamedKey::ArrowDown));
        assert_eq!(
            picker.handle_key(&named(winit::keyboard::NamedKey::Enter)),
            Pick::Start(1)
        );
    }

    #[test]
    fn escape_closes_the_picker_without_a_choice() {
        let mut picker = a_picker();
        assert_eq!(
            picker.handle_key(&named(winit::keyboard::NamedKey::Escape)),
            Pick::Close
        );
    }

    #[test]
    fn a_picker_with_nothing_to_pick_does_not_start_anything() {
        let mut picker = Picker::new(Vec::new());
        assert_eq!(
            picker.handle_key(&named(winit::keyboard::NamedKey::Enter)),
            Pick::Close
        );
    }
}
