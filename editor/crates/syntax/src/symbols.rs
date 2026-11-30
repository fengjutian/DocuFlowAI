//! The symbols that are defined in a piece of text.
//!
//! The highlighter says what a piece of text *is*; the symbols say what a
//! piece of text *defines*. A call is not a definition: a project that calls
//! `main` a hundred times has one `main` in it, not a hundred.
//!
//! The work is split in two:
//!
//! - [`SymbolScanner`] holds the grammar and the queries of one language, so
//!   that a project is not built a new query for every file in it.
//! - [`symbols_of_text`] pulls the symbols out of one text.

use tree_sitter::{Node, Parser, Query, QueryCursor, StreamingIterator};

use crate::Language;

/// What a symbol is.
///
/// The kinds are what a person reads next to a name, so they are few: a
/// theme that has a colour for every kind of symbol is a theme nobody can
/// read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SymbolKind {
    /// A function that is not a method.
    Function,
    /// A function that belongs to a class, a trait or an implementation.
    Method,
    /// A class.
    Class,
    /// A structure.
    Struct,
    /// An enumeration.
    Enum,
    /// One of the members of an enumeration.
    Variant,
    /// An interface.
    Interface,
    /// A trait.
    Trait,
    /// A module or a namespace.
    Module,
    /// A name that stands for a type.
    Type,
    /// A value that cannot change.
    Constant,
    /// A name that holds a value.
    Variable,
    /// A macro.
    Macro,
}

impl SymbolKind {
    /// The kind that a capture of a query stands for.
    ///
    /// The queries of the symbols name their captures after what they
    /// capture: `definition.function` is a function. A capture that says
    /// nothing about a definition is not a symbol.
    pub fn from_capture(name: &str) -> Option<SymbolKind> {
        Some(match name {
            "definition.function" => SymbolKind::Function,
            "definition.method" => SymbolKind::Method,
            "definition.class" => SymbolKind::Class,
            "definition.struct" => SymbolKind::Struct,
            "definition.enum" => SymbolKind::Enum,
            "definition.variant" => SymbolKind::Variant,
            "definition.interface" => SymbolKind::Interface,
            "definition.trait" => SymbolKind::Trait,
            "definition.module" => SymbolKind::Module,
            "definition.type" => SymbolKind::Type,
            "definition.constant" => SymbolKind::Constant,
            "definition.variable" => SymbolKind::Variable,
            "definition.macro" => SymbolKind::Macro,
            _ => return None,
        })
    }

    /// The kind as it is shown to a person.
    pub fn name(self) -> &'static str {
        match self {
            SymbolKind::Function => "函数",
            SymbolKind::Method => "方法",
            SymbolKind::Class => "类",
            SymbolKind::Struct => "结构体",
            SymbolKind::Enum => "枚举",
            SymbolKind::Variant => "枚举成员",
            SymbolKind::Interface => "接口",
            SymbolKind::Trait => "trait",
            SymbolKind::Module => "模块",
            SymbolKind::Type => "类型",
            SymbolKind::Constant => "常量",
            SymbolKind::Variable => "变量",
            SymbolKind::Macro => "宏",
        }
    }
}

/// One symbol that is defined in a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbol {
    /// The name of the symbol.
    pub name: String,
    /// What the symbol is.
    pub kind: SymbolKind,
    /// The line the symbol is on, counted from one.
    pub line: usize,
    /// The column the name of the symbol starts at, counted from zero.
    pub column: usize,
}

/// The nodes that hold a function.
///
/// A thing that is inside a function is a local thing: the local variable of
/// a function is not a symbol of the project.
const FUNCTION_LIKE: &[&str] = &[
    "function_item",
    "function_signature_item",
    "function_definition",
    "function_declaration",
    "generator_function_declaration",
    "function_expression",
    "arrow_function",
    "method_definition",
    "method_declaration",
    "method_signature",
    "abstract_method_signature",
    "closure_expression",
    "lambda",
];

/// The nodes that hold a method.
///
/// A function in one of these is a method: the same function outside of them
/// is a plain function.
const METHOD_HOLDERS: &[&str] = &["impl_item", "trait_item", "class_definition"];

/// Pulls the symbols out of the texts of one language.
///
/// The scanner holds the grammar and the queries, so a project is not built
/// a new query for every file in it.
pub struct SymbolScanner {
    parser: Parser,
    query: Option<Query>,
}

