//! The columns of the window, and the tabs in them.
//!
//! A window with one column shows one group of tabs. When the person splits
//! the window, there are two: each group has its own tabs and its own tab in
//! front, and the tabs of one group are not the tabs of the other.
//!
//! The groups do **not** own the tabs themselves — the tab bar of the window
//! owns those. A group says *which* tabs it shows, by their place in the tab
//! bar of the window, so that the text, the scroll position and the history of
//! a file stay where they are, no matter which column shows it.
//!
//! The places of the columns in the window are not here: that is the job of
//! `layout.rs`, and the two are kept apart so that both can be tested without
//! a window. What *is* here is the **shape** — which column is beside which,
//! and which one is under which (see [`crate::panes::Shape`]).

use crate::panes::{Axis, Shape};

/// One column of the window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Group {
    /// The tabs of this column, by their place in the tab bar of the window.
    tabs: Vec<usize>,
    /// Which of them is in front.
    ///
    /// It is a place in `tabs`, not a place in the tab bar: the tabs of the
    /// window move when one of them is closed, but the order inside a column
    /// does not.
    front: usize,
}

impl Group {
    /// The tabs of this column.
    pub fn tabs(&self) -> &[usize] {
        &self.tabs
    }

    /// The tab in front of this column, by its place in the tab bar.
    pub fn front(&self) -> Option<usize> {
        self.tabs.get(self.front).copied()
    }

    /// Whether this column shows the tab with that place.
    pub fn holds(&self, tab: usize) -> bool {
        self.tabs.contains(&tab)
    }

    /// Brings the tab to the front of this column.
    ///
    /// Returns `false` when the column does not show that tab.
    pub fn front_tab(&mut self, tab: usize) -> bool {
        let Some(place) = self.tabs.iter().position(|held| *held == tab) else {
            return false;
        };
        self.front = place;
        true
    }

    /// Puts the tab at the front of this column.
    ///
    /// A tab that is already here is only brought to the front: the column
    /// does not show the same tab twice.
    pub fn push(&mut self, tab: usize) {
        if let Some(place) = self.tabs.iter().position(|held| *held == tab) {
            self.front = place;
            return;
        }
        self.tabs.push(tab);
        self.front = self.tabs.len() - 1;
    }

    /// Takes the tab out of this column.
    ///
    /// Returns `false` when the column does not show that tab.
    pub fn take(&mut self, tab: usize) -> bool {
        let Some(place) = self.tabs.iter().position(|held| *held == tab) else {
            return false;
        };
        self.tabs.remove(place);
        // The tab that was in front is gone: the one that took its place is in
        // front now.
        if self.front == place {
            self.front = self.front.min(self.tabs.len().saturating_sub(1));
        } else if self.front > place {
            self.front -= 1;
        }
        true
    }

    /// Whether the column shows no tabs at all.
    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }

    /// Moves the places of the tabs after a closed one.
    ///
    /// When a tab is closed, the tabs behind it move one place forward in the
    /// tab bar of the window. The columns have to move them too, or they
    /// would point at the wrong files.
    pub fn shift_after(&mut self, closed: usize) {
        for tab in &mut self.tabs {
            if *tab > closed {
                *tab -= 1;
            }
        }
    }
}

/// The columns of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Groups {
    /// The shape of the window: which column is beside which.
    ///
    /// Its leaves are the columns, in the order a person reads them: from
    /// left to right, and from top to bottom inside one column.
    shape: Shape,
    /// The columns themselves, in the order of the leaves of the shape.
    leaves: Vec<Group>,
    /// Which column is the active one.
    active: usize,
}

impl Default for Groups {
    fn default() -> Self {
        Groups::new()
    }
}

impl Groups {
    /// A window with one column and nothing in it.
    ///
    /// A window always has a column: it shows something, even if that is
    /// nothing yet.
    pub fn new() -> Self {
        Groups {
            shape: Shape::leaf(),
            leaves: vec![Group::default()],
            active: 0,
        }
    }

