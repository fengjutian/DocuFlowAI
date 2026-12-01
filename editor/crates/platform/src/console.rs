//! The console of the debugger.
//!
//! An expression used to be asked for in a box that closed as soon as it was
//! answered: to try three expressions a person opened the box three times,
//! and the answers scrolled away in the panel of the debugger. The console is
//! the same idea kept open: the transcript of what the adapter said, and a
//! line to type into, the way a REPL works.
//!
//! The console owns only its own state — the text that is being typed, the
//! expressions that were typed before, and the names the adapter offered for
//! the text that is being typed. What the adapter said lives in the session of
//! the debugger, and asking the adapter is the window's job: the console says
//! *what* to ask, not how.

use codeweaver_dap::protocol::CompletionItem;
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
/// How many names are shown at once.
const SHOWN_SUGGESTIONS: usize = 6;
/// The height of one name in the list.
const SUGGESTION: f32 = 20.0;
/// How wide the list of the names is.
const SUGGESTION_WIDTH: f32 = 320.0;

/// What the console wants the window to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConsoleCommand {
    /// Nothing outside the console has to happen.
    None,
    /// The console is closed.
    Close,
    /// The adapter is to be asked what this expression is worth.
    Evaluate(String),
    /// The adapter is to be asked what names it offers for this text.
    ///
    /// The names that are in scope are the adapter's business: it is the one
    /// that knows the language of the program. The console says *what* to ask
    /// about, not how.
    AskForCompletions { text: String, column: u32 },
}

/// The console of the debugger.
pub struct Console {
    /// The line that is being typed.
    input: CommandBox,
    /// The expressions that were typed before, the oldest first.
    history: Vec<String>,
    /// The names the adapter offered for the text that is being typed.
    suggestions: Vec<CompletionItem>,
    /// Which of the names is picked.
    picked: usize,
}

