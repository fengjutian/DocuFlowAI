//! The bar with the activities, on the left of the window.
//!
//! The bar is the way into the side bar: every activity is one section of
//! it. Clicking an activity shows its section, clicking it again hides the
//! side bar — the way VS Code does it.
//!
//! The component knows nothing about the editor: it says which activities
//! there are, where they are drawn, and which one was clicked.

use codeweaver_render::{Color, FrameScene, Point, Rect};

use crate::icons;

/// The height of one activity on the bar.
pub const ITEM_HEIGHT: f32 = 48.0;
/// The size of the icon of an activity.
const ICON_SIZE: f32 = icons::ACTIVITY_SIZE;
/// The size of the badge that tells how much there is.
const BADGE_HEIGHT: f32 = 14.0;

/// The color of the bar.
const BAR_COLOR: Color = Color::rgb(0.075, 0.086, 0.11);
/// The color of the border on the right of the bar.
const BORDER_COLOR: Color = Color::rgb(0.16, 0.18, 0.22);
/// The color of an icon that is not picked.
const ICON_COLOR: Color = Color::rgb(0.58, 0.62, 0.70);
/// The color of the icon of the activity that is on screen.
const ICON_ACTIVE_COLOR: Color = Color::rgb(0.92, 0.94, 0.97);
/// The color of the bar that is drawn on the left of the picked activity.
const MARK_COLOR: Color = Color::rgb(0.30, 0.58, 0.96);
/// The color of the badge.
const BADGE_COLOR: Color = Color::rgb(0.30, 0.58, 0.96);
/// The color of the text of the badge.
const BADGE_TEXT_COLOR: Color = Color::rgb(1.0, 1.0, 1.0);

/// One of the things the side bar can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Activity {
    /// The files of the project.
    Files,
    /// The text that was found in the files.
    Search,
    /// The files that git knows have changed.
    SourceControl,
    /// The breakpoints and the session of the debugger.
    Debug,
    /// The extensions of the editor.
    Extensions,
}

impl Activity {
    /// All of them, in the order they are drawn.
    pub const ALL: [Activity; 5] = [
        Activity::Files,
        Activity::Search,
        Activity::SourceControl,
        Activity::Debug,
        Activity::Extensions,
    ];

    /// The name of it, for the person.
    pub fn label(self) -> &'static str {
        match self {
            Activity::Files => "资源管理器",
            Activity::Search => "搜索",
            Activity::SourceControl => "源代码管理",
            Activity::Debug => "调试",
            Activity::Extensions => "扩展",
        }
    }

    /// The id of it, the way it is written down.
    pub fn id(self) -> &'static str {
        match self {
            Activity::Files => "files",
            Activity::Search => "search",
            Activity::SourceControl => "sourceControl",
            Activity::Debug => "debug",
            Activity::Extensions => "extensions",
        }
    }

    /// The sections of the side bar that belong to the editor.
    pub fn sections() -> Vec<Section> {
        Activity::ALL.iter().map(|one| Section::Builtin(*one)).collect()
    }
}

/// One thing the side bar can show.
///
/// The editor has sections of its own, and an extension may add one of its
/// own: a **view**. The two are told apart by the thing itself, so that a
/// section can be named, drawn and picked without knowing where it came from.
#[derive(Clone, Debug)]
pub enum Section {
    /// One of the editor's own.
    Builtin(Activity),
    /// A view that an extension added.
    ///
    /// The id says **which** view it is; the name is what the person reads.
    /// Two sections with one id are one section, whatever their names say.
    View {
        /// The id of the view.
        id: String,
        /// The name the person reads above it.
        name: String,
    },
}

impl Section {
    /// The identity of the section: the id of the view, or the activity.
    pub fn id(&self) -> String {
        match self {
            Section::Builtin(activity) => activity.id().to_owned(),
            Section::View { id, .. } => id.clone(),
        }
    }

    /// The name the person reads.
    pub fn label(&self) -> &str {
        match self {
            Section::Builtin(activity) => activity.label(),
            Section::View { name, .. } => name,
        }
    }
}