    /// The shape of the window.
    pub fn shape(&self) -> &Shape {
        &self.shape
    }

    /// Whether the window is divided downwards anywhere.
    ///
    /// A window that is only divided to the right is a row of columns; one
    /// that is divided downwards has a part under another part.
    pub fn has_stacked(&self) -> bool {
        self.shape.has_stacked()
    }

    /// The columns of a window that is put back the way it was.
    ///
    /// The columns come as the tabs they show, in the order of the tab strip,
    /// and the one in front of each. Two rules make a shape that a window can
    /// actually show:
    ///
    /// * a column that shows nothing is not a column — it is dropped;
    /// * a tab is in one column at a time — a place that is named twice stays
    ///   in the first column that names it.
    ///
    /// The front of a column and the active column stay inside what is there:
    /// a file that is gone must not leave the window pointing at a column that
    /// is not.
    ///
    /// The columns are put side by side: a window that is put back this way
    /// has no shape of its own (see [`Groups::from_shape`]).
    pub fn from_columns(columns: &[(Vec<usize>, usize)], active: usize) -> Self {
        Groups::from_shape(Shape::of_leaves(columns.len()), columns, active)
    }

    /// The columns of a window that is put back with the shape it had.
    ///
    /// The shape says which column is beside which; the columns say which
    /// tabs each of them shows. A shape that does not fit the columns — it
    /// has more columns than there are, or fewer — is **not used**: the
    /// window is put back as a row of columns, which is a shape every window
    /// can show.
    pub fn from_shape(shape: Shape, columns: &[(Vec<usize>, usize)], active: usize) -> Self {
        let mut leaves: Vec<Group> = Vec::new();
        for (tabs, front) in columns {
            let mut group = Group::default();
            for tab in tabs {
                if leaves.iter().any(|column| column.holds(*tab)) {
                    continue;
                }
                if group.holds(*tab) {
                    continue;
                }
                group.push(*tab);
            }
            if group.is_empty() {
                continue;
            }
            // A front that is past the column is nowhere: the first tab is
            // in front instead, which is what a window with no front shows.
            group.front = if *front < group.tabs.len() { *front } else { 0 };
            leaves.push(group);
        }
        let shape = if shape.leaves() == leaves.len() {
            shape
        } else {
            Shape::of_leaves(leaves.len())
        };
        if leaves.is_empty() {
            // A window always has a column: it shows something, even if that
            // is nothing yet.
            leaves.push(Group::default());
        }
        let mut active = active;
        if leaves.is_empty() {
            active = 0;
        } else {
            active = active.min(leaves.len() - 1);
        }
        Groups {
            shape,
            leaves,
            active,
        }
    }

    /// The number of columns.
    pub fn len(&self) -> usize {
        self.leaves.len()
    }

    /// Which column is the active one.
    pub fn active(&self) -> usize {
        self.active
    }

    /// The active column.
    pub fn active_group(&self) -> Option<&Group> {
        self.leaves.get(self.active)
    }

    /// The tab in front of the active column, by its place in the tab bar.
    pub fn front(&self) -> Option<usize> {
        self.active_group().and_then(|group| group.front())
    }

    /// The tab in front of a column, by its place in the tab bar.
    pub fn front_of(&self, column: usize) -> Option<usize> {
        self.leaves.get(column).and_then(|group| group.front())
    }

    /// The tabs of a column.
    pub fn tabs_of(&self, column: usize) -> &[usize] {
        self.leaves.get(column).map(|group| group.tabs()).unwrap_or(&[])
    }

    /// Which column shows the tab with that place.
    pub fn column_of(&self, tab: usize) -> Option<usize> {
        self.leaves.iter().position(|group| group.holds(tab))
    }

    /// Makes a column the active one.
    ///
    /// Returns `false` when there is no such column.
    pub fn activate(&mut self, column: usize) -> bool {
        if column >= self.leaves.len() {
            return false;
        }
        self.active = column;
        true
    }

