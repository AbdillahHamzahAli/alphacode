use std::ops::Range;

use crate::buffer::{Buffer, Position};

#[derive(Clone, Copy, Debug)]
pub enum Motion {
    Left,
    Right,
    Up(usize),
    Down(usize),
    LineStart,
    LineEnd,
    BufferStart,
    BufferEnd,
}

#[derive(Default)]
pub struct Cursor {
    anchor: Position,
    head: Position,
    goal_display_column: Option<usize>,
}

impl Cursor {
    pub fn head(&self) -> Position {
        self.head
    }

    pub fn selection(&self) -> Range<Position> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    pub fn set_position(&mut self, position: Position) {
        self.anchor = position;
        self.select_to(position);
    }

    pub fn select_to(&mut self, position: Position) {
        self.head = position;
        self.goal_display_column = None;
    }

    pub fn select_all(&mut self, buffer: &Buffer) {
        self.anchor = Position::default();
        self.select_to(buffer.last_position());
    }

    pub fn move_by(&mut self, buffer: &Buffer, motion: Motion, extend: bool) {
        let selection = self.selection();
        if !extend && !selection.is_empty() {
            match motion {
                Motion::Left => return self.set_position(selection.start),
                Motion::Right => return self.set_position(selection.end),
                _ => {}
            }
        }

        let goal = self.goal_display_column.take();
        let row = self.head.row;
        let last_row = buffer.line_count() - 1;
        self.head = match motion {
            Motion::Left => buffer.previous_position(self.head),
            Motion::Right => buffer.next_position(self.head),
            Motion::Up(rows) if row > 0 => self.move_to_row(buffer, goal, row.saturating_sub(rows)),
            Motion::Down(rows) if row < last_row => {
                self.move_to_row(buffer, goal, (row + rows).min(last_row))
            }
            Motion::Up(_) | Motion::LineStart => Position::new(row, 0),
            Motion::Down(_) | Motion::LineEnd => Position::new(row, buffer.line_len(row)),
            Motion::BufferStart => Position::default(),
            Motion::BufferEnd => buffer.last_position(),
        };
        if !extend {
            self.anchor = self.head;
        }
    }

    fn move_to_row(&mut self, buffer: &Buffer, goal: Option<usize>, row: usize) -> Position {
        let goal = goal.unwrap_or_else(|| buffer.display_column(self.head));
        self.goal_display_column = Some(goal);
        Position::new(row, buffer.column_for_display_column(row, goal))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cursor_at(row: usize, column: usize) -> Cursor {
        let mut cursor = Cursor::default();
        cursor.set_position(Position::new(row, column));
        cursor
    }

    #[test]
    fn remembers_column_when_passing_a_short_line() {
        let buffer = Buffer::from_text("long line\nab\nanother long line");
        let mut cursor = cursor_at(0, 7);

        cursor.move_by(&buffer, Motion::Down(1), false);
        assert_eq!(cursor.head(), Position::new(1, 2));

        cursor.move_by(&buffer, Motion::Down(1), false);
        assert_eq!(cursor.head(), Position::new(2, 7));
    }

    #[test]
    fn horizontal_move_forgets_the_remembered_column() {
        let buffer = Buffer::from_text("long line\nab\nanother long line");
        let mut cursor = cursor_at(0, 7);

        cursor.move_by(&buffer, Motion::Down(1), false);
        cursor.move_by(&buffer, Motion::Left, false);
        cursor.move_by(&buffer, Motion::Down(1), false);
        assert_eq!(cursor.head(), Position::new(2, 1));
    }

    #[test]
    fn up_on_first_line_goes_to_line_start() {
        let buffer = Buffer::from_text("hello\nworld");
        let mut cursor = cursor_at(0, 3);
        cursor.move_by(&buffer, Motion::Up(1), false);
        assert_eq!(cursor.head(), Position::new(0, 0));
    }

    #[test]
    fn down_on_last_line_goes_to_line_end() {
        let buffer = Buffer::from_text("hello\nworld");
        let mut cursor = cursor_at(1, 2);
        cursor.move_by(&buffer, Motion::Down(1), false);
        assert_eq!(cursor.head(), Position::new(1, 5));
    }

    #[test]
    fn page_down_stops_at_last_line() {
        let buffer = Buffer::from_text("a\nb\nc");
        let mut cursor = cursor_at(0, 0);
        cursor.move_by(&buffer, Motion::Down(50), false);
        assert_eq!(cursor.head(), Position::new(2, 0));
    }

    #[test]
    fn left_at_line_start_wraps_to_previous_line_end() {
        let buffer = Buffer::from_text("abc\ndef");
        let mut cursor = cursor_at(1, 0);
        cursor.move_by(&buffer, Motion::Left, false);
        assert_eq!(cursor.head(), Position::new(0, 3));
    }

    #[test]
    fn extending_moves_only_the_head() {
        let buffer = Buffer::from_text("abc\ndef");
        let mut cursor = cursor_at(0, 1);
        cursor.move_by(&buffer, Motion::Right, true);
        cursor.move_by(&buffer, Motion::Down(1), true);
        assert_eq!(cursor.head(), Position::new(1, 2));
        assert_eq!(cursor.selection(), Position::new(0, 1)..Position::new(1, 2));
    }

    #[test]
    fn selection_is_ordered_when_extending_backwards() {
        let buffer = Buffer::from_text("abc");
        let mut cursor = cursor_at(0, 2);
        cursor.move_by(&buffer, Motion::LineStart, true);
        assert_eq!(cursor.selection(), Position::new(0, 0)..Position::new(0, 2));
    }

    #[test]
    fn left_and_right_collapse_a_selection_to_its_edges() {
        let buffer = Buffer::from_text("abcdef");

        let mut cursor = cursor_at(0, 1);
        cursor.select_to(Position::new(0, 4));
        cursor.move_by(&buffer, Motion::Left, false);
        assert_eq!(cursor.head(), Position::new(0, 1));
        assert!(cursor.selection().is_empty());

        let mut cursor = cursor_at(0, 4);
        cursor.select_to(Position::new(0, 1));
        cursor.move_by(&buffer, Motion::Right, false);
        assert_eq!(cursor.head(), Position::new(0, 4));
        assert!(cursor.selection().is_empty());
    }

    #[test]
    fn other_motions_collapse_a_selection_after_moving_the_head() {
        let buffer = Buffer::from_text("abc\ndef");
        let mut cursor = cursor_at(0, 0);
        cursor.select_to(Position::new(0, 2));
        cursor.move_by(&buffer, Motion::Down(1), false);
        assert_eq!(cursor.head(), Position::new(1, 2));
        assert!(cursor.selection().is_empty());
    }

    #[test]
    fn select_all_covers_the_whole_buffer() {
        let buffer = Buffer::from_text("abc\ndef");
        let mut cursor = cursor_at(1, 1);
        cursor.select_all(&buffer);
        assert_eq!(cursor.selection(), Position::new(0, 0)..Position::new(1, 3));
        assert_eq!(cursor.head(), Position::new(1, 3));
    }
}
