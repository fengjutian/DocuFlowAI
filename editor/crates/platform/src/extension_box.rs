//! The box that asks which extension goes away.
//!
//! "Uninstall an extension" cannot be answered by a name that is already
//! known: several extensions may be installed, and the person has to pick
//! one. The box lists them, and the picked one is the one that goes.
//!
//! Taking something away is not like switching it off, so the box says it
//! **twice**: the first time the person hears which folder is about to be
//! deleted, and only the second time is it deleted. A box that deletes on the
//! first keystroke is a box that a person cannot stop halfway through.
//!
//! The box is a thing of its own: it has no window in it, and it does not
//! know what happens to the extension that is picked.

use std::path::PathBuf;

/// One extension, as the box shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionItem {
    /// The id the extension is known by: `publisher.name`.
    pub id: String,
    /// The name the person reads.
    pub name: String,
    /// The version it says about itself.
    pub version: String,
    /// Where it lives on disk.
    pub folder: PathBuf,
    /// Whether the editor may take this one away.
    ///
    /// An extension of the project is the person's own source: it is not
    /// deleted, and the box says so.
    pub removable: bool,
}

/// The box that asks which extension is taken away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionBox {
    /// The extensions that are installed, in the order they are shown.
    items: Vec<ExtensionItem>,
    /// Which one is picked, counted from the first one.
    selected: usize,
    /// Whether the box has already said what is about to happen.
    said_again: bool,
}

impl ExtensionBox {
    /// Opens the box with the extensions that are installed.
    pub fn new(items: Vec<ExtensionItem>) -> Self {
        ExtensionBox {
            items,
            selected: 0,
            said_again: false,
        }
    }

    /// The extensions the box shows.
    pub fn items(&self) -> &[ExtensionItem] {
        &self.items
    }

    /// Which one is picked, counted from the first one.
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// The one that is picked.
    pub fn selected_item(&self) -> Option<&ExtensionItem> {
        self.items.get(self.selected)
    }

    /// Whether the box has already said what is about to happen.
    pub fn said_again(&self) -> bool {
        self.said_again
    }

    /// Says it again: the person has been told what is about to happen, and
    /// the next time they press the key it happens.
    pub fn say_it_again(&mut self) {
        self.said_again = true;
    }

    /// Picks the one after this one.
    ///
    /// The last one is the end of the list: there is nothing after it.
    pub fn select_next(&mut self) {
        if self.selected + 1 < self.items.len() {
            self.selected += 1;
            // What was said was said about the one that was picked: picking
            // another one starts the saying over.
            self.said_again = false;
        }
    }

    /// Picks the one before this one.
    ///
    /// The first one is the beginning of the list: there is nothing before it.
    pub fn select_previous(&mut self) {
        if self.selected > 0 {
            self.selected -= 1;
            self.said_again = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An extension in the box.
    fn an_item(name: &str, removable: bool) -> ExtensionItem {
        ExtensionItem {
            id: format!("codeweaver.{name}"),
            name: name.to_owned(),
            version: "1.0.0".to_owned(),
            folder: PathBuf::from(format!("C:/ext/{name}")),
            removable,
        }
    }

    /// A box with two extensions in it.
    fn a_box() -> ExtensionBox {
        ExtensionBox::new(vec![an_item("one", true), an_item("two", false)])
    }

    #[test]
    fn a_new_box_picks_the_first_extension() {
        let box_ = a_box();
        assert_eq!(box_.selected(), 0);
        assert_eq!(
            box_.selected_item().map(|item| item.name.as_str()),
            Some("one")
        );
    }

    #[test]
    fn the_extension_after_the_one_that_is_picked_is_picked() {
        let mut box_ = a_box();
        box_.select_next();
        assert_eq!(
            box_.selected_item().map(|item| item.name.as_str()),
            Some("two")
        );
    }

    #[test]
    fn the_end_of_the_list_is_the_end() {
        let mut box_ = a_box();
        box_.select_next();
        box_.select_next();
        assert_eq!(box_.selected(), 1, "there is nothing after the last one");
        box_.select_previous();
        box_.select_previous();
        assert_eq!(box_.selected(), 0, "there is nothing before the first one");
    }

    #[test]
    fn a_box_with_one_extension_in_it_stays_where_it_is() {
        let mut box_ = ExtensionBox::new(vec![an_item("one", true)]);
        box_.select_previous();
        assert_eq!(box_.selected(), 0);
        box_.select_next();
        assert_eq!(box_.selected(), 0);
    }

    #[test]
    fn a_box_with_nothing_in_it_picks_nothing() {
        let box_ = ExtensionBox::new(Vec::new());
        assert!(box_.selected_item().is_none());
        assert!(box_.items().is_empty());
    }

    #[test]
    fn what_was_said_is_remembered_until_another_one_is_picked() {
        let mut box_ = a_box();
        assert!(!box_.said_again());
        box_.say_it_again();
        assert!(box_.said_again());

        // Picking another extension starts over: the thing that was said was
        // said about the other one.
        box_.select_next();
        assert!(!box_.said_again(), "got {:?}", box_.said_again());
    }

    #[test]
    fn an_extension_of_the_project_is_marked_as_one_that_stays() {
        let box_ = a_box();
        assert!(box_.items()[0].removable);
        assert!(
            !box_.items()[1].removable,
            "an extension of the project is not taken away"
        );
    }
}
