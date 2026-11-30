//! The symbols of a project.
//!
//! The search finds text; the index finds the things that are **defined**.
//! A project that calls `main` a hundred times has one `main` in it, and this
//! is where that one place is written down.
//!
//! The index is built from the files on the disk, so it is a snapshot: a file
//! that is changed after the index was built still has the old symbols in it.
//! That is said out loud where the index is used, not hidden.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use codeweaver_syntax::{Language, SymbolKind, SymbolScanner};

use crate::tree;

/// The most bytes a file may have to be read into the index.
///
/// A megabyte of source is already far past what a person reads in one
/// sitting. The same limit the highlighter uses, so that the editor is
/// consistent about the files it is willing to look at.
pub const MAX_FILE_BYTES: u64 = 1_000_000;

/// The most lines a file may have to be read into the index.
pub const MAX_FILE_LINES: usize = 50_000;

/// The most files that are read when the index is built.
pub const MAX_FILES: usize = 5_000;

/// The most symbols that are collected when the index is built.
pub const MAX_SYMBOLS: usize = 50_000;

/// One symbol of the project, and the file it is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SymbolEntry {
    /// The file the symbol is in.
    pub path: PathBuf,
    /// The name of the symbol.
    pub name: String,
    /// What the symbol is.
    pub kind: SymbolKind,
    /// The line the symbol is on, counted from one.
    pub line: usize,
    /// The column the name of the symbol starts at, counted from zero.
    pub column: usize,
}

/// The symbols of a project.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SymbolIndex {
    /// The symbols, in the order the files were read.
    pub entries: Vec<SymbolEntry>,
    /// How many files were read.
    pub files: usize,
    /// How many files were skipped: they are not source, or they are too
    /// big, or they are not text.
    pub skipped: usize,
    /// Whether the index stopped because there were too many files.
    pub truncated: bool,
}

impl SymbolIndex {
    /// The places of the symbols whose name has the given text in it.
    ///
    /// The case of the letters does not count, and a symbol whose name
    /// **starts** with the text comes before one that only has it somewhere
    /// inside: the thing a person is looking for is almost always at the
    /// start of the name.
    ///
    /// The places are the numbers of the symbols in the list, so that the
    /// caller can hold on to them without borrowing the index.
    pub fn matching(&self, needle: &str) -> Vec<usize> {
        let needle = needle.trim().to_lowercase();
        if needle.is_empty() {
            return (0..self.entries.len()).collect();
        }
        let mut at_start: Vec<usize> = Vec::new();
        let mut inside: Vec<usize> = Vec::new();
        for (place, entry) in self.entries.iter().enumerate() {
            let name = entry.name.to_lowercase();
            if name.starts_with(&needle) {
                at_start.push(place);
            } else if name.contains(&needle) {
                inside.push(place);
            }
        }
        at_start.extend(inside);
        at_start
    }
}

/// How much of the project is read when the index is built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndexOptions {
    /// The most files that are read.
    pub max_files: usize,
    /// The most symbols that are collected.
    pub max_symbols: usize,
}

impl Default for IndexOptions {
    fn default() -> Self {
        IndexOptions {
            max_files: MAX_FILES,
            max_symbols: MAX_SYMBOLS,
        }
    }
}

