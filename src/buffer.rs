use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use unicode_segmentation::UnicodeSegmentation;

pub const TAB_WIDTH: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Position {
    pub row: usize,
    pub column: usize,
}

impl Position {
    pub fn new(row: usize, column: usize) -> Self {
        Self { row, column }
    }
}

pub struct Buffer {
    path: Option<PathBuf>,
    lines: Vec<String>,
    modified: bool,
}

impl Buffer {
    pub fn empty() -> Self {
        Self::from_text("")
    }

    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref();
        let text = fs::read_to_string(path)?;
        let mut buffer = Self::from_text(&text);
        buffer.path = Some(path.to_path_buf());
        Ok(buffer)
    }

    pub fn from_text(text: &str) -> Self {
        Self {
            path: None,
            lines: split_lines(text).map(str::to_string).collect(),
            modified: false,
        }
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

    pub fn is_modified(&self) -> bool {
        self.modified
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

    pub fn insert(&mut self, at: Position, text: &str) -> Position {
        let at = self.clamp(at);
        if text.is_empty() {
            return at;
        }
        let text_after_cursor = self.lines[at.row].split_off(at.column);

        let mut new_lines = split_lines(text);
        let first_line = new_lines.next().unwrap_or_default();
        self.lines[at.row].push_str(first_line);

        let mut row = at.row;
        for line in new_lines {
            row += 1;
            self.lines.insert(row, line.to_string());
        }

        let column = self.lines[row].len();
        self.lines[row].push_str(&text_after_cursor);
        self.modified = true;
        Position::new(row, column)
    }

    pub fn delete_backward(&mut self, at: Position) -> Position {
        let end = self.clamp(at);
        let start = self.previous_position(end);
        self.delete_between(start, end);
        start
    }

    pub fn delete_forward(&mut self, at: Position) -> Position {
        let start = self.clamp(at);
        let end = self.next_position(start);
        self.delete_between(start, end);
        start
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

    fn delete_between(&mut self, start: Position, end: Position) {
        if start == end {
            return;
        }

        if start.row == end.row {
            self.lines[start.row].replace_range(start.column..end.column, "");
        } else {
            let text_after_end = self.lines[end.row][end.column..].to_string();
            self.lines.drain(start.row + 1..=end.row);
            self.lines[start.row].truncate(start.column);
            self.lines[start.row].push_str(&text_after_end);
        }
        self.modified = true;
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
        buffer.lines.join("\n")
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
        let cursor = buffer.insert(Position::new(0, 5), ",");
        assert_eq!(text_of(&buffer), "hello, world");
        assert_eq!(cursor, Position::new(0, 6));
        assert!(buffer.is_modified());
    }

    #[test]
    fn inserting_nothing_does_not_mark_buffer_modified() {
        let mut buffer = Buffer::from_text("abc");
        let cursor = buffer.insert(Position::new(0, 1), "");
        assert_eq!(cursor, Position::new(0, 1));
        assert!(!buffer.is_modified());
    }

    #[test]
    fn insert_newline_splits_the_line() {
        let mut buffer = Buffer::from_text("hello world");
        let cursor = buffer.insert(Position::new(0, 5), "\n");
        assert_eq!(text_of(&buffer), "hello\n world");
        assert_eq!(cursor, Position::new(1, 0));
    }

    #[test]
    fn insert_multiple_lines() {
        let mut buffer = Buffer::from_text("ad");
        let cursor = buffer.insert(Position::new(0, 1), "b\nc\nX");
        assert_eq!(text_of(&buffer), "ab\nc\nXd");
        assert_eq!(cursor, Position::new(2, 1));
    }

    #[test]
    fn delete_backward_removes_previous_character() {
        let mut buffer = Buffer::from_text("abc");
        let cursor = buffer.delete_backward(Position::new(0, 2));
        assert_eq!(text_of(&buffer), "ac");
        assert_eq!(cursor, Position::new(0, 1));
    }

    #[test]
    fn delete_backward_at_line_start_joins_lines() {
        let mut buffer = Buffer::from_text("ab\ncd");
        let cursor = buffer.delete_backward(Position::new(1, 0));
        assert_eq!(text_of(&buffer), "abcd");
        assert_eq!(cursor, Position::new(0, 2));
    }

    #[test]
    fn delete_backward_at_buffer_start_does_nothing() {
        let mut buffer = Buffer::from_text("ab");
        let cursor = buffer.delete_backward(Position::new(0, 0));
        assert_eq!(text_of(&buffer), "ab");
        assert_eq!(cursor, Position::new(0, 0));
        assert!(!buffer.is_modified());
    }

    #[test]
    fn delete_forward_at_line_end_joins_lines() {
        let mut buffer = Buffer::from_text("ab\ncd");
        let cursor = buffer.delete_forward(Position::new(0, 2));
        assert_eq!(text_of(&buffer), "abcd");
        assert_eq!(cursor, Position::new(0, 2));
    }

    #[test]
    fn deletes_whole_grapheme_not_single_byte() {
        let mut buffer = Buffer::from_text("ae\u{301}b");
        let after_accent = 1 + "e\u{301}".len();
        let cursor = buffer.delete_backward(Position::new(0, after_accent));
        assert_eq!(text_of(&buffer), "ab");
        assert_eq!(cursor, Position::new(0, 1));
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
