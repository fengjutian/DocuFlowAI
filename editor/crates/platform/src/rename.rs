//! The box that asks for the new name of a thing.
//!
//! The name is settled before the language server is asked to do the
//! renaming: the user may want to change it again, and the server should
//! only be troubled once the name is what the user wants.
//!
//! The box knows which name it is about, so that the editor can say where
//! the name is in the document without keeping that in two places.

use codeweaver_lsp::protocol::WorkspaceEdit;
use codeweaver_text::Buffer;
use winit::keyboard::{Key, NamedKey};

/// What a rename is about to change.
///
/// The user is told this **before** anything is changed: a rename that
/// touches thirty places in six files is not something that should happen
/// because somebody pressed a key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RenameSummary {
    /// The files that change, by their name.
    pub files: Vec<String>,
    /// How many places change in all.
    pub places: usize,
}

impl RenameSummary {
    /// What the summary says, in words.
    pub fn say(&self, old_name: &str, new_name: &str) -> String {
        if self.files.is_empty() {
            return format!("没有地方要改成 {new_name}");
        }
        let mut text = format!("要把 {old_name} 改成 {new_name}：");
        text.push_str(&format!("{} 个文件，{} 处", self.files.len(), self.places));
        if self.files.len() <= 4 {
            text.push_str(&format!("（{}）", self.files.join("、")));
        }
        text
    }
}

/// Says what a rename is about to change.
///
/// The files are named by their own name, not by their address: a person
/// cannot do anything with a URI.
pub fn summary_of(edit: &WorkspaceEdit) -> RenameSummary {
    let files: Vec<String> = edit.files().iter().map(|uri| name_of(uri)).collect();
    let places: usize = edit
        .files()
        .iter()
        .map(|uri| edit.edits_of(uri).len())
        .sum();
    RenameSummary { files, places }
}

/// The name of a file, as the summary says it.
fn name_of(uri: &str) -> String {
    match codeweaver_lsp::protocol::uri_to_path(uri) {
        Some(path) => path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| path.to_string_lossy().to_string()),
        None => uri.to_owned(),
    }
}

/// The box that asks for the new name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RenameBox {
    /// The name as it is now.
    original: String,
    /// The name as the user has it.
    current: String,
    /// Where the caret is in the name, counted in bytes.
    caret: usize,
    /// The byte offset where the name starts in the document.
    start: usize,
    /// What the box is asking for, when it is not a name.
    ///
    /// A box that asks for a name says so by itself; a box that asks for
    /// something else says what that is.
    title: Option<String>,
}

impl RenameBox {
    /// Opens the box with the name as it is now.
    ///
    /// `start` is where the name begins in the document: the place the
    /// language server is asked about.
    pub fn new(original: impl Into<String>, start: usize) -> Self {
        let original = original.into();
        let caret = original.len();
        RenameBox {
            current: original.clone(),
            original,
            caret,
            start,
            title: None,
        }
    }

    /// Opens a box that asks for a text that is not a name.
    ///
    /// The message of a commit is such a text: the box is the same one, it
    /// just asks for something else.
    pub fn message(title: impl Into<String>) -> Self {
        RenameBox {
            original: String::new(),
            current: String::new(),
            caret: 0,
            start: 0,
            title: Some(title.into()),
        }
    }

    /// What the box is asking for, in words.
    pub fn title(&self) -> String {
        match self.title.as_ref() {
            Some(title) => title.clone(),
            None => format!("把 {} 改名为", self.original()),
        }
    }

    /// The name as it is now.
    pub fn original(&self) -> &str {
        &self.original
    }

    /// The name as the user has it.
    pub fn text(&self) -> &str {
        &self.current
    }

    /// Where the name starts in the document.
    pub fn start(&self) -> usize {
        self.start
    }

    /// Where the caret is in the name.
    pub fn caret(&self) -> usize {
        self.caret
    }

    /// Whether the name is still the one it was.
    pub fn is_unchanged(&self) -> bool {
        self.current == self.original
    }

    /// Adds text at the caret.
    pub fn type_text(&mut self, text: &str) {
        self.current.insert_str(self.caret, text);
        self.caret += text.len();
    }

