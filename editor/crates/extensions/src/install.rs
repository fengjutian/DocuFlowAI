//! Putting an extension into the extensions folder, and taking it out again.
//!
//! An extension is a folder with a manifest in it. Installing one is
//! **copying that folder** into the extensions folder of the user, under the
//! name of the extension; uninstalling one is **taking that folder away**.
//!
//! Two rules matter more than the copying itself:
//!
//! * **What is not an extension is not installed.** A folder without a
//!   manifest is a folder of something else, and the person is told so.
//! * **Only what the editor put there is taken away.** An extension that
//!   lives in the project (`.codeweaver/extensions`) is the person's own
//!   source code: deleting it would be a surprise, so it is refused and the
//!   way to turn it off is named instead.
//!
//! Whether a folder is *the same* folder is decided by the file system, not
//! by the way the path is written: `C:/x/../x` and `C:/x` are one folder, and
//! a check that compares the strings would install a second copy of it.

use std::path::Path;

use crate::discovery::{FILE_NAME, Installed};
use crate::manifest;

/// Installs the extension in `source` into `folder`.
///
/// `folder` is the extensions folder of the user. The copy is named after the
/// id of the extension, so that the folder that holds it says which extension
/// it is.
///
/// `known` is the extensions that are installed already. An extension whose
/// **id** is the same is not installed a second time: the id is what an
/// extension is, and the folder it is in may be written in any way at all.
///
/// The manifest is read **before** anything is written: an extension whose
/// manifest cannot be read is not installed, and the reason it could not be
/// read is what is said.
pub fn install(
    source: &Path,
    folder: &Path,
    known: &[Installed],
) -> Result<Installed, String> {
    if !source.is_dir() {
        return Err(format!(
            "{} 不是一个文件夹，没有东西可以装",
            source.display()
        ));
    }
    let manifest_path = source.join(FILE_NAME);
    if !manifest_path.is_file() {
        return Err(format!(
            "{} 里没有 {FILE_NAME}：这不是一个扩展",
            source.display()
        ));
    }
    let loaded = manifest::read(&manifest_path);
    let Some(manifest) = loaded.manifest else {
        // The reasons are the ones the manifest gave: they say which field is
        // wrong, and a person who wrote the manifest is the one who can fix
        // it.
        return Err(loaded.errors.join("；"));
    };

    let id = manifest.id();
    // The id is the identity of an extension: two extensions with one id are
    // one extension, wherever they happen to live.
    if let Some(there) = known
        .iter()
        .find(|one| one.manifest.id() == id)
        .map(|one| one.folder.clone())
    {
        return Err(format!(
            "扩展 {id} 已经装过了（在 {}）；要换一份的话，先把旧的删了",
            there.display()
        ));
    }
    let target = folder.join(&id);
    if target.exists() {
        return Err(format!(
            "扩展 {id} 已经装过了（在 {}）；要换一份的话，先把旧的删了",
            target.display()
        ));
    }

    copy_folder(source, &target)?;
    Ok(Installed {
        folder: target,
        manifest,
        enabled: true,
    })
}

/// Takes the folder of an extension away.
///
/// The extension has to be in `user_folder`: an extension of the project is
/// the person's own source, and it is not deleted here.
pub fn uninstall(installed: &Installed, user_folder: &Path) -> Result<(), String> {
    if !installed.folder.exists() {
        // Somebody took the folder away from the outside. There is nothing
        // left to take away, and saying so is better than saying that the
        // extension is somebody else's.
        return Err(format!(
            "扩展 {} 的文件夹已经不在了（{}）",
            installed.manifest.id(),
            installed.folder.display()
        ));
    }
    if !is_in(&installed.folder, user_folder) {
        return Err(format!(
            "扩展 {} 在 {}，不在你的扩展目录里：这是工程里的扩展，删了会动了你的源码；把它关掉就行",
            installed.manifest.id(),
            installed.folder.display()
        ));
    }
    remove_folder(&installed.folder)
}

/// Whether the folder is **inside** the other one.
///
/// The two folders are asked of the file system first: the file system knows
/// what a path really points at, and the way a path is written does not
/// change what it points at. A folder that is not there is **not** inside
/// anything: it is nowhere, and saying so is better than guessing.
pub fn is_in(folder: &Path, parent: &Path) -> bool {
    let Ok(folder) = folder.canonicalize() else {
        return false;
    };
    let Ok(parent) = parent.canonicalize() else {
        return false;
    };
    // The folder itself is not inside itself: the extensions folder is not an
    // extension.
    folder != parent && folder.starts_with(&parent)
}

/// Copies a folder and everything in it.
fn copy_folder(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|error| format!("{} 建不出来：{error}", to.display()))?;
    let entries = std::fs::read_dir(from)
        .map_err(|error| format!("{} 读不出来：{error}", from.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("{} 读不出来：{error}", from.display()))?;
        let path = entry.path();
        let name = entry.file_name();
        let target = to.join(&name);
        if path.is_dir() {
            copy_folder(&path, &target)?;
        } else {
            std::fs::copy(&path, &target).map_err(|error| {
                format!("{} 复制不到 {}：{error}", path.display(), target.display())
            })?;
        }
    }
    Ok(())
}

