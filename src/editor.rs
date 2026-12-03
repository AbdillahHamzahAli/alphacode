use std::fmt::Display;
use std::path::{Path, PathBuf};

use gpui::{
    Action, App, ClipboardItem, Context, Div, FocusHandle, Focusable, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathPromptOptions, Pixels, Point, PromptLevel,
    ScrollStrategy, Stateful, UniformListScrollHandle, Window, div, font, prelude::*, px, rgb,
    uniform_list,
};
use gpui::{HighlightStyle, StyledText};

use crate::buffer::{Buffer, EditKind, Position, TAB_WIDTH};
use crate::cursor::{Cursor, Motion};
use crate::keymap::*;
use crate::syntax::Highlight;

const FONT: &str = "Fira Code";
const FONT_SIZE: f32 = 14.;
const LINE_HEIGHT: f32 = 20.;
const CURSOR_WIDTH: f32 = 2.;
const DIGIT_WIDTH: f32 = 9.;
const GUTTER_PADDING: f32 = 24.;
const TEXT_PADDING: f32 = 12.;

const BACKGROUND: u32 = 0x1e1f22;
const CURRENT_LINE_BACKGROUND: u32 = 0x26282c;
const GUTTER_BACKGROUND: u32 = 0x1a1b1e;
const GUTTER_TEXT: u32 = 0x5c6370;
const GUTTER_CURRENT_TEXT: u32 = 0xc8ccd4;
const TEXT: u32 = 0xd4d4d4;
const CURSOR: u32 = 0x528bff;
const SELECTION_BACKGROUND: u32 = 0x264f78;
const STATUS_BAR_BACKGROUND: u32 = 0x2b2d31;
const STATUS_BAR_TEXT: u32 = 0x9da0a6;

fn highlight_color(highlight: Highlight) -> u32 {
    match highlight {
        Highlight::Attribute | Highlight::Constant | Highlight::Number => 0xd19a66,
        Highlight::Comment => 0x7f848e,
        Highlight::Escape | Highlight::Operator => 0x56b6c2,
        Highlight::Function => 0x61afef,
        Highlight::Keyword => 0xc678dd,
        Highlight::Property => 0xe06c75,
        Highlight::Punctuation => 0xabb2bf,
        Highlight::String => 0x98c379,
        Highlight::Type => 0xe5c07b,
    }
}

pub struct Editor {
    buffer: Buffer,
    cursor: Cursor,
    focus_handle: FocusHandle,
    scroll_handle: UniformListScrollHandle,
    dragging: bool,
    status_message: Option<String>,
}

impl Editor {
    pub fn new(buffer: Buffer, cx: &mut Context<Self>) -> Self {
        Self {
            buffer,
            cursor: Cursor::default(),
            focus_handle: cx.focus_handle(),
            scroll_handle: UniformListScrollHandle::new(),
            dragging: false,
            status_message: None,
        }
    }