    /// Removes the character before the caret.
    pub fn backspace(&mut self) {
        if self.caret == 0 {
            return;
        }
        let start = self.previous_boundary(self.caret);
        self.current.replace_range(start..self.caret, "");
        self.caret = start;
    }

    /// Removes the character at the caret.
    pub fn delete(&mut self) {
        if self.caret >= self.current.len() {
            return;
        }
        let end = self.next_boundary(self.caret);
        self.current.replace_range(self.caret..end, "");
    }

    /// Moves the caret one character to the left.
    pub fn left(&mut self) {
        if self.caret == 0 {
            return;
        }
        self.caret = self.previous_boundary(self.caret);
    }

    /// Moves the caret one character to the right.
    pub fn right(&mut self) {
        if self.caret >= self.current.len() {
            return;
        }
        self.caret = self.next_boundary(self.caret);
    }

    /// Puts other text into the box.
    ///
    /// The caret goes to the end of the new text: the text is something the
    /// user is looking at, and the caret is where they go on from there.
    pub fn set_text(&mut self, text: &str) {
        self.current = text.to_owned();
        self.caret = self.current.len();
    }

    /// Replaces a part of the text with something else.
    ///
    /// `start` and `length` say which part of the text is to be replaced, and
    /// they are counted in bytes. A place that is not there is not replaced:
    /// the text is the person's, and half of it is better than none of it.
    ///
    /// The caret goes to the end of what was put in: the text is something the
    /// user is looking at, and the caret is where they go on from there.
    pub fn replace(&mut self, start: usize, length: usize, text: &str) {
        if start > self.current.len() {
            // The place is past the end of the text: there is nothing to
            // replace, and the text stays as it is.
            return;
        }
        let start = self.back_to_a_boundary(start);
        let end = self.back_to_a_boundary((start + length).min(self.current.len()));
        self.current.replace_range(start..end, text);
        self.caret = start + text.len();
    }

    /// Moves a place back to the start of the character it is in.
    ///
    /// A place in the middle of a character is not a place: the text is cut
    /// at the places between the characters, and nowhere else.
    fn back_to_a_boundary(&self, place: usize) -> usize {
        if place >= self.current.len() {
            return self.current.len();
        }
        let mut place = place;
        while place > 0 && !self.current.is_char_boundary(place) {
            place -= 1;
        }
        place
    }

    /// Gives a key to the box.
    ///
    /// The keys that move the caret and change the text are the ones of the
    /// box. Anything else is not the box's, and the caller decides what to
    /// do with it.
    ///
    /// `control` says whether the control key is held: a key with it is
    /// not text, and text must not land in the box because of it.
    ///
    /// Returns whether the key was one of the box's.
    pub fn handle_key<T: AsRef<str>>(
        &mut self,
        key: &Key<T>,
        text: Option<&str>,
        control: bool,
    ) -> bool {
        match key {
            Key::Named(NamedKey::Backspace) => self.backspace(),
            Key::Named(NamedKey::Delete) => self.delete(),
            Key::Named(NamedKey::ArrowLeft) => self.left(),
            Key::Named(NamedKey::ArrowRight) => self.right(),
            Key::Named(NamedKey::Home) => self.home(),
            Key::Named(NamedKey::End) => self.end(),
            // The window system names the space bar instead of making it a
            // character: without this arm the space would fall through to
            // the document behind the box.
            Key::Named(NamedKey::Space) => self.type_text(" "),
            Key::Character(character) if !control => {
                let character = character.as_ref();
                if character.chars().any(char::is_control) {
                    // The key did not produce text of its own; the text of the
                    // event is what the user typed.
                    match text.filter(|typed| !typed.chars().any(char::is_control)) {
                        Some(typed) => self.type_text(typed),
                        // Nothing was typed at all: this key is not the box's.
                        None => return false,
                    }
                } else {
                    self.type_text(character);
                }
            }
            _ => return false,
        }
        true
    }

    /// Moves the caret to the beginning of the name.
    pub fn home(&mut self) {
        self.caret = 0;
    }

    /// Moves the caret to the end of the name.
    pub fn end(&mut self) {
        self.caret = self.current.len();
    }

