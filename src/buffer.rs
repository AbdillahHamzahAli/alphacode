//! Buffer: stores the text content.
//!
//! This module intentionally does NOT depend on GPUI, so its logic
//! can be tested with `cargo test` without opening a window.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub struct Buffer {
    /// Location of the file on disk. `None` means a new, unsaved buffer.
    path: Option<PathBuf>,
    /// Text content, one `String` per line (without the `\n` character).
    lines: Vec<String>,
}

impl Buffer {
    /// An empty ("untitled") buffer.
    pub fn empty() -> Self {
        Self {
            path: None,
            lines: vec![String::new()],
        }
    }

    /// Reads a file from disk. Errors (missing file, not UTF-8, etc.)
    /// are returned to the caller as a `Result` instead of panicking.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref();
        let text = fs::read_to_string(path)?;
        let mut buffer = Self::from_text(&text);
        buffer.path = Some(path.to_path_buf());
        Ok(buffer)
    }

    /// Creates a buffer from a string. Supports both `\n` and `\r\n` line endings.
    pub fn from_text(text: &str) -> Self {
        let lines = text
            .split('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line).to_string())
            .collect();
        Self { path: None, lines }
    }

    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// Returns a single line. `Option` because the index may be out of range.
    pub fn line(&self, index: usize) -> Option<&str> {
        self.lines.get(index).map(String::as_str)
    }

    /// Name shown in the window title and status bar.
    pub fn display_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "untitled".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_buffer_has_one_line() {
        let buffer = Buffer::empty();
        assert_eq!(buffer.line_count(), 1);
        assert_eq!(buffer.line(0), Some(""));
        assert_eq!(buffer.display_name(), "untitled");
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
        // A trailing newline produces an empty last line,
        // just like most editors display it.
        assert_eq!(buffer.line_count(), 3);
    }

    #[test]
    fn open_missing_file_is_error() {
        assert!(Buffer::open("/does/not/exist.rs").is_err());
    }
}
