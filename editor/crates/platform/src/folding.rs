//! The parts of the document that are folded.
//!
//! A fold hides the lines of a region: the first line of the region stays on
//! the screen with a dot at the end of it, and the lines below are gone until
//! the region is opened again.
//!
//! The state of a fold is **two anchors**, not two numbers. A number is a
//! place in the text *as it is now*; an anchor is a place in the text that
//! moves with the text around it. A fold that is stored as a number comes
//! loose the moment a line is added above it, and the region stays hidden
//! while its arrow says it is open.

use std::ops::Range;

use codeweaver_render::Rect;
use codeweaver_syntax::Foldable;
use codeweaver_text::{Anchor, Bias, Buffer, TextOffset};

/// A region of the document that is folded, as the view sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Folded {
    /// The line the region starts on: the line that stays on the screen.
    pub line: usize,
    /// The last line of the region.
    pub end_line: usize,
    /// The byte offset where the hidden part begins: the end of the first line.
    pub start: usize,
}

/// A region that can be folded, and whether it is folded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoldArrow {
    /// The line the region starts on.
    pub line: usize,
    /// Whether the region is folded.
    pub folded: bool,
}

/// One folded region.
#[derive(Clone, Debug)]
struct Fold {
    /// The anchor at the place where the region begins.
    origin: Anchor,
    /// The anchor at the place where the region ends.
    end: Anchor,
}

/// The folds of one document.
#[derive(Clone, Debug, Default)]
pub struct Folds {
    folds: Vec<Fold>,
}

impl Folds {
    /// Folds the region.
    ///
    /// Returns whether something changed: a region that is folded already is
    /// not folded twice.
    pub fn fold(&mut self, buffer: &mut Buffer, foldable: &Foldable) -> bool {
        if self.is_folded(buffer, foldable) {
            return false;
        }
        let origin = buffer.anchor(TextOffset(foldable.origin), Bias::Right);
        let end = buffer.anchor(TextOffset(foldable.end), Bias::Left);
        self.folds.push(Fold { origin, end });
        true
    }

    /// Opens the region.
    ///
    /// Returns whether something changed.
    pub fn unfold(&mut self, buffer: &mut Buffer, foldable: &Foldable) -> bool {
        let Some(index) = self.index_of(buffer, foldable) else {
            return false;
        };
        self.remove(buffer, index);
        true
    }

    /// Whether the region is folded.
    pub fn is_folded(&self, buffer: &Buffer, foldable: &Foldable) -> bool {
        self.index_of(buffer, foldable).is_some()
    }

    /// Opens the fold that holds the offset, if there is one.
    ///
    /// The caret cannot be inside a folded region: the text is not on the
    /// screen, and a caret that cannot be seen is a caret that is lost.
    pub fn unfold_at(&mut self, buffer: &mut Buffer, offset: usize) -> bool {
        let line = buffer.line_of_offset(offset);
        let Some(index) = self.folds.iter().position(|fold| {
            let Some(origin) = buffer.resolve_anchor(&fold.origin) else {
                return false;
            };
            let Some(end) = buffer.resolve_anchor(&fold.end) else {
                return false;
            };
            let first = buffer.line_of_offset(origin.0);
            let last = buffer.line_of_offset(end.0);
            line > first && line <= last
        }) else {
            return false;
        };
        self.remove(buffer, index);
        true
    }

    /// The regions that are folded, as the view sees them.
    pub fn folded_regions(&self, buffer: &Buffer) -> Vec<Folded> {
        self.folds
            .iter()
            .filter_map(|fold| {
                let origin = buffer.resolve_anchor(&fold.origin)?.0;
                let end = buffer.resolve_anchor(&fold.end)?.0;
                let line = buffer.line_of_offset(origin);
                let end_line = buffer.line_of_offset(end);
                Some(Folded {
                    line,
                    end_line,
                    start: buffer.line_range(line).end.0,
                })
            })
            .collect()
    }

    /// The arrows of the regions that can be folded.
    ///
    /// The regions come from the highlighter; which of them are folded is
    /// known here.
    pub fn arrows(&self, buffer: &Buffer, foldables: &[Foldable]) -> Vec<FoldArrow> {
        foldables
            .iter()
            .map(|foldable| FoldArrow {
                line: foldable.line,
                folded: self.is_folded(buffer, foldable),
            })
            .collect()
    }

    /// Whether there is any fold.
    pub fn is_empty(&self) -> bool {
        self.folds.is_empty()
    }

    /// The number of folds.
    pub fn len(&self) -> usize {
        self.folds.len()
    }