/// Takes a folder away, with everything in it.
fn remove_folder(folder: &Path) -> Result<(), String> {
    std::fs::remove_dir_all(folder)
        .map_err(|error| format!("{} 删不掉：{error}", folder.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::scratch_dir;
    use std::path::PathBuf;

    /// A folder with an extension in it.
    fn an_extension(folder: &Path, name: &str, with_main: bool) {
        std::fs::create_dir_all(folder).expect("the folder is made");
        let main = if with_main {
            r#", "main": "./main.js""#
        } else {
            ""
        };
        std::fs::write(
            folder.join(FILE_NAME),
            format!(
                r#"{{ "name": "{name}", "version": "1.0.0", "engines": {{ "codeweaver": ">=0.10.0" }}{main} }}"#
            ),
        )
        .expect("the manifest is written");
    }

    #[test]
    fn an_extension_is_copied_into_the_extensions_folder() {
        let source = scratch_dir("extensions-install-source").join("my-tool");
        an_extension(&source, "my-tool", true);
        std::fs::write(source.join("main.js"), "export function activate() {}\n")
            .expect("the program is written");
        let folder = scratch_dir("extensions-install-target");

        let installed = install(&source, &folder, &[]).expect("the extension is installed");
        assert_eq!(installed.manifest.id(), "my-tool");
        assert!(installed.folder.join(FILE_NAME).is_file(), "the manifest came along");
        assert!(
            installed.folder.join("main.js").is_file(),
            "the program came along"
        );
    }

    #[test]
    fn a_folder_that_is_not_an_extension_is_not_installed() {
        let source = scratch_dir("extensions-install-not-an-extension");
        std::fs::create_dir_all(&source).expect("the folder is made");
        let folder = scratch_dir("extensions-install-not-an-extension-target");

        let said = install(&source, &folder, &[]).expect_err("it is not an extension");
        assert!(said.contains("extension.json"), "got {said}");
        assert!(
            !folder.join("not-an-extension").exists(),
            "nothing was written"
        );
    }

    #[test]
    fn a_manifest_that_cannot_be_read_says_which_field_is_wrong() {
        let source = scratch_dir("extensions-install-broken");
        std::fs::create_dir_all(&source).expect("the folder is made");
        std::fs::write(source.join(FILE_NAME), r#"{ "version": "1.0.0" }"#)
            .expect("the manifest is written");
        let folder = scratch_dir("extensions-install-broken-target");

        let said = install(&source, &folder, &[]).expect_err("the manifest is not whole");
        assert!(said.contains("name"), "got {said}");
        assert!(
            std::fs::read_dir(&folder)
                .expect("the folder is there")
                .next()
                .is_none(),
            "nothing was written"
        );
    }

    #[test]
    fn an_extension_that_is_already_there_is_not_installed_again() {
        let source = scratch_dir("extensions-install-twice-source").join("one");
        an_extension(&source, "one", true);
        let folder = scratch_dir("extensions-install-twice-target");

        install(&source, &folder, &[]).expect("the first one is installed");
        let said = install(&source, &folder, &[]).expect_err("it is already there");
        assert!(said.contains("已经装过"), "got {said}");
    }

    #[test]
    fn an_extension_with_the_id_of_one_that_is_installed_is_not_installed_again() {
        // The same extension, in another folder: the id is what an extension
        // is, so it is the same extension and it is not installed twice.
        let source = scratch_dir("extensions-install-same-id-source").join("one");
        an_extension(&source, "one", true);
        let folder = scratch_dir("extensions-install-same-id-target");

        let known = vec![Installed {
            folder: PathBuf::from("C:/somewhere/else/one"),
            manifest: manifest::parse(
                r#"{ "name": "one", "version": "1.0.0", "engines": { "codeweaver": ">=0.10.0" } }"#,
            )
            .manifest
            .expect("the manifest is read"),
            enabled: true,
        }];

        let said = install(&source, &folder, &known).expect_err("it is the same extension");
        assert!(said.contains("已经装过"), "got {said}");
        assert!(
            said.contains("C:/somewhere/else/one"),
            "the place of the other one is said: {said}"
        );
        assert!(
            !folder.join("one").exists(),
            "the second copy was not made"
        );
    }

    #[test]
    fn an_extension_is_taken_away_again() {
        let source = scratch_dir("extensions-uninstall-source").join("one");
        an_extension(&source, "one", true);
        let folder = scratch_dir("extensions-uninstall-target");
        let installed = install(&source, &folder, &[]).expect("the extension is installed");

        uninstall(&installed, &folder).expect("the extension is removed");
        assert!(!installed.folder.exists(), "the folder is gone");
    }

    #[test]
    fn an_extension_of_the_project_is_not_taken_away() {
        let project = scratch_dir("extensions-uninstall-project");
        let source = project.join(".codeweaver").join("extensions").join("one");
        an_extension(&source, "one", true);
        let user = scratch_dir("extensions-uninstall-user");
        let installed = Installed {
            folder: source.clone(),
            manifest: manifest::parse(
                r#"{ "name": "one", "version": "1.0.0", "engines": { "codeweaver": ">=0.10.0" } }"#,
            )
            .manifest
            .expect("the manifest is read"),
            enabled: true,
        };

        let said = uninstall(&installed, &user).expect_err("it is not the user's");
        assert!(said.contains("关掉"), "got {said}");
        assert!(source.exists(), "the source is still there");
    }

    #[test]
    fn a_folder_is_in_its_parent_when_the_file_system_says_so() {
        let parent = scratch_dir("extensions-is-in");
        let child = parent.join("child");
        std::fs::create_dir_all(&child).expect("the folder is made");

        assert!(is_in(&child, &parent));
        assert!(!is_in(&parent, &parent), "a folder is not inside itself");
        assert!(!is_in(&parent.join("other"), &parent));
    }

    #[test]
    fn a_folder_written_in_another_way_is_the_same_folder() {
        // The same folder, written two ways: the check must not be fooled by
        // the way the path is written.
        let parent = scratch_dir("extensions-is-in-same");
        let child = parent.join("child");
        std::fs::create_dir_all(&child).expect("the folder is made");

        let roundabout = parent.join("child").join("..").join("child");
        assert!(is_in(&roundabout, &parent), "got the same folder");
    }
}