/// Two sections are one section when they say the same id.
///
/// The name of a view is what the person reads, not what the view **is**: two
/// sections with one id are one section, and the names may differ.
impl PartialEq for Section {
    fn eq(&self, other: &Self) -> bool {
        self.id() == other.id()
    }
}

impl Eq for Section {}

impl std::hash::Hash for Section {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.id().hash(state);
    }
}

/// The numbers that are drawn on the activities.
///
/// The numbers are drawn on the icons, so that the person sees that there is
/// something to look at without going to look at it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Badges {
    /// How many hits the last search found.
    pub search: usize,
    /// How many files git knows have changed.
    pub source_control: usize,
    /// How many breakpoints there are.
    pub debug: usize,
}

impl Badges {
    /// The number that is drawn on the activity, if there is one.
    pub fn of(&self, section: &Section) -> Option<usize> {
        let count = match section {
            Section::Builtin(Activity::Search) => self.search,
            Section::Builtin(Activity::SourceControl) => self.source_control,
            Section::Builtin(Activity::Debug) => self.debug,
            Section::Builtin(Activity::Files) | Section::Builtin(Activity::Extensions) => 0,
            // A view of an extension has no number of its own yet.
            Section::View { .. } => 0,
        };
        (count > 0).then_some(count)
    }
}

/// The section the side bar shows, and whether it is shown at all.
///
/// The section is a state: switching to another one and back again leaves
/// the content of the section as it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SideBar {
    /// The section that is on screen.
    pub section: Section,
    /// Whether the side bar is shown.
    pub open: bool,
}

impl Default for SideBar {
    fn default() -> Self {
        SideBar {
            section: Section::Builtin(Activity::Files),
            open: true,
        }
    }
}

impl SideBar {
    /// The activity that was picked.
    ///
    /// Picking the activity that is on screen hides the side bar; picking
    /// another one shows that one. This is the way VS Code does it.
    pub fn pick(&mut self, section: Section) {
        if self.open && self.section == section {
            self.open = false;
            return;
        }
        self.section = section;
        self.open = true;
    }

    /// Shows the section, whether it is shown already or not.
    pub fn show(&mut self, section: Section) {
        self.section = section;
        self.open = true;
    }

    /// Hides the side bar.
    pub fn hide(&mut self) {
        self.open = false;
    }

    /// Whether the side bar is shown.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The section that is on screen, if the side bar is shown.
    pub fn selected(&self) -> Option<&Section> {
        self.open.then_some(&self.section)
    }

    /// The section after this one, going round to the first one.
    ///
    /// The list is the one that is on screen: the editor's own sections and
    /// the views the extensions added. A section that is not in the list any
    /// more (an extension was taken away) falls back to the first one.
    pub fn next(&self, sections: &[Section]) -> Section {
        if sections.is_empty() {
            return self.section.clone();
        }
        match sections.iter().position(|one| one == &self.section) {
            Some(index) => sections[(index + 1) % sections.len()].clone(),
            None => sections[0].clone(),
        }
    }

    /// The section before this one, going round to the last one.
    pub fn previous(&self, sections: &[Section]) -> Section {
        if sections.is_empty() {
            return self.section.clone();
        }
        match sections.iter().position(|one| one == &self.section) {
            Some(index) => sections[(index + sections.len() - 1) % sections.len()].clone(),
            None => sections[sections.len() - 1].clone(),
        }
    }
}

/// One activity on the bar.
#[derive(Clone, Debug, PartialEq)]
pub struct ActivityItem {
    /// Which section it is.
    pub section: Section,
    /// The number that is drawn on the icon, if there is one.
    pub badge: Option<usize>,
    /// Whether this is the activity that is on screen.
    pub selected: bool,
    /// Where the icon is drawn.
    pub rect: Rect,
}

/// The bar with the activities.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActivityBar {
    /// The activities, in the order they are drawn.
    pub items: Vec<ActivityItem>,
}

