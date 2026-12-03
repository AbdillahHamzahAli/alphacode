use gpui::{
    App, Context, Div, FocusHandle, Focusable, KeyDownEvent, Pixels, ScrollStrategy, Stateful,
    UniformListScrollHandle, Window, div, font, prelude::*, px, rgb, uniform_list,
};

use crate::buffer::{Buffer, EditKind, TAB_WIDTH};
use crate::cursor::Cursor;
use crate::keymap::*;

const FONT: &str = "Fira Code";
const FONT_SIZE: f32 = 14.;
const LINE_HEIGHT: f32 = 20.;
const CURSOR_WIDTH: f32 = 2.;
const DIGIT_WIDTH: f32 = 9.;
const GUTTER_PADDING: f32 = 24.;

const BACKGROUND: u32 = 0x1e1f22;
const CURRENT_LINE_BACKGROUND: u32 = 0x26282c;
const GUTTER_BACKGROUND: u32 = 0x1a1b1e;
const GUTTER_TEXT: u32 = 0x5c6370;
const GUTTER_CURRENT_TEXT: u32 = 0xc8ccd4;
const TEXT: u32 = 0xd4d4d4;
const CURSOR: u32 = 0x528bff;
const STATUS_BAR_BACKGROUND: u32 = 0x2b2d31;
const STATUS_BAR_TEXT: u32 = 0x9da0a6;

pub struct Editor {
    buffer: Buffer,
    cursor: Cursor,
    focus_handle: FocusHandle,
    scroll_handle: UniformListScrollHandle,
}

impl Editor {
    pub fn new(buffer: Buffer, cx: &mut Context<Self>) -> Self {
        Self {
            buffer,
            cursor: Cursor::default(),
            focus_handle: cx.focus_handle(),
            scroll_handle: UniformListScrollHandle::new(),
        }
    }

    fn move_left(&mut self, _: &MoveLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.cursor.move_left(&self.buffer);
        self.after_cursor_moved(cx);
    }

    fn move_right(&mut self, _: &MoveRight, _: &mut Window, cx: &mut Context<Self>) {
        self.cursor.move_right(&self.buffer);
        self.after_cursor_moved(cx);
    }

    fn move_up(&mut self, _: &MoveUp, _: &mut Window, cx: &mut Context<Self>) {
        self.cursor.move_up(&self.buffer, 1);
        self.after_cursor_moved(cx);
    }

    fn move_down(&mut self, _: &MoveDown, _: &mut Window, cx: &mut Context<Self>) {
        self.cursor.move_down(&self.buffer, 1);
        self.after_cursor_moved(cx);
    }

    fn page_up(&mut self, _: &PageUp, window: &mut Window, cx: &mut Context<Self>) {
        self.cursor.move_up(&self.buffer, rows_per_page(window));
        self.after_cursor_moved(cx);
    }

    fn page_down(&mut self, _: &PageDown, window: &mut Window, cx: &mut Context<Self>) {
        self.cursor.move_down(&self.buffer, rows_per_page(window));
        self.after_cursor_moved(cx);
    }

    fn move_to_line_start(&mut self, _: &MoveToLineStart, _: &mut Window, cx: &mut Context<Self>) {
        self.cursor.move_to_line_start();
        self.after_cursor_moved(cx);
    }

    fn move_to_line_end(&mut self, _: &MoveToLineEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.cursor.move_to_line_end(&self.buffer);
        self.after_cursor_moved(cx);
    }

    fn move_to_buffer_start(
        &mut self,
        _: &MoveToBufferStart,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cursor.move_to_buffer_start();
        self.after_cursor_moved(cx);
    }

    fn move_to_buffer_end(&mut self, _: &MoveToBufferEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.cursor.move_to_buffer_end(&self.buffer);
        self.after_cursor_moved(cx);
    }

    fn backspace(&mut self, _: &Backspace, _: &mut Window, cx: &mut Context<Self>) {
        let end = self.cursor.position();
        let start = self.buffer.previous_position(end);
        self.edit(start..end, "", EditKind::DeleteBackward, cx);
    }

    fn delete(&mut self, _: &Delete, _: &mut Window, cx: &mut Context<Self>) {
        let start = self.cursor.position();
        let end = self.buffer.next_position(start);
        self.edit(start..end, "", EditKind::DeleteForward, cx);
    }

    fn newline(&mut self, _: &Newline, _: &mut Window, cx: &mut Context<Self>) {
        self.insert("\n", EditKind::Other, cx);
    }

    fn tab(&mut self, _: &Tab, _: &mut Window, cx: &mut Context<Self>) {
        self.insert(&" ".repeat(TAB_WIDTH), EditKind::Other, cx);
    }

    fn undo(&mut self, _: &Undo, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(position) = self.buffer.undo() {
            self.cursor.set_position(position);
            self.after_cursor_moved(cx);
        }
    }

