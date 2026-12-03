use gpui::{KeyBinding, actions};

pub const EDITOR_CONTEXT: &str = "Editor";
pub const WORKSPACE_CONTEXT: &str = "Workspace";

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
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        SelectToLineStart,
        SelectToLineEnd,
        SelectToBufferStart,
        SelectToBufferEnd,
        SelectPageUp,
        SelectPageDown,
        SelectAll,
        Backspace,
        Delete,
        Newline,
        Tab,
        Copy,
        Cut,
        Paste,
        Undo,
        Redo,
        Save,
        SaveAs,
        Open,
    ]
);

actions!(workspace, [ToggleSidebar]);

actions!(alphacode, [Quit]);

pub fn key_bindings() -> Vec<KeyBinding> {
    let editor = Some(EDITOR_CONTEXT);
    vec![
        KeyBinding::new("ctrl-q", Quit, None),
        KeyBinding::new("ctrl-b", ToggleSidebar, Some(WORKSPACE_CONTEXT)),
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
        KeyBinding::new("shift-left", SelectLeft, editor),
        KeyBinding::new("shift-right", SelectRight, editor),
        KeyBinding::new("shift-up", SelectUp, editor),
        KeyBinding::new("shift-down", SelectDown, editor),
        KeyBinding::new("shift-home", SelectToLineStart, editor),
        KeyBinding::new("shift-end", SelectToLineEnd, editor),
        KeyBinding::new("ctrl-shift-home", SelectToBufferStart, editor),
        KeyBinding::new("ctrl-shift-end", SelectToBufferEnd, editor),
        KeyBinding::new("shift-pageup", SelectPageUp, editor),
        KeyBinding::new("shift-pagedown", SelectPageDown, editor),
        KeyBinding::new("ctrl-a", SelectAll, editor),
        KeyBinding::new("backspace", Backspace, editor),
        KeyBinding::new("delete", Delete, editor),
        KeyBinding::new("enter", Newline, editor),
        KeyBinding::new("tab", Tab, editor),
        KeyBinding::new("ctrl-c", Copy, editor),
        KeyBinding::new("ctrl-x", Cut, editor),
        KeyBinding::new("ctrl-v", Paste, editor),
        KeyBinding::new("ctrl-z", Undo, editor),
        KeyBinding::new("ctrl-shift-z", Redo, editor),
        KeyBinding::new("ctrl-y", Redo, editor),
        KeyBinding::new("ctrl-s", Save, editor),
        KeyBinding::new("ctrl-shift-s", SaveAs, editor),
        KeyBinding::new("ctrl-o", Open, editor),
    ]
}
