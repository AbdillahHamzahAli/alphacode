use std::ops::Range;
use std::path::Path;
use std::sync::OnceLock;

use tree_sitter::{
    InputEdit, Language, Node, Parser, Point, Query, QueryCursor, StreamingIterator, Tree,
};
use tree_sitter_language::LanguageFn;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Highlight {
    Attribute,
    Comment,
    Constant,
    Escape,
    Function,
    Keyword,
    Number,
    Operator,
    Property,
    Punctuation,
    String,
    Type,
}

const CAPTURE_HIGHLIGHTS: &[(&str, Highlight)] = &[
    ("attribute", Highlight::Attribute),
    ("boolean", Highlight::Constant),
    ("comment", Highlight::Comment),
    ("constant", Highlight::Constant),
    ("constructor", Highlight::Type),
    ("escape", Highlight::Escape),
    ("function", Highlight::Function),
    ("keyword", Highlight::Keyword),
    ("number", Highlight::Number),
    ("operator", Highlight::Operator),
    ("property", Highlight::Property),
    ("punctuation", Highlight::Punctuation),
    ("string", Highlight::String),
    ("type", Highlight::Type),
    ("variable.builtin", Highlight::Keyword),
];

fn highlight_for_capture(mut name: &str) -> Option<Highlight> {
    loop {
        if let Some(&(_, highlight)) = CAPTURE_HIGHLIGHTS
            .iter()
            .find(|(capture, _)| *capture == name)
        {
            return Some(highlight);
        }
        name = name.rsplit_once('.')?.0;
    }
}

struct LanguageConfig {
    extensions: &'static [&'static str],
    language: LanguageFn,
    highlights_query: &'static str,
    compiled_query: OnceLock<HighlightQuery>,
}

struct HighlightQuery {
    query: Query,
    capture_highlights: Vec<Option<Highlight>>,
}

static LANGUAGES: [LanguageConfig; 5] = [
    LanguageConfig::new(
        &["rs"],
        tree_sitter_rust::LANGUAGE,
        tree_sitter_rust::HIGHLIGHTS_QUERY,
    ),
    LanguageConfig::new(
        &["py", "pyi"],
        tree_sitter_python::LANGUAGE,
        tree_sitter_python::HIGHLIGHTS_QUERY,
    ),
    LanguageConfig::new(
        &["js", "mjs", "cjs"],
        tree_sitter_javascript::LANGUAGE,
        tree_sitter_javascript::HIGHLIGHT_QUERY,
    ),
    LanguageConfig::new(
        &["json"],
        tree_sitter_json::LANGUAGE,
        tree_sitter_json::HIGHLIGHTS_QUERY,
    ),
    LanguageConfig::new(
        &["toml"],
        tree_sitter_toml_ng::LANGUAGE,
        tree_sitter_toml_ng::HIGHLIGHTS_QUERY,
    ),
];

impl LanguageConfig {
    const fn new(
        extensions: &'static [&'static str],
        language: LanguageFn,
        highlights_query: &'static str,
    ) -> Self {
        Self {
            extensions,
            language,
            highlights_query,
            compiled_query: OnceLock::new(),
        }
    }

    fn for_path(path: &Path) -> Option<&'static Self> {
        let extension = path.extension()?.to_str()?;
        LANGUAGES
            .iter()
            .find(|config| config.extensions.contains(&extension))
    }

    fn language(&self) -> Language {
        self.language.into()
    }

    fn highlight_query(&self) -> &HighlightQuery {
        self.compiled_query.get_or_init(|| {
            let query =
                Query::new(&self.language(), self.highlights_query).unwrap_or_else(|error| {
                    panic!("bundled {:?} highlights query: {error}", self.extensions)
                });
            let capture_highlights = query
                .capture_names()
                .iter()
                .map(|name| highlight_for_capture(name))
                .collect();
            HighlightQuery {
                query,
                capture_highlights,
            }
        })
    }
}

pub struct Syntax {
    language: &'static LanguageConfig,
    parser: Parser,
    tree: Tree,
}

impl Syntax {
    pub fn for_path(path: &Path, lines: &[String]) -> Option<Self> {
        let language = LanguageConfig::for_path(path)?;
        let mut parser = Parser::new();
        parser
            .set_language(&language.language())
            .expect("bundled grammars match the tree-sitter ABI");
        let tree = parse(&mut parser, lines, None);
        Some(Self {
            language,
            parser,
            tree,
        })
    }

    pub fn edit(&mut self, edit: &InputEdit, lines: &[String]) {
        self.tree.edit(edit);
        self.tree = parse(&mut self.parser, lines, Some(&self.tree));
    }

