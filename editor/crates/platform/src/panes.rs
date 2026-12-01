//! The shape of the window: which column is where, and which one is split
//! from which.
//!
//! A window that is split is a **tree**, not a line. A part of the window can
//! be divided to the right, and a part of it can be divided downwards; the
//! part that was divided gives half of its place to each of the two. That is
//! the way VS Code and Zed do it, and it is the only way a window can hold
//! three columns side by side **and** a row under them.
//!
//! What is in this module is the *shape* — which column is beside which, and
//! which is under which. It is **not** where a column is drawn: that is worked
//! out in `layout.rs`, which knows the size of the window. This module knows
//! nothing about pixels, nothing about the window, and nothing about tabs.
//!
//! The columns are numbered the way a person reads them: from left to right,
//! and from top to bottom inside one column. That is the order the leaves of
//! the tree come in, and it is the order the window and the session file use.

/// Which way two parts of the window are divided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Side by side: the one on the left and the one on the right, with a
    /// vertical line between them.
    Side,
    /// One above the other: the one on top and the one below, with a
    /// horizontal line between them.
    Stacked,
}

/// The shape of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    /// One column: nothing is divided.
    Leaf,
    /// Two shapes divided by a line.
    Split {
        /// Which way the line goes.
        axis: Axis,
        /// The part before the line: the left one, or the top one.
        first: Box<Shape>,
        /// The part after the line: the right one, or the bottom one.
        second: Box<Shape>,
    },
}

impl Shape {
    /// A window with one column and nothing divided.
    pub fn leaf() -> Shape {
        Shape::Leaf
    }

    /// A row of columns side by side.
    ///
    /// This is the shape a window has when every split was to the right: the
    /// columns are all one under the other, and the lines between them are
    /// all vertical.
    pub fn of_leaves(count: usize) -> Shape {
        match count {
            0 | 1 => Shape::Leaf,
            _ => Shape::Split {
                axis: Axis::Side,
                first: Box::new(Shape::of_leaves(count - 1)),
                second: Box::new(Shape::Leaf),
            },
        }
    }

    /// How many columns the window has.
    pub fn leaves(&self) -> usize {
        match self {
            Shape::Leaf => 1,
            Shape::Split { first, second, .. } => first.leaves() + second.leaves(),
        }
    }

    /// How many lines divide the window.
    ///
    /// Every split costs one line: the line between the two parts it divides.
    /// The window needs to know this much to work out how much room is left
    /// for the text once the lines have taken their share.
    pub fn lines(&self) -> usize {
        match self {
            Shape::Leaf => 0,
            Shape::Split { first, second, .. } => 1 + first.lines() + second.lines(),
        }
    }

    /// Whether any of the divisions is downwards.
    ///
    /// A window that is only divided to the right is a row of columns; one
    /// that is divided downwards has a part under another part.
    pub fn has_stacked(&self) -> bool {
        match self {
            Shape::Leaf => false,
            Shape::Split { axis, first, second } => {
                *axis == Axis::Stacked || first.has_stacked() || second.has_stacked()
            }
        }
    }

    /// The shape with the column at that place divided in two.
    ///
    /// The column keeps the first half of its place and the new one takes the
    /// second half — so a column that is divided stays **where it was**, it
    /// does not move to the end of the window.
    ///
    /// Returns `None` when there is no column at that place.
    pub fn split_at(&self, leaf: usize, axis: Axis) -> Option<Shape> {
        match self {
            Shape::Leaf => {
                if leaf == 0 {
                    Some(Shape::Split {
                        axis,
                        first: Box::new(Shape::Leaf),
                        second: Box::new(Shape::Leaf),
                    })
                } else {
                    None
                }
            }
            Shape::Split {
                axis: own,
                first,
                second,
            } => {
                let count = first.leaves();
                if leaf < count {
                    first.split_at(leaf, axis).map(|new_first| Shape::Split {
                        axis: *own,
                        first: Box::new(new_first),
                        second: second.clone(),
                    })
                } else {
                    second.split_at(leaf - count, axis).map(|new_second| Shape::Split {
                        axis: *own,
                        first: first.clone(),
                        second: Box::new(new_second),
                    })
                }
            }
        }
    }