    /// The place before the given one that is between two characters.
    fn previous_boundary(&self, place: usize) -> usize {
        let mut start = place.saturating_sub(1);
        while start > 0 && !self.current.is_char_boundary(start) {
            start -= 1;
        }
        start
    }

    /// The place after the given one that is between two characters.
    fn next_boundary(&self, place: usize) -> usize {
        let mut end = place + 1;
        while end < self.current.len() && !self.current.is_char_boundary(end) {
            end += 1;
        }
        end.min(self.current.len())
    }
}

/// The name that is under the caret, and where it is.
///
/// The name is the run of letters, digits and underscores around the caret:
/// the same thing a completion replaces. The caret may be in the middle of
/// the name or at its end; either way the whole name is found.
///
/// Returns the byte range of the name in the document, or nothing when the
/// caret is not on a name at all.
pub fn word_at_caret(buffer: &Buffer, caret: usize) -> Option<(usize, usize)> {
    let line = buffer.line_of_offset(caret);
    let text = buffer.line_text(line);
    let start = buffer.line_range(line).start.0;
    let caret = caret.min(start + text.len());
    let column = caret - start;
    // The caret is between two characters, so the text in front of it can be
    // cut there.
    let column = text
        .char_indices()
        .map(|(index, _)| index)
        .take_while(|index| *index <= column)
        .last()
        .unwrap_or(0);
    let column = if column > text.len() { text.len() } else { column };

    let is_name_character =
        |character: char| character.is_alphanumeric() || character == '_';

    let mut left = column;
    for (index, character) in text[..column].char_indices().rev() {
        if !is_name_character(character) {
            break;
        }
        left = index;
    }
    let mut right = column;
    for (index, character) in text[column..].char_indices() {
        if !is_name_character(character) {
            break;
        }
        // The index is counted from the caret, so the place in the line is
        // the caret plus it.
        right = column + index + character.len_utf8();
    }
    if left == right {
        return None;
    }
    Some((start + left, start + right))
}

#[cfg(test)]
mod tests {
    use super::*;
    use codeweaver_lsp::protocol::{Position, Range, TextEdit};

    #[test]
    fn a_part_of_the_text_is_replaced() {
        let mut box_ = RenameBox::message("名字");
        box_.set_text("x = tot");
        box_.replace(4, 3, "total");
        assert_eq!(box_.text(), "x = total");
        assert_eq!(box_.caret(), 9, "the caret goes after what was put in");
    }

    #[test]
    fn a_part_that_is_not_there_is_not_replaced() {
        let mut box_ = RenameBox::message("名字");
        box_.set_text("total");
        // The text is shorter than the place that is named: the text stays.
        box_.replace(40, 3, "sum");
        assert_eq!(box_.text(), "total");
    }

    #[test]
    fn the_name_under_the_caret_is_found() {
        let buffer = Buffer::new("let value = 1;\n");
        // The caret is in the middle of "value".
        let (start, end) = word_at_caret(&buffer, 6).expect("there is a name");
        assert_eq!((start, end), (4, 9));
    }

    #[test]
    fn the_name_is_found_when_the_caret_is_at_its_end() {
        let buffer = Buffer::new("let value = 1;\n");
        let (start, end) = word_at_caret(&buffer, 9).expect("there is a name");
        assert_eq!((start, end), (4, 9));
    }

    #[test]
    fn there_is_no_name_where_there_is_none() {
        let buffer = Buffer::new("let value = 1;\n");
        // The caret is in front of the equals sign.
        assert_eq!(word_at_caret(&buffer, 10), None);
        // The caret is between two words.
        let buffer = Buffer::new("let  value = 1;\n");
        assert_eq!(word_at_caret(&buffer, 4), None);
    }

    #[test]
    fn a_name_with_underscores_and_digits_is_one_name() {
        let buffer = Buffer::new("let my_value2 = 1;\n");
        let (start, end) = word_at_caret(&buffer, 6).expect("there is a name");
        assert_eq!((start, end), (4, 13));
    }

