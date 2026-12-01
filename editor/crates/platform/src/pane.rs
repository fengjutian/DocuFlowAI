//! One open document, and everything that belongs to it.
//!
//! The editor used to have exactly one document: the text, the view of it and
//! the highlights were fields of the window. With more than one file open at a
//! time, all of that belongs to the *file*, not to the window — so it lives
//! here, and the window keeps a list of panes.
//!
//! A pane owns:
//!
//! - the text and its history (`Editor`),
//! - the file on disk, when there is one (`Document`),
//! - the scroll position and the layout of the text (`EditorView`),
//! - the highlighter, which runs on a thread of its own (`SyntaxWorker`),
//! - what the language server said about the document.

use std::ops::Range;

use codeweaver_editor_core::Editor;
use codeweaver_syntax::{Foldable, Highlight, HighlightPolicy, Language, SyntaxWorker};
use codeweaver_text::BufferVersion;
use codeweaver_workspace::Document;
use codeweaver_workbench::TabId;

use crate::breadcrumbs;
use crate::editor_view::{EditorView, Mark};
use crate::folding::Folds;
use crate::multicursor::ColumnSelection;

/// One open document.
pub struct EditorPane {
    /// The tab this pane belongs to.
    pub tab: TabId,
    /// The text of the document and the history of the changes to it.
    pub editor: Editor,
    /// The file on disk, when the document has one.
    pub document: Option<Document>,
    /// The scroll position and the layout of the text.
    pub view: EditorView,
    /// The highlighter, on a thread of its own.
    pub syntax: SyntaxWorker,
    /// The sizes at which the highlighter gives up.
    ///
    /// The policy is kept here as well as in the worker: the pane has to
    /// decide whether a file is too big *before* it copies the text over, and
    /// the worker has to decide again on its own thread. The two are always
    /// the same.
    pub policy: HighlightPolicy,
    /// The highlights of the last answer of the highlighter.
    pub highlights: Vec<Highlight>,
    /// Whether the document is too big to be highlighted.
    pub degraded: bool,
    /// What the language server found wrong in the document.
    pub marks: Vec<Mark>,
    /// How many of the marks are errors.
    pub errors: usize,
    /// How many of the marks are warnings.
    pub warnings: usize,
    /// The URI of the document.
    ///
    /// It is known from the moment the file is opened: whether a file is
    /// open is a question about the file, not about the language server.
    pub document_uri: Option<String>,
    /// The version the language server was told about.
    pub server_version: Option<u64>,
    /// The version and the range the highlighter was last asked about.
    ///
    /// The highlighter is asked again when the text or the visible part
    /// changed; a scroll is a new range, a keystroke is a new version.
    ///
    /// The third part of the key is the caret, and only when it is next to a
    /// bracket: a caret in the middle of a word has nothing to do with
    /// brackets, and asking about it would copy the whole document for
    /// nothing.
    pub asked: Option<(BufferVersion, Range<usize>, Option<usize>)>,
    /// The bracket that goes with the one next to the caret.
    ///
    /// It is found on the highlighter's own thread, because the answer is a
    /// fact about the syntax tree.
    pub matching: Option<Range<usize>>,
    /// The regions of the document that are folded.
    ///
    /// The state of a fold belongs to the file: two columns show two files,
    /// and each of them folds its own.
    pub folds: Folds,
    /// The regions of the document that can be folded.
    ///
    /// They are found on the highlighter's own thread, because they are a
    /// fact about the syntax tree.
    pub foldables: Vec<Foldable>,
    /// The pieces of the path of this file.
    ///
    /// The path belongs to the file and not to the window: two columns show
    /// two files, and each of them has its own path above the text.
    pub crumbs: Vec<breadcrumbs::Crumb>,
    /// The box of text that is being selected, when there is one.
    ///
    /// A box is the same columns of several lines. It belongs to the file:
    /// the box of one file is not the box of another.
    pub column: Option<ColumnSelection>,
}

impl EditorPane {
    /// A pane for a document that is not on disk yet.
    pub fn scratch(tab: TabId, language: Option<Language>) -> Self {
        EditorPane {
            tab,
            editor: Editor::new(""),
            document: None,
            view: EditorView::new(),
            syntax: SyntaxWorker::new(language),
            policy: HighlightPolicy::default(),
            highlights: Vec::new(),
            degraded: false,
            marks: Vec::new(),
            errors: 0,
            warnings: 0,
            document_uri: None,
            server_version: None,
            asked: None,
            matching: None,
            folds: Folds::default(),
            foldables: Vec::new(),
            crumbs: Vec::new(),
            column: None,
        }
    }

    /// A pane for a file that was opened.
    pub fn opened(tab: TabId, document: Document, language: Option<Language>) -> Self {
        let editor = Editor::new(document.saved_text());
        // The document has its address from the start: the editor has to know
        // which files are open even when no language server is running.
        let document_uri = Some(codeweaver_lsp::protocol::file_uri(document.path()));
        EditorPane {
            tab,
            editor,
            document: Some(document),
            view: EditorView::new(),
            syntax: SyntaxWorker::new(language),
            policy: HighlightPolicy::default(),
            highlights: Vec::new(),
            degraded: false,
            marks: Vec::new(),
            errors: 0,
            warnings: 0,
            document_uri,
            server_version: None,
            asked: None,
            matching: None,
            folds: Folds::default(),
            foldables: Vec::new(),
            crumbs: Vec::new(),
            column: None,
        }
    }

    /// Sets the sizes at which the highlighter gives up.
    ///
    /// The new limits are used by the pane and by the worker, so that the two
    /// never disagree about whether a file is too big.
    pub fn set_policy(&mut self, policy: HighlightPolicy) {
        if self.policy == policy {
            return;
        }
        self.policy = policy;
        self.syntax.set_policy(policy);
        // The highlighter is asked again about the text on screen. Without
        // this, a file that was too big stays uncoloured even after the limit
        // is raised: the pane remembers that it has already asked, and the
        // question it remembers is about the limit that was in force then.
        self.asked = None;
    }

    /// Whether the document has changes that are not on disk yet.
    ///
    /// The answer is read from the text and the file, not remembered: a
    /// remembered flag is wrong the moment something else touches the buffer.
    pub fn is_dirty(&self) -> bool {
        match self.document.as_ref() {
            Some(document) => document.is_dirty(&self.editor.text()),
            None => !self.editor.text().is_empty(),
        }
    }

    /// Tells the view which regions are folded.
    ///
    /// The view does not know about the folds: it is told, so that it can
    /// leave the lines of a folded region out and put the dot at the end of
    /// the first line of it.
    pub fn tell_the_view_about_the_folds(&mut self) {
        let folded = self.folds.folded_regions(self.editor.buffer());
        self.view.folded = folded;
    }
}