    pub fn highlights(
        &self,
        lines: &[String],
        rows: Range<usize>,
    ) -> Vec<Vec<(Range<usize>, Highlight)>> {
        let HighlightQuery {
            query,
            capture_highlights,
        } = self.language.highlight_query();
        let mut cursor = QueryCursor::new();
        cursor.set_point_range(Point::new(rows.start, 0)..Point::new(rows.end, 0));
        let mut ordered_captures = cursor.captures(query, self.tree.root_node(), |node: Node| {
            text_between(lines, node.start_position(), node.end_position())
        });

        let mut captures: Vec<(Node, Option<Highlight>)> = Vec::new();
        while let Some((query_match, index)) = ordered_captures.next() {
            let capture = query_match.captures()[*index];
            let highlight = capture_highlights[capture.index as usize];
            match captures.last_mut() {
                Some((node, last)) if *node == capture.node => *last = highlight,
                _ => captures.push((capture.node, highlight)),
            }
        }

        let mut painted: Vec<Vec<Option<Highlight>>> = rows
            .clone()
            .map(|row| vec![None; lines.get(row).map_or(0, String::len)])
            .collect();
        for (node, highlight) in captures {
            let Some(highlight) = highlight else {
                continue;
            };
            let (start, end) = (node.start_position(), node.end_position());
            for row in start.row.max(rows.start)..(end.row + 1).min(rows.end) {
                let cells = &mut painted[row - rows.start];
                let from = if row == start.row { start.column } else { 0 };
                let to = if row == end.row {
                    end.column
                } else {
                    cells.len()
                };
                cells[from..to].fill(Some(highlight));
            }
        }
        painted.iter().map(|cells| spans(cells)).collect()
    }
}

fn parse(parser: &mut Parser, lines: &[String], old_tree: Option<&Tree>) -> Tree {
    parser
        .parse_with_options(&mut |_, point| chunk_at(lines, point), old_tree, None)
        .expect("parsing without a timeout or cancellation flag always yields a tree")
}

fn chunk_at(lines: &[String], point: Point) -> &[u8] {
    let Some(line) = lines.get(point.row) else {
        return b"";
    };
    match line.as_bytes().get(point.column..) {
        Some(rest) if !rest.is_empty() => rest,
        _ if point.row + 1 < lines.len() => b"\n",
        _ => b"",
    }
}

fn text_between(lines: &[String], start: Point, end: Point) -> impl Iterator<Item = &[u8]> {
    (start.row..=end.row).flat_map(move |row| {
        let line = lines[row].as_bytes();
        let from = if row == start.row { start.column } else { 0 };
        let (to, separator): (usize, &[u8]) = if row == end.row {
            (end.column, b"")
        } else {
            (line.len(), b"\n")
        };
        [&line[from..to], separator]
    })
}

