//! The icons of the chrome of the editor.
//!
//! The shapes that used to be drawn here — discs, rings, triangles, outlines —
//! said "some kind of button" and nothing more. The editor now carries the
//! glyphs of **Codicons**, the icon font of Visual Studio Code, so that the
//! activity bar and the marks in front of file names read the way they do in
//! the editor people already know.
//!
//! The font is part of the editor (it is not installed on the machine):
//! `editor/assets/codicons/codicon.ttf`, with its licenses next to it. The
//! family of a run of icon text is [`TextFamily::Icon`], which the renderer
//! loads from memory.
//!
//! Every icon names the codepoint of its glyph. The font says its ascent is
//! the whole em, so a glyph drawn at `font-size = the size of the box` fills
//! the box; centering the glyph is centering the box in the room the caller
//! gives.

use codeweaver_render::{Color, FrameScene, Rect, TextFamily, TextStyle};

/// The size of the icon of an activity.
pub const ACTIVITY_SIZE: f32 = 20.0;

/// One icon of the chrome.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    /// The files of the project.
    Files,
    /// The text that is looked for.
    Search,
    /// The changes git knows about.
    SourceControl,
    /// The debugger.
    Debug,
    /// The extensions.
    Extensions,
    /// A file of code.
    FileCode,
    /// A file that says how something is run or built.
    FileSetting,
    /// A file that is read by a person.
    FileText,
    /// A picture.
    FilePicture,
    /// A file that names the folders of a project.
    FileWorkspace,
    /// A file the editor does not know.
    File,
    /// A folder that is closed.
    Folder,
    /// A folder that is open.
    FolderOpened,
    /// The mark of a folder that is folded open.
    ChevronDown,
    /// The mark of a folder that is folded shut.
    ChevronRight,
}

impl Icon {
    /// The codepoint of the glyph in the icon font.
    ///
    /// The numbers come from the `codicon.css` of the package, whose comments
    /// name every icon; they are written here so that the font can be updated
    /// without hunting for magic numbers in the drawing code.
    pub fn codepoint(self) -> char {
        match self {
            Icon::Files => '\u{eaf0}',
            Icon::Search => '\u{ea6d}',
            Icon::SourceControl => '\u{ea68}',
            Icon::Debug => '\u{eb91}',
            Icon::Extensions => '\u{eae6}',
            Icon::FileCode => '\u{eae9}',
            Icon::FileSetting => '\u{eb51}',
            Icon::FileText => '\u{ec5e}',
            Icon::FilePicture => '\u{eaea}',
            Icon::FileWorkspace => '\u{eb57}',
            Icon::File => '\u{ea7b}',
            Icon::Folder => '\u{ea83}',
            Icon::FolderOpened => '\u{eaf7}',
            Icon::ChevronDown => '\u{eab4}',
            Icon::ChevronRight => '\u{eab6}',
        }
    }

    /// The name of the icon in the font, for the tests and for a log.
    pub fn name(self) -> &'static str {
        match self {
            Icon::Files => "files",
            Icon::Search => "search",
            Icon::SourceControl => "source-control",
            Icon::Debug => "debug-alt",
            Icon::Extensions => "extensions",
            Icon::FileCode => "file-code",
            Icon::FileSetting => "settings-gear",
            Icon::FileText => "file-text",
            Icon::FilePicture => "file-media",
            Icon::FileWorkspace => "split-vertical",
            Icon::File => "file",
            Icon::Folder => "folder",
            Icon::FolderOpened => "folder-opened",
            Icon::ChevronDown => "chevron-down",
            Icon::ChevronRight => "chevron-right",
        }
    }
}

/// Draws an icon in the room the caller gives it.
///
/// The glyph is centered in `rect` and is drawn at the size of the smaller
/// side, so that an icon in a wide row and in a square box look the same.
pub fn draw(scene: &mut FrameScene, viewport: Rect, rect: Rect, icon: Icon, color: Color) {
    let size = rect.size.width.min(rect.size.height).max(1.0);
    let bounds = Rect::new(
        rect.origin.x + (rect.size.width - size) / 2.0,
        rect.origin.y + (rect.size.height - size) / 2.0,
        size,
        size,
    );
    scene.push_text(
        icon.codepoint().to_string(),
        bounds,
        TextStyle {
            clip: viewport,
            color,
            font_size: size,
            line_height: size,
            family: TextFamily::Icon,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Icon; 15] = [
        Icon::Files,
        Icon::Search,
        Icon::SourceControl,
        Icon::Debug,
        Icon::Extensions,
        Icon::FileCode,
        Icon::FileSetting,
        Icon::FileText,
        Icon::FilePicture,
        Icon::FileWorkspace,
        Icon::File,
        Icon::Folder,
        Icon::FolderOpened,
        Icon::ChevronDown,
        Icon::ChevronRight,
    ];

    #[test]
    fn every_icon_has_a_glyph_of_its_own() {
        let mut seen: Vec<char> = Vec::new();
        for icon in ALL {
            let glyph = icon.codepoint();
            assert!(
                !seen.contains(&glyph),
                "{} has the glyph of another icon",
                icon.name()
            );
            seen.push(glyph);
        }
    }

    #[test]
    fn the_glyphs_are_the_ones_the_font_of_codicons_names() {
        // The numbers of the package's `codicon.css`. A font that is updated
        // and moves a glyph has to be walked through here, not guessed at.
        assert_eq!(Icon::Files.codepoint(), '\u{eaf0}');
        assert_eq!(Icon::Search.codepoint(), '\u{ea6d}');
        assert_eq!(Icon::SourceControl.codepoint(), '\u{ea68}');
        assert_eq!(Icon::Debug.codepoint(), '\u{eb91}');
        assert_eq!(Icon::Extensions.codepoint(), '\u{eae6}');
        assert_eq!(Icon::FileCode.codepoint(), '\u{eae9}');
    }

    #[test]
    fn an_icon_is_drawn_as_one_run_of_the_icon_family() {
        let mut scene = FrameScene::default();
        draw(
            &mut scene,
            Rect::new(0.0, 0.0, 100.0, 100.0),
            Rect::new(10.0, 20.0, 20.0, 20.0),
            Icon::Search,
            Color::rgb(1.0, 1.0, 1.0),
        );
        assert_eq!(scene.glyph_runs.len(), 1, "one glyph");
        let run = &scene.glyph_runs[0];
        assert_eq!(run.family, TextFamily::Icon);
        assert_eq!(run.text, Icon::Search.codepoint().to_string());
        assert_eq!(run.font_size, 20.0);
        assert_eq!(run.bounds.origin.x, 10.0);
        assert_eq!(run.bounds.origin.y, 20.0);
    }

    #[test]
    fn an_icon_is_centered_in_a_room_that_is_not_square() {
        let mut scene = FrameScene::default();
        draw(
            &mut scene,
            Rect::new(0.0, 0.0, 100.0, 100.0),
            Rect::new(0.0, 0.0, 40.0, 20.0),
            Icon::Files,
            Color::rgb(1.0, 1.0, 1.0),
        );
        let run = &scene.glyph_runs[0];
        assert_eq!(run.font_size, 20.0, "the smaller side is the size");
        assert_eq!(run.bounds.origin.x, 10.0, "the middle of the row");
    }
}