    fn redo(&mut self, _: &Redo, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(position) = self.buffer.redo() {
            self.cursor.set_position(position);
            self.after_cursor_moved(cx);
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        if keystroke.modifiers.control || keystroke.modifiers.platform {
            return;
        }
        let Some(typed_text) = keystroke.key_char.as_deref() else {
            return;
        };
        if typed_text.is_empty() || typed_text.chars().any(char::is_control) {
            return;
        }

        self.insert(typed_text, EditKind::Typing, cx);
        cx.stop_propagation();
    }

    fn insert(&mut self, text: &str, kind: EditKind, cx: &mut Context<Self>) {
        let position = self.cursor.position();
        self.edit(position..position, text, kind, cx);
    }

    fn edit(
        &mut self,
        range: std::ops::Range<crate::buffer::Position>,
        text: &str,
        kind: EditKind,
        cx: &mut Context<Self>,
    ) {
        let new_position = self.buffer.edit(range, text, kind);
        self.cursor.set_position(new_position);
        self.after_cursor_moved(cx);
    }

    fn after_cursor_moved(&mut self, cx: &mut Context<Self>) {
        self.scroll_handle
            .scroll_to_item(self.cursor.position().row, ScrollStrategy::Top);
        cx.notify();
    }

    fn render_line(&self, row: usize, char_width: Pixels, show_cursor: bool) -> Stateful<Div> {
        let text = self
            .buffer
            .line(row)
            .unwrap_or_default()
            .replace('\t', &" ".repeat(TAB_WIDTH));
        let is_cursor_row = row == self.cursor.position().row;
        let cursor_x = char_width * self.buffer.display_column(self.cursor.position()) as f32;

        let line_number = div()
            .w(px(gutter_width(self.buffer.line_count())))
            .flex_none()
            .flex()
            .justify_end()
            .pr_3()
            .bg(rgb(GUTTER_BACKGROUND))
            .text_color(rgb(if is_cursor_row {
                GUTTER_CURRENT_TEXT
            } else {
                GUTTER_TEXT
            }))
            .child((row + 1).to_string());

        let cursor = div()
            .absolute()
            .top_0()
            .left(cursor_x)
            .w(px(CURSOR_WIDTH))
            .h(px(LINE_HEIGHT))
            .bg(rgb(CURSOR));

        let line_text = div()
            .relative()
            .h(px(LINE_HEIGHT))
            .whitespace_nowrap()
            .child(text)
            .when(is_cursor_row && show_cursor, |line| line.child(cursor));

        div()
            .id(row)
            .flex()
            .h(px(LINE_HEIGHT))
            .when(is_cursor_row, |line| line.bg(rgb(CURRENT_LINE_BACKGROUND)))
            .child(line_number)
            .child(div().pl_3().child(line_text))
    }

    fn render_status_bar(&self) -> Div {
        let modified_marker = if self.buffer.is_modified() {
            " •"
        } else {
            ""
        };
        let position = self.cursor.position();
        let line_and_column = format!(
            "Ln {}, Col {}    {} lines",
            position.row + 1,
            self.buffer.display_column(position) + 1,
            self.buffer.line_count()
        );

        div()
            .flex()
            .justify_between()
            .px_3()
            .py_1()
            .bg(rgb(STATUS_BAR_BACKGROUND))
            .text_color(rgb(STATUS_BAR_TEXT))
            .text_size(px(12.))
            .child(format!("{}{modified_marker}", self.buffer.display_name()))
            .child(line_and_column)
    }
}

impl Focusable for Editor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let char_width = monospace_char_width(window);
        let show_cursor = self.focus_handle.is_focused(window);

        let lines = uniform_list(
            "editor-lines",
            self.buffer.line_count(),
            cx.processor(move |editor, rows: std::ops::Range<usize>, _, _| {
                rows.map(|row| editor.render_line(row, char_width, show_cursor))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(self.scroll_handle.clone())
        .flex_1();

        div()
            .key_context(EDITOR_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::move_left))
            .on_action(cx.listener(Self::move_right))
            .on_action(cx.listener(Self::move_up))
            .on_action(cx.listener(Self::move_down))
            .on_action(cx.listener(Self::page_up))
            .on_action(cx.listener(Self::page_down))
            .on_action(cx.listener(Self::move_to_line_start))
            .on_action(cx.listener(Self::move_to_line_end))
            .on_action(cx.listener(Self::move_to_buffer_start))
            .on_action(cx.listener(Self::move_to_buffer_end))
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::newline))
            .on_action(cx.listener(Self::tab))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_key_down(cx.listener(Self::on_key_down))
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BACKGROUND))
            .text_color(rgb(TEXT))
            .font_family(FONT)
            .text_size(px(FONT_SIZE))
            .line_height(px(LINE_HEIGHT))
            .child(lines)
            .child(self.render_status_bar())
    }
}

fn monospace_char_width(window: &Window) -> Pixels {
    let text_system = window.text_system();
    let font_id = text_system.resolve_font(&font(FONT));
    text_system
        .advance(font_id, px(FONT_SIZE), 'm')
        .map(|size| size.width)
        .unwrap_or(px(FONT_SIZE * 0.6))
}

fn rows_per_page(window: &Window) -> usize {
    let visible_rows = (window.viewport_size().height / px(LINE_HEIGHT)) as usize;
    visible_rows.saturating_sub(2).max(1)
}

fn gutter_width(line_count: usize) -> f32 {
    digit_count(line_count) as f32 * DIGIT_WIDTH + GUTTER_PADDING
}

fn digit_count(number: usize) -> usize {
    number.max(1).ilog10() as usize + 1
}

#[cfg(test)]
mod tests {
    use super::digit_count;

    #[test]
    fn counts_digits() {
        assert_eq!(digit_count(0), 1);
        assert_eq!(digit_count(9), 1);
        assert_eq!(digit_count(10), 2);
        assert_eq!(digit_count(1234), 4);
    }
}