impl Console {
    /// A console with nothing typed into it yet.
    pub fn new() -> Self {
        Console {
            input: CommandBox::titled("表达式"),
            history: Vec::new(),
            suggestions: Vec::new(),
            picked: 0,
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

    /// The names the adapter offered, for the window to draw.
    pub fn suggestions(&self) -> &[CompletionItem] {
        &self.suggestions
    }

    /// Which of the names is picked, counted from the first.
    pub fn picked(&self) -> usize {
        self.picked
    }

    /// Puts the names of the adapter into the console.
    ///
    /// The first one is picked: the person is typing, and the name that fits
    /// best is the one that is offered first.
    pub fn set_suggestions(&mut self, suggestions: Vec<CompletionItem>) {
        self.suggestions = suggestions;
        self.picked = 0;
    }

    /// Takes the names away.
    pub fn close_suggestions(&mut self) {
        self.suggestions.clear();
        self.picked = 0;
    }

    /// Moves the pick one name down or one name up.
    ///
    /// The list is short: the pick goes round when it comes to an end.
    pub fn move_the_pick(&mut self, down: bool) {
        if self.suggestions.is_empty() {
            return;
        }
        let count = self.suggestions.len();
        self.picked = if down {
            (self.picked + 1) % count
        } else {
            (self.picked + count - 1) % count
        };
    }

    /// Puts the picked name into the line, in place of the word it replaces.
    ///
    /// Returns whether something was put in.
    pub fn accept_the_pick(&mut self) -> bool {
        let Some(item) = self.suggestions.get(self.picked) else {
            return false;
        };
        let text = item.insert_text().to_owned();
        let (start, length) = match item.replaced_word() {
            Some((start, length)) => {
                // The adapter says where the word is: the places are counted
                // in UTF-16 code units, and the text of the editor is bytes.
                let text = self.input.field().text();
                let begin = byte_of_utf16(text, start as usize);
                let end = byte_of_utf16(text, (start + length) as usize);
                (begin, end.saturating_sub(begin))
            }
            None => {
                // The adapter did not say: the word before the caret is it.
                let (start, length) = word_before_the_caret(self.input.field());
                (start, length)
            }
        };
        self.input.replace(start, length, &text);
        self.close_suggestions();
        true
    }

    /// The text to ask the adapter about, and where the caret is in it.
    ///
    /// Nothing means there is nothing worth asking about: the person has not
    /// started a word yet, and the adapter would answer with every name in
    /// scope, which is of no help to anybody.
    pub fn what_to_ask(&self) -> Option<(String, u32)> {
        let field = self.input.field();
        let text = field.text();
        let caret = field.caret().min(text.len());
        let before = &text[..caret];
        let last = before.chars().last()?;
        if !(last.is_alphanumeric() || last == '_' || last == '.') {
            return None;
        }
        // The place of the caret is counted in UTF-16 code units, from one:
        // the editor said so in the hello.
        Some((text.to_owned(), utf16_units(before) as u32 + 1))
    }

    /// Puts text into the line, the way an input method does.
    ///
    /// The names that fit the new text are asked for again.
    pub fn type_text(&mut self, text: &str) -> ConsoleCommand {
        self.input.type_text(text);
        self.ask_again()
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
            Key::Named(NamedKey::Escape) => {
                // The list of the names is closed first: the console is under
                // it, and it is the one that is left.
                if !self.suggestions.is_empty() {
                    self.close_suggestions();
                    return ConsoleCommand::None;
                }
                return ConsoleCommand::Close;
            }
            Key::Named(NamedKey::Tab) => {
                // The picked name goes into the line, in place of the word it
                // replaces.
                if self.accept_the_pick() {
                    return ConsoleCommand::None;
                }
            }
            Key::Named(NamedKey::Enter) => {
                let expression = self.input.text().trim().to_owned();
                self.close_suggestions();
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
                // While the names are there, the keys move in the list: the
                // history is for when there are none.
                if !self.suggestions.is_empty() {
                    self.move_the_pick(false);
                    return ConsoleCommand::None;
                }
                if let Some(expression) = self.input.previous(&self.history) {
                    self.input.set_text(&expression);
                }
                return ConsoleCommand::None;
            }
            Key::Named(NamedKey::ArrowDown) => {
                if !self.suggestions.is_empty() {
                    self.move_the_pick(true);
                    return ConsoleCommand::None;
                }
                if let Some(expression) = self.input.next(&self.history) {
                    self.input.set_text(&expression);
                }
                return ConsoleCommand::None;
            }
            _ => {}
        }
        let before = self.input.text().to_owned();
        self.input.handle_key(key, text, control);
        if self.input.text() == before {
            return ConsoleCommand::None;
        }
        self.ask_again()
    }

    /// Asks for the names that fit the text that is being typed.
    ///
    /// The text changed, so the names that were there are of no use any more:
    /// they are taken away, and the new ones are asked for.
    fn ask_again(&mut self) -> ConsoleCommand {
        match self.what_to_ask() {
            Some((text, column)) => ConsoleCommand::AskForCompletions { text, column },
            None => {
                self.close_suggestions();
                ConsoleCommand::None
            }
        }
    }
}

impl Default for Console {
    fn default() -> Self {
        Self::new()
    }
}

/// The word before the caret, and how long it is.
///
/// The place is in bytes: it is where the word is in the text.
fn word_before_the_caret(field: &crate::rename::RenameBox) -> (usize, usize) {
    let text = field.text();
    let caret = field.caret().min(text.len());
    let before = &text[..caret];
    let start = before
        .char_indices()
        .rev()
        .find(|(_, character)| !is_part_of_a_word(*character))
        .map(|(index, character)| index + character.len_utf8())
        .unwrap_or(0);
    (start, before.len() - start)
}

/// Whether a character is part of a word.
fn is_part_of_a_word(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// How many UTF-16 code units the text has.
///
/// The protocol counts the places in UTF-16 code units, and the text of the
/// editor is bytes: the two are not the same.
fn utf16_units(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// The place in the text that is the given number of UTF-16 code units in.
fn byte_of_utf16(text: &str, units: usize) -> usize {
    let mut counted = 0;
    for (index, character) in text.char_indices() {
        if counted >= units {
            return index;
        }
        counted += character.len_utf16();
    }
    text.len()
}

/// The first of the names that are shown.
///
/// The list is longer than the room there is: the picked name has to stay in
/// sight.
fn first_shown(suggestions: &[CompletionItem], picked: usize) -> usize {
    let shown = suggestions.len().min(SHOWN_SUGGESTIONS);
    picked
        .saturating_sub(shown.saturating_sub(1))
        .min(suggestions.len() - shown)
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
    let hint = match (console.suggestions().is_empty(), console.history().len()) {
        // While the names are there, the keys move in the list: the hint has
        // to say so, or the person walks the history by accident.
        (false, _) => "↑↓ 挑名字 · Tab 填进去 · Esc 关掉".to_owned(),
        (true, 0) => "Enter 求值 · ↑↓ 历史 · Esc 关闭".to_owned(),
        (true, count) => format!("Enter 求值 · ↑↓ 历史（{count}）· Esc 关闭"),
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

    // The names the adapter offered are over the line that is typed into:
    // the panel has no room under it.
    draw_suggestions(scene, viewport, panel, input_top, console, measurer);
}

/// Draws the list of the names the adapter offered.
///
/// The list is over the line that is typed into, and the name that is picked
/// is the one that is marked.
fn draw_suggestions(
    scene: &mut FrameScene,
    viewport: Rect,
    panel: Rect,
    input_top: f32,
    console: &Console,
    measurer: &mut dyn TextMeasurer,
) {
    let suggestions = console.suggestions();
    if suggestions.is_empty() {
        return;
    }
    let shown = suggestions.len().min(SHOWN_SUGGESTIONS);
    let first = first_shown(suggestions, console.picked());
    let height = shown as f32 * SUGGESTION + 4.0;
    let bottom = (input_top - 2.0).max(panel.origin.y + HEADER);
    let top = (bottom - height).max(panel.origin.y + HEADER);
    let list = Rect::new(
        panel.origin.x + 12.0,
        top,
        SUGGESTION_WIDTH.min(panel.size.width - 24.0).max(1.0),
        bottom - top,
    );
    scene.push_quad(list, Color::rgb(0.13, 0.15, 0.19), viewport);

    for (index, item) in suggestions.iter().skip(first).take(shown).enumerate() {
        let number = first + index;
        let y = list.origin.y + 2.0 + index as f32 * SUGGESTION;
        if number == console.picked() {
            scene.push_quad(
                Rect::new(list.origin.x + 1.0, y, list.size.width - 2.0, SUGGESTION),
                Color::rgb(0.20, 0.28, 0.42),
                viewport,
            );
        }
        scene.push_text(
            item.label.clone(),
            Rect::new(
                list.origin.x + 8.0,
                y + 3.0,
                (list.size.width - 90.0).max(1.0),
                16.0,
            ),
            TextStyle {
                clip: list,
                color: Color::rgb(0.92, 0.94, 0.97),
                font_size: 13.0,
                line_height: 16.0,
                family: TextFamily::Monospace,
            },
        );
        // What kind of thing it is, at the end of the row.
        if let Some(kind) = item.kind.as_ref() {
            let width = measurer.measure(kind, 11.0).width;
            scene.push_text(
                kind.clone(),
                Rect::new(list.max_x() - width - 8.0, y + 4.0, width + 2.0, 16.0),
                TextStyle {
                    clip: list,
                    color: Color::rgb(0.50, 0.55, 0.64),
                    font_size: 11.0,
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
    use winit::keyboard::NamedKey;

    fn named(key: NamedKey) -> Key<&'static str> {
        Key::Named(key)
    }

    fn typed(console: &mut Console, text: &str) -> ConsoleCommand {
        let mut command = ConsoleCommand::None;
        for letter in text.chars() {
            let letter = letter.to_string();
            command = console.handle_key(&Key::Character(letter.as_str()), Some(&letter), false);
        }
        command
    }

    /// A name the adapter offers.
    fn offered(label: &str, kind: &str, start: u32, length: u32) -> CompletionItem {
        CompletionItem {
            label: label.to_owned(),
            text: None,
            kind: Some(kind.to_owned()),
            start: Some(start),
            length: Some(length),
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

    #[test]
    fn the_adapter_is_asked_when_a_word_is_being_typed() {
        let mut console = Console::new();
        let command = typed(&mut console, "tot");
        assert_eq!(
            command,
            ConsoleCommand::AskForCompletions {
                text: "tot".to_owned(),
                column: 4,
            },
            "the text and the place of the caret go with the question"
        );
    }

    #[test]
    fn nothing_is_asked_when_the_person_has_not_started_a_word() {
        let mut console = Console::new();
        // A space is not a word: the adapter would answer with every name in
        // scope, which is of no help to anybody.
        let command = console.handle_key(&named(NamedKey::Space), None, false);
        assert_eq!(command, ConsoleCommand::None);
    }

    #[test]
    fn a_dot_is_asked_about_too() {
        let mut console = Console::new();
        // After a dot the names of what the dot names are the ones on offer.
        let command = typed(&mut console, "greeting.");
        assert_eq!(
            command,
            ConsoleCommand::AskForCompletions {
                text: "greeting.".to_owned(),
                column: 10,
            }
        );
    }

    #[test]
    fn the_place_of_the_caret_is_the_place_in_the_text() {
        let mut console = Console::new();
        typed(&mut console, "tot");
        // The caret goes one to the left, and a letter goes in there.
        console.handle_key(&named(NamedKey::ArrowLeft), None, false);
        let command = console.handle_key(&Key::Character("x"), Some("x"), false);
        assert_eq!(
            command,
            ConsoleCommand::AskForCompletions {
                text: "toxt".to_owned(),
                column: 4,
            }
        );
    }

    #[test]
    fn the_names_of_the_adapter_are_shown() {
        let mut console = Console::new();
        console.set_suggestions(vec![
            offered("total", "field", 0, 3),
            offered("totally", "field", 0, 3),
        ]);
        assert_eq!(console.suggestions().len(), 2);
        assert_eq!(console.picked(), 0, "the first name is picked");
    }

    #[test]
    fn the_pick_moves_with_the_up_and_down_keys() {
        let mut console = Console::new();
        console.set_suggestions(vec![
            offered("total", "field", 0, 3),
            offered("totally", "field", 0, 3),
        ]);

        let command = console.handle_key(&named(NamedKey::ArrowDown), None, false);
        assert_eq!(command, ConsoleCommand::None);
        assert_eq!(console.picked(), 1);

        console.handle_key(&named(NamedKey::ArrowUp), None, false);
        assert_eq!(console.picked(), 0);
        // The list is short: the pick goes round when it comes to an end.
        console.handle_key(&named(NamedKey::ArrowUp), None, false);
        assert_eq!(console.picked(), 1);
    }

    #[test]
    fn the_history_is_not_walked_while_the_names_are_there() {
        let mut console = Console::new();
        typed(&mut console, "one");
        console.handle_key(&named(NamedKey::Enter), None, false);
        console.set_suggestions(vec![offered("total", "field", 0, 3)]);

        console.handle_key(&named(NamedKey::ArrowUp), None, false);
        assert_eq!(
            console.input().field().text(),
            "",
            "the text is not the history: the names are there"
        );
    }

    #[test]
    fn the_picked_name_replaces_the_word_it_is_asked_about() {
        let mut console = Console::new();
        typed(&mut console, "x = tot");
        console.set_suggestions(vec![offered("total", "field", 4, 3)]);

        let command = console.handle_key(&named(NamedKey::Tab), None, false);
        assert_eq!(command, ConsoleCommand::None);
        assert_eq!(
            console.input().field().text(),
            "x = total",
            "the word is replaced, not added to"
        );
        assert!(console.suggestions().is_empty(), "the list is closed");
    }

    #[test]
    fn the_name_replaces_the_word_when_the_adapter_says_nothing_about_it() {
        let mut console = Console::new();
        typed(&mut console, "tot");
        console.set_suggestions(vec![CompletionItem {
            label: "total".to_owned(),
            text: None,
            kind: None,
            start: None,
            length: None,
        }]);

        console.handle_key(&named(NamedKey::Tab), None, false);
        assert_eq!(console.input().field().text(), "total");
    }

    #[test]
    fn the_tab_key_does_nothing_when_there_are_no_names() {
        let mut console = Console::new();
        typed(&mut console, "tot");
        let command = console.handle_key(&named(NamedKey::Tab), None, false);
        assert_eq!(command, ConsoleCommand::None);
        assert_eq!(console.input().field().text(), "tot");
    }

    #[test]
    fn the_escape_key_closes_the_names_first() {
        let mut console = Console::new();
        console.set_suggestions(vec![offered("total", "field", 0, 3)]);

        assert_eq!(
            console.handle_key(&named(NamedKey::Escape), None, false),
            ConsoleCommand::None,
            "the list is under the console: it is closed first"
        );
        assert!(console.suggestions().is_empty());
        assert_eq!(
            console.handle_key(&named(NamedKey::Escape), None, false),
            ConsoleCommand::Close
        );
    }

    #[test]
    fn the_names_are_asked_for_again_when_the_text_changes() {
        let mut console = Console::new();
        typed(&mut console, "tot");
        console.set_suggestions(vec![offered("total", "field", 0, 3)]);

        let command = console.handle_key(&Key::Character("a"), Some("a"), false);
        assert_eq!(
            command,
            ConsoleCommand::AskForCompletions {
                text: "tota".to_owned(),
                column: 5,
            }
        );
    }

    #[test]
    fn the_names_are_gone_when_the_word_is_over() {
        let mut console = Console::new();
        typed(&mut console, "tot");
        console.set_suggestions(vec![offered("total", "field", 0, 3)]);

        // A space ends the word: the names of the word are of no use.
        let command = console.handle_key(&named(NamedKey::Space), None, false);
        assert_eq!(command, ConsoleCommand::None);
        assert!(console.suggestions().is_empty());
    }
}
