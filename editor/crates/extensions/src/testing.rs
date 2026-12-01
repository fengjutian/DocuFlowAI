//! The folders the checks of this crate write in.
//!
//! The binary of the checks runs with the low label of the workspace, so it
//! cannot write into the folder of the system; the folder of the crate is
//! inside the workspace, where writing works.

use std::fs;
use std::path::PathBuf;

/// A folder of its own, for one check.
pub(crate) fn scratch_dir(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-scratch")
        .join(name);
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).expect("the scratch directory can be created");
    directory
}