impl SymbolScanner {
    /// A scanner for the given language.
    ///
    /// A language whose queries cannot be built has no symbols: the caller
    /// is told so by the empty list it gets.
    pub fn new(language: Language) -> Self {
        let grammar = language.grammar();
        let mut parser = Parser::new();
        let _ = parser.set_language(&grammar);
        // The queries of one language are put together: TypeScript knows
        // everything JavaScript knows, and a little more.
        let sources = language.tag_queries();
        let query = if sources.is_empty() {
            None
        } else {
            let mut joined = String::new();
            for source in sources {
                joined.push_str(source);
                joined.push('\n');
            }
            Query::new(&grammar, &joined).ok()
        };
        SymbolScanner { parser, query }
    }

    /// The symbols that are defined in the given text.
    ///
    /// The symbols are in the order they are in the text.
    pub fn symbols_of(&mut self, text: &str) -> Vec<Symbol> {
        let Some(query) = self.query.as_ref() else {
            return Vec::new();
        };
        let Some(tree) = self.parser.parse(text, None) else {
            return Vec::new();
        };
        let mut cursor = QueryCursor::new();
        let mut captures = cursor.captures(query, tree.root_node(), TextOf { text });
        let mut symbols: Vec<Symbol> = Vec::new();
        while let Some((matched, index)) = captures.next() {
            let capture = matched.captures[*index];
            let capture_name = query.capture_names()[capture.index as usize];
            let Some(kind) = SymbolKind::from_capture(capture_name) else {
                continue;
            };
            let node = capture.node;
            // The name of a definition is in its `name` field: the query
            // captures the whole definition, not the name, so that the kind
            // of the symbol can be told from where it stands.
            let Some(name_node) = node.child_by_field_name("name") else {
                continue;
            };
            let Ok(name) = name_node.utf8_text(text.as_bytes()) else {
                continue;
            };
            if name.is_empty() {
                continue;
            }
            if is_local(node) {
                continue;
            }
            let kind = the_kind_of(kind, node);
            let position = name_node.start_position();
            symbols.push(Symbol {
                name: name.to_owned(),
                kind,
                line: position.row + 1,
                column: position.column,
            });
        }
        symbols.sort_by_key(|symbol| (symbol.line, symbol.column));
        symbols.dedup_by_key(|symbol| (symbol.line, symbol.column));
        symbols
    }
}

/// The symbols that are defined in the given text.
///
/// This is the way a single text is looked at. A project is read with a
/// [`SymbolScanner`], so that its grammar and its queries are built once.
pub fn symbols_of_text(language: Language, text: &str) -> Vec<Symbol> {
    SymbolScanner::new(language).symbols_of(text)
}

/// Whether the definition is inside a function.
///
/// The local variable of a function is not a symbol of the project: a list
/// of them is a list of every temporary name in the code.
fn is_local(node: Node) -> bool {
    let mut current = node.parent();
    while let Some(parent) = current {
        if FUNCTION_LIKE.contains(&parent.kind()) {
            return true;
        }
        current = parent.parent();
    }
    false
}

/// The kind the definition really has.
///
/// A function in an implementation or in a class is a method, the same
/// function outside of them is a plain function.
fn the_kind_of(kind: SymbolKind, node: Node) -> SymbolKind {
    if kind != SymbolKind::Function {
        return kind;
    }
    let mut current = node.parent();
    while let Some(parent) = current {
        if METHOD_HOLDERS.contains(&parent.kind()) {
            return SymbolKind::Method;
        }
        current = parent.parent();
    }
    kind
}

/// Hands the text of a node to a query, without copying it.
struct TextOf<'a> {
    text: &'a str,
}