impl ActivityBar {
    /// Works out where every activity is drawn.
    ///
    /// `selected` is the section that is on screen. When the side bar is
    /// hidden there is none, and no activity is picked.
    ///
    /// The **views** are the sections the extensions added: they come after
    /// the editor's own, in the order the extensions were found.
    pub fn layout(
        bar: Rect,
        selected: Option<&Section>,
        badges: &Badges,
        views: &[Section],
    ) -> ActivityBar {
        let mut all = Activity::sections();
        all.extend(views.iter().cloned());
        let items = all
            .iter()
            .enumerate()
            .map(|(index, section)| ActivityItem {
                section: section.clone(),
                badge: badges.of(section),
                selected: selected == Some(section),
                rect: Rect::new(
                    bar.origin.x,
                    bar.origin.y + index as f32 * ITEM_HEIGHT,
                    bar.size.width,
                    ITEM_HEIGHT,
                ),
            })
            .collect();
        ActivityBar { items }
    }

    /// The section that was clicked, if one was.
    pub fn hit(&self, point: Point) -> Option<Section> {
        self.items
            .iter()
            .find(|item| item.rect.contains(point))
            .map(|item| item.section.clone())
    }
}

/// Draws the bar and its icons.
///
/// The icons are made of shapes, not of pictures: the editor has no images of
/// its own, and a shape that fits the theme is worth more than a picture
/// that does not.
pub fn draw(scene: &mut FrameScene, viewport: Rect, bar: Rect, items: &[ActivityItem]) {
    scene.push_quad(bar, BAR_COLOR, viewport);
    scene.push_quad(
        Rect::new(bar.max_x() - 1.0, bar.origin.y, 1.0, bar.size.height),
        BORDER_COLOR,
        viewport,
    );

    for item in items {
        if item.selected {
            // The activity that is on screen has a bar on its left: the
            // person has to see which one it is without reading.
            scene.push_quad(
                Rect::new(bar.origin.x, item.rect.origin.y, 2.0, item.rect.size.height),
                MARK_COLOR,
                viewport,
            );
        }
        let color = if item.selected {
            ICON_ACTIVE_COLOR
        } else {
            ICON_COLOR
        };
        let icon = Rect::new(
            item.rect.origin.x + (item.rect.size.width - ICON_SIZE) / 2.0,
            item.rect.origin.y + (ITEM_HEIGHT - ICON_SIZE) / 2.0,
            ICON_SIZE,
            ICON_SIZE,
        );
        draw_icon(scene, viewport, &item.section, icon, color);
        if let Some(count) = item.badge {
            draw_badge(scene, viewport, item.rect, count);
        }
    }
}

/// Draws the icon of one activity.
fn draw_icon(
    scene: &mut FrameScene,
    viewport: Rect,
    section: &Section,
    icon: Rect,
    color: Color,
) {
    icons::draw(scene, viewport, icon, icon_of(section), color);
}

/// The glyph of an activity in the icon font.
///
/// The names are the ones Codicons gives them: the file tree is `files`, the
/// debugger is `debug-alt` (the bug with a play mark on it).
///
/// An extension cannot bring an icon of its own yet, so a view of an
/// extension gets the icon of the extensions: it says that this one belongs
/// to an extension.
fn icon_of(section: &Section) -> icons::Icon {
    match section {
        Section::Builtin(Activity::Files) => icons::Icon::Files,
        Section::Builtin(Activity::Search) => icons::Icon::Search,
        Section::Builtin(Activity::SourceControl) => icons::Icon::SourceControl,
        Section::Builtin(Activity::Debug) => icons::Icon::Debug,
        Section::Builtin(Activity::Extensions) | Section::View { .. } => icons::Icon::Extensions,
    }
}

