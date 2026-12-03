use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};

use tree_sitter::{InputEdit, Point};
use unicode_segmentation::UnicodeSegmentation;

use crate::syntax::{Highlight, Syntax};

pub const TAB_WIDTH: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    pub row: usize,
    pub column: usize,
}

impl Position {
    pub fn new(row: usize, column: usize) -> Self {
        Self { row, column }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    Typing,
    DeleteBackward,
    DeleteForward,
    Other,
}

struct Edit {
    start: Position,
    old_text: String,
    new_text: String,
}

struct Transaction {
    id: u64,
    kind: EditKind,
    edits: Vec<Edit>,
    cursor_after: Position,
}

pub struct Buffer {
    path: Option<PathBuf>,
    lines: Vec<String>,
    line_ending: &'static str,
    undo_stack: Vec<Transaction>,
    redo_stack: Vec<Transaction>,
    next_id: u64,
    saved_id: u64,
    syntax: Option<Syntax>,
}

impl Buffer {
    pub fn empty() -> Self {
        Self::from_text("")
    }

    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref();
        let text = fs::read_to_string(path)?;
        let mut buffer = Self::from_text(&text);
        buffer.syntax = Syntax::for_path(path, &buffer.lines);
        buffer.path = Some(path.to_path_buf());
        Ok(buffer)
    }

    pub fn from_text(text: &str) -> Self {
        Self {
            path: None,
            lines: split_lines(text).map(str::to_string).collect(),
            line_ending: if text.contains("\r\n") { "\r\n" } else { "\n" },
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            next_id: 1,
            saved_id: 0,
            syntax: None,
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn save(&mut self) -> io::Result<()> {
        let path = self
            .path
            .clone()
            .ok_or_else(|| io::Error::other("buffer has no path"))?;
        self.save_as(path)
    }

    pub fn save_as(&mut self, path: PathBuf) -> io::Result<()> {
        fs::write(&path, self.lines.join(self.line_ending))?;
        if self.path.as_ref() != Some(&path) {
            self.syntax = Syntax::for_path(&path, &self.lines);
        }
        self.path = Some(path);
        self.saved_id = self.state_id();
        Ok(())
    }

    fn state_id(&self) -> u64 {
        self.undo_stack
            .last()
            .map_or(0, |transaction| transaction.id)
    }

    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    pub fn line(&self, row: usize) -> Option<&str> {
        self.lines.get(row).map(String::as_str)
    }

    pub fn line_len(&self, row: usize) -> usize {
        self.line(row).map_or(0, str::len)
    }

    pub fn highlights(&self, rows: Range<usize>) -> Vec<Vec<(Range<usize>, Highlight)>> {
        match &self.syntax {
            Some(syntax) => syntax.highlights(&self.lines, rows),
            None => vec![Vec::new(); rows.len()],
        }
    }

    pub fn is_modified(&self) -> bool {
        self.state_id() != self.saved_id
    }

    pub fn display_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "untitled".to_string())
    }

    pub fn last_position(&self) -> Position {
        let last_row = self.line_count() - 1;
        Position::new(last_row, self.line_len(last_row))
    }

    pub fn clamp(&self, position: Position) -> Position {
        let row = position.row.min(self.line_count() - 1);
        let column = position.column.min(self.line_len(row));
        Position::new(row, column)
    }

    pub fn edit(&mut self, range: Range<Position>, text: &str, kind: EditKind) -> Position {
        let (start, end) = (self.clamp(range.start), self.clamp(range.end));
        let (start, end) = (start.min(end), start.max(end));
        if start == end && text.is_empty() {
            return start;
        }

        let edit = Edit {
            start,
            old_text: self.text_in(start..end),
            new_text: split_lines(text).collect::<Vec<_>>().join("\n"),
        };
        let cursor_after = self.replace(start..end, &edit.new_text);
        self.redo_stack.clear();

        match self.undo_stack.last_mut() {
            Some(top)
                if kind != EditKind::Other
                    && top.kind == kind
                    && top.id != self.saved_id
                    && (start == top.cursor_after || end == top.cursor_after) =>
            {
                top.edits.push(edit);
                top.cursor_after = cursor_after;
            }
            _ => {
                self.undo_stack.push(Transaction {
                    id: self.next_id,
                    kind,
                    edits: vec![edit],
                    cursor_after,
                });
                self.next_id += 1;
            }
        }
        cursor_after
    }

