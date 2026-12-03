mod buffer;
mod cursor;
mod editor;
mod file_tree;
mod keymap;
mod syntax;
mod workspace;

use std::path::{Path, PathBuf};

use gpui::{
    App, Application, Bounds, Focusable, WindowBounds, WindowOptions, prelude::*, px, size,
};

use buffer::Buffer;
use editor::Editor;
use keymap::Quit;
use workspace::Workspace;

fn main() {
    let current_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let (root, buffer) = match std::env::args().nth(1) {
        Some(path) if Path::new(&path).is_dir() => (absolute(&path), Buffer::empty()),
        Some(path) => {
            let buffer = Buffer::open(absolute(&path)).unwrap_or_else(|err| {
                eprintln!("alphacode: failed to open {path}: {err}");
                std::process::exit(1);
            });
            (current_dir, buffer)
        }
        None => (current_dir, Buffer::empty()),
    };

    Application::new().run(move |cx: &mut App| {
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.bind_keys(keymap::key_bindings());

        let bounds = Bounds::centered(None, size(px(1000.), px(700.)), cx);
        let window_options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            app_id: Some("alphacode".into()),
            ..Default::default()
        };

        cx.open_window(window_options, |window, cx| {
            let editor = cx.new(|cx| Editor::new(buffer, cx));
            window.focus(&editor.focus_handle(cx));
            cx.new(|cx| Workspace::new(root, editor, cx))
        })
        .expect("failed to open window");

        cx.activate(true);
    });
}

fn absolute(path: &str) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| PathBuf::from(path))
}