/// Draws the number that tells how much there is.
fn draw_badge(scene: &mut FrameScene, viewport: Rect, item: Rect, count: usize) {
    let text = count.to_string();
    // The badge is as wide as its number: a badge that is too wide covers the
    // icon next to it.
    let width = (text.len() as f32 * 7.0 + 8.0).min(item.size.width - 4.0);
    let badge = Rect::new(
        item.max_x() - width - 2.0,
        item.max_y() - BADGE_HEIGHT - 4.0,
        width,
        BADGE_HEIGHT,
    );
    scene.push_quad(badge, BADGE_COLOR, viewport);
    scene.push_text(
        text,
        Rect::new(badge.origin.x, badge.origin.y + 1.0, badge.size.width, BADGE_HEIGHT),
        codeweaver_render::TextStyle {
            clip: viewport,
            color: BADGE_TEXT_COLOR,
            font_size: 10.0,
            line_height: 12.0,
            family: codeweaver_render::TextFamily::SansSerif,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bar of a window that is 800 pixels wide.
    fn bar() -> Rect {
        Rect::new(0.0, 0.0, 48.0, 800.0)
    }

    /// A view an extension added.
    fn a_view(id: &str, name: &str) -> Section {
        Section::View {
            id: id.to_owned(),
            name: name.to_owned(),
        }
    }

    /// The bar with nothing but the editor's own sections.
    fn the_bar() -> ActivityBar {
        ActivityBar::layout(bar(), None, &Badges::default(), &[])
    }

    #[test]
    fn the_bar_has_five_activities_in_the_order_they_are_drawn() {
        let items = the_bar();
        let sections: Vec<Section> = items.items.iter().map(|item| item.section.clone()).collect();
        assert_eq!(sections, vec![
            Section::Builtin(Activity::Files),
            Section::Builtin(Activity::Search),
            Section::Builtin(Activity::SourceControl),
            Section::Builtin(Activity::Debug),
            Section::Builtin(Activity::Extensions),
        ]);
    }

    #[test]
    fn the_activities_are_stacked_one_under_the_other() {
        let items = the_bar();
        assert_eq!(items.items[0].rect.origin.y, 0.0);
        assert_eq!(items.items[1].rect.origin.y, ITEM_HEIGHT);
        assert_eq!(items.items[4].rect.origin.y, 4.0 * ITEM_HEIGHT);
        for item in &items.items {
            assert_eq!(item.rect.origin.x, 0.0);
            assert_eq!(item.rect.size.width, 48.0);
        }
    }

    #[test]
    fn the_activity_that_was_clicked_is_the_one_under_the_point() {
        let items = the_bar();
        assert_eq!(
            items.hit(Point { x: 24.0, y: 10.0 }),
            Some(Section::Builtin(Activity::Files))
        );
        assert_eq!(
            items.hit(Point { x: 24.0, y: 60.0 }),
            Some(Section::Builtin(Activity::Search))
        );
        assert_eq!(items.hit(Point { x: 24.0, y: 500.0 }), None);
        assert_eq!(items.hit(Point { x: 100.0, y: 10.0 }), None);
    }

    #[test]
    fn the_activity_that_is_on_screen_is_marked() {
        let items = ActivityBar::layout(
            bar(),
            Some(&Section::Builtin(Activity::Debug)),
            &Badges::default(),
            &[],
        );
        assert!(items.items[3].selected);
        assert!(!items.items[0].selected);
    }

    #[test]
    fn a_hidden_side_bar_has_no_activity_on_screen() {
        let items = the_bar();
        assert!(items.items.iter().all(|item| !item.selected));
    }

    #[test]
    fn the_badge_tells_how_much_there_is() {
        let badges = Badges {
            search: 3,
            source_control: 12,
            debug: 0,
        };
        let items = ActivityBar::layout(bar(), None, &badges, &[]);
        assert_eq!(items.items[1].badge, Some(3));
        assert_eq!(items.items[2].badge, Some(12));
        // A section with nothing in it has no badge: a zero says nothing.
        assert_eq!(items.items[3].badge, None);
        assert_eq!(items.items[0].badge, None);
    }

    #[test]
    fn the_keyboard_can_walk_through_the_activities() {
        let mut side = SideBar::default();
        let sections = Activity::sections();
        // The walk is the caller's: `next` says which one comes next, and
        // the caller shows it.
        assert_eq!(side.next(&sections), Section::Builtin(Activity::Search));
        side.show(Section::Builtin(Activity::Search));
        assert_eq!(
            side.next(&sections),
            Section::Builtin(Activity::SourceControl)
        );
        side.show(Section::Builtin(Activity::Extensions));
        assert_eq!(side.next(&sections), Section::Builtin(Activity::Files));
        assert_eq!(
            side.previous(&sections),
            Section::Builtin(Activity::Debug)
        );
        side.show(Section::Builtin(Activity::Debug));
        assert_eq!(
            side.previous(&sections),
            Section::Builtin(Activity::SourceControl)
        );
    }

    #[test]
    fn the_side_bar_starts_with_the_files_of_the_project() {
        let side = SideBar::default();
        assert!(side.is_open());
        assert_eq!(side.selected(), Some(&Section::Builtin(Activity::Files)));
    }

    #[test]
    fn picking_an_activity_shows_its_section() {
        let mut side = SideBar::default();
        side.pick(Section::Builtin(Activity::Debug));
        assert!(side.is_open());
        assert_eq!(side.selected(), Some(&Section::Builtin(Activity::Debug)));
    }

    #[test]
    fn picking_the_same_activity_again_hides_the_side_bar() {
        let mut side = SideBar::default();
        side.pick(Section::Builtin(Activity::Files));
        assert!(!side.is_open());
        assert_eq!(side.selected(), None);
    }

    #[test]
    fn the_section_is_a_state_and_stays_what_it_was() {
        let mut side = SideBar::default();
        side.pick(Section::Builtin(Activity::Search));
        side.pick(Section::Builtin(Activity::Debug));
        // The side bar was hidden and shown again: the section it shows is
        // the one that was picked last.
        assert_eq!(side.selected(), Some(&Section::Builtin(Activity::Debug)));
        side.pick(Section::Builtin(Activity::Debug));
        assert_eq!(side.section, Section::Builtin(Activity::Debug));
    }

    #[test]
    fn the_side_bar_can_be_hidden_and_shown_again() {
        let mut side = SideBar::default();
        side.hide();
        assert!(!side.is_open());
        side.show(Section::Builtin(Activity::Extensions));
        assert!(side.is_open());
        assert_eq!(side.selected(), Some(&Section::Builtin(Activity::Extensions)));
    }

    #[test]
    fn the_view_of_an_extension_is_on_the_bar_after_the_own_ones() {
        let view = a_view("one.panel", "我的面板");
        let items = ActivityBar::layout(bar(), None, &Badges::default(), std::slice::from_ref(&view));
        assert_eq!(items.items.len(), 6);
        assert_eq!(items.items[5].section, view);
        // It is drawn below the five of the editor.
        assert_eq!(items.items[5].rect.origin.y, 5.0 * ITEM_HEIGHT);
    }

    #[test]
    fn the_view_of_an_extension_can_be_clicked() {
        let view = a_view("one.panel", "我的面板");
        let items = ActivityBar::layout(bar(), None, &Badges::default(), std::slice::from_ref(&view));
        assert_eq!(items.hit(Point { x: 24.0, y: 5.0 * ITEM_HEIGHT + 10.0 }), Some(view));
    }

    #[test]
    fn two_views_with_one_id_are_one_section() {
        let one = a_view("one.panel", "第一个名字");
        let another = a_view("one.panel", "第二个名字");
        assert_eq!(one, another);
        // The name is what the person reads; the id is what the view **is**.
        assert_eq!(one.label(), "第一个名字");
        assert_eq!(another.label(), "第二个名字");
    }

    #[test]
    fn the_keyboard_walks_into_the_view_of_an_extension() {
        let view = a_view("one.panel", "我的面板");
        let mut sections = Activity::sections();
        sections.push(view.clone());
        let mut side = SideBar::default();
        side.show(Section::Builtin(Activity::Extensions));
        assert_eq!(side.next(&sections), view);
        side.show(view);
        assert_eq!(side.next(&sections), Section::Builtin(Activity::Files));
    }

    #[test]
    fn a_section_that_is_gone_falls_back_to_the_first_one() {
        let mut side = SideBar::default();
        side.show(a_view("gone.panel", "走了的视图"));
        let sections = Activity::sections();
        assert_eq!(side.next(&sections), Section::Builtin(Activity::Files));
    }
}
