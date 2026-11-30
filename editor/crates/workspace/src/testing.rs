//! The files the checks write to.
//!
//! They live inside the crate's own build directory, because the binary of
//! the checks runs with the low integrity label of the workspace, and a low
//! integrity process cannot write to the folders of the user (the
//! `%LOCALAPPDATA%` of the machine, for one).

use std::fs;
use std::path::PathBuf;

/// The directory the scratch files of the checks live in.
fn root() -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-scratch");
    fs::create_dir_all(&root).expect("the scratch directory can be created");
    root
}

/// A directory of its own, for a check that needs more than one file.
pub(crate) fn scratch_dir(name: &str) -> PathBuf {
    let directory = root().join(name);
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).expect("the scratch directory can be created");
    directory
}