    /// Puts a tab in the active column and brings it to the front.
    ///
    /// A tab that is in another column moves here: a file is in one column at
    /// a time, or the two columns would edit the same buffer behind the
    /// person's back.
    pub fn add(&mut self, tab: usize) {
        if self.leaves.is_empty() {
            self.leaves.push(Group::default());
            self.shape = Shape::leaf();
        }
        let active = self.active.min(self.leaves.len() - 1);
        // A tab that is already in this column comes to the front without
        // moving: the strip does not shuffle under the cursor.
        if self.leaves[active].holds(tab) {
            self.leaves[active].front_tab(tab);
            return;
        }
        for group in &mut self.leaves {
            group.take(tab);
        }
        self.leaves[active].push(tab);
    }

    /// Opens a new column to the right of the active one, with a tab of its
    /// own, and makes that column the active one.
    ///
    /// The new column takes the second half of the place the active column
    /// had: the active column keeps the first half and stays where it was.
    ///
    /// Returns the place of the new column.
    pub fn split(&mut self, tab: usize) -> usize {
        self.split_within(Axis::Side, tab)
    }

    /// Opens a new column **below** the active one, with a tab of its own,
    /// and makes that column the active one.
    ///
    /// Returns the place of the new column.
    pub fn split_down(&mut self, tab: usize) -> usize {
        self.split_within(Axis::Stacked, tab)
    }

    /// Divides the active column in two, and puts a tab of its own in the
    /// new one.
    fn split_within(&mut self, axis: Axis, tab: usize) -> usize {
        if self.leaves.is_empty() {
            self.leaves.push(Group::default());
            self.shape = Shape::leaf();
        }
        let active = self.active.min(self.leaves.len() - 1);
        let Some(shape) = self.shape.split_at(active, axis) else {
            return active;
        };
        let mut group = Group::default();
        group.push(tab);
        self.shape = shape;
        self.leaves.insert(active + 1, group);
        self.active = active + 1;
        self.active
    }

    /// Brings a tab to the front of the column that shows it, and makes that
    /// column the active one.
    ///
    /// Returns `false` when no column shows that tab.
    pub fn focus(&mut self, tab: usize) -> bool {
        let Some(column) = self.column_of(tab) else {
            return false;
        };
        self.active = column;
        self.leaves[column].front_tab(tab);
        true
    }

