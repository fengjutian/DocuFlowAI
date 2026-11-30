//! The console of the debugger.
//!
//! An expression used to be asked for in a box that closed as soon as it was
//! answered: to try three expressions a person opened the box three times,
//! and the answers scrolled away in the panel of the debugger. The console is
//! the same idea kept open: the transcript of what the adapter said, and a
//! line to type into, the way a REPL works.
//!
//! The console owns only its own state — the text that is being typed and the
//! expressions that were typed before. What the adapter said lives in the
//! session of the debugger, and asking the adapter is the window's job: the
//! console says *what* to ask, not how.

use codeweaver_render::{Color, FrameScene, Rect, Size, TextFamily, TextStyle};
use codeweaver_ui::TextMeasurer;
use winit::keyboard::{Key, NamedKey};

use crate::command::CommandBox;

/// How tall the console is.
pub const HEIGHT: f32 = 220.0;
/// The height of the line at the top of the console.
const HEADER: f32 = 30.0;
/// The height of the line that is typed into.
const INPUT: f32 = 32.0;
/// The height of one line of the transcript.
const LINE: f32 = 18.0;

/// What the console wants the window to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConsoleCommand {
    /// Nothing outside the console has to happen.
    None,
    /// The console is closed.
    Close,
    /// The adapter is to be asked what this expression is worth.
    Evaluate(String),
}

/// The console of the debugger.
pub struct Console {
    /// The line that is being typed.
    input: CommandBox,
    /// The expressions that were typed before, the oldest first.
    history: Vec<String>,
}

impl Console {
    /// A console with nothing typed into it yet.
    pub fn new() -> Self {
        Console {
            input: CommandBox::titled("表达式"),
            history: Vec::new(),
        }
    }

    /// The line that is being typed, for the window to draw.
    pub fn input(&self) -> &CommandBox {
        &self.input
    }

    /// The expressions that were typed before.
    pub fn history(&self) -> &[String] {
        &self.history
    }

    /// Gives a key to the console.
    ///
    /// The console takes every key while it is open: a letter that is typed
    /// into it is not a letter of the document behind it.
    pub fn handle_key<T: AsRef<str>>(
        &mut self,
        key: &Key<T>,
        text: Option<&str>,
        control: bool,
    ) -> ConsoleCommand {
        match key {
            Key::Named(NamedKey::Escape) => return ConsoleCommand::Close,
            Key::Named(NamedKey::Enter) => {
                let expression = self.input.text().trim().to_owned();
                if expression.is_empty() {
                    return ConsoleCommand::None;
                }
                // The same expression twice in a row is one entry: the
                // history is there to save typing, not to repeat itself.
                if self.history.last() != Some(&expression) {
                    self.history.push(expression.clone());
                }
                self.input.set_text("");
                return ConsoleCommand::Evaluate(expression);
            }
            Key::Named(NamedKey::ArrowUp) => {
                if let Some(expression) = self.input.previous(&self.history) {
                    self.input.set_text(&expression);
                }
                return ConsoleCommand::None;
            }
            Key::Named(NamedKey::ArrowDown) => {
                if let Some(expression) = self.input.next(&self.history) {
                    self.input.set_text(&expression);
                }
                return ConsoleCommand::None;
            }
            _ => {}
        }
        self.input.handle_key(key, text, control);
        ConsoleCommand::None
    }
}

impl Default for Console {
    fn default() -> Self {
        Self::new()
    }
}

