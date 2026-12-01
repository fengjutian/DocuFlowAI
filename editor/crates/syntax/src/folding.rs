//! Finding the parts of a document that can be folded.
//!
//! A fold hides a piece of the document: everything from the end of the first
//! line of a region to the end of its last line. Which regions there are is a
//! question about the **syntax tree**, not about counting braces: a region is
//! a node that spans more than one line.
//!
//! The tree is already there — the highlighter parsed the document to colour
//! it — so the regions come from the same tree, on the same thread, and they
//! cost nothing extra.

use std::ops::Range;

use tree_sitter::{Node, Tree};

use crate::Syntax;

/// A region of the document that can be folded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Foldable {
    /// The byte offset where the region begins.
    ///
    /// This is what tells one region from another: the tree is parsed again
    /// after every change, so the offsets move, but a region that is folded
    /// keeps its place in the document.
    pub origin: usize,
    /// The line the region starts on, counting from zero.
    pub line: usize,
    /// The last line of the region.
    pub end_line: usize,
    /// The byte offset where the folded part begins: the end of the first line.
    pub start: usize,
    /// The byte offset where the folded part ends: the end of the last line.
    pub end: usize,
}

/// The regions of the text that can be folded.
///
/// `range` is the part of the text that is on screen: a region that starts
/// outside it has no arrow next to it, so it is of no use here.
pub fn foldables_of(text: &str, tree: &Tree, range: Range<usize>) -> Vec<Foldable> {
    let mut found: Vec<Foldable> = Vec::new();
    // The line of the region that was found last. The tree is walked in the
    // order of the document, so the lines do not go backwards.
    let mut last_line: Option<usize> = None;
    let mut cursor = tree.walk();
    loop {
        let node = cursor.node();
        if let Some(foldable) = foldable_of(text, node, &range)
            && last_line != Some(foldable.line)
        {
            // Two regions that start on the same line are one arrow: the
            // outermost one is the one that is found first, and it is the one
            // that hides the most.
            last_line = Some(foldable.line);
            found.push(foldable);
        }
        if cursor.goto_first_child() {
            continue;
        }
        loop {
            if cursor.goto_next_sibling() {
                break;
            }
            if !cursor.goto_parent() {
                return found;
            }
        }
    }
}

/// The region the node is, when it is one.
fn foldable_of(text: &str, node: Node, range: &Range<usize>) -> Option<Foldable> {
    // The root of the document is not a region: folding the whole file away
    // would leave nothing to unfold it again.
    node.parent()?;
    // A bracket or a name is not a region, and a piece of text that the
    // parser could not make sense of is not a region either.
    if !node.is_named() || node.child_count() == 0 || node.is_error() || node.is_missing() {
        return None;
    }
    let start = node.start_position();
    let end = node.end_position();
    if end.row <= start.row {
        // One line: there is nothing to hide.
        return None;
    }
    // The arrow is drawn next to the first line of the region, so the region
    // has to begin on a line that is on screen.
    if node.start_byte() < range.start || node.start_byte() > range.end {
        return None;
    }
    Some(Foldable {
        origin: node.start_byte(),
        line: start.row,
        end_line: end.row,
        start: end_of_line(text, node.start_byte()),
        end: end_of_the_last_line(text, node),
    })
}

/// The offset of the end of the line that holds `offset`.
fn end_of_line(text: &str, offset: usize) -> usize {
    let offset = offset.min(text.len());
    let Some(tail) = text.get(offset..) else {
        return text.len();
    };
    match tail.find('\n') {
        Some(at) => offset + at,
        None => text.len(),
    }
}

/// The offset of the end of the line that holds the last character of the node.
fn end_of_the_last_line(text: &str, node: Node) -> usize {
    let end = node.end_byte();
    if end == 0 {
        return 0;
    }
    let before = text.get(..end).and_then(|head| head.as_bytes().get(end - 1));
    if before == Some(&b'\n') {
        // The node ends with a line break: the last line of it is the one
        // before that break.
        return end - 1;
    }
    end_of_line(text, end)
}

