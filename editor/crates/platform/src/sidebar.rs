//! The side bar: the section that the activity bar picked.
//!
//! Every activity has its own section, and the section shows what belongs to
//! it: the file tree, the hits of the last search, the files that git knows
//! have changed, the breakpoints of the file that is open.
//!
//! The component knows nothing about the editor: the rows are given to it,
//! and it says where they are and draws them. What a row does when it is
//! clicked is said in the row itself, so that the drawing and the clicking
//! cannot disagree.

use std::path::PathBuf;

use codeweaver_render::{Color, FrameScene, Point, Rect, TextFamily, TextStyle};
use codeweaver_ui::TextMeasurer;
use codeweaver_workspace::{NodeKind, TreeNode};

use crate::{file_icons, icons};

/// The height of the title of a section.
pub const TITLE_HEIGHT: f32 = 28.0;
/// The height of one row.
pub const ROW_HEIGHT: f32 = 22.0;
/// How much a level of the tree is indented.
pub const INDENT: f32 = 14.0;
/// The space on the left of the rows.
const PADDING: f32 = 8.0;
/// The room the mark of a row takes before the name of the file.
///
/// A folder has an arrow and a file has a mark of its own. Both take the same
/// room, so that the names of the files and of the folders stand in one
/// column.
pub const MARK_WIDTH: f32 = file_icons::SIZE + file_icons::GAP;

/// The color of the panel.
const PANEL_COLOR: Color = Color::rgb(0.10, 0.12, 0.16);
/// The color of the border on the right of the panel.
const BORDER_COLOR: Color = Color::rgb(0.20, 0.23, 0.29);
/// The color of the title of the section.
const TITLE_COLOR: Color = Color::rgb(0.72, 0.76, 0.84);
/// The color of the name of a directory.
const DIRECTORY_COLOR: Color = Color::rgb(0.76, 0.80, 0.88);
/// The color of the name of a file.
const FILE_COLOR: Color = Color::rgb(0.60, 0.64, 0.72);
/// The color of the text on the right of a row.
const DETAIL_COLOR: Color = Color::rgb(0.45, 0.49, 0.57);

/// What happens when a row is clicked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Nothing happens: the row is there to be read.
    None,
    /// The file is opened.
    OpenFile(PathBuf),
    /// The file is opened at a line.
    OpenFileAt { path: PathBuf, line: usize },
    /// The breakpoint of a line is put in, or taken out.
    ToggleBreakpoint(u32),
    /// A directory of the tree is opened, or closed.
    ToggleDirectory(PathBuf),
    /// An extension is switched on, or off.
    ///
    /// The id is the one the extension is known by: `publisher.name`.
    ToggleExtension(String),
    /// A command is run: the row of a view of an extension.
    ///
    /// The id is the id of the command: `publisher.name.something`.
    RunCommand(String),
    /// The row has no command: clicking it says so.
    NoCommand,
}

/// One row of the side bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// What the row says.
    pub title: String,
    /// What is written on the right of it.
    pub detail: String,
    /// How deep the row is below the top of the section.
    pub depth: usize,
    /// Whether the row is a directory that can be opened.
    pub directory: bool,
    /// Whether the directory is open.
    pub expanded: bool,
    /// What happens when the row is clicked.
    pub action: Action,
    /// Where the row is drawn.
    pub rect: Rect,
}

impl Row {
    /// A row that says one thing.
    pub fn text(title: impl Into<String>, detail: impl Into<String>) -> Row {
        Row {
            title: title.into(),
            detail: detail.into(),
            depth: 0,
            directory: false,
            expanded: false,
            action: Action::None,
            rect: Rect::new(0.0, 0.0, 0.0, 0.0),
        }
    }
}

/// What a button of the title bar says and does.
///
/// The component does not know where the button comes from: it knows what the
/// button says and what it does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TitleAction {
    /// The text of the button.
    pub title: String,
    /// The command the button runs.
    pub command: String,
}

/// One button of the title bar, and where it is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct TitleButton {
    /// The text of the button.
    pub title: String,
    /// The command the button runs.
    pub command: String,
    /// Where the button is drawn.
    pub rect: Rect,
}

