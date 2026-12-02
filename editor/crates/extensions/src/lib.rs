//! The extensions of the editor: what they are, where they live, and which of
//! them are on.
//!
//! This crate is the **bookkeeping** of the extension ecosystem, not the
//! running of it: it reads `extension.json`, finds the folders that hold
//! extensions, and remembers which ones the person switched off. Starting an
//! extension's program is a later step, and it is not in this crate.
//!
//! Nothing here knows about a window: the files and folders are handed in, so
//! that every rule can be read and tested without an editor.

mod discovery;
mod install;
mod manifest;
mod store;
#[cfg(test)]
mod testing;

pub use discovery::{
    discover, project_folder, user_folder, Discovery, Installed, FILE_NAME as MANIFEST_FILE_NAME,
};
pub use install::{install, is_in, uninstall};
pub use manifest::{
    parse, read, Contribution, Loaded as LoadedManifest, Manifest, MenuContribution,
    ViewContribution, SIDEBAR_CONTAINER, VIEW_TITLE_MENU,
};
pub use store::{read as read_store, user_path, write as write_store, Loaded as LoadedStore, Store};