/// Builds the index of the symbols of the given roots.
///
/// A root that names the same folder as another one is read once: the
/// folders are compared by what they are on the disk, not by the way they
/// are written down.
pub fn index_in(roots: &[PathBuf], options: IndexOptions) -> SymbolIndex {
    let mut index = SymbolIndex::default();
    let ignored = tree::ignored_directories();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    // The grammar and the queries of a language are built once: a project
    // holds thousands of files, and building them again for every file would
    // cost more than the parsing itself.
    let mut scanners: Vec<(Language, SymbolScanner)> = Vec::new();

    let mut directories: Vec<PathBuf> = Vec::new();
    for root in roots {
        let root = canonical(root);
        if seen.insert(root.clone()) {
            directories.push(root);
        }
    }

    while let Some(directory) = directories.pop() {
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if metadata.is_dir() {
                if !tree::is_ignored_directory(&name, &ignored) {
                    directories.push(entry.path());
                }
                continue;
            }
            if !metadata.is_file() {
                continue;
            }
            let path = entry.path();
            // The same file can be in two roots. It is one file, so it is
            // read once.
            if !seen.insert(path.clone()) {
                continue;
            }
            if index.files >= options.max_files {
                index.truncated = true;
                return index;
            }
            let Some(language) = language_of(&path) else {
                index.skipped += 1;
                continue;
            };
            if metadata.len() > MAX_FILE_BYTES {
                index.skipped += 1;
                continue;
            }
            let Ok(bytes) = fs::read(&path) else {
                index.skipped += 1;
                continue;
            };
            let Ok(text) = String::from_utf8(bytes) else {
                // Not UTF-8: not the text of the project.
                index.skipped += 1;
                continue;
            };
            if text.lines().count() > MAX_FILE_LINES {
                index.skipped += 1;
                continue;
            }
            index.files += 1;
            let position = scanners.iter().position(|(known, _)| *known == language);
            let scanner = match position {
                Some(position) => &mut scanners[position].1,
                None => {
                    scanners.push((language, SymbolScanner::new(language)));
                    let last = scanners.len() - 1;
                    &mut scanners[last].1
                }
            };
            for symbol in scanner.symbols_of(&text) {
                index.entries.push(SymbolEntry {
                    path: path.clone(),
                    name: symbol.name,
                    kind: symbol.kind,
                    line: symbol.line,
                    column: symbol.column,
                });
                if index.entries.len() >= options.max_symbols {
                    index.truncated = true;
                    return index;
                }
            }
        }
    }
    index
}

/// The language of a file, when the editor knows it and knows its symbols.
///
/// The extension decides, and not the name of the file: a `Cargo.toml` is a
/// manifest and holds no symbols, even though the highlighter reads it as
/// Rust.
fn language_of(path: &Path) -> Option<Language> {
    let extension = path.extension()?.to_str()?;
    let language = Language::from_extension(extension)?;
    if language.tag_queries().is_empty() {
        return None;
    }
    Some(language)
}