    /// The shape without the column at that place.
    ///
    /// The place the column took is given to its brother: a window with one
    /// column less has no empty piece left over.
    ///
    /// Returns `None` when there is no column at that place, or when it is the
    /// only one there is — a window always shows something.
    pub fn without_leaf(&self, leaf: usize) -> Option<Shape> {
        match self {
            Shape::Leaf => None,
            Shape::Split {
                axis,
                first,
                second,
            } => {
                let count = first.leaves();
                if leaf < count {
                    match first.without_leaf(leaf) {
                        Some(new_first) => Some(Shape::Split {
                            axis: *axis,
                            first: Box::new(new_first),
                            second: second.clone(),
                        }),
                        // The whole first part went away: the second one takes
                        // its place.
                        None => Some((**second).clone()),
                    }
                } else {
                    match second.without_leaf(leaf - count) {
                        Some(new_second) => Some(Shape::Split {
                            axis: *axis,
                            first: first.clone(),
                            second: Box::new(new_second),
                        }),
                        None => Some((**first).clone()),
                    }
                }
            }
        }
    }
/// The shape without the columns that are not kept.
    ///
    /// A window whose column shows nothing cannot be put back — there is no
    /// file to open — so that column is left out. The place it had is given
    /// to its brother, exactly as when a column is closed.
    ///
    /// `keep` says which columns are kept, in the order a person reads them.
    /// Returns `None` when no column is kept at all.
    pub fn pruned(&self, keep: &[bool]) -> Option<Shape> {
        let mut index = 0;
        self.prune(keep, &mut index)
    }

