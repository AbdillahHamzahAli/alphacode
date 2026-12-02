mod buffer;
mod editor;

use gpui::{
    App, Application, Bounds, KeyBinding, TitlebarOptions, WindowBounds, WindowOptions, actions,
    prelude::*, px, size,
};

use buffer::Buffer;
use editor::Editor;

actions!(alphacode, [Quit]);

fn main() {
    // Usage: `alphacode [path/to/file]`
    let buffer = match std::env::args().nth(1) {
        Some(path) => match Buffer::open(&path) {
            Ok(buffer) => buffer,
            Err(err) => {
                eprintln!("alphacode: failed to open {path}: {err}");
                std::process::exit(1);
            }
        },
        None => Buffer::empty(),
    };

    Application::new().run(move |cx: &mut App| {
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.bind_keys([KeyBinding::new("ctrl-q", Quit, None)]);

        let editor = Editor::new(buffer);
        let bounds = Bounds::centered(None, size(px(1000.), px(700.)), cx);

        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some(editor.title().into()),
                    ..Default::default()
                }),
                app_id: Some("alphacode".into()),
                ..Default::default()
            },
            |_window, cx| cx.new(|_| editor),
        )
        .expect("failed to open window");

        cx.activate(true);
    });
}