/// Draws the console over the bottom of the window, above the status bar.
///
/// `output` is what the adapter has said, the oldest first; the newest lines
/// are the ones next to the line that is typed into.
pub fn draw(
    scene: &mut FrameScene,
    viewport: Rect,
    size: Size,
    console: &Console,
    output: &[String],
    measurer: &mut dyn TextMeasurer,
) {
    if size.width < 40.0 || size.height < HEADER + INPUT {
        return;
    }
    let height = HEIGHT.min(size.height - crate::layout::STATUS_BAR_HEIGHT);
    let panel = Rect::new(
        0.0,
        size.height - crate::layout::STATUS_BAR_HEIGHT - height,
        size.width,
        height,
    );

    scene.push_quad(panel, Color::rgb(0.10, 0.12, 0.16), viewport);
    scene.push_quad(
        Rect::new(panel.origin.x, panel.origin.y, panel.size.width, 1.0),
        Color::rgb(0.30, 0.58, 0.96),
        viewport,
    );

    // The title of the console, and the keys it takes, on one line.
    scene.push_text(
        "调试控制台".to_owned(),
        Rect::new(panel.origin.x + 12.0, panel.origin.y + 7.0, 160.0, 18.0),
        TextStyle {
            clip: viewport,
            color: Color::rgb(0.90, 0.92, 0.96),
            font_size: 13.0,
            line_height: 18.0,
            family: TextFamily::SansSerif,
        },
    );
    let hint = match console.history().len() {
        0 => "Enter 求值 · ↑↓ 历史 · Esc 关闭".to_owned(),
        count => format!("Enter 求值 · ↑↓ 历史（{count}）· Esc 关闭"),
    };
    let hint_width = measurer.measure(&hint, 11.0).width;
    scene.push_text(
        hint,
        Rect::new(
            (panel.max_x() - hint_width - 12.0).max(panel.origin.x + 12.0),
            panel.origin.y + 8.0,
            hint_width + 2.0,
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

    // The transcript: the last lines that fit between the title and the line
    // that is typed into.
    let input_top = panel.max_y() - INPUT;
    let transcript_top = panel.origin.y + HEADER;
    let rows = (((input_top - transcript_top) / LINE).floor() as usize).max(1);
    let start = output.len().saturating_sub(rows);
    let mut y = transcript_top;
    for line in &output[start..] {
        scene.push_text(
            line.clone(),
            Rect::new(panel.origin.x + 12.0, y, (panel.size.width - 24.0).max(1.0), LINE),
            TextStyle {
                clip: panel,
                color: Color::rgb(0.70, 0.75, 0.84),
                font_size: 12.0,
                line_height: LINE,
                family: TextFamily::Monospace,
            },
        );
        y += LINE;
    }

    // The line that is typed into.
    scene.push_quad(
        Rect::new(panel.origin.x, input_top, panel.size.width, 1.0),
        Color::rgb(0.18, 0.20, 0.25),
        viewport,
    );
    let field = console.input().field();
    let prefix = "› ";
    let prefix_width = measurer.measure(prefix, 13.0).width;
    scene.push_text(
        prefix.to_owned(),
        Rect::new(panel.origin.x + 12.0, input_top + 8.0, prefix_width + 2.0, 18.0),
        TextStyle {
            clip: viewport,
            color: Color::rgb(0.30, 0.58, 0.96),
            font_size: 13.0,
            line_height: 18.0,
            family: TextFamily::SansSerif,
        },
    );
    scene.push_text(
        field.text().to_owned(),
        Rect::new(
            panel.origin.x + 12.0 + prefix_width,
            input_top + 8.0,
            (panel.size.width - 24.0 - prefix_width).max(1.0),
            18.0,
        ),
        TextStyle {
            clip: panel,
            color: Color::rgb(0.92, 0.94, 0.97),
            font_size: 13.0,
            line_height: 18.0,
            family: TextFamily::Monospace,
        },
    );
    // The caret sits where the next letter will go.
    let before = &field.text()[..field.caret().min(field.text().len())];
    let caret_x = panel.origin.x + 12.0 + prefix_width + measurer.measure(before, 13.0).width;
    scene.push_quad(
        Rect::new(caret_x, input_top + 8.0, 1.5, 16.0),
        Color::rgb(0.30, 0.58, 0.96),
        viewport,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::keyboard::NamedKey;

    fn named(key: NamedKey) -> Key<&'static str> {
        Key::Named(key)
    }

    fn typed(console: &mut Console, text: &str) {
        for letter in text.chars() {
            let letter = letter.to_string();
            console.handle_key(&Key::Character(letter.as_str()), Some(&letter), false);
        }
    }

    #[test]
    fn enter_asks_the_adapter_what_the_expression_is_worth() {
        let mut console = Console::new();
        typed(&mut console, "total + 1");
        let command = console.handle_key(&named(NamedKey::Enter), None, false);
        assert_eq!(command, ConsoleCommand::Evaluate("total + 1".to_owned()));
        assert_eq!(console.input().field().text(), "", "the line is empty again");
        assert_eq!(console.history(), ["total + 1"]);
    }

    #[test]
    fn an_empty_line_is_not_asked_about() {
        let mut console = Console::new();
        let command = console.handle_key(&named(NamedKey::Enter), None, false);
        assert_eq!(command, ConsoleCommand::None);
        assert!(console.history().is_empty());
    }

    #[test]
    fn the_history_is_walked_with_the_up_and_down_keys() {
        let mut console = Console::new();
        typed(&mut console, "one");
        console.handle_key(&named(NamedKey::Enter), None, false);
        typed(&mut console, "two");
        console.handle_key(&named(NamedKey::Enter), None, false);

        console.handle_key(&named(NamedKey::ArrowUp), None, false);
        assert_eq!(console.input().field().text(), "two");
        console.handle_key(&named(NamedKey::ArrowUp), None, false);
        assert_eq!(console.input().field().text(), "one");
        console.handle_key(&named(NamedKey::ArrowDown), None, false);
        assert_eq!(console.input().field().text(), "two");
        console.handle_key(&named(NamedKey::ArrowDown), None, false);
        assert_eq!(console.input().field().text(), "", "back to a new line");
    }

    #[test]
    fn the_same_expression_twice_is_one_entry_of_the_history() {
        let mut console = Console::new();
        typed(&mut console, "value");
        console.handle_key(&named(NamedKey::Enter), None, false);
        typed(&mut console, "value");
        console.handle_key(&named(NamedKey::Enter), None, false);
        assert_eq!(console.history(), ["value"]);
    }

    #[test]
    fn the_escape_key_closes_the_console() {
        let mut console = Console::new();
        assert_eq!(
            console.handle_key(&named(NamedKey::Escape), None, false),
            ConsoleCommand::Close
        );
    }

    #[test]
    fn a_letter_is_kept_for_the_line_that_is_being_typed() {
        let mut console = Console::new();
        typed(&mut console, "ab");
        let command = console.handle_key(&named(NamedKey::ArrowRight), None, false);
        assert_eq!(command, ConsoleCommand::None);
        assert_eq!(console.input().field().text(), "ab");
    }
}