    fn motion<A: Action>(
        cx: &mut Context<Self>,
        extend: bool,
        motion: fn(&Window) -> Motion,
    ) -> impl Fn(&A, &mut Window, &mut App) + 'static {
        cx.listener(move |editor: &mut Self, _: &A, window, cx| {
            editor
                .cursor
                .move_by(&editor.buffer, motion(window), extend);
            editor.after_cursor_moved(cx);
        })
    }

    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.cursor.select_all(&self.buffer);
        cx.notify();
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle);
        let position = self.position_for_point(event.position, window);
        if event.modifiers.shift {
            self.cursor.select_to(position);
        } else {
            self.cursor.set_position(position);
        }
        self.dragging = true;
        self.after_cursor_moved(cx);
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.dragging && event.pressed_button == Some(MouseButton::Left) {
            self.cursor
                .select_to(self.position_for_point(event.position, window));
            self.after_cursor_moved(cx);
        }
    }

    fn mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.dragging = false;
    }

    fn position_for_point(&self, point: Point<Pixels>, window: &Window) -> Position {
        let list = &self.scroll_handle.0.borrow().base_handle;
        let (bounds, offset) = (list.bounds(), list.offset());
        let row = ((point.y - bounds.top() - offset.y) / px(LINE_HEIGHT)) as usize;
        let row = row.min(self.buffer.line_count() - 1);
        let text_left =
            bounds.left() + offset.x + px(gutter_width(self.buffer.line_count()) + TEXT_PADDING);
        let display_column = ((point.x - text_left) / monospace_char_width(window)).round();
        Position::new(
            row,
            self.buffer
                .column_for_display_column(row, display_column as usize),
        )
    }

    fn backspace(&mut self, _: &Backspace, _: &mut Window, cx: &mut Context<Self>) {
        self.delete_selection_or(Buffer::previous_position, EditKind::DeleteBackward, cx);
    }

    fn delete(&mut self, _: &Delete, _: &mut Window, cx: &mut Context<Self>) {
        self.delete_selection_or(Buffer::next_position, EditKind::DeleteForward, cx);
    }

    fn delete_selection_or(
        &mut self,
        step: fn(&Buffer, Position) -> Position,
        kind: EditKind,
        cx: &mut Context<Self>,
    ) {
        let kind = if self.cursor.selection().is_empty() {
            self.cursor
                .select_to(step(&self.buffer, self.cursor.head()));
            kind
        } else {
            EditKind::Other
        };
        self.replace_selection("", kind, cx);
    }

    fn newline(&mut self, _: &Newline, _: &mut Window, cx: &mut Context<Self>) {
        self.replace_selection("\n", EditKind::Other, cx);
    }

    fn tab(&mut self, _: &Tab, _: &mut Window, cx: &mut Context<Self>) {
        self.replace_selection(&" ".repeat(TAB_WIDTH), EditKind::Other, cx);
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        let selection = self.cursor.selection();
        if !selection.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.buffer.text_in(selection)));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.cursor.selection().is_empty() {
            self.copy(&Copy, window, cx);
            self.replace_selection("", EditKind::Other, cx);
        }
    }

    fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.replace_selection(&text, EditKind::Other, cx);
        }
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

    fn save(&mut self, _: &Save, window: &mut Window, cx: &mut Context<Self>) {
        if self.buffer.path().is_none() {
            return self.save_as(&SaveAs, window, cx);
        }
        let result = self.buffer.save();
        self.show_result("save", result, cx);
    }

    fn save_as(&mut self, _: &SaveAs, window: &mut Window, cx: &mut Context<Self>) {
        let directory = match self.buffer.path().and_then(Path::parent) {
            Some(directory) => directory.to_path_buf(),
            None => std::env::current_dir().unwrap_or_default(),
        };
        let chosen_path = cx.prompt_for_new_path(&directory, Some(&self.buffer.display_name()));
        cx.spawn_in(window, async move |editor, cx| {
            let path = match chosen_path.await {
                Ok(Ok(Some(path))) => Ok(path),
                Ok(Err(error)) => Err(std::io::Error::other(error)),
                Ok(Ok(None)) | Err(_) => return,
            };
            editor
                .update(cx, |editor, cx| {
                    let result = path.and_then(|path| editor.buffer.save_as(path));
                    if result.is_ok() {
                        cx.emit(EditorEvent::PathChanged);
                    }
                    editor.show_result("save", result, cx);
                })
                .ok();
        })
        .detach();
    }

    fn open(&mut self, _: &Open, window: &mut Window, cx: &mut Context<Self>) {
        let chosen_paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |editor, cx| {
            let path = match chosen_paths.await {
                Ok(Ok(Some(paths))) => match paths.into_iter().next() {
                    Some(path) => path,
                    None => return,
                },
                Ok(Err(error)) => {
                    editor
                        .update(cx, |editor, cx| editor.show_result("open", Err(error), cx))
                        .ok();
                    return;
                }
                Ok(Ok(None)) | Err(_) => return,
            };
            editor
                .update_in(cx, |editor, window, cx| editor.open_path(path, window, cx))
                .ok();
        })
        .detach();
    }

    pub fn open_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let modified = self.buffer.is_modified();
        cx.spawn_in(window, async move |editor, cx| {
            if modified {
                let answer = cx.prompt(
                    PromptLevel::Warning,
                    "Discard unsaved changes?",
                    None,
                    &["Discard", "Cancel"],
                );
                if !matches!(answer.await, Ok(0)) {
                    return;
                }
            }
            let opened = Buffer::open(path);
            editor
                .update(cx, |editor, cx| match opened {
                    Ok(buffer) => {
                        editor.buffer = buffer;
                        editor.cursor = Cursor::default();
                        editor.after_cursor_moved(cx);
                        cx.emit(EditorEvent::PathChanged);
                    }
                    Err(error) => editor.show_result("open", Err(error), cx),
                })
                .ok();
        })
        .detach();
    }

    pub fn path(&self) -> Option<&Path> {
        self.buffer.path()
    }

    fn show_result(
        &mut self,
        action: &str,
        result: Result<(), impl Display>,
        cx: &mut Context<Self>,
    ) {
        if let Err(error) = result {
            self.status_message = Some(format!("Could not {action}: {error}"));
        }
        cx.notify();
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

        self.replace_selection(typed_text, EditKind::Typing, cx);
        cx.stop_propagation();
    }

    fn replace_selection(&mut self, text: &str, kind: EditKind, cx: &mut Context<Self>) {
        let head = self.buffer.edit(self.cursor.selection(), text, kind);
        self.cursor.set_position(head);
        self.after_cursor_moved(cx);
    }

    fn after_cursor_moved(&mut self, cx: &mut Context<Self>) {
        self.status_message = None;
        self.scroll_handle
            .scroll_to_item(self.cursor.head().row, ScrollStrategy::Top);
        cx.notify();
    }

    fn render_line(
        &self,
        row: usize,
        highlights: &[(std::ops::Range<usize>, Highlight)],
        char_width: Pixels,
        show_cursor: bool,
    ) -> Stateful<Div> {
        let line = self.buffer.line(row).unwrap_or_default();
        let text = StyledText::new(line.replace('\t', &" ".repeat(TAB_WIDTH))).with_highlights(
            highlights.iter().map(|(range, highlight)| {
                (
                    expanded_column(line, range.start)..expanded_column(line, range.end),
                    HighlightStyle::from(rgb(highlight_color(*highlight))),
                )
            }),
        );
        let is_cursor_row = row == self.cursor.head().row;
        let cursor_x = char_width * self.buffer.display_column(self.cursor.head()) as f32;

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

        let selection = self.cursor.selection();
        let selection_background = (!selection.is_empty()
            && (selection.start.row..=selection.end.row).contains(&row))
        .then(|| {
            let start = if row == selection.start.row {
                self.buffer.display_column(selection.start)
            } else {
                0
            };
            let end = if row == selection.end.row {
                self.buffer.display_column(selection.end)
            } else {
                self.buffer
                    .display_column(Position::new(row, self.buffer.line_len(row)))
                    + 1
            };
            div()
                .absolute()
                .top_0()
                .left(char_width * start as f32)
                .w(char_width * (end - start) as f32)
                .h(px(LINE_HEIGHT))
                .bg(rgb(SELECTION_BACKGROUND))
        });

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
            .children(selection_background)
            .child(text)
            .when(is_cursor_row && show_cursor, |line| line.child(cursor));

        div()
            .id(row)
            .flex()
            .h(px(LINE_HEIGHT))
            .when(is_cursor_row, |line| line.bg(rgb(CURRENT_LINE_BACKGROUND)))
            .child(line_number)
            .child(div().pl(px(TEXT_PADDING)).child(line_text))
    }

    fn render_status_bar(&self) -> Div {
        let modified_marker = if self.buffer.is_modified() {
            " •"
        } else {
            ""
        };
        let position = self.cursor.head();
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
            .children(self.status_message.clone())
            .child(line_and_column)
    }
}