    /// Forgets the folds whose region is not there any more.
    ///
    /// The regions are the ones the highlighter found. A fold whose region is
    /// gone — the text around it was changed into something that does not
    /// parse — would hide lines that nothing can open again.
    ///
    /// `range` is the part of the text that is on screen: a fold that is not
    /// there cannot be checked, so it is left alone.
    pub fn forget_the_gone(
        &mut self,
        buffer: &mut Buffer,
        foldables: &[Foldable],
        range: Range<usize>,
    ) {
        let mut kept = Vec::with_capacity(self.folds.len());
        for fold in self.folds.drain(..) {
            let gone = buffer.resolve_anchor(&fold.origin).is_some_and(|origin| {
                origin.0 >= range.start
                    && origin.0 <= range.end
                    && !foldables.iter().any(|foldable| foldable.origin == origin.0)
            });
            if gone {
                buffer.release_anchor(&fold.origin);
                buffer.release_anchor(&fold.end);
            } else {
                kept.push(fold);
            }
        }
        self.folds = kept;
    }

    /// Forgets every fold.
    pub fn clear(&mut self, buffer: &mut Buffer) {
        while let Some(fold) = self.folds.pop() {
            buffer.release_anchor(&fold.origin);
            buffer.release_anchor(&fold.end);
        }
    }

    /// The fold of the region, if there is one.
    fn index_of(&self, buffer: &Buffer, foldable: &Foldable) -> Option<usize> {
        self.folds.iter().position(|fold| {
            buffer
                .resolve_anchor(&fold.origin)
                .is_some_and(|origin| origin.0 == foldable.origin)
        })
    }

    /// Takes a fold away and lets go of its anchors.
    fn remove(&mut self, buffer: &mut Buffer, index: usize) {
        let fold = self.folds.remove(index);
        buffer.release_anchor(&fold.origin);
        buffer.release_anchor(&fold.end);
    }
}

/// The lines that the folded regions hide.
///
/// The first line of a region stays on the screen; the ones below it are gone.
pub fn hidden_lines(regions: &[Folded]) -> Vec<usize> {
    let mut lines = Vec::new();
    for region in regions {
        for line in (region.line + 1)..=region.end_line {
            lines.push(line);
        }
    }
    lines.sort_unstable();
    lines
}

/// The place of the arrow of a region that can be folded.
///
/// The arrow is in the strip with the line numbers, on their left: the
/// numbers sit on the right of the strip, so the arrow has the room.
pub fn arrow_rect(gutter: Rect, y: f32, line_height: f32) -> Rect {
    Rect::new(
        gutter.origin.x + 2.0,
        gutter.origin.y + y,
        14.0,
        line_height,
    )
}

