//! The panel that finds the symbols of the project.
//!
//! The search finds text; this finds the things that are **defined** — the
//! functions, the classes, the types — so that a person can write a name and
//! land on the line where it is made.
//!
//! The index is built on a thread of its own: a project with many files
//! takes a while to be walked, and the window has to stay alive while it
//! happens. The answer comes in through a channel, and the window collects
//! it once per frame, the way the answer of the search comes in.
//!
//! The filtering is done in the memory of the panel: the index is already
//! there, so writing one more letter does not make the project be walked
//! again.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

use codeweaver_render::{Color, FrameScene, Rect, Size, TextFamily, TextStyle};
use codeweaver_ui::TextMeasurer;
use codeweaver_workspace::index::{IndexOptions, SymbolEntry, SymbolIndex, index_in};
use winit::keyboard::{Key, NamedKey};

use crate::rename::RenameBox;

/// The width of the box.
const BOX_WIDTH: f32 = 560.0;
/// The height of the line the name is typed into.
const INPUT_HEIGHT: f32 = 40.0;
/// The height of one row of the list.
const ROW_HEIGHT: f32 = 22.0;
/// How many rows of the list are drawn at once.
const VISIBLE_ROWS: usize = 12;
/// The width of the column that says what the symbol is.
const KIND_WIDTH: f32 = 72.0;
/// The width of the column that says where the symbol is.
const PLACE_WIDTH: f32 = 240.0;

/// The keys the panel takes.
pub const HINT: &str = "↑↓ 挑符号 · Enter 打开 · 写名字过滤 · Esc 关掉";

/// What the panel says to the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SymbolCommand {
    /// Nothing happened.
    None,
    /// The panel is to be closed.
    Close,
    /// The symbol that is picked is to be opened.
    Open(SymbolEntry),
}

/// The panel that lists the symbols of the project.
pub struct SymbolPanel {
    /// The box the name is typed into.
    box_: RenameBox,
    /// The folders that are looked in.
    roots: Vec<PathBuf>,
    /// The index of the symbols, once it has come.
    index: SymbolIndex,
    /// The places of the symbols that pass the filter.
    shown: Vec<usize>,
    /// Which one of them is picked.
    selected: usize,
    /// Whether the index is being built.
    running: bool,
    /// The channel the index comes in.
    answers: Option<Receiver<SymbolIndex>>,
    /// What is said about it.
    status: String,
}

impl SymbolPanel {
    /// A panel that looks in the given folders.
    ///
    /// The index is built on a thread of its own, so the panel is there right
    /// away and the symbols come in a moment later.
    pub fn new(roots: Vec<PathBuf>) -> Self {
        let (sender, answers) = channel();
        let where_ = roots.clone();
        // The thread is left to finish on its own: the panel may be gone by
        // then, and the answer is dropped then.
        std::thread::spawn(move || {
            let index = index_in(&where_, IndexOptions::default());
            let _ = sender.send(index);
        });
        SymbolPanel {
            box_: RenameBox::message("符号"),
            roots,
            index: SymbolIndex::default(),
            shown: Vec::new(),
            selected: 0,
            running: true,
            answers: Some(answers),
            status: "正在找符号…".to_owned(),
        }
    }

    /// The box the name is typed into.
    pub fn field(&self) -> &RenameBox {
        &self.box_
    }

    /// What is said about the panel.
    pub fn status(&self) -> &str {
        &self.status
    }

    /// The symbols that pass the filter, in the order they are shown.
    pub fn shown(&self) -> Vec<&SymbolEntry> {
        self.shown
            .iter()
            .filter_map(|place| self.index.entries.get(*place))
            .collect()
    }

    /// Which symbol is picked.
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// The symbol that is picked.
    pub fn selected_entry(&self) -> Option<&SymbolEntry> {
        self.shown
            .get(self.selected)
            .and_then(|place| self.index.entries.get(*place))
    }

    /// Picks the next symbol, going round to the first one.
    pub fn select_next(&mut self) {
        if self.shown.is_empty() {
            return;
        }
        self.selected = (self.selected + 1) % self.shown.len();
    }

    /// Picks the symbol before this one, going round to the last one.
    pub fn select_previous(&mut self) {
        if self.shown.is_empty() {
            return;
        }
        self.selected = if self.selected == 0 {
            self.shown.len() - 1
        } else {
            self.selected - 1
        };
    }

