mod buffer;
mod cursor;
mod editor;
mod keymap;

use gpui::{
    App, Application, Bounds, Focusable, TitlebarOptions, WindowBounds, WindowOptions, prelude::*,
    px, size,
};

use buffer::Buffer;
use editor::Editor;
use keymap::Quit;

fn main() {
    let buffer = match std::env::args().nth(1) {
        Some(path) => Buffer::open(&path).unwrap_or_else(|err| {
            eprintln!("alphacode: failed to open {path}: {err}");
            std::process::exit(1);
        }),
        None => Buffer::empty(),
    };

    Application::new().run(move |cx: &mut App| {
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.bind_keys(keymap::key_bindings());

        let title = format!("{} — alphacode", buffer.display_name());
        let bounds = Bounds::centered(None, size(px(1000.), px(700.)), cx);
        let window_options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some(title.into()),
                ..Default::default()
            }),
            app_id: Some("alphacode".into()),
            ..Default::default()
        };

        cx.open_window(window_options, |window, cx| {
            let editor = cx.new(|cx| Editor::new(buffer, cx));
            window.focus(&editor.focus_handle(cx));
            editor
        })
        .expect("failed to open window");

        cx.activate(true);
    });
}