/// The arrow of the region that is on the line, if there is one.
pub fn arrow_at(arrows: &[FoldArrow], line: usize) -> Option<FoldArrow> {
    arrows.iter().copied().find(|arrow| arrow.line == line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use codeweaver_syntax::Language;
    use codeweaver_text::{TextEdit, Transaction};

    /// The text of a file with two functions in it.
    const TEXT: &str = "fn a() {\n    let x = 1;\n}\n\nfn b() {\n    let y = 2;\n}\n";

    /// The regions of the text that can be folded.
    fn foldables(text: &str) -> Vec<Foldable> {
        let mut syntax = codeweaver_syntax::Syntax::new();
        syntax.set_language(Some(Language::Rust));
        syntax.parse_text(text, 1, text.lines().count());
        syntax.foldables_of_text(text, 0..text.len())
    }

    #[test]
    fn a_region_that_is_folded_is_folded() {
        let mut buffer = Buffer::new(TEXT);
        let regions = foldables(TEXT);
        let mut folds = Folds::default();

        assert!(!folds.is_folded(&buffer, &regions[0]));
        assert!(folds.fold(&mut buffer, &regions[0]));
        assert!(folds.is_folded(&buffer, &regions[0]));
        assert!(!folds.is_empty());
    }

    #[test]
    fn a_region_that_is_folded_twice_is_folded_once() {
        let mut buffer = Buffer::new(TEXT);
        let regions = foldables(TEXT);
        let mut folds = Folds::default();

        assert!(folds.fold(&mut buffer, &regions[0]));
        assert!(!folds.fold(&mut buffer, &regions[0]));
    }

    #[test]
    fn a_folded_region_can_be_opened_again() {
        let mut buffer = Buffer::new(TEXT);
        let regions = foldables(TEXT);
        let mut folds = Folds::default();

        folds.fold(&mut buffer, &regions[0]);
        assert!(folds.unfold(&mut buffer, &regions[0]));
        assert!(!folds.is_folded(&buffer, &regions[0]));
        assert!(folds.is_empty());
    }

    #[test]
    fn a_region_that_is_not_folded_cannot_be_opened() {
        let mut buffer = Buffer::new(TEXT);
        let regions = foldables(TEXT);
        let mut folds = Folds::default();

        assert!(!folds.unfold(&mut buffer, &regions[0]));
    }

    #[test]
    fn the_lines_of_a_folded_region_are_hidden() {
        let mut buffer = Buffer::new(TEXT);
        let regions = foldables(TEXT);
        let mut folds = Folds::default();
        folds.fold(&mut buffer, &regions[0]);

        let folded = folds.folded_regions(&buffer);
        assert_eq!(folded.len(), 1);
        assert_eq!(folded[0].line, 0);
        assert_eq!(folded[0].end_line, 2);
        assert_eq!(hidden_lines(&folded), vec![1, 2]);
    }

    #[test]
    fn the_hidden_part_begins_at_the_end_of_the_first_line() {
        let mut buffer = Buffer::new(TEXT);
        let regions = foldables(TEXT);
        let mut folds = Folds::default();
        folds.fold(&mut buffer, &regions[0]);

        let folded = folds.folded_regions(&buffer);
        assert_eq!(&TEXT[folded[0].start..], "\n    let x = 1;\n}\n\nfn b() {\n    let y = 2;\n}\n");
    }

    #[test]
    fn a_fold_survives_a_change_to_the_text_above_it() {
        let mut buffer = Buffer::new(TEXT);
        let regions = foldables(TEXT);
        let mut folds = Folds::default();
        folds.fold(&mut buffer, &regions[0]);

        // A line is added above the folded region.
        buffer
            .apply(Transaction::new(
                buffer.version(),
                vec![TextEdit::new(TextOffset(0)..TextOffset(0), "// a note\n")],
            ))
            .unwrap();
        let text = buffer.text();
        let mut syntax = codeweaver_syntax::Syntax::new();
        syntax.set_language(Some(Language::Rust));
        syntax.parse_text(&text, 2, text.lines().count());
        let regions = syntax.foldables_of_text(&text, 0..text.len());

        assert!(
            folds.is_folded(&buffer, &regions[0]),
            "the fold is still the fold of that region"
        );
        let folded = folds.folded_regions(&buffer);
        assert_eq!(folded[0].line, 1, "the region moved down by one line");
        assert_eq!(hidden_lines(&folded), vec![2, 3]);
    }

    #[test]
    fn the_caret_opens_the_region_it_is_in() {
        let mut buffer = Buffer::new(TEXT);
        let regions = foldables(TEXT);
        let mut folds = Folds::default();
        folds.fold(&mut buffer, &regions[0]);

        // The caret is in the middle of the hidden part.
        let inside = TEXT.find("let x").unwrap() + 2;
        assert!(folds.unfold_at(&mut buffer, inside));
        assert!(!folds.is_folded(&buffer, &regions[0]));
    }

    #[test]
    fn the_caret_outside_the_region_does_not_open_it() {
        let mut buffer = Buffer::new(TEXT);
        let regions = foldables(TEXT);
        let mut folds = Folds::default();
        folds.fold(&mut buffer, &regions[0]);

        assert!(!folds.unfold_at(&mut buffer, 0));
        assert!(folds.is_folded(&buffer, &regions[0]));
    }

    #[test]
    fn the_arrows_say_which_regions_are_folded() {
        let mut buffer = Buffer::new(TEXT);
        let regions = foldables(TEXT);
        let mut folds = Folds::default();
        folds.fold(&mut buffer, &regions[0]);

        let arrows = folds.arrows(&buffer, &regions);
        assert_eq!(arrows.len(), 2);
        assert!(arrows[0].folded);
        assert!(!arrows[1].folded);
    }

    #[test]
    fn the_arrow_of_a_line_is_the_one_of_that_line() {
        let arrows = vec![
            FoldArrow {
                line: 3,
                folded: true,
            },
            FoldArrow {
                line: 7,
                folded: false,
            },
        ];
        assert_eq!(
            arrow_at(&arrows, 7),
            Some(FoldArrow {
                line: 7,
                folded: false
            })
        );
        assert_eq!(arrow_at(&arrows, 4), None);
    }

    #[test]
    fn the_folds_can_be_forgotten() {
        let mut buffer = Buffer::new(TEXT);
        let regions = foldables(TEXT);
        let mut folds = Folds::default();
        folds.fold(&mut buffer, &regions[0]);

        folds.clear(&mut buffer);
        assert!(folds.is_empty());
        assert!(!folds.is_folded(&buffer, &regions[0]));
    }

    #[test]
    fn a_fold_whose_region_is_gone_is_forgotten() {
        let mut buffer = Buffer::new(TEXT);
        let regions = foldables(TEXT);
        let mut folds = Folds::default();
        folds.fold(&mut buffer, &regions[0]);

        // The highlighter finds no region at all: the text does not parse
        // any more, so there is nothing to open again.
        folds.forget_the_gone(&mut buffer, &[], 0..TEXT.len());
        assert!(
            folds.is_empty(),
            "a fold of a region that is gone would hide lines that nothing can open"
        );
    }

    #[test]
    fn a_fold_that_is_not_on_the_screen_is_left_alone() {
        let mut buffer = Buffer::new(TEXT);
        let regions = foldables(TEXT);
        let mut folds = Folds::default();
        folds.fold(&mut buffer, &regions[0]);

        // The range is somewhere else, so the region cannot be checked.
        folds.forget_the_gone(&mut buffer, &[], 100..200);
        assert!(
            !folds.is_empty(),
            "a fold that is not on the screen is left alone"
        );
    }
}