    /// Collects the index, if it has come.
    ///
    /// Returns whether something changed, so that the window knows that it
    /// has to draw again.
    pub fn pump(&mut self) -> bool {
        if !self.running {
            return false;
        }
        let Some(answers) = self.answers.as_ref() else {
            return false;
        };
        let Ok(index) = answers.try_recv() else {
            return false;
        };
        self.running = false;
        self.index = index;
        self.look_again();
        self.status = if self.index.truncated {
            format!(
                "在 {} 个文件里找到 {} 个符号（太多了，只看前面这些）",
                self.index.files,
                self.index.entries.len()
            )
        } else if self.index.entries.is_empty() {
            format!("在 {} 个文件里没有找到符号", self.index.files)
        } else {
            format!(
                "在 {} 个文件里找到 {} 个符号",
                self.index.files,
                self.index.entries.len()
            )
        };
        true
    }

    /// The symbols that pass the filter are looked at again.
    fn look_again(&mut self) {
        self.shown = self.index.matching(self.box_.text());
        self.selected = 0;
        // The status says how many of the symbols pass the filter: the
        // person who wrote a name wants to know whether it found anything.
        let name = self.box_.text().trim();
        if name.is_empty() {
            return;
        }
        self.status = if self.shown.is_empty() {
            format!("没有找到叫 {name} 的符号")
        } else {
            format!("找到 {} 个叫 {name} 的符号", self.shown.len())
        };
    }

    /// Gives a key to the panel.
    ///
    /// The panel takes every key while it is open: a word that is typed into
    /// the document behind it is not a word the person is looking for.
    pub fn handle_key<T: AsRef<str>>(
        &mut self,
        key: &Key<T>,
        text: Option<&str>,
        control: bool,
    ) -> SymbolCommand {
        match key {
            Key::Named(NamedKey::Escape) => return SymbolCommand::Close,
            Key::Named(NamedKey::ArrowDown) => {
                self.select_next();
                return SymbolCommand::None;
            }
            Key::Named(NamedKey::ArrowUp) => {
                self.select_previous();
                return SymbolCommand::None;
            }
            Key::Named(NamedKey::Enter) => {
                if self.running {
                    // The symbols that are there are the ones of the index
                    // that is still being built: opening one of them now
                    // would open the wrong place.
                    self.status = "还在找符号".to_owned();
                    return SymbolCommand::None;
                }
                return match self.selected_entry().cloned() {
                    Some(entry) => SymbolCommand::Open(entry),
                    None => {
                        let name = self.box_.text().trim().to_owned();
                        if name.is_empty() {
                            self.status = "还没有符号".to_owned();
                        } else {
                            self.status = format!("没有找到叫 {name} 的符号");
                        }
                        SymbolCommand::None
                    }
                };
            }
            Key::Named(NamedKey::Backspace) | Key::Named(NamedKey::Delete) => {
                self.box_.handle_key(key, text, control);
                self.look_again();
                return SymbolCommand::None;
            }
            Key::Character(character) if !control => {
                let character = character.as_ref();
                if character.chars().any(char::is_control) {
                    // The key did not produce text of its own; the text of
                    // the event is what the user typed.
                    match text.filter(|typed| !typed.chars().any(char::is_control)) {
                        Some(typed) => self.box_.type_text(typed),
                        None => return SymbolCommand::None,
                    }
                } else {
                    self.box_.type_text(character);
                }
                self.look_again();
                return SymbolCommand::None;
            }
            _ => {}
        }
        self.box_.handle_key(key, text, control);
        SymbolCommand::None
    }

    /// Where a symbol is, said the way the search says it: relative to the
    /// root it is in.
    pub fn place_of(&self, entry: &SymbolEntry) -> String {
        for root in &self.roots {
            if let Ok(relative) = entry.path.strip_prefix(root) {
                return relative.to_string_lossy().replace('\\', "/");
            }
        }
        entry.path.to_string_lossy().replace('\\', "/")
    }
}