    /// Takes a tab out of the window.
    ///
    /// The column it was in goes away when it was its last tab, unless it is
    /// the only column there is: a window always shows something. The place
    /// that column had is given to its brother.
    pub fn remove(&mut self, tab: usize) -> bool {
        let Some(column) = self.column_of(tab) else {
            return false;
        };
        self.leaves[column].take(tab);
        // The tabs behind the closed one moved one place forward in the tab
        // bar: the columns have to move them too.
        for group in &mut self.leaves {
            group.shift_after(tab);
        }
        if self.leaves[column].is_empty() && self.leaves.len() > 1 {
            self.leaves.remove(column);
            if let Some(shape) = self.shape.without_leaf(column) {
                self.shape = shape;
            }
            if self.active > column {
                self.active -= 1;
            }
            self.active = self.active.min(self.leaves.len() - 1);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_with_one_column_shows_one_tab() {
        let mut groups = Groups::new();
        groups.add(0);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups.front(), Some(0));
        assert_eq!(groups.tabs_of(0), &[0]);
    }

    #[test]
    fn a_tab_that_is_opened_again_comes_to_the_front() {
        let mut groups = Groups::new();
        groups.add(0);
        groups.add(1);
        groups.add(0);
        assert_eq!(groups.front(), Some(0));
        assert_eq!(groups.tabs_of(0), &[0, 1]);
    }

    #[test]
    fn a_split_makes_a_column_of_its_own() {
        let mut groups = Groups::new();
        groups.add(0);
        let column = groups.split(1);
        assert_eq!(column, 1);
        assert_eq!(groups.len(), 2);
        // The new column is the active one, and it shows the new tab.
        assert_eq!(groups.active(), 1);
        assert_eq!(groups.front(), Some(1));
        // The old column still shows the tab it had.
        assert_eq!(groups.tabs_of(0), &[0]);
    }

    #[test]
    fn a_split_to_the_right_keeps_the_columns_in_a_row() {
        let mut groups = Groups::new();
        groups.add(0);
        groups.split(1);
        groups.split(2);
        assert_eq!(groups.len(), 3);
        assert!(!groups.has_stacked());
    }

    #[test]
    fn a_split_downwards_puts_the_new_column_under_the_old_one() {
        let mut groups = Groups::new();
        groups.add(0);
        let column = groups.split_down(1);
        assert_eq!(column, 1);
        assert_eq!(groups.len(), 2);
        assert!(groups.has_stacked(), "the window is divided downwards");
        // The old column is still there, with the tab it had.
        assert_eq!(groups.tabs_of(0), &[0]);
        assert_eq!(groups.tabs_of(1), &[1]);
    }

    #[test]
    fn a_column_can_be_split_three_times_over() {
        let mut groups = Groups::new();
        groups.add(0);
        groups.split(1);
        groups.split(2);
        groups.split(3);
        assert_eq!(groups.len(), 4);
        assert_eq!(groups.front(), Some(3));
    }

    #[test]
    fn the_new_column_stays_next_to_the_one_that_was_split() {
        let mut groups = Groups::new();
        groups.add(0);
        groups.split(1);
        groups.split(2);
        // The middle column is split: the new one is the third, not the last.
        groups.activate(1);
        let column = groups.split(3);
        assert_eq!(column, 2);
        assert_eq!(groups.len(), 4);
        assert_eq!(groups.tabs_of(1), &[1]);
        assert_eq!(groups.tabs_of(2), &[3]);
    }

    #[test]
    fn each_column_knows_its_own_tabs() {
        let mut groups = Groups::new();
        groups.add(0);
        groups.split(1);
        groups.activate(0);
        groups.add(2);
        assert_eq!(groups.tabs_of(0), &[0, 2]);
        assert_eq!(groups.tabs_of(1), &[1]);
        assert_eq!(groups.column_of(2), Some(0));
        assert_eq!(groups.column_of(1), Some(1));
    }

    #[test]
    fn a_file_that_is_in_another_column_moves_to_the_active_one() {
        let mut groups = Groups::new();
        groups.add(0);
        groups.split(1);
        groups.activate(1);
        groups.add(0);
        assert_eq!(groups.tabs_of(0), &[] as &[usize]);
        assert_eq!(groups.tabs_of(1), &[1, 0]);
        assert_eq!(groups.front(), Some(0));
    }

    #[test]
    fn a_tab_that_is_shown_somewhere_is_brought_to_the_front_there() {
        let mut groups = Groups::new();
        groups.add(0);
        groups.split(1);
        groups.activate(1);
        assert!(groups.focus(0));
        assert_eq!(groups.active(), 0);
        assert_eq!(groups.front(), Some(0));
    }

    #[test]
    fn a_tab_that_is_nowhere_is_not_brought_to_the_front() {
        let mut groups = Groups::new();
        groups.add(0);
        assert!(!groups.focus(7));
    }

    #[test]
    fn the_last_tab_of_a_column_takes_the_column_with_it() {
        let mut groups = Groups::new();
        groups.add(0);
        groups.split(1);
        groups.remove(1);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups.front(), Some(0));
    }