    pub fn undo(&mut self) -> Option<Position> {
        let transaction = self.undo_stack.pop()?;
        let mut cursor = None;
        for edit in transaction.edits.iter().rev() {
            let end = end_after(edit.start, &edit.new_text);
            cursor = Some(self.replace(edit.start..end, &edit.old_text));
        }
        self.redo_stack.push(transaction);
        cursor
    }

    pub fn redo(&mut self) -> Option<Position> {
        let transaction = self.redo_stack.pop()?;
        let mut cursor = None;
        for edit in &transaction.edits {
            let end = end_after(edit.start, &edit.old_text);
            cursor = Some(self.replace(edit.start..end, &edit.new_text));
        }
        self.undo_stack.push(transaction);
        cursor
    }

    pub fn text_in(&self, range: Range<Position>) -> String {
        let (start, end) = (self.clamp(range.start), self.clamp(range.end));
        let (start, end) = (start.min(end), start.max(end));
        if start.row == end.row {
            return self.lines[start.row][start.column..end.column].to_string();
        }
        let mut text = self.lines[start.row][start.column..].to_string();
        for line in &self.lines[start.row + 1..end.row] {
            text.push('\n');
            text.push_str(line);
        }
        text.push('\n');
        text.push_str(&self.lines[end.row][..end.column]);
        text
    }

    pub fn previous_position(&self, at: Position) -> Position {
        let at = self.clamp(at);
        if at.column > 0 {
            let line = &self.lines[at.row];
            Position::new(at.row, previous_grapheme_boundary(line, at.column))
        } else if at.row > 0 {
            Position::new(at.row - 1, self.line_len(at.row - 1))
        } else {
            at
        }
    }

    pub fn next_position(&self, at: Position) -> Position {
        let at = self.clamp(at);
        if at.column < self.line_len(at.row) {
            let line = &self.lines[at.row];
            Position::new(at.row, next_grapheme_boundary(line, at.column))
        } else if at.row + 1 < self.line_count() {
            Position::new(at.row + 1, 0)
        } else {
            at
        }
    }

    pub fn display_column(&self, at: Position) -> usize {
        let at = self.clamp(at);
        self.lines[at.row][..at.column]
            .graphemes(true)
            .map(display_width)
            .sum()
    }

    pub fn column_for_display_column(&self, row: usize, display_column: usize) -> usize {
        let Some(line) = self.line(row) else {
            return 0;
        };

        let mut width_so_far = 0;
        for (column, grapheme) in line.grapheme_indices(true) {
            width_so_far += display_width(grapheme);
            if width_so_far > display_column {
                return column;
            }
        }
        line.len()
    }

    fn replace(&mut self, range: Range<Position>, text: &str) -> Position {
        let Range { start, end } = range;
        let start_byte = self.byte_offset(start);
        let old_end_byte = self.byte_offset(end);
        let text_after_end = self.lines[end.row][end.column..].to_string();
        let mut new_lines = text.split('\n');
        self.lines[start.row].truncate(start.column);
        self.lines[start.row].push_str(new_lines.next().unwrap_or_default());
        let new_lines: Vec<String> = new_lines.map(str::to_string).collect();
        let row = start.row + new_lines.len();
        self.lines.splice(start.row + 1..=end.row, new_lines);
        let cursor = Position::new(row, self.lines[row].len());
        self.lines[row].push_str(&text_after_end);
        if let Some(syntax) = &mut self.syntax {
            let edit = InputEdit {
                start_byte,
                old_end_byte,
                new_end_byte: start_byte + text.len(),
                start_position: point(start),
                old_end_position: point(end),
                new_end_position: point(cursor),
            };
            syntax.edit(&edit, &self.lines);
        }
        cursor
    }

    fn byte_offset(&self, position: Position) -> usize {
        let preceding_lines: usize = self.lines[..position.row]
            .iter()
            .map(|line| line.len() + 1)
            .sum();
        preceding_lines + position.column
    }
}

