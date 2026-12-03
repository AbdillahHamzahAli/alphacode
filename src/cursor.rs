use crate::buffer::{Buffer, Position};

#[derive(Default)]
pub struct Cursor {
    position: Position,
    goal_display_column: Option<usize>,
}

impl Cursor {
    pub fn position(&self) -> Position {
        self.position
    }

    pub fn set_position(&mut self, position: Position) {
        self.position = position;
        self.goal_display_column = None;
    }

    pub fn move_left(&mut self, buffer: &Buffer) {
        self.set_position(buffer.previous_position(self.position));
    }

    pub fn move_right(&mut self, buffer: &Buffer) {
        self.set_position(buffer.next_position(self.position));
    }

    pub fn move_up(&mut self, buffer: &Buffer, rows: usize) {
        if self.position.row == 0 {
            self.move_to_line_start();
        } else {
            self.move_to_row(buffer, self.position.row.saturating_sub(rows));
        }
    }

    pub fn move_down(&mut self, buffer: &Buffer, rows: usize) {
        let last_row = buffer.line_count() - 1;
        if self.position.row == last_row {
            self.move_to_line_end(buffer);
        } else {
            self.move_to_row(buffer, (self.position.row + rows).min(last_row));
        }
    }

    pub fn move_to_line_start(&mut self) {
        self.set_position(Position::new(self.position.row, 0));
    }

    pub fn move_to_line_end(&mut self, buffer: &Buffer) {
        let row = self.position.row;
        self.set_position(Position::new(row, buffer.line_len(row)));
    }

    pub fn move_to_buffer_start(&mut self) {
        self.set_position(Position::default());
    }

    pub fn move_to_buffer_end(&mut self, buffer: &Buffer) {
        self.set_position(buffer.last_position());
    }

    fn move_to_row(&mut self, buffer: &Buffer, row: usize) {
        let goal = *self
            .goal_display_column
            .get_or_insert_with(|| buffer.display_column(self.position));
        let column = buffer.column_for_display_column(row, goal);
        self.position = Position::new(row, column);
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

        cursor.move_down(&buffer, 1);
        assert_eq!(cursor.position(), Position::new(1, 2));

        cursor.move_down(&buffer, 1);
        assert_eq!(cursor.position(), Position::new(2, 7));
    }

    #[test]
    fn horizontal_move_forgets_the_remembered_column() {
        let buffer = Buffer::from_text("long line\nab\nanother long line");
        let mut cursor = cursor_at(0, 7);

        cursor.move_down(&buffer, 1);
        cursor.move_left(&buffer);
        cursor.move_down(&buffer, 1);
        assert_eq!(cursor.position(), Position::new(2, 1));
    }

    #[test]
    fn up_on_first_line_goes_to_line_start() {
        let buffer = Buffer::from_text("hello\nworld");
        let mut cursor = cursor_at(0, 3);
        cursor.move_up(&buffer, 1);
        assert_eq!(cursor.position(), Position::new(0, 0));
    }

    #[test]
    fn down_on_last_line_goes_to_line_end() {
        let buffer = Buffer::from_text("hello\nworld");
        let mut cursor = cursor_at(1, 2);
        cursor.move_down(&buffer, 1);
        assert_eq!(cursor.position(), Position::new(1, 5));
    }

    #[test]
    fn page_down_stops_at_last_line() {
        let buffer = Buffer::from_text("a\nb\nc");
        let mut cursor = cursor_at(0, 0);
        cursor.move_down(&buffer, 50);
        assert_eq!(cursor.position(), Position::new(2, 0));
    }

    #[test]
    fn left_at_line_start_wraps_to_previous_line_end() {
        let buffer = Buffer::from_text("abc\ndef");
        let mut cursor = cursor_at(1, 0);
        cursor.move_left(&buffer);
        assert_eq!(cursor.position(), Position::new(0, 3));
    }
}