pub enum EditorEvent {
    PathChanged,
}

impl gpui::EventEmitter<EditorEvent> for Editor {}

impl Focusable for Editor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let char_width = monospace_char_width(window);
        let show_cursor = self.focus_handle.is_focused(window);
        let modified_marker = if self.buffer.is_modified() {
            "• "
        } else {
            ""
        };
        window.set_window_title(&format!(
            "{modified_marker}{} — alphacode",
            self.buffer.display_name()
        ));

        let lines = uniform_list(
            "editor-lines",
            self.buffer.line_count(),
            cx.processor(move |editor, rows: std::ops::Range<usize>, _, _| {
                let highlights = editor.buffer.highlights(rows.clone());
                rows.zip(highlights)
                    .map(|(row, highlights)| {
                        editor.render_line(row, &highlights, char_width, show_cursor)
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(self.scroll_handle.clone())
        .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
        .flex_1();

        div()
            .key_context(EDITOR_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(Self::motion::<MoveLeft>(cx, false, |_| Motion::Left))
            .on_action(Self::motion::<MoveRight>(cx, false, |_| Motion::Right))
            .on_action(Self::motion::<MoveUp>(cx, false, |_| Motion::Up(1)))
            .on_action(Self::motion::<MoveDown>(cx, false, |_| Motion::Down(1)))
            .on_action(Self::motion::<PageUp>(cx, false, |w| {
                Motion::Up(rows_per_page(w))
            }))
            .on_action(Self::motion::<PageDown>(cx, false, |w| {
                Motion::Down(rows_per_page(w))
            }))
            .on_action(Self::motion::<MoveToLineStart>(cx, false, |_| {
                Motion::LineStart
            }))
            .on_action(Self::motion::<MoveToLineEnd>(cx, false, |_| {
                Motion::LineEnd
            }))
            .on_action(Self::motion::<MoveToBufferStart>(cx, false, |_| {
                Motion::BufferStart
            }))
            .on_action(Self::motion::<MoveToBufferEnd>(cx, false, |_| {
                Motion::BufferEnd
            }))
            .on_action(Self::motion::<SelectLeft>(cx, true, |_| Motion::Left))
            .on_action(Self::motion::<SelectRight>(cx, true, |_| Motion::Right))
            .on_action(Self::motion::<SelectUp>(cx, true, |_| Motion::Up(1)))
            .on_action(Self::motion::<SelectDown>(cx, true, |_| Motion::Down(1)))
            .on_action(Self::motion::<SelectPageUp>(cx, true, |w| {
                Motion::Up(rows_per_page(w))
            }))
            .on_action(Self::motion::<SelectPageDown>(cx, true, |w| {
                Motion::Down(rows_per_page(w))
            }))
            .on_action(Self::motion::<SelectToLineStart>(cx, true, |_| {
                Motion::LineStart
            }))
            .on_action(Self::motion::<SelectToLineEnd>(cx, true, |_| {
                Motion::LineEnd
            }))
            .on_action(Self::motion::<SelectToBufferStart>(cx, true, |_| {
                Motion::BufferStart
            }))
            .on_action(Self::motion::<SelectToBufferEnd>(cx, true, |_| {
                Motion::BufferEnd
            }))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::newline))
            .on_action(cx.listener(Self::tab))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::save))
            .on_action(cx.listener(Self::save_as))
            .on_action(cx.listener(Self::open))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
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

fn expanded_column(line: &str, column: usize) -> usize {
    let tabs = line.as_bytes()[..column]
        .iter()
        .filter(|&&byte| byte == b'\t')
        .count();
    column + tabs * (TAB_WIDTH - 1)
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
    use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, point};

    use super::*;

    fn open_editor(
        buffer: Buffer,
        cx: &mut TestAppContext,
    ) -> (Entity<Editor>, &mut VisualTestContext) {
        cx.update(|cx| cx.bind_keys(key_bindings()));
        let (editor, cx) = cx.add_window_view(|_, cx| Editor::new(buffer, cx));
        cx.update(|window, cx| window.focus(&editor.focus_handle(cx)));
        cx.run_until_parked();
        (editor, cx)
    }

    fn text(editor: &Entity<Editor>, cx: &mut VisualTestContext) -> String {
        editor.read_with(cx, |editor, _| {
            let buffer = &editor.buffer;
            buffer.text_in(Position::default()..buffer.last_position())
        })
    }

    fn modified(editor: &Entity<Editor>, cx: &mut VisualTestContext) -> bool {
        editor.read_with(cx, |editor, _| editor.buffer.is_modified())
    }

    fn clipboard(cx: &mut VisualTestContext) -> Option<String> {
        cx.read_from_clipboard().and_then(|item| item.text())
    }

    #[gpui::test]
    fn keyboard_selection_clipboard_and_undo(cx: &mut TestAppContext) {
        let (editor, cx) = open_editor(Buffer::empty(), cx);

        cx.simulate_keystrokes("h e l l o shift-left shift-left ctrl-x");
        assert_eq!(text(&editor, cx), "hel");
        assert_eq!(clipboard(cx).as_deref(), Some("lo"));

        cx.simulate_keystrokes("home ctrl-v");
        assert_eq!(text(&editor, cx), "lohel");

        cx.simulate_keystrokes("ctrl-z");
        assert_eq!(text(&editor, cx), "hel");
        cx.simulate_keystrokes("ctrl-z");
        assert_eq!(text(&editor, cx), "hello");
        cx.simulate_keystrokes("ctrl-z");
        assert_eq!(text(&editor, cx), "");
        assert!(!modified(&editor, cx));

        cx.simulate_keystrokes("ctrl-shift-z");
        assert_eq!(text(&editor, cx), "hello");
        assert!(modified(&editor, cx));
    }

    #[gpui::test]
    fn select_all_then_type_replaces_everything(cx: &mut TestAppContext) {
        let (editor, cx) = open_editor(Buffer::from_text("one\ntwo"), cx);
        cx.simulate_keystrokes("ctrl-a x");
        assert_eq!(text(&editor, cx), "x");
    }

    #[gpui::test]
    fn mouse_drag_selects_text(cx: &mut TestAppContext) {
        let (_editor, cx) = open_editor(Buffer::from_text("alpha\nbravo\ncharlie"), cx);
        let char_width = cx.update(|window, _| monospace_char_width(window));
        let text_left = px(gutter_width(3) + TEXT_PADDING);
        let at = |row: f32, column: f32| {
            point(
                text_left + char_width * column,
                px(LINE_HEIGHT * row + LINE_HEIGHT / 2.),
            )
        };

        cx.simulate_mouse_down(at(0., 2.), MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(at(1., 1.), MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(at(2., 3.), MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(at(2., 3.), MouseButton::Left, Modifiers::none());
        cx.simulate_keystrokes("ctrl-c");
        assert_eq!(clipboard(cx).as_deref(), Some("pha\nbravo\ncha"));
    }

    #[gpui::test]
    fn ctrl_s_writes_the_file_and_clears_the_dirty_flag(cx: &mut TestAppContext) {
        let path =
            std::env::temp_dir().join(format!("alphacode-view-save-{}.txt", std::process::id()));
        std::fs::write(&path, "abc").unwrap();
        let (editor, cx) = open_editor(Buffer::open(&path).unwrap(), cx);

        cx.simulate_keystrokes("end ! ctrl-s");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "abc!");
        assert!(!modified(&editor, cx));
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn highlight_columns_shift_past_expanded_tabs() {
        let line = "\tlet\tx";
        let expanded = line.replace('\t', &" ".repeat(TAB_WIDTH));
        let let_keyword = expanded_column(line, 1)..expanded_column(line, 4);
        let x = expanded_column(line, 5)..expanded_column(line, 6);
        assert_eq!(&expanded[let_keyword], "let");
        assert_eq!(&expanded[x], "x");
        assert_eq!(expanded_column(line, line.len()), expanded.len());
    }

    #[test]
    fn counts_digits() {
        assert_eq!(digit_count(0), 1);
        assert_eq!(digit_count(9), 1);
        assert_eq!(digit_count(10), 2);
        assert_eq!(digit_count(1234), 4);
    }
}