fn point(position: Position) -> Point {
    Point::new(position.row, position.column)
}

fn end_after(start: Position, text: &str) -> Position {
    match text.rsplit_once('\n') {
        Some((before, last_line)) => Position::new(
            start.row + before.matches('\n').count() + 1,
            last_line.len(),
        ),
        None => Position::new(start.row, start.column + text.len()),
    }
}

fn split_lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
}

fn previous_grapheme_boundary(line: &str, column: usize) -> usize {
    line[..column]
        .grapheme_indices(true)
        .next_back()
        .map_or(0, |(start, _)| start)
}

fn next_grapheme_boundary(line: &str, column: usize) -> usize {
    line[column..]
        .graphemes(true)
        .next()
        .map_or(line.len(), |grapheme| column + grapheme.len())
}

fn display_width(grapheme: &str) -> usize {
    if grapheme == "\t" {
        TAB_WIDTH
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_of(buffer: &Buffer) -> String {
        buffer.text_in(Position::default()..buffer.last_position())
    }

    fn insert(buffer: &mut Buffer, at: Position, text: &str, kind: EditKind) -> Position {
        buffer.edit(at..at, text, kind)
    }

    fn type_text(buffer: &mut Buffer, mut at: Position, text: &str) -> Position {
        for character in text.chars() {
            at = insert(buffer, at, &character.to_string(), EditKind::Typing);
        }
        at
    }

    fn backspace(buffer: &mut Buffer, at: Position) -> Position {
        buffer.edit(
            buffer.previous_position(at)..at,
            "",
            EditKind::DeleteBackward,
        )
    }

    #[test]
    fn empty_buffer_has_one_line() {
        let buffer = Buffer::empty();
        assert_eq!(buffer.line_count(), 1);
        assert_eq!(buffer.line(0), Some(""));
        assert_eq!(buffer.display_name(), "untitled");
        assert!(!buffer.is_modified());
    }

    #[test]
    fn splits_lines() {
        let buffer = Buffer::from_text("fn main() {\n    println!(\"hi\");\n}");
        assert_eq!(buffer.line_count(), 3);
        assert_eq!(buffer.line(1), Some("    println!(\"hi\");"));
        assert_eq!(buffer.line(3), None);
    }

    #[test]
    fn handles_windows_line_endings() {
        let buffer = Buffer::from_text("a\r\nb\r\n");
        assert_eq!(buffer.line(0), Some("a"));
        assert_eq!(buffer.line(1), Some("b"));
        assert_eq!(buffer.line_count(), 3);
    }

    #[test]
    fn open_missing_file_is_error() {
        assert!(Buffer::open("/does/not/exist.rs").is_err());
    }

    #[test]
    fn insert_text_in_the_middle_of_a_line() {
        let mut buffer = Buffer::from_text("hello world");
        let cursor = insert(&mut buffer, Position::new(0, 5), ",", EditKind::Typing);
        assert_eq!(text_of(&buffer), "hello, world");
        assert_eq!(cursor, Position::new(0, 6));
        assert!(buffer.is_modified());
    }

    #[test]
    fn inserting_nothing_does_not_mark_buffer_modified() {
        let mut buffer = Buffer::from_text("abc");
        let cursor = insert(&mut buffer, Position::new(0, 1), "", EditKind::Typing);
        assert_eq!(cursor, Position::new(0, 1));
        assert!(!buffer.is_modified());
        assert_eq!(buffer.undo(), None);
    }

    #[test]
    fn insert_newline_splits_the_line() {
        let mut buffer = Buffer::from_text("hello world");
        let cursor = insert(&mut buffer, Position::new(0, 5), "\n", EditKind::Other);
        assert_eq!(text_of(&buffer), "hello\n world");
        assert_eq!(cursor, Position::new(1, 0));
    }

    #[test]
    fn insert_multiple_lines() {
        let mut buffer = Buffer::from_text("ad");
        let cursor = insert(&mut buffer, Position::new(0, 1), "b\nc\nX", EditKind::Other);
        assert_eq!(text_of(&buffer), "ab\nc\nXd");
        assert_eq!(cursor, Position::new(2, 1));
    }

    #[test]
    fn inserted_windows_line_endings_are_normalized() {
        let mut buffer = Buffer::from_text("ad");
        let cursor = insert(&mut buffer, Position::new(0, 1), "b\r\nc", EditKind::Other);
        assert_eq!(text_of(&buffer), "ab\ncd");
        assert_eq!(cursor, Position::new(1, 1));
    }

    #[test]
    fn edit_replaces_a_range_across_lines() {
        let mut buffer = Buffer::from_text("one\ntwo\nthree");
        let cursor = buffer.edit(
            Position::new(0, 1)..Position::new(2, 2),
            "X\nY",
            EditKind::Other,
        );
        assert_eq!(text_of(&buffer), "oX\nYree");
        assert_eq!(cursor, Position::new(1, 1));
    }

    #[test]
    fn edit_accepts_a_reversed_range() {
        let mut buffer = Buffer::from_text("abcd");
        let cursor = buffer.edit(
            Position::new(0, 3)..Position::new(0, 1),
            "",
            EditKind::Other,
        );
        assert_eq!(text_of(&buffer), "ad");
        assert_eq!(cursor, Position::new(0, 1));
    }

    #[test]
    fn text_in_spans_lines() {
        let buffer = Buffer::from_text("one\ntwo\nthree");
        assert_eq!(
            buffer.text_in(Position::new(0, 1)..Position::new(2, 2)),
            "ne\ntwo\nth"
        );
        assert_eq!(
            buffer.text_in(Position::new(1, 1)..Position::new(1, 3)),
            "wo"
        );
    }

    #[test]
    fn backspace_at_line_start_joins_lines() {
        let mut buffer = Buffer::from_text("ab\ncd");
        let cursor = backspace(&mut buffer, Position::new(1, 0));
        assert_eq!(text_of(&buffer), "abcd");
        assert_eq!(cursor, Position::new(0, 2));
    }

    #[test]
    fn backspace_at_buffer_start_does_nothing() {
        let mut buffer = Buffer::from_text("ab");
        let cursor = backspace(&mut buffer, Position::new(0, 0));
        assert_eq!(text_of(&buffer), "ab");
        assert_eq!(cursor, Position::new(0, 0));
        assert!(!buffer.is_modified());
    }

    #[test]
    fn delete_forward_at_line_end_joins_lines() {
        let mut buffer = Buffer::from_text("ab\ncd");
        let at = Position::new(0, 2);
        let cursor = buffer.edit(at..buffer.next_position(at), "", EditKind::DeleteForward);
        assert_eq!(text_of(&buffer), "abcd");
        assert_eq!(cursor, Position::new(0, 2));
    }

    #[test]
    fn backspace_deletes_whole_grapheme_not_single_byte() {
        let mut buffer = Buffer::from_text("ae\u{301}b");
        let after_accent = 1 + "e\u{301}".len();
        let cursor = backspace(&mut buffer, Position::new(0, after_accent));
        assert_eq!(text_of(&buffer), "ab");
        assert_eq!(cursor, Position::new(0, 1));
    }

    #[test]
    fn undo_and_redo_round_trip() {
        let mut buffer = Buffer::from_text("one\ntwo\nthree");
        buffer.edit(
            Position::new(0, 1)..Position::new(2, 2),
            "X",
            EditKind::Other,
        );

        assert_eq!(buffer.undo(), Some(Position::new(2, 2)));
        assert_eq!(text_of(&buffer), "one\ntwo\nthree");
        assert_eq!(buffer.undo(), None);

        assert_eq!(buffer.redo(), Some(Position::new(0, 2)));
        assert_eq!(text_of(&buffer), "oXree");
        assert_eq!(buffer.redo(), None);
    }

    #[test]
    fn typing_is_undone_as_one_step() {
        let mut buffer = Buffer::from_text("ab");
        type_text(&mut buffer, Position::new(0, 1), "xyz");
        assert_eq!(text_of(&buffer), "axyzb");

        assert_eq!(buffer.undo(), Some(Position::new(0, 1)));
        assert_eq!(text_of(&buffer), "ab");
        assert!(!buffer.is_modified());
    }

    #[test]
    fn consecutive_backspaces_are_undone_as_one_step() {
        let mut buffer = Buffer::from_text("abcd");
        let cursor = backspace(&mut buffer, Position::new(0, 4));
        backspace(&mut buffer, cursor);
        assert_eq!(text_of(&buffer), "ab");

        assert_eq!(buffer.undo(), Some(Position::new(0, 4)));
        assert_eq!(text_of(&buffer), "abcd");
    }

    #[test]
    fn typing_elsewhere_starts_a_new_undo_step() {
        let mut buffer = Buffer::from_text("ab");
        type_text(&mut buffer, Position::new(0, 0), "x");
        type_text(&mut buffer, Position::new(0, 3), "y");
        assert_eq!(text_of(&buffer), "xaby");

        buffer.undo();
        assert_eq!(text_of(&buffer), "xab");
        buffer.undo();
        assert_eq!(text_of(&buffer), "ab");
    }

    #[test]
    fn a_new_edit_clears_redo() {
        let mut buffer = Buffer::from_text("");
        type_text(&mut buffer, Position::default(), "a");
        buffer.undo();
        type_text(&mut buffer, Position::default(), "b");
        assert_eq!(buffer.redo(), None);
        assert_eq!(text_of(&buffer), "b");
    }

    #[test]
    fn undoing_every_edit_clears_the_modified_flag() {
        let mut buffer = Buffer::from_text("ab");
        type_text(&mut buffer, Position::new(0, 2), "c");
        assert!(buffer.is_modified());
        buffer.undo();
        assert!(!buffer.is_modified());
        buffer.redo();
        assert!(buffer.is_modified());
    }

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("alphacode-{}-{name}", std::process::id()))
    }

    #[test]
    fn saving_and_undoing_back_to_the_saved_state_clear_the_modified_flag() {
        let path = temp_path("modified.txt");
        let mut buffer = Buffer::from_text("");
        let cursor = type_text(&mut buffer, Position::default(), "a");
        buffer.save_as(path.clone()).unwrap();
        assert!(!buffer.is_modified());

        type_text(&mut buffer, cursor, "b");
        assert!(buffer.is_modified());
        buffer.undo();
        assert_eq!(text_of(&buffer), "a");
        assert!(!buffer.is_modified());

        buffer.undo();
        assert!(buffer.is_modified());
        buffer.redo();
        assert!(!buffer.is_modified());
        buffer.redo();
        assert!(buffer.is_modified());

        buffer.save().unwrap();
        assert!(!buffer.is_modified());
        assert_eq!(fs::read_to_string(&path).unwrap(), "ab");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn save_preserves_windows_line_endings() {
        let path = temp_path("crlf.txt");
        fs::write(&path, "one\r\ntwo\r\n").unwrap();
        let mut buffer = Buffer::open(&path).unwrap();
        insert(&mut buffer, Position::new(1, 3), "\nthree", EditKind::Other);
        buffer.save().unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "one\r\ntwo\r\nthree\r\n"
        );
        fs::remove_file(path).unwrap();
    }

    fn open_with_text(name: &str, text: &str) -> Buffer {
        let path = temp_path(name);
        fs::write(&path, text).unwrap();
        let buffer = Buffer::open(&path).unwrap();
        fs::remove_file(path).unwrap();
        buffer
    }

    fn highlight_at(buffer: &Buffer, row: usize, needle: &str) -> Option<Highlight> {
        let start = buffer.line(row).unwrap().find(needle).unwrap();
        let end = start + needle.len();
        buffer.highlights(row..row + 1)[0]
            .iter()
            .find(|(range, _)| range.start <= start && end <= range.end)
            .map(|&(_, highlight)| highlight)
    }

    fn assert_matches_fresh_parse(buffer: &Buffer) {
        let rows = 0..buffer.line_count();
        let fresh = open_with_text("fresh-parse.rs", &text_of(buffer));
        let highlights = buffer.highlights(rows.clone());
        assert!(highlights.iter().any(|spans| !spans.is_empty()));
        assert_eq!(highlights, fresh.highlights(rows), "{}", text_of(buffer));
    }

    #[test]
    fn edits_undo_and_redo_reparse_the_syntax_tree() {
        let mut buffer = open_with_text("reparse.rs", "fn f() {\n    let x = 1;\n}");
        assert_eq!(highlight_at(&buffer, 1, "1"), Some(Highlight::Constant));

        buffer.edit(
            Position::new(1, 12)..Position::new(1, 13),
            "\"a\"",
            EditKind::Other,
        );
        assert_eq!(buffer.line(1), Some("    let x = \"a\";"));
        assert_eq!(highlight_at(&buffer, 1, "\"a\""), Some(Highlight::String));

        buffer.undo();
        assert_eq!(highlight_at(&buffer, 1, "1"), Some(Highlight::Constant));
        buffer.redo();
        assert_eq!(highlight_at(&buffer, 1, "\"a\""), Some(Highlight::String));
    }

    #[test]
    fn multiline_edits_highlight_like_a_fresh_parse() {
        let mut buffer = open_with_text(
            "multiline.rs",
            "fn a() {}\nfn b() {\n    let s = \"x\";\n}\nfn c() { 1 }\nfn d() {}",
        );
        let edits = [
            (Position::new(1, 0)..Position::new(4, 0), ""),
            (Position::new(1, 3)..Position::new(1, 3), "/* \u{e9}\n*/ "),
            (Position::new(0, 9)..Position::new(2, 3), "\nfn e"),
        ];
        for (range, text) in edits {
            buffer.edit(range, text, EditKind::Other);
            assert_matches_fresh_parse(&buffer);
        }
        while buffer.undo().is_some() {
            assert_matches_fresh_parse(&buffer);
        }
    }

    #[test]
    fn plain_text_and_untitled_buffers_have_no_highlights() {
        let untitled = Buffer::from_text("fn main() {}\n");
        assert_eq!(untitled.highlights(0..2), vec![vec![], vec![]]);
        let notes = open_with_text("notes.txt", "fn main() {}\n");
        assert_eq!(notes.highlights(0..2), vec![vec![], vec![]]);
    }

    #[test]
    fn save_as_picks_the_language_of_the_new_path() {
        let (rust_path, text_path) = (temp_path("save-as.rs"), temp_path("save-as.txt"));
        let mut buffer = Buffer::from_text("fn main() {}");

        buffer.save_as(rust_path.clone()).unwrap();
        assert_eq!(highlight_at(&buffer, 0, "fn"), Some(Highlight::Keyword));
        insert(&mut buffer, Position::new(0, 0), "// ", EditKind::Other);
        buffer.save().unwrap();
        assert_eq!(highlight_at(&buffer, 0, "fn"), Some(Highlight::Comment));

        buffer.save_as(text_path.clone()).unwrap();
        assert_eq!(buffer.highlights(0..1), vec![vec![]]);
        fs::remove_file(rust_path).unwrap();
        fs::remove_file(text_path).unwrap();
    }

    #[test]
    fn save_without_a_path_is_an_error() {
        let mut buffer = Buffer::from_text("a");
        assert!(buffer.save().is_err());
        assert_eq!(buffer.path(), None);
    }

    #[test]
    fn moving_across_line_boundaries() {
        let buffer = Buffer::from_text("ab\ncd");
        assert_eq!(
            buffer.next_position(Position::new(0, 2)),
            Position::new(1, 0)
        );
        assert_eq!(
            buffer.previous_position(Position::new(1, 0)),
            Position::new(0, 2)
        );
        assert_eq!(
            buffer.next_position(buffer.last_position()),
            buffer.last_position()
        );
    }

    #[test]
    fn tabs_count_as_multiple_display_columns() {
        let buffer = Buffer::from_text("\tx");
        assert_eq!(buffer.display_column(Position::new(0, 1)), TAB_WIDTH);
        assert_eq!(buffer.column_for_display_column(0, TAB_WIDTH), 1);
        assert_eq!(buffer.column_for_display_column(0, 2), 0);
        assert_eq!(buffer.column_for_display_column(0, 99), 2);
    }
}