/// Works out where the buttons of the title bar are.
///
/// The buttons come **from the right**: the first one in the list is the one
/// nearest to the edge of the window, the way VS Code puts the button of a
/// view next to the edge.
///
/// A button that does not fit is **left out**: a button that is drawn half is
/// a button that cannot be pressed.
pub fn title_buttons(
    panel: Rect,
    actions: &[TitleAction],
    measurer: &mut dyn TextMeasurer,
) -> Vec<TitleButton> {
    let mut buttons = Vec::new();
    let mut right = panel.max_x() - PADDING;
    for action in actions {
        let width = measurer.measure(&action.title, 12.0).width + 14.0;
        if right - width < panel.origin.x + PADDING {
            break;
        }
        right -= width;
        buttons.push(TitleButton {
            title: action.title.clone(),
            command: action.command.clone(),
            rect: Rect::new(
                right,
                panel.origin.y + 3.0,
                width,
                TITLE_HEIGHT - 6.0,
            ),
        });
    }
    // The list keeps the order the extension wrote them in: the first one is
    // the one nearest to the edge of the window.
    buttons
}

/// The button under the point, if one is.
pub fn hit_button(buttons: &[TitleButton], point: Point) -> Option<&TitleButton> {
    buttons
        .iter()
        .find(|button| button.rect.contains(point))
}

/// The rows of the file tree, in the order they are drawn.
///
/// The rows that do not fit in the panel are left out: a row that is drawn
/// under the edge of the panel cannot be clicked.
pub fn tree_rows(nodes: &[TreeNode], panel: Rect) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut y = panel.origin.y;
    for node in nodes {
        if y + ROW_HEIGHT > panel.origin.y + panel.size.height {
            break;
        }
        rows.push(Row {
            title: node.name.clone(),
            detail: String::new(),
            depth: node.depth,
            directory: node.kind == NodeKind::Directory,
            expanded: node.expanded,
            action: if node.kind == NodeKind::Directory {
                Action::ToggleDirectory(node.path.clone())
            } else {
                Action::OpenFile(node.path.clone())
            },
            rect: Rect::new(panel.origin.x, y, panel.size.width, ROW_HEIGHT),
        });
        y += ROW_HEIGHT;
    }
    rows
}

/// The rows of a list of things, one under the other.
pub fn list_rows(panel: Rect, things: Vec<Row>) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut y = panel.origin.y;
    for mut thing in things {
        if y + ROW_HEIGHT > panel.origin.y + panel.size.height {
            break;
        }
        thing.rect = Rect::new(panel.origin.x, y, panel.size.width, ROW_HEIGHT);
        rows.push(thing);
        y += ROW_HEIGHT;
    }
    rows
}

/// The row that was clicked, if one was.
pub fn hit(rows: &[Row], point: Point) -> Option<&Row> {
    rows.iter().find(|row| row.rect.contains(point))
}

/// The kind of thing a row stands for, when the row is a file.
///
/// The row says what happens when it is clicked, and a row that opens a file
/// is a file: the mark in front of the name is the mark of that file. A row
/// that opens nothing has no mark.
fn kind_of(action: &Action) -> Option<file_icons::Kind> {
    match action {
        Action::OpenFile(path) => Some(file_icons::Kind::of(path)),
        Action::OpenFileAt { path, .. } => Some(file_icons::Kind::of(path)),
        Action::None
        | Action::ToggleBreakpoint(_)
        | Action::ToggleDirectory(_)
        | Action::ToggleExtension(_)
        | Action::RunCommand(_)
        | Action::NoCommand => None,
    }
}