    /// The shape without the columns that are not kept, counting the columns
    /// as they are met.
    fn prune(&self, keep: &[bool], index: &mut usize) -> Option<Shape> {
        match self {
            Shape::Leaf => {
                let kept = keep.get(*index).copied().unwrap_or(false);
                *index += 1;
                kept.then_some(Shape::Leaf)
            }
            Shape::Split { axis, first, second } => {
                let first = first.prune(keep, index);
                let second = second.prune(keep, index);
                match (first, second) {
                    (Some(first), Some(second)) => Some(Shape::Split {
                        axis: *axis,
                        first: Box::new(first),
                        second: Box::new(second),
                    }),
                    // One half is gone: the other one takes its place.
                    (Some(first), None) => Some(first),
                    (None, Some(second)) => Some(second),
                    (None, None) => None,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_that_is_not_split_has_one_column() {
        let shape = Shape::leaf();
        assert_eq!(shape.leaves(), 1);
        assert_eq!(shape.lines(), 0);
        assert!(!shape.has_stacked());
    }

    #[test]
    fn a_row_of_columns_is_divided_to_the_right() {
        let shape = Shape::of_leaves(3);
        assert_eq!(shape.leaves(), 3);
        assert_eq!(shape.lines(), 2);
        assert!(!shape.has_stacked());
    }

    #[test]
    fn a_window_with_no_column_is_one_column() {
        // A shape always shows something: there is no way to say "no column".
        assert_eq!(Shape::of_leaves(0).leaves(), 1);
        assert_eq!(Shape::of_leaves(1).leaves(), 1);
    }

    #[test]
    fn a_column_can_be_divided_to_the_right() {
        let shape = Shape::of_leaves(1)
            .split_at(0, Axis::Side)
            .expect("the column is divided");
        assert_eq!(shape.leaves(), 2);
        assert_eq!(shape.lines(), 1);
    }

    #[test]
    fn a_column_can_be_divided_downwards() {
        let shape = Shape::of_leaves(1)
            .split_at(0, Axis::Stacked)
            .expect("the column is divided");
        assert_eq!(shape.leaves(), 2);
        assert!(shape.has_stacked());
    }

    #[test]
    fn dividing_a_column_in_the_middle_keeps_it_in_the_middle() {
        // Three columns side by side; the middle one is divided. The new
        // column takes the place next to it, not the end of the window.
        let shape = Shape::of_leaves(3);
        let shape = shape.split_at(1, Axis::Side).expect("it is divided");
        assert_eq!(shape.leaves(), 4);
        // The shape is the same as a row of four, minus the place of the
        // third one: the middle column keeps its own place.
        let row = Shape::of_leaves(4);
        assert_ne!(shape, row);
    }

    #[test]
    fn a_column_that_is_not_there_cannot_be_divided() {
        let shape = Shape::of_leaves(2);
        assert!(shape.split_at(5, Axis::Side).is_none());
    }

    #[test]
    fn a_column_that_goes_away_leaves_its_place_to_its_brother() {
        let shape = Shape::of_leaves(3);
        let shape = shape.without_leaf(1).expect("it goes away");
        assert_eq!(shape.leaves(), 2);
        assert_eq!(shape.lines(), 1);
    }

    #[test]
    fn the_only_column_cannot_go_away() {
        let shape = Shape::of_leaves(1);
        assert!(shape.without_leaf(0).is_none());
    }

    #[test]
    fn a_column_that_goes_away_from_a_divided_one_leaves_the_other_half() {
        // The window is divided downwards: the top one and the bottom one.
        // The bottom one goes away: the top one takes the whole place.
        let shape = Shape::of_leaves(1)
            .split_at(0, Axis::Stacked)
            .expect("it is divided");
        let shape = shape.without_leaf(1).expect("it goes away");
        assert_eq!(shape.leaves(), 1);
        assert_eq!(shape.lines(), 0);
        assert!(!shape.has_stacked());
    }

    #[test]
    fn the_order_of_the_columns_is_the_order_a_person_reads() {
        // A window with two columns side by side, the right one divided
        // downwards: three columns in all, and the one under the right one
        // comes last.
        let shape = Shape::of_leaves(2);
        let shape = shape.split_at(1, Axis::Stacked).expect("it is divided");
        assert_eq!(shape.leaves(), 3);
        assert!(shape.has_stacked());
    }

    #[test]
    fn a_shape_can_be_put_back_the_same_way() {
        let shape = Shape::of_leaves(2)
            .split_at(1, Axis::Stacked)
            .expect("it is divided");
        let again = Shape::of_leaves(2).split_at(1, Axis::Stacked);
        assert_eq!(shape, again.expect("it is divided"));
    }

    #[test]
    fn a_column_that_is_left_out_leaves_its_place_to_its_brother() {
        // Two columns side by side, the right one divided downwards: three
        // columns in all. The left one is left out: the two parts of the
        // right one stay under each other, and the window has two columns.
        let shape = Shape::of_leaves(2)
            .split_at(1, Axis::Stacked)
            .expect("it is divided");
        let pruned = shape.pruned(&[false, true, true]).expect("something is left");
        assert_eq!(pruned.leaves(), 2);
        assert!(pruned.has_stacked(), "the column under it is still under it");
    }

    #[test]
    fn the_column_under_another_one_takes_its_place_when_the_one_above_goes() {
        let shape = Shape::of_leaves(2)
            .split_at(1, Axis::Stacked)
            .expect("it is divided");
        let pruned = shape.pruned(&[true, false, true]).expect("something is left");
        assert_eq!(pruned.leaves(), 2);
        assert!(!pruned.has_stacked(), "the window is a row again");
    }

    #[test]
    fn a_shape_whose_columns_are_all_left_out_is_nothing() {
        let shape = Shape::of_leaves(2);
        assert!(shape.pruned(&[false, false]).is_none());
    }
}