/// The place of the box.
fn box_rect(body: Rect, rows: usize) -> Rect {
    let width = BOX_WIDTH.min(body.size.width.max(1.0));
    let height = INPUT_HEIGHT + rows.min(VISIBLE_ROWS) as f32 * ROW_HEIGHT + 8.0;
    Rect::new(body.origin.x + 8.0, body.origin.y + 8.0, width, height)
}

/// Draws the panel that lists the symbols.
pub fn draw_panel(
    scene: &mut FrameScene,
    _viewport: Rect,
    _size: Size,
    body: Rect,
    panel: &SymbolPanel,
    measurer: &mut dyn TextMeasurer,
) {
    let viewport = Rect::new(0.0, 0.0, body.size.width, body.size.height);
    let shown = panel.shown();
    let rows = shown.len();
    let rect = box_rect(body, rows);

    scene.push_quad(rect, Color::rgb(0.10, 0.12, 0.16), viewport);
    scene.push_quad(
        Rect::new(rect.origin.x, rect.origin.y, rect.size.width, 1.0),
        Color::rgb(0.30, 0.58, 0.96),
        viewport,
    );

    // The line the name is typed into.
    let label = panel.field().title();
    let label_width = measurer.measure(&label, 13.0).width;
    scene.push_text(
        label,
        Rect::new(
            rect.origin.x + 12.0,
            rect.origin.y + 11.0,
            label_width + 4.0,
            20.0,
        ),
        TextStyle {
            clip: viewport,
            color: Color::rgb(0.55, 0.60, 0.68),
            font_size: 13.0,
            line_height: 20.0,
            family: TextFamily::SansSerif,
        },
    );

    let field = Rect::new(
        rect.origin.x + 16.0 + label_width,
        rect.origin.y + 8.0,
        (rect.size.width - label_width - 32.0).max(1.0),
        24.0,
    );
    scene.push_quad(field, Color::rgb(0.06, 0.07, 0.09), viewport);
    scene.push_quad(
        Rect::new(field.origin.x, field.origin.y, field.size.width, 1.0),
        Color::rgb(0.30, 0.58, 0.96),
        viewport,
    );
    let text = panel.field().text();
    let before = text.get(..panel.field().caret().min(text.len())).unwrap_or("");
    let width_before = measurer.measure(before, 14.0).width;
    scene.push_text(
        text.to_owned(),
        Rect::new(
            field.origin.x + 6.0,
            field.origin.y + 2.0,
            (field.size.width - 12.0).max(1.0),
            (field.size.height - 4.0).max(1.0),
        ),
        TextStyle {
            clip: field,
            color: Color::rgb(0.86, 0.89, 0.94),
            font_size: 14.0,
            line_height: 20.0,
            family: TextFamily::SansSerif,
        },
    );
    scene.push_quad(
        Rect::new(
            field.origin.x + 6.0 + width_before + 1.0,
            field.origin.y + 4.0,
            1.5,
            (field.size.height - 8.0).max(1.0),
        ),
        Color::rgb(0.30, 0.58, 0.96),
        field,
    );

    // The list of the symbols.
    let first = if rows > VISIBLE_ROWS {
        panel.selected().saturating_sub(VISIBLE_ROWS - 1)
    } else {
        0
    };
    for (row, entry) in shown.iter().enumerate().skip(first).take(VISIBLE_ROWS) {
        let y = rect.origin.y + INPUT_HEIGHT + 4.0 + row as f32 * ROW_HEIGHT;
        let picked = row == panel.selected();
        if picked {
            scene.push_quad(
                Rect::new(
                    rect.origin.x + 4.0,
                    y,
                    (rect.size.width - 8.0).max(1.0),
                    ROW_HEIGHT,
                ),
                Color::rgb(0.18, 0.30, 0.52),
                viewport,
            );
        }
        scene.push_text(
            entry.name.clone(),
            Rect::new(
                rect.origin.x + 12.0,
                y + 1.0,
                (rect.size.width - KIND_WIDTH - PLACE_WIDTH - 24.0).max(1.0),
                20.0,
            ),
            TextStyle {
                clip: viewport,
                color: Color::rgb(0.86, 0.89, 0.94),
                font_size: 13.0,
                line_height: 18.0,
                family: TextFamily::SansSerif,
            },
        );
        scene.push_text(
            entry.kind.name().to_owned(),
            Rect::new(
                rect.origin.x + 12.0 + rect.size.width - KIND_WIDTH - PLACE_WIDTH,
                y + 1.0,
                KIND_WIDTH,
                20.0,
            ),
            TextStyle {
                clip: viewport,
                color: Color::rgb(0.62, 0.70, 0.86),
                font_size: 12.0,
                line_height: 18.0,
                family: TextFamily::SansSerif,
            },
        );
        scene.push_text(
            format!("{}:{}", panel.place_of(entry), entry.line),
            Rect::new(
                rect.origin.x + 12.0 + rect.size.width - PLACE_WIDTH,
                y + 1.0,
                PLACE_WIDTH,
                20.0,
            ),
            TextStyle {
                clip: viewport,
                color: Color::rgb(0.55, 0.60, 0.68),
                font_size: 12.0,
                line_height: 18.0,
                family: TextFamily::SansSerif,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A panel over a folder with a file in it.
    fn panel_of(name: &str) -> SymbolPanel {
        let folder = crate::testing::scratch_dir(name);
        std::fs::write(folder.join("a.rs"), "fn hello() {}\nfn goodbye() {}\n").expect("the file");
        SymbolPanel::new(vec![folder])
    }

    /// Waits for the index of the panel.
    fn wait(panel: &mut SymbolPanel) {
        for _ in 0..200 {
            if panel.pump() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the index came");
    }

    /// A key that is a character.
    fn character(letter: &str) -> Key<&'_ str> {
        Key::Character(letter)
    }

    /// A key that is a named key.
    fn named(key: NamedKey) -> Key<&'static str> {
        Key::Named(key)
    }

    #[test]
    fn the_panel_starts_with_the_index_being_built() {
        let panel = panel_of("symbol-panel-starting");
        assert!(panel.status().contains("正在找"), "got {}", panel.status());
    }

    #[test]
    fn the_symbols_of_the_project_are_in_the_panel() {
        let mut panel = panel_of("symbol-panel-found");
        wait(&mut panel);
        let names: Vec<&str> = panel.shown().iter().map(|entry| entry.name.as_str()).collect();
        assert!(names.contains(&"hello"), "{names:?}");
        assert!(names.contains(&"goodbye"), "{names:?}");
    }

    #[test]
    fn the_text_filters_the_symbols() {
        let mut panel = panel_of("symbol-panel-filter");
        wait(&mut panel);
        panel.handle_key(&character("g"), None, false);
        let names: Vec<&str> = panel.shown().iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, vec!["goodbye"]);
    }

    #[test]
    fn the_symbols_are_picked_one_after_the_other() {
        let mut panel = panel_of("symbol-panel-pick");
        wait(&mut panel);
        assert_eq!(panel.selected(), 0);
        panel.select_next();
        assert_eq!(panel.selected(), 1);
        panel.select_previous();
        assert_eq!(panel.selected(), 0);
    }

    #[test]
    fn the_enter_key_opens_the_symbol_that_is_picked() {
        let mut panel = panel_of("symbol-panel-enter");
        wait(&mut panel);
        let command = panel.handle_key(&named(NamedKey::Enter), None, false);
        match command {
            SymbolCommand::Open(entry) => assert_eq!(entry.line, 1),
            other => panic!("the symbol is opened, got {other:?}"),
        }
    }

    #[test]
    fn the_escape_key_closes_the_panel() {
        let mut panel = panel_of("symbol-panel-escape");
        wait(&mut panel);
        let command = panel.handle_key(&named(NamedKey::Escape), None, false);
        assert_eq!(command, SymbolCommand::Close);
    }

    #[test]
    fn a_name_that_is_not_there_is_said_out_loud() {
        let mut panel = panel_of("symbol-panel-not-found");
        wait(&mut panel);
        panel.handle_key(&character("z"), None, false);
        let command = panel.handle_key(&named(NamedKey::Enter), None, false);
        assert_eq!(command, SymbolCommand::None);
        assert!(
            panel.status().contains("没有找到"),
            "got {}",
            panel.status()
        );
    }

    #[test]
    fn the_panel_says_how_many_symbols_it_found() {
        let mut panel = panel_of("symbol-panel-status");
        wait(&mut panel);
        assert!(
            panel.status().contains("找到 2 个符号"),
            "got {}",
            panel.status()
        );
    }
}