impl Syntax {
    /// The regions of the text that can be folded.
    ///
    /// The regions come from the tree of the last parse, so the text has to be
    /// parsed first. `range` is the part of the text that is on screen: a
    /// region that starts outside it has no arrow next to it.
    pub fn foldables_of_text(&self, text: &str, range: Range<usize>) -> Vec<Foldable> {
        let Some(tree) = self.tree.as_ref() else {
            return Vec::new();
        };
        foldables_of(text, tree, range)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Language, Syntax};

    /// The regions of the text that can be folded.
    fn foldables_of_text(language: Language, text: &str) -> Vec<Foldable> {
        let mut syntax = Syntax::new();
        syntax.set_language(Some(language));
        syntax.parse_text(text, 1, text.lines().count().max(1));
        syntax.foldables_of_text(text, 0..text.len())
    }

    /// The lines of the regions that can be folded.
    fn lines_of(language: Language, text: &str) -> Vec<usize> {
        foldables_of_text(language, text)
            .iter()
            .map(|foldable| foldable.line)
            .collect()
    }

    #[test]
    fn a_function_can_be_folded() {
        let text = "fn main() {\n    let x = 1;\n}\n";
        let foldables = foldables_of_text(Language::Rust, text);
        assert_eq!(foldables.len(), 1, "one region: the function");
        assert_eq!(foldables[0].line, 0);
        assert_eq!(foldables[0].end_line, 2);
    }

    #[test]
    fn the_folded_part_is_the_text_between_the_two_lines() {
        let text = "fn main() {\n    let x = 1;\n}\n";
        let foldable = foldables_of_text(Language::Rust, text)[0];
        assert_eq!(&text[foldable.start..], "\n    let x = 1;\n}\n");
        assert_eq!(&text[..foldable.end], "fn main() {\n    let x = 1;\n}");
    }

    #[test]
    fn a_line_on_its_own_cannot_be_folded() {
        let text = "fn main() {}\n";
        assert!(foldables_of_text(Language::Rust, text).is_empty());
    }

    #[test]
    fn the_functions_of_a_file_are_folded_one_by_one() {
        let text = "fn a() {\n    let x = 1;\n}\n\nfn b() {\n    let y = 2;\n}\n";
        assert_eq!(lines_of(Language::Rust, text), vec![0, 4]);
    }

    #[test]
    fn a_function_inside_a_function_has_its_own_region() {
        let text = "fn a() {\n    fn b() {\n        let x = 1;\n    }\n}\n";
        assert_eq!(lines_of(Language::Rust, text), vec![0, 1]);
    }

    #[test]
    fn the_region_of_a_function_starts_at_its_first_line() {
        let text = "fn a() {\n    let x = 1;\n}\n";
        let foldable = foldables_of_text(Language::Rust, text)[0];
        assert_eq!(foldable.origin, 0);
    }

    #[test]
    fn the_regions_of_python_are_found() {
        let text = "def f(a):\n    return a\n\n\nclass C:\n    def g(self):\n        return 1\n";
        let lines = lines_of(Language::Python, text);
        assert!(lines.contains(&0), "the function: {lines:?}");
        assert!(lines.contains(&4), "the class: {lines:?}");
    }

    #[test]
    fn the_regions_of_javascript_are_found() {
        let text = "function f(a) {\n  return a;\n}\n";
        assert_eq!(lines_of(Language::JavaScript, text), vec![0]);
    }

    #[test]
    fn a_region_that_is_not_on_the_screen_is_not_found() {
        let text = "fn a() {\n    let x = 1;\n}\n";
        let mut syntax = Syntax::new();
        syntax.set_language(Some(Language::Rust));
        syntax.parse_text(text, 1, 3);
        // The range is the second line only: the region starts before it.
        let range = 13..25;
        assert!(
            syntax.foldables_of_text(text, range).is_empty(),
            "a region that starts off the screen has no arrow"
        );
    }

    #[test]
    fn a_document_without_a_grammar_has_no_regions() {
        let mut syntax = Syntax::new();
        syntax.parse_text("fn main() {\n}\n", 1, 2);
        assert!(syntax.foldables_of_text("fn main() {\n}\n", 0..12).is_empty());
    }
}
