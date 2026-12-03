use std::path::PathBuf;

use gpui::{
    ClickEvent, Context, Div, Entity, Focusable, Stateful, Subscription, UniformListScrollHandle,
    Window, div, prelude::*, px, rgb, uniform_list,
};

use crate::editor::{Editor, EditorEvent};
use crate::file_tree::{FileTree, Row};
use crate::keymap::{ToggleSidebar, WORKSPACE_CONTEXT};

const SIDEBAR_WIDTH: f32 = 240.;
const ROW_HEIGHT: f32 = 22.;
const ROW_PADDING: f32 = 8.;
const INDENT: f32 = 14.;
const MARKER_WIDTH: f32 = 14.;

const SIDEBAR_BACKGROUND: u32 = 0x18191b;
const SIDEBAR_TEXT: u32 = 0xa9adb5;
const SIDEBAR_HOVER_BACKGROUND: u32 = 0x232428;
const SIDEBAR_CURRENT_BACKGROUND: u32 = 0x2c313c;
const SIDEBAR_CURRENT_TEXT: u32 = 0xe6e8ec;

pub struct Workspace {
    tree: FileTree,
    editor: Entity<Editor>,
    sidebar_visible: bool,
    scroll_handle: UniformListScrollHandle,
    _editor_events: Subscription,
}

impl Workspace {
    pub fn new(root: PathBuf, editor: Entity<Editor>, cx: &mut Context<Self>) -> Self {
        let editor_events = cx.subscribe(&editor, |workspace, _, event, cx| match event {
            EditorEvent::PathChanged => {
                workspace.tree.refresh();
                cx.notify();
            }
        });
        Self {
            tree: FileTree::new(root),
            editor,
            sidebar_visible: true,
            scroll_handle: UniformListScrollHandle::new(),
            _editor_events: editor_events,
        }
    }

    fn toggle_sidebar(&mut self, _: &ToggleSidebar, _: &mut Window, cx: &mut Context<Self>) {
        self.sidebar_visible = !self.sidebar_visible;
        cx.notify();
    }

    fn click_row(&mut self, row: &Row, window: &mut Window, cx: &mut Context<Self>) {
        if row.is_dir {
            self.tree.toggle(&row.path);
            cx.notify();
        } else {
            let path = row.path.clone();
            self.editor
                .update(cx, |editor, cx| editor.open_path(path, window, cx));
        }
        window.focus(&self.editor.focus_handle(cx));
    }

    fn render_row(
        &self,
        index: usize,
        row: Row,
        is_current: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let marker = match (row.is_dir, row.expanded) {
            (true, true) => "▾",
            (true, false) => "▸",
            (false, _) => "",
        };
        let name = row
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();

        div()
            .id(index)
            .flex()
            .items_center()
            .w_full()
            .h(px(ROW_HEIGHT))
            .pl(px(ROW_PADDING + INDENT * row.depth as f32))
            .whitespace_nowrap()
            .cursor_pointer()
            .hover(|style| style.bg(rgb(SIDEBAR_HOVER_BACKGROUND)))
            .when(is_current, |div| {
                div.bg(rgb(SIDEBAR_CURRENT_BACKGROUND))
                    .text_color(rgb(SIDEBAR_CURRENT_TEXT))
            })
            .child(div().w(px(MARKER_WIDTH)).flex_none().child(marker))
            .child(name)
            .on_click(cx.listener(move |workspace, _: &ClickEvent, window, cx| {
                workspace.click_row(&row, window, cx)
            }))
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.tree.rows();
        let current = self.editor.read(cx).path().map(PathBuf::from);
        let list = uniform_list(
            "file-tree",
            rows.len(),
            cx.processor(move |workspace, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|index| {
                        let row = rows[index].clone();
                        let is_current = current.as_ref() == Some(&row.path);
                        workspace.render_row(index, row, is_current, cx)
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(self.scroll_handle.clone())
        .size_full();

        div()
            .w(px(SIDEBAR_WIDTH))
            .flex_none()
            .h_full()
            .overflow_hidden()
            .bg(rgb(SIDEBAR_BACKGROUND))
            .text_color(rgb(SIDEBAR_TEXT))
            .text_size(px(13.))
            .child(list)
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .key_context(WORKSPACE_CONTEXT)
            .on_action(cx.listener(Self::toggle_sidebar))
            .size_full()
            .flex()
            .when(self.sidebar_visible, |workspace| {
                workspace.child(self.render_sidebar(cx))
            })
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .overflow_hidden()
                    .child(self.editor.clone()),
            )
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point};

    use super::*;
    use crate::buffer::Buffer;
    use crate::file_tree::tests::TempDir;
    use crate::keymap::key_bindings;

    fn open_workspace(
        root: PathBuf,
        cx: &mut TestAppContext,
    ) -> (Entity<Workspace>, &mut VisualTestContext) {
        cx.update(|cx| cx.bind_keys(key_bindings()));
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            let editor = cx.new(|cx| Editor::new(Buffer::empty(), cx));
            window.focus(&editor.focus_handle(cx));
            Workspace::new(root, editor, cx)
        });
        cx.run_until_parked();
        (workspace, cx)
    }