/// The folder as it is on the disk.
///
/// Two roots that name the same folder in two ways are one folder: the
/// paths are compared by what they are, not by the way they are written.
fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder with a file in it, written in the crate's own target folder.
    fn scratch_project(name: &str) -> PathBuf {
        let folder = crate::testing::scratch_dir(name);
        std::fs::create_dir_all(&folder).expect("the scratch folder");
        folder
    }

    /// Writes a file into the folder.
    fn write(folder: &Path, name: &str, text: &str) {
        std::fs::write(folder.join(name), text).expect("the file is written");
    }

    #[test]
    fn the_symbols_of_a_file_are_found() {
        let folder = scratch_project("index-symbols");
        write(&folder, "lib.rs", "pub fn hello() {}\nstruct Thing;\n");
        let index = index_in(&[folder], IndexOptions::default());
        let names: Vec<&str> = index.entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, vec!["hello", "Thing"]);
        assert_eq!(index.files, 1);
    }

    #[test]
    fn the_place_of_a_symbol_is_the_line_it_is_on() {
        let folder = scratch_project("index-line");
        write(&folder, "lib.rs", "fn first() {}\n\nfn second() {}\n");
        let index = index_in(&[folder], IndexOptions::default());
        let second = index
            .entries
            .iter()
            .find(|entry| entry.name == "second")
            .expect("the second function");
        assert_eq!(second.line, 3);
    }

    #[test]
    fn a_file_that_is_not_source_is_skipped() {
        let folder = scratch_project("index-not-source");
        write(&folder, "notes.md", "# not code\n");
        write(&folder, "data.json", "{\"a\": 1}\n");
        write(&folder, "lib.rs", "fn hello() {}\n");
        let index = index_in(&[folder], IndexOptions::default());
        assert_eq!(index.files, 1);
        assert_eq!(index.skipped, 2);
        assert_eq!(index.entries.len(), 1);
    }

    #[test]
    fn the_symbols_of_every_root_are_in_the_index() {
        let one = scratch_project("index-root-one");
        write(&one, "a.rs", "fn from_one() {}\n");
        let two = scratch_project("index-root-two");
        write(&two, "b.rs", "fn from_two() {}\n");
        let index = index_in(&[one, two], IndexOptions::default());
        let names: Vec<&str> = index.entries.iter().map(|entry| entry.name.as_str()).collect();
        assert!(names.contains(&"from_one"), "{names:?}");
        assert!(names.contains(&"from_two"), "{names:?}");
    }

    #[test]
    fn a_file_in_two_roots_is_one_file() {
        let outer = scratch_project("index-nested-outer");
        let inner = outer.join("inner");
        std::fs::create_dir_all(&inner).expect("the inner folder");
        write(&inner, "a.rs", "fn only_once() {}\n");
        let index = index_in(&[outer.clone(), inner], IndexOptions::default());
        let count = index
            .entries
            .iter()
            .filter(|entry| entry.name == "only_once")
            .count();
        assert_eq!(count, 1);
    }

    #[test]
    fn the_index_stops_when_there_are_too_many_files() {
        let folder = scratch_project("index-too-many");
        for number in 0..5 {
            write(&folder, &format!("file{number}.rs"), "fn hello() {}\n");
        }
        let index = index_in(
            &[folder],
            IndexOptions {
                max_files: 2,
                max_symbols: MAX_SYMBOLS,
            },
        );
        assert!(index.truncated);
        assert_eq!(index.files, 2);
    }

    #[test]
    fn the_index_stops_when_there_are_too_many_symbols() {
        let folder = scratch_project("index-too-many-symbols");
        write(&folder, "a.rs", "fn one() {}\nfn two() {}\nfn three() {}\n");
        let index = index_in(
            &[folder],
            IndexOptions {
                max_files: MAX_FILES,
                max_symbols: 2,
            },
        );
        assert!(index.truncated);
        assert_eq!(index.entries.len(), 2);
    }

    #[test]
    fn the_symbols_that_match_the_text_are_found() {
        let folder = scratch_project("index-match");
        write(&folder, "a.rs", "fn hello() {}\nfn goodbye() {}\n");
        let index = index_in(&[folder], IndexOptions::default());
        let found = index.matching("good");
        assert_eq!(found.len(), 1);
        assert_eq!(index.entries[found[0]].name, "goodbye");
    }

    #[test]
    fn the_case_of_the_letters_does_not_count() {
        let folder = scratch_project("index-case");
        write(&folder, "a.rs", "fn Hello() {}\n");
        let index = index_in(&[folder], IndexOptions::default());
        assert_eq!(index.matching("hello").len(), 1);
    }

    #[test]
    fn the_symbols_that_start_with_the_text_come_first() {
        let folder = scratch_project("index-order");
        write(&folder, "a.rs", "fn say_hello() {}\nfn hello_world() {}\n");
        let index = index_in(&[folder], IndexOptions::default());
        let found = index.matching("hello");
        assert_eq!(found.len(), 2);
        assert_eq!(index.entries[found[0]].name, "hello_world");
        assert_eq!(index.entries[found[1]].name, "say_hello");
    }

    #[test]
    fn an_empty_text_matches_everything() {
        let folder = scratch_project("index-empty");
        write(&folder, "a.rs", "fn hello() {}\n");
        let index = index_in(&[folder], IndexOptions::default());
        assert_eq!(index.matching("  ").len(), 1);
    }
}
