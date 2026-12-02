//! Editor: the GPUI view for a `Buffer`.
//!
//! Step 1 is still read-only: it shows the file content with line numbers.

use gpui::{Context, Div, IntoElement, Stateful, Window, div, prelude::*, px, rgb, uniform_list};

use crate::buffer::Buffer;

const FONT: &str = "Fira Code";
const FONT_SIZE: f32 = 14.;
const LINE_HEIGHT: f32 = 20.;
const TAB: &str = "    ";

// Simple dark theme colors (0xRRGGBB format).
const BG: u32 = 0x1e1f22;
const GUTTER_BG: u32 = 0x1a1b1e;
const GUTTER_FG: u32 = 0x5c6370;
const TEXT_FG: u32 = 0xd4d4d4;
const BAR_BG: u32 = 0x2b2d31;
const BAR_FG: u32 = 0x9da0a6;

pub struct Editor {
    buffer: Buffer,
}

impl Editor {
    pub fn new(buffer: Buffer) -> Self {
        Self { buffer }
    }

    pub fn title(&self) -> String {
        format!("{} — alphacode", self.buffer.display_name())
    }

    /// A single line: line number on the left, text on the right.
    ///
    /// The return type is concrete (`Stateful<Div>`) rather than `impl IntoElement`:
    /// in edition 2024, `impl Trait` also captures the `&self` lifetime, so the
    /// result would be treated as still borrowing `self` and could not be
    /// returned from the `uniform_list` closure.
    fn render_line(&self, index: usize) -> Stateful<Div> {
        let text = self
            .buffer
            .line(index)
            .unwrap_or_default()
            .replace('\t', TAB);
        let gutter_width = digits(self.buffer.line_count()) as f32 * 9. + 24.;

        div()
            .id(index)
            .flex()
            .h(px(LINE_HEIGHT))
            .child(
                div()
                    .w(px(gutter_width))
                    .flex_none()
                    .pr_3()
                    .flex()
                    .justify_end()
                    .bg(rgb(GUTTER_BG))
                    .text_color(rgb(GUTTER_FG))
                    .child((index + 1).to_string()),
            )
            .child(div().pl_3().whitespace_nowrap().child(text))
    }
}

impl Render for Editor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let line_count = self.buffer.line_count();

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BG))
            .text_color(rgb(TEXT_FG))
            .font_family(FONT)
            .text_size(px(FONT_SIZE))
            .line_height(px(LINE_HEIGHT))
            // Text area. `uniform_list` only renders the visible lines,
            // so it stays fast even for files with thousands of lines.
            .child(
                uniform_list(
                    "editor-lines",
                    line_count,
                    cx.processor(|this, range: std::ops::Range<usize>, _window, _cx| {
                        range.map(|ix| this.render_line(ix)).collect::<Vec<_>>()
                    }),
                )
                .flex_1(),
            )
            // Status bar.
            .child(
                div()
                    .flex()
                    .justify_between()
                    .px_3()
                    .py_1()
                    .bg(rgb(BAR_BG))
                    .text_color(rgb(BAR_FG))
                    .text_size(px(12.))
                    .child(self.buffer.display_name())
                    .child(format!("{line_count} lines")),
            )
    }
}

/// Number of digits in a number, used to size the line-number gutter.
fn digits(n: usize) -> usize {
    n.max(1).ilog10() as usize + 1
}

#[cfg(test)]
mod tests {
    use super::digits;

    #[test]
    fn counts_digits() {
        assert_eq!(digits(0), 1);
        assert_eq!(digits(9), 1);
        assert_eq!(digits(10), 2);
        assert_eq!(digits(1234), 4);
    }
}