impl<'a> tree_sitter::TextProvider<&'a [u8]> for TextOf<'a> {
    type I = std::vec::IntoIter<&'a [u8]>;

    fn text(&mut self, node: Node) -> Self::I {
        let bytes = self.text.as_bytes();
        let start = node.start_byte().min(bytes.len());
        let end = node.end_byte().min(bytes.len());
        let mut pieces = Vec::new();
        if start < end {
            pieces.push(&bytes[start..end]);
        }
        pieces.into_iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names of the symbols of the given text.
    fn names_of(language: Language, text: &str) -> Vec<String> {
        symbols_of_text(language, text)
            .into_iter()
            .map(|symbol| symbol.name)
            .collect()
    }

    /// The kinds of the symbols of the given text, by name.
    fn kinds_of(language: Language, text: &str) -> Vec<(String, SymbolKind)> {
        symbols_of_text(language, text)
            .into_iter()
            .map(|symbol| (symbol.name, symbol.kind))
            .collect()
    }

    #[test]
    fn every_query_of_the_symbols_can_be_built() {
        for language in [
            Language::Rust,
            Language::Python,
            Language::JavaScript,
            Language::TypeScript,
            Language::Tsx,
            Language::Go,
        ] {
            let grammar = language.grammar();
            for text in language.tag_queries() {
                Query::new(&grammar, text)
                    .unwrap_or_else(|error| panic!("the query of {language:?} is written right: {error}"));
            }
        }
    }

    #[test]
    fn a_language_without_queries_has_no_symbols() {
        assert!(symbols_of_text(Language::Json, "{\"a\": 1}").is_empty());
        assert!(symbols_of_text(Language::C, "int main(void) { return 0; }").is_empty());
    }

    #[test]
    fn the_definitions_of_rust_are_found() {
        let text = r#"
pub fn hello() -> usize { 1 }
struct Person { age: usize }
enum Color { Red, Green }
trait Speak { fn talk(&self); }
mod inner { }
type Alias = usize;
const MAX: usize = 10;
macro_rules! mac { () => {} }
"#;
        assert_eq!(
            names_of(Language::Rust, text),
            vec![
                "hello",
                "Person",
                "Color",
                "Red",
                "Green",
                "Speak",
                "talk",
                "inner",
                "Alias",
                "MAX",
                "mac",
            ]
        );
    }

    #[test]
    fn the_function_of_an_implementation_is_a_method() {
        let text = "impl Person { pub fn new() -> Self { Self { age: 0 } } }";
        assert_eq!(
            kinds_of(Language::Rust, text),
            vec![("new".to_owned(), SymbolKind::Method)]
        );
    }

    #[test]
    fn a_call_is_not_a_definition() {
        let text = "fn main() { println!(\"hi\"); }";
        assert_eq!(names_of(Language::Rust, text), vec!["main"]);
    }

    #[test]
    fn the_line_of_a_symbol_is_the_line_it_is_on() {
        let text = "fn first() {}\n\nfn second() {}\n";
        let symbols = symbols_of_text(Language::Rust, text);
        assert_eq!(symbols[0].line, 1);
        assert_eq!(symbols[1].line, 3);
    }

    #[test]
    fn the_definitions_of_python_are_found() {
        let text = "def top(a):\n    pass\n\nclass Thing:\n    def method(self):\n        pass\n";
        assert_eq!(
            names_of(Language::Python, text),
            vec!["top", "Thing", "method"]
        );
    }

    #[test]
    fn the_method_of_a_class_is_a_method() {
        let text = "class Thing:\n    def method(self):\n        pass\n";
        assert_eq!(
            kinds_of(Language::Python, text),
            vec![
                ("Thing".to_owned(), SymbolKind::Class),
                ("method".to_owned(), SymbolKind::Method),
            ]
        );
    }

    #[test]
    fn the_definitions_of_javascript_are_found() {
        let text = "function top() {}\nclass Thing {\n  method() {}\n}\nconst value = 1;\n";
        assert_eq!(
            names_of(Language::JavaScript, text),
            vec!["top", "Thing", "method", "value"]
        );
    }

    #[test]
    fn a_variable_inside_a_function_is_not_a_symbol() {
        let text = "function top() { const inside = 1; }\nconst outside = 2;\n";
        assert_eq!(names_of(Language::JavaScript, text), vec!["top", "outside"]);
    }

    #[test]
    fn the_definitions_of_typescript_are_found() {
        let text = "interface Shape { area(): number; }\ntype Alias = string;\nenum Color { Red }\n";
        assert_eq!(
            kinds_of(Language::TypeScript, text),
            vec![
                ("Shape".to_owned(), SymbolKind::Interface),
                ("area".to_owned(), SymbolKind::Method),
                ("Alias".to_owned(), SymbolKind::Type),
                ("Color".to_owned(), SymbolKind::Enum),
            ]
        );
    }

    #[test]
    fn the_definitions_of_go_are_found() {
        let text = "func Top() {}\nfunc (t *Thing) Method() {}\ntype Thing struct {}\nconst Max = 10\n";
        assert_eq!(
            kinds_of(Language::Go, text),
            vec![
                ("Top".to_owned(), SymbolKind::Function),
                ("Method".to_owned(), SymbolKind::Method),
                ("Thing".to_owned(), SymbolKind::Type),
                ("Max".to_owned(), SymbolKind::Constant),
            ]
        );
    }

    #[test]
    fn the_column_of_a_symbol_is_where_its_name_starts() {
        let text = "    fn indented() {}";
        let symbols = symbols_of_text(Language::Rust, text);
        assert_eq!(symbols[0].column, 7);
    }
}