fn spans(cells: &[Option<Highlight>]) -> Vec<(Range<usize>, Highlight)> {
    let mut spans: Vec<(Range<usize>, Highlight)> = Vec::new();
    for (column, cell) in cells.iter().enumerate() {
        let Some(highlight) = *cell else {
            continue;
        };
        match spans.last_mut() {
            Some((range, last)) if range.end == column && *last == highlight => range.end += 1,
            _ => spans.push((column..column + 1, highlight)),
        }
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines_of(text: &str) -> Vec<String> {
        text.split('\n').map(str::to_string).collect()
    }

    fn highlights_of(path: &str, text: &str) -> Vec<Vec<(Range<usize>, Highlight)>> {
        let lines = lines_of(text);
        let syntax = Syntax::for_path(Path::new(path), &lines).expect("known language");
        syntax.highlights(&lines, 0..lines.len())
    }

    fn highlight_at(
        spans: &[(Range<usize>, Highlight)],
        line: &str,
        needle: &str,
    ) -> Option<Highlight> {
        let start = line.find(needle).expect("needle is on the line");
        let end = start + needle.len();
        spans
            .iter()
            .find(|(range, _)| range.start <= start && end <= range.end)
            .map(|&(_, highlight)| highlight)
    }

    #[test]
    fn highlights_rust_keywords_functions_strings_and_comments() {
        let text = "fn main() {\n    let s = \"hi\"; // c\n}";
        let lines = lines_of(text);
        let rows = highlights_of("main.rs", text);

        assert_eq!(
            highlight_at(&rows[0], &lines[0], "fn"),
            Some(Highlight::Keyword)
        );
        assert_eq!(
            highlight_at(&rows[0], &lines[0], "main"),
            Some(Highlight::Function)
        );
        assert_eq!(
            highlight_at(&rows[1], &lines[1], "let"),
            Some(Highlight::Keyword)
        );
        assert_eq!(
            highlight_at(&rows[1], &lines[1], "\"hi\""),
            Some(Highlight::String)
        );
        assert_eq!(
            highlight_at(&rows[1], &lines[1], "// c"),
            Some(Highlight::Comment)
        );
        assert_eq!(highlight_at(&rows[1], &lines[1], " s "), None);
    }

    #[test]
    fn the_innermost_capture_wins() {
        let line = "let s = \"hi\\n\";";
        let rows = highlights_of("a.rs", line);
        assert_eq!(
            highlight_at(&rows[0], line, "\"hi"),
            Some(Highlight::String)
        );
        assert_eq!(highlight_at(&rows[0], line, "\\n"), Some(Highlight::Escape));
    }

    #[test]
    fn the_last_pattern_wins_for_the_same_node() {
        let line = "fn f(v: Vec<u8>) -> usize { v.len() }";
        let rows = highlights_of("a.rs", line);
        assert_eq!(
            highlight_at(&rows[0], line, "len"),
            Some(Highlight::Function)
        );
    }

    #[test]
    fn a_later_pattern_without_a_color_still_claims_the_node() {
        let line = "fn f<'A>() {}";
        let rows = highlights_of("a.rs", line);
        assert_eq!(highlight_at(&rows[0], line, "A"), None);
    }

    #[test]
    fn text_predicates_see_the_node_text() {
        let line = "let none = None;";
        let rows = highlights_of("a.rs", line);
        assert_eq!(highlight_at(&rows[0], line, "None"), Some(Highlight::Type));
        assert_eq!(highlight_at(&rows[0], line, "none"), None);
    }

    #[test]
    fn a_later_specific_pattern_beats_an_earlier_generic_one() {
        let line = "def greet(): pass";
        let rows = highlights_of("greet.py", line);
        assert_eq!(
            highlight_at(&rows[0], line, "greet"),
            Some(Highlight::Function)
        );
    }

    #[test]
    fn toml_table_names_are_types_and_keys_are_properties() {
        let text = "[package]\nname = \"x\"";
        let lines = lines_of(text);
        let rows = highlights_of("Cargo.toml", text);
        assert_eq!(
            highlight_at(&rows[0], &lines[0], "package"),
            Some(Highlight::Type)
        );
        assert_eq!(
            highlight_at(&rows[1], &lines[1], "name"),
            Some(Highlight::Property)
        );
        assert_eq!(
            highlight_at(&rows[1], &lines[1], "\"x\""),
            Some(Highlight::String)
        );
    }

    #[test]
    fn a_block_comment_highlights_every_row_it_covers() {
        let rows = highlights_of("a.rs", "/* one\ntwo\nthree */\nfn f() {}");
        assert_eq!(rows[0], [(0..6, Highlight::Comment)]);
        assert_eq!(rows[1], [(0..3, Highlight::Comment)]);
        assert_eq!(rows[2], [(0..8, Highlight::Comment)]);
        assert_eq!(rows[3][0], (0..2, Highlight::Keyword));
    }

    #[test]
    fn a_comment_that_starts_above_the_requested_rows_still_highlights_them() {
        let lines = lines_of("/* one\ntwo\nthree */\nfn f() {}");
        let syntax = Syntax::for_path(Path::new("a.rs"), &lines).unwrap();
        assert_eq!(
            syntax.highlights(&lines, 1..2),
            vec![vec![(0..3, Highlight::Comment)]]
        );
    }

    #[test]
    fn spans_are_sorted_and_disjoint() {
        let text = "#[derive(Debug)]\nstruct S { a: u8 }\nfn f(x: &S) -> u8 { x.a.max(1) }";
        for spans in highlights_of("a.rs", text) {
            for pair in spans.windows(2) {
                assert!(pair[0].0.end <= pair[1].0.start, "{spans:?}");
            }
        }
    }

    #[test]
    fn unknown_extensions_have_no_syntax() {
        let lines = lines_of("fn main() {}");
        assert!(Syntax::for_path(Path::new("notes.txt"), &lines).is_none());
        assert!(Syntax::for_path(Path::new("Makefile"), &lines).is_none());
    }

    #[test]
    fn capture_names_map_by_longest_dotted_prefix() {
        assert_eq!(
            highlight_for_capture("function.method"),
            Some(Highlight::Function)
        );
        assert_eq!(
            highlight_for_capture("string.special"),
            Some(Highlight::String)
        );
        assert_eq!(
            highlight_for_capture("string.special.key"),
            Some(Highlight::String)
        );
        assert_eq!(highlight_for_capture("variable"), None);
        assert_eq!(
            highlight_for_capture("variable.builtin"),
            Some(Highlight::Keyword)
        );
    }

    #[test]
    fn every_language_parses_a_sample_without_errors() {
        let samples = [
            ("rs", "fn main() { let x: u8 = 1; }"),
            ("py", "def f(x):\n    return x + 1\n"),
            ("js", "const f = (x) => x + 1;"),
            ("json", "{\"a\": [1, true, null]}"),
            ("toml", "[package]\nname = \"x\"\n"),
        ];
        for config in &LANGUAGES {
            let extension = config.extensions[0];
            let (_, sample) = samples
                .iter()
                .find(|(sample_extension, _)| *sample_extension == extension)
                .unwrap_or_else(|| panic!("no sample for .{extension}"));
            let lines = lines_of(sample);
            let syntax = Syntax::for_path(Path::new(&format!("sample.{extension}")), &lines)
                .expect("registered extension");
            assert!(!syntax.tree.root_node().has_error(), ".{extension}");
            assert!(
                !syntax.highlights(&lines, 0..lines.len())[0].is_empty(),
                ".{extension}"
            );
        }
    }
}