/// Draws the section: its title, the buttons of its title, and its rows.
pub fn draw(
    scene: &mut FrameScene,
    viewport: Rect,
    panel: Rect,
    title: &str,
    buttons: &[TitleButton],
    rows: &[Row],
    measurer: &mut dyn TextMeasurer,
) {
    scene.push_quad(panel, PANEL_COLOR, viewport);
    scene.push_quad(
        Rect::new(
            panel.max_x() - 1.0,
            panel.origin.y,
            1.0,
            panel.size.height,
        ),
        BORDER_COLOR,
        viewport,
    );
    scene.push_quad(
        Rect::new(panel.origin.x, panel.origin.y, panel.size.width, TITLE_HEIGHT),
        Color::rgb(0.12, 0.14, 0.18),
        viewport,
    );
    scene.push_text(
        title,
        Rect::new(
            panel.origin.x + PADDING,
            panel.origin.y + 6.0,
            (panel.size.width - PADDING * 2.0).max(1.0),
            18.0,
        ),
        TextStyle {
            clip: viewport,
            color: TITLE_COLOR,
            font_size: 12.0,
            line_height: 16.0,
            family: TextFamily::SansSerif,
        },
    );

    // The buttons of the title bar are on the right of the title: they are
    // what the person can do with the section that is on screen.
    for button in buttons {
        scene.push_quad(button.rect, Color::rgb(0.17, 0.19, 0.24), viewport);
        scene.push_text(
            button.title.clone(),
            Rect::new(
                button.rect.origin.x + 7.0,
                button.rect.origin.y + 2.0,
                (button.rect.size.width - 10.0).max(1.0),
                16.0,
            ),
            TextStyle {
                clip: viewport,
                color: TITLE_COLOR,
                font_size: 12.0,
                line_height: 16.0,
                family: TextFamily::SansSerif,
            },
        );
    }

    for row in rows {
        let indent = panel.origin.x + PADDING + row.depth as f32 * INDENT;
        let kind = kind_of(&row.action);
        let name_x = if row.directory || kind.is_some() {
            indent + MARK_WIDTH
        } else {
            indent
        };
        if row.directory {
            let marker = if row.expanded {
                icons::Icon::ChevronDown
            } else {
                icons::Icon::ChevronRight
            };
            icons::draw(
                scene,
                viewport,
                Rect::new(indent, row.rect.origin.y + 3.0, MARK_WIDTH, 18.0),
                marker,
                DIRECTORY_COLOR,
            );
        } else if let Some(kind) = kind {
            // The mark of the file says what kind of file it is.
            file_icons::draw(
                scene,
                viewport,
                Rect::new(
                    indent,
                    row.rect.origin.y + 5.0,
                    file_icons::SIZE,
                    file_icons::SIZE,
                ),
                kind,
            );
        }
        scene.push_text(
            row.title.clone(),
            Rect::new(
                name_x,
                row.rect.origin.y + 3.0,
                (panel.max_x() - name_x - PADDING).max(1.0),
                18.0,
            ),
            TextStyle {
                clip: viewport,
                color: if row.directory {
                    DIRECTORY_COLOR
                } else {
                    FILE_COLOR
                },
                font_size: 13.0,
                line_height: 18.0,
                family: TextFamily::SansSerif,
            },
        );
        if !row.detail.is_empty() {
            let width = measurer.measure(&row.detail, 12.0).width;
            scene.push_text(
                row.detail.clone(),
                Rect::new(
                    panel.max_x() - PADDING - width,
                    row.rect.origin.y + 4.0,
                    width + 2.0,
                    16.0,
                ),
                TextStyle {
                    clip: viewport,
                    color: DETAIL_COLOR,
                    font_size: 12.0,
                    line_height: 16.0,
                    family: TextFamily::SansSerif,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use codeweaver_ui::MonospaceMeasurer;

    /// The panel of a side bar.
    fn panel() -> Rect {
        Rect::new(48.0, 0.0, 220.0, 400.0)
    }

    /// A tree with one directory and one file.
    fn nodes() -> Vec<TreeNode> {
        vec![
            TreeNode {
                name: "src".to_owned(),
                path: PathBuf::from("src"),
                kind: NodeKind::Directory,
                children: Vec::new(),
                expanded: true,
                depth: 0,
            },
            TreeNode {
                name: "main.rs".to_owned(),
                path: PathBuf::from("src/main.rs"),
                kind: NodeKind::File,
                children: Vec::new(),
                expanded: false,
                depth: 1,
            },
        ]
    }

    #[test]
    fn the_rows_of_the_tree_are_under_each_other() {
        let rows = tree_rows(&nodes(), panel());
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].rect.origin.y, panel().origin.y);
        assert_eq!(rows[1].rect.origin.y, panel().origin.y + ROW_HEIGHT);
    }

    #[test]
    fn a_directory_is_told_from_a_file() {
        let rows = tree_rows(&nodes(), panel());
        assert!(rows[0].directory);
        assert!(rows[0].expanded);
        assert!(!rows[1].directory);
        assert_eq!(rows[1].depth, 1);
    }

    #[test]
    fn the_rows_that_do_not_fit_are_left_out() {
        let small = Rect::new(48.0, 0.0, 220.0, 30.0);
        let rows = tree_rows(&nodes(), small);
        assert_eq!(rows.len(), 1);
    }

    #[test]
    fn the_row_that_was_clicked_is_the_one_under_the_point() {
        let rows = tree_rows(&nodes(), panel());
        let first = rows[0].rect;
        assert_eq!(
            hit(&rows, Point { x: 60.0, y: first.origin.y + 4.0 }),
            Some(&rows[0])
        );
        assert_eq!(hit(&rows, Point { x: 60.0, y: 380.0 }), None);
    }

    #[test]
    fn clicking_a_row_of_the_tree_opens_the_file() {
        let rows = tree_rows(&nodes(), panel());
        assert_eq!(rows[1].action, Action::OpenFile(PathBuf::from("src/main.rs")));
    }

    #[test]
    fn the_file_has_a_mark_that_says_what_kind_of_file_it_is() {
        let mut scene = FrameScene::default();
        let mut measurer = MonospaceMeasurer::new(8.0);
        let rows = tree_rows(&nodes(), panel());
        draw(
            &mut scene,
            Rect::new(0.0, 0.0, 800.0, 600.0),
            panel(),
            "文件",
            &[],
            &rows,
            &mut measurer,
        );
        // The mark of the file is drawn in the colour of its kind, as a glyph
        // of the icon font.
        let code = file_icons::color_of(file_icons::Kind::Code);
        assert!(
            scene
                .glyph_runs
                .iter()
                .any(|run| run.color == code && run.family == TextFamily::Icon),
            "the mark of the file is drawn"
        );
    }

    #[test]
    fn the_name_of_the_file_starts_after_its_mark() {
        let mut scene = FrameScene::default();
        let mut measurer = MonospaceMeasurer::new(8.0);
        let rows = tree_rows(&nodes(), panel());
        draw(
            &mut scene,
            Rect::new(0.0, 0.0, 800.0, 600.0),
            panel(),
            "文件",
            &[],
            &rows,
            &mut measurer,
        );
        // The title of the section, the arrow of the folder, the name of the
        // folder, the mark of the file and the name of the file.
        assert_eq!(scene.glyph_runs.len(), 5);
        let name = scene.glyph_runs[4].bounds;
        assert_eq!(
            name.origin.x,
            panel().origin.x + PADDING + INDENT + MARK_WIDTH
        );
    }

    /// A button of the title bar.
    fn an_action(title: &str, command: &str) -> TitleAction {
        TitleAction {
            title: title.to_owned(),
            command: command.to_owned(),
        }
    }

    #[test]
    fn the_buttons_of_the_title_bar_come_from_the_right() {
        let mut measurer = MonospaceMeasurer::new(8.0);
        let actions = vec![an_action("一", "one.go"), an_action("二", "two.go")];
        let buttons = title_buttons(panel(), &actions, &mut measurer);
        assert_eq!(buttons.len(), 2);
        // The first one in the list is the one nearest to the edge of the
        // window, the way VS Code puts it.
        assert!(buttons[0].rect.max_x() > buttons[1].rect.max_x());
        assert_eq!(buttons[0].title, "一");
        assert_eq!(buttons[0].command, "one.go");
    }

    #[test]
    fn a_button_that_does_not_fit_is_left_out() {
        let mut measurer = MonospaceMeasurer::new(8.0);
        let actions: Vec<TitleAction> = (0..8)
            .map(|number| an_action("一个按钮", &format!("command{number}")))
            .collect();
        let buttons = title_buttons(panel(), &actions, &mut measurer);
        assert!(
            buttons.len() < actions.len(),
            "the buttons that do not fit are left out"
        );
        // Every button that is there is whole: a button that is drawn half is
        // a button that cannot be pressed.
        for button in &buttons {
            assert!(button.rect.max_x() <= panel().max_x());
            assert!(button.rect.origin.x >= panel().origin.x);
        }
    }

    #[test]
    fn the_button_under_the_point_is_the_one_that_was_pressed() {
        let mut measurer = MonospaceMeasurer::new(8.0);
        let actions = vec![an_action("刷新", "one.go")];
        let buttons = title_buttons(panel(), &actions, &mut measurer);
        let button = &buttons[0];
        let point = Point {
            x: button.rect.origin.x + 2.0,
            y: button.rect.origin.y + 2.0,
        };
        assert_eq!(
            hit_button(&buttons, point).map(|one| one.command.as_str()),
            Some("one.go")
        );
        assert!(hit_button(&buttons, Point { x: 0.0, y: 500.0 }).is_none());
    }
}