    fn click_row(index: usize, cx: &mut VisualTestContext) {
        let position = point(
            px(SIDEBAR_WIDTH / 2.),
            px(ROW_HEIGHT * index as f32 + ROW_HEIGHT / 2.),
        );
        cx.simulate_mouse_down(position, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(position, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
    }

    fn editor_path(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<PathBuf> {
        let editor = workspace.read_with(cx, |workspace, _| workspace.editor.clone());
        editor.read_with(cx, |editor, _| editor.path().map(PathBuf::from))
    }

    fn editor_text(cx: &mut VisualTestContext) -> Option<String> {
        cx.simulate_keystrokes("ctrl-a ctrl-c");
        cx.read_from_clipboard().and_then(|item| item.text())
    }

    fn row_paths(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<PathBuf> {
        workspace.read_with(cx, |workspace, _| {
            workspace
                .tree
                .rows()
                .into_iter()
                .map(|row| row.path)
                .collect()
        })
    }

    #[gpui::test]
    fn clicking_a_file_opens_it_and_clicking_a_directory_expands_it(cx: &mut TestAppContext) {
        let dir = TempDir::new("workspace-click", &["src/main.rs", "notes.txt"]);
        let (workspace, cx) = open_workspace(dir.0.clone(), cx);
        cx.update(|window, _| window.blur());

        click_row(1, cx);
        assert_eq!(editor_path(&workspace, cx), Some(dir.0.join("notes.txt")));
        assert_eq!(editor_text(cx).as_deref(), Some("notes.txt"));

        click_row(0, cx);
        assert_eq!(
            row_paths(&workspace, cx),
            [
                dir.0.join("src"),
                dir.0.join("src/main.rs"),
                dir.0.join("notes.txt")
            ]
        );

        click_row(1, cx);
        assert_eq!(editor_path(&workspace, cx), Some(dir.0.join("src/main.rs")));
        assert_eq!(editor_text(cx).as_deref(), Some("src/main.rs"));
    }

    #[gpui::test]
    fn ctrl_b_toggles_the_sidebar(cx: &mut TestAppContext) {
        let dir = TempDir::new("workspace-toggle", &["notes.txt"]);
        let (workspace, cx) = open_workspace(dir.0.clone(), cx);

        cx.simulate_keystrokes("ctrl-b");
        click_row(0, cx);
        assert_eq!(editor_path(&workspace, cx), None);

        cx.simulate_keystrokes("ctrl-b");
        click_row(0, cx);
        assert_eq!(editor_path(&workspace, cx), Some(dir.0.join("notes.txt")));
    }

    #[gpui::test]
    fn opening_a_file_refreshes_the_tree(cx: &mut TestAppContext) {
        let dir = TempDir::new("workspace-refresh", &["a.txt"]);
        let (workspace, cx) = open_workspace(dir.0.clone(), cx);

        std::fs::write(dir.0.join("b.txt"), "").unwrap();
        click_row(0, cx);
        assert_eq!(
            row_paths(&workspace, cx),
            [dir.0.join("a.txt"), dir.0.join("b.txt")]
        );
    }
}
