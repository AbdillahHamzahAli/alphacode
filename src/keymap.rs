use gpui::{KeyBinding, actions};

pub const EDITOR_CONTEXT: &str = "Editor";

actions!(
    editor,
    [
        MoveLeft,
        MoveRight,
        MoveUp,
        MoveDown,
        MoveToLineStart,
        MoveToLineEnd,
        MoveToBufferStart,
        MoveToBufferEnd,
        PageUp,
        PageDown,
        Backspace,
        Delete,
        Newline,
        Tab,
        Undo,
        Redo,
    ]
);

actions!(alphacode, [Quit]);

pub fn key_bindings() -> Vec<KeyBinding> {
    let editor = Some(EDITOR_CONTEXT);
    vec![
        KeyBinding::new("ctrl-q", Quit, None),
        KeyBinding::new("left", MoveLeft, editor),
        KeyBinding::new("right", MoveRight, editor),
        KeyBinding::new("up", MoveUp, editor),
        KeyBinding::new("down", MoveDown, editor),
        KeyBinding::new("home", MoveToLineStart, editor),
        KeyBinding::new("end", MoveToLineEnd, editor),
        KeyBinding::new("ctrl-home", MoveToBufferStart, editor),
        KeyBinding::new("ctrl-end", MoveToBufferEnd, editor),
        KeyBinding::new("pageup", PageUp, editor),
        KeyBinding::new("pagedown", PageDown, editor),
        KeyBinding::new("backspace", Backspace, editor),
        KeyBinding::new("delete", Delete, editor),
        KeyBinding::new("enter", Newline, editor),
        KeyBinding::new("tab", Tab, editor),
        KeyBinding::new("ctrl-z", Undo, editor),
        KeyBinding::new("ctrl-shift-z", Redo, editor),
        KeyBinding::new("ctrl-y", Redo, editor),
    ]
}