    #[test]
    fn a_column_that_goes_away_leaves_its_place_to_its_brother() {
        let mut groups = Groups::new();
        groups.add(0);
        groups.split(1);
        groups.split(2);
        // The middle column is the only one with a tab of its own here.
        groups.remove(1);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups.tabs_of(0), &[0]);
        // The tab of the third column moved one place forward in the tab bar
        // of the window, because the second one closed.
        assert_eq!(groups.tabs_of(1), &[1]);
        // The shape is a row again: the piece the column had is gone, and its
        // brother took it.
        assert!(!groups.has_stacked());
    }

    #[test]
    fn a_window_with_one_column_keeps_it_when_its_tab_goes() {
        let mut groups = Groups::new();
        groups.add(0);
        groups.remove(0);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups.front(), None);
    }

    #[test]
    fn the_tabs_behind_a_closed_one_move_one_place_forward() {
        let mut groups = Groups::new();
        groups.add(0);
        groups.add(1);
        groups.add(2);
        groups.split(3);
        // The tab in front of the second column is 3; the first one closes.
        groups.remove(0);
        assert_eq!(groups.tabs_of(0), &[0, 1]);
        assert_eq!(groups.tabs_of(1), &[2]);
        assert_eq!(groups.front_of(1), Some(2));
    }

    #[test]
    fn the_active_column_stays_the_active_one_when_another_column_goes() {
        let mut groups = Groups::new();
        groups.add(0);
        groups.split(1);
        groups.split(2);
        assert_eq!(groups.active(), 2);
        // The column in the middle goes away: the active one is still the
        // one that was active.
        groups.remove(1);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups.active(), 1);
        // The tab that was the third one moved one place forward in the tab
        // bar of the window, because the second one closed.
        assert_eq!(groups.front(), Some(1));
    }

    #[test]
    fn a_window_that_is_put_back_keeps_its_columns_and_its_fronts() {
        // Two columns: the first shows the first tab, the second shows the
        // second one and has it in front.
        let groups = Groups::from_columns(&[(vec![0], 0), (vec![1, 2], 1)], 1);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups.tabs_of(0), &[0]);
        assert_eq!(groups.tabs_of(1), &[1, 2]);
        assert_eq!(groups.front_of(1), Some(2));
        assert_eq!(groups.active(), 1);
    }

    #[test]
    fn a_column_that_shows_nothing_is_not_put_back() {
        let groups = Groups::from_columns(&[(vec![], 0), (vec![0], 0)], 1);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups.active(), 0, "the active column moved with the rest");
    }

    #[test]
    fn a_tab_that_is_named_twice_stays_in_the_first_column() {
        let groups = Groups::from_columns(&[(vec![0, 1], 0), (vec![1], 0)], 0);
        assert_eq!(groups.tabs_of(0), &[0, 1]);
        assert_eq!(groups.tabs_of(1), &[] as &[usize]);
        assert_eq!(groups.len(), 1);
    }

    #[test]
    fn a_front_that_is_past_its_column_is_brought_back() {
        let groups = Groups::from_columns(&[(vec![0, 1], 9)], 0);
        assert_eq!(groups.front(), Some(0));
    }

    #[test]
    fn a_window_that_is_put_back_keeps_the_shape_it_had() {
        // Two columns side by side, the second one divided downwards: three
        // columns in all.
        let shape = Shape::of_leaves(2)
            .split_at(1, Axis::Stacked)
            .expect("the second column is divided");
        let groups = Groups::from_shape(shape, &[(vec![0], 0), (vec![1], 0), (vec![2], 0)], 2);
        assert_eq!(groups.len(), 3);
        assert!(groups.has_stacked(), "the shape came back with it");
        assert_eq!(groups.tabs_of(2), &[2]);
    }

    #[test]
    fn a_shape_that_does_not_fit_the_columns_is_not_used() {
        // The shape says three columns, the columns say two.
        let shape = Shape::of_leaves(3);
        let groups = Groups::from_shape(shape, &[(vec![0], 0), (vec![1], 0)], 1);
        assert_eq!(groups.len(), 2);
        assert!(!groups.has_stacked());
        assert_eq!(groups.shape().leaves(), 2);
    }
}