    #[test]
    fn the_box_starts_with_the_name_as_it_is() {
        let box_ = RenameBox::new("value", 4);
        assert_eq!(box_.text(), "value");
        assert_eq!(box_.original(), "value");
        assert_eq!(box_.start(), 4);
        assert!(box_.is_unchanged());
    }

    #[test]
    fn typing_changes_the_name_and_where_the_caret_is() {
        let mut box_ = RenameBox::new("value", 0);
        box_.type_text("s");
        assert_eq!(box_.text(), "values");
        assert_eq!(box_.caret(), 6);
        assert!(!box_.is_unchanged());
    }

    #[test]
    fn the_caret_can_go_back_and_forth_in_the_name() {
        let mut box_ = RenameBox::new("value", 0);
        box_.left();
        assert_eq!(box_.caret(), 4);
        box_.home();
        assert_eq!(box_.caret(), 0);
        box_.right();
        assert_eq!(box_.caret(), 1);
        box_.end();
        assert_eq!(box_.caret(), 5);
    }

    #[test]
    fn the_name_can_be_edited_in_the_middle() {
        let mut box_ = RenameBox::new("value", 0);
        box_.left();
        box_.type_text("s");
        assert_eq!(box_.text(), "valuse");
        box_.backspace();
        assert_eq!(box_.text(), "value");
        assert_eq!(box_.caret(), 4);
    }

    #[test]
    fn nothing_happens_at_the_ends_of_the_name() {
        let mut box_ = RenameBox::new("value", 0);
        box_.home();
        box_.backspace();
        assert_eq!(box_.text(), "value");
        box_.left();
        assert_eq!(box_.caret(), 0);
        box_.end();
        box_.delete();
        assert_eq!(box_.text(), "value");
    }

    #[test]
    fn a_name_with_a_character_outside_the_basic_plane_survives_the_edits() {
        let mut box_ = RenameBox::new("a😀b", 0);
        box_.left();
        box_.backspace();
        assert_eq!(box_.text(), "ab");
        assert_eq!(box_.caret(), 1);
    }

    #[test]
    fn the_space_bar_goes_into_the_box() {
        let mut box_ = RenameBox::new("value", 0);
        // The window system names the space bar: it is not a character, and
        // the box has to take it anyway.
        assert!(box_.handle_key(&Key::<&str>::Named(NamedKey::Space), None, false));
        assert_eq!(box_.text(), "value ");
        assert_eq!(box_.caret(), 6);
    }

    /// A change that renames a thing in two files.
    fn a_rename() -> WorkspaceEdit {
        let mut edit = WorkspaceEdit::default();
        edit.changes.insert(
            "file:///C:/work/one.rs".to_owned(),
            vec![TextEdit {
                range: Range {
                    start: Position::new(0, 0),
                    end: Position::new(0, 1),
                },
                new_text: "two".to_owned(),
            }],
        );
        edit.changes.insert(
            "file:///C:/work/two.rs".to_owned(),
            vec![
                TextEdit {
                    range: Range {
                        start: Position::new(2, 0),
                        end: Position::new(2, 1),
                    },
                    new_text: "two".to_owned(),
                },
                TextEdit {
                    range: Range {
                        start: Position::new(5, 0),
                        end: Position::new(5, 1),
                    },
                    new_text: "two".to_owned(),
                },
            ],
        );
        edit
    }

    #[test]
    fn a_summary_says_which_files_change_and_how_many_places() {
        let summary = summary_of(&a_rename());
        assert_eq!(summary.files, vec!["one.rs".to_owned(), "two.rs".to_owned()]);
        assert_eq!(summary.places, 3);
    }

    #[test]
    fn a_summary_says_what_is_about_to_happen() {
        let summary = summary_of(&a_rename());
        let said = summary.say("one", "two");
        assert!(said.contains("one"), "got {said}");
        assert!(said.contains("two"), "got {said}");
        assert!(said.contains("2 个文件"), "got {said}");
        assert!(said.contains("3 处"), "got {said}");
    }

    #[test]
    fn a_summary_of_nothing_says_that_there_is_nothing() {
        let summary = summary_of(&WorkspaceEdit::default());
        assert_eq!(summary.places, 0);
        assert!(summary.say("one", "two").contains("没有地方"), "got a summary");
    }
}
