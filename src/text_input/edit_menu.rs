use super::*;
use crate::keyboard::{FocusNext, FocusPrevious};
use crate::menu::{MenuItem, context_menu};
use crate::state::{ControlHost, ControlState};

const MENU: &str = "text-input-edit-menu";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Command {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Delete,
    SelectAll,
    Characters,
}

#[derive(Clone, Copy)]
struct Availability {
    password: bool,
    selection: bool,
    content: bool,
    undo: bool,
    redo: bool,
    clipboard: bool,
}

impl Availability {
    fn enabled(self, command: Command) -> bool {
        match command {
            Command::Undo => self.undo,
            Command::Redo => self.redo,
            Command::Cut | Command::Copy => !self.password && self.selection,
            Command::Paste => self.clipboard,
            Command::Delete => self.selection,
            Command::SelectAll => self.content,
            Command::Characters => true,
        }
    }

    fn items(self) -> Vec<MenuItem<Command>> {
        use Command::*;
        let redo = if cfg!(target_os = "windows") {
            "secondary-y"
        } else {
            "secondary-shift-z"
        };
        let row = |command, label, shortcut| {
            let mut row = MenuItem::action(command, label).enabled(self.enabled(command));
            if let Some(shortcut) = shortcut {
                row = row.shortcut(crate::display(shortcut));
            }
            row
        };
        let mut items = vec![
            row(Undo, "Undo", Some("secondary-z")),
            row(Redo, "Redo", Some(redo)),
            MenuItem::separator(),
            row(Cut, "Cut", Some("secondary-x")),
            row(Copy, "Copy", Some("secondary-c")),
            row(Paste, "Paste", Some("secondary-v")),
            row(Delete, "Delete", None),
            MenuItem::separator(),
            row(SelectAll, "Select All", Some("secondary-a")),
        ];
        if cfg!(any(target_os = "macos", target_os = "windows")) {
            items.push(MenuItem::separator());
            items.push(row(
                Characters,
                "Emoji & Symbols",
                if cfg!(target_os = "macos") {
                    Some("ctrl-cmd-space")
                } else {
                    None
                },
            ));
        }
        items
    }
}

fn context_selection(selection: Range<usize>, index: usize) -> Range<usize> {
    if !selection.is_empty() && selection.start <= index && index <= selection.end {
        selection
    } else {
        index..index
    }
}

fn clipboard_has_text(cx: &App) -> bool {
    cx.read_from_clipboard()
        .and_then(|item| item.text())
        .is_some_and(|text| !text.is_empty())
}

impl TextInput {
    fn edit_availability(&self, clipboard: bool) -> Availability {
        Availability {
            password: self.password,
            selection: !self.selected_range.is_empty(),
            content: !self.content.is_empty(),
            undo: !self.undo_stack.is_empty(),
            redo: !self.redo_stack.is_empty(),
            clipboard,
        }
    }

    fn run_edit_command(
        &mut self,
        command: Command,
        clipboard: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.disabled || !self.edit_availability(clipboard).enabled(command) {
            return;
        }
        match command {
            Command::Undo => self.undo(&Undo, window, cx),
            Command::Redo => self.redo(&Redo, window, cx),
            Command::Cut => self.cut(&Cut, window, cx),
            Command::Copy => self.copy(&Copy, window, cx),
            Command::Paste => self.paste(&Paste, window, cx),
            Command::Delete => self.replace_text_in_range(None, "", window, cx),
            Command::SelectAll => self.select_all(&SelectAll, window, cx),
            Command::Characters => self.show_character_palette(&ShowCharacterPalette, window, cx),
        }
    }

    pub(super) fn open_edit_menu(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_edit_menu_at(position, true, window, cx);
    }

    pub(super) fn open_edit_menu_at(
        &mut self,
        position: Point<Pixels>,
        move_selection: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A disabled field has no menu, as on the platform, and leaves the
        // press to whatever is under it: the host may have a menu of its own.
        if self.disabled {
            return;
        }
        self.is_selecting = false;
        if move_selection {
            let index = self.index_for_mouse_position(position);
            // A context click inside the selection operates on that selection.
            // Elsewhere it places a caret, without starting a left-button drag.
            self.selected_range = context_selection(self.selected_range.clone(), index);
            if self.selected_range.is_empty() {
                self.selection_reversed = false;
            }
        }
        window.focus(&self.focus_handle, cx);
        window.prevent_default();
        cx.stop_propagation();
        let input = cx.weak_entity();
        let palette = self.menu_palette;
        let clipboard = clipboard_has_text(cx);
        // Nothing the rows depend on changes while the menu is open: a
        // command, chosen or typed, closes it.
        let items: Rc<[MenuItem<Command>]> = self.edit_availability(clipboard).items().into();
        self.edit_menu = Some(cx.new(|cx| {
            let mut controls = ControlState::new();
            controls.slow_motion_from_env();
            controls.open_menu(MENU, position, "");
            let focus = controls.menu_focus(cx);
            let focus_out = cx.on_focus_out(&focus, window, |menu: &mut InputMenu, _, _, cx| {
                menu.controls.close_menu();
                cx.notify();
            });
            InputMenu {
                controls,
                input,
                palette,
                items,
                _focus_out: focus_out,
            }
        }));
        cx.notify();
    }
}

// A separate entity puts the menu outside the editor's TextInput key
// context. Otherwise bound Up/Down/Enter editing actions eat menu navigation.
// It has only a weak reference back, and is released with its owning input.
pub(super) struct InputMenu {
    controls: ControlState,
    input: gpui::WeakEntity<TextInput>,
    pub(super) palette: Palette,
    items: Rc<[MenuItem<Command>]>,
    _focus_out: gpui::Subscription,
}

impl ControlHost for InputMenu {
    fn control_state(&self) -> &ControlState {
        &self.controls
    }
    fn control_state_mut(&mut self) -> &mut ControlState {
        &mut self.controls
    }
}

impl InputMenu {
    pub(super) fn menu_closed(&self) -> bool {
        self.controls.menu.is_none()
    }

    fn execute(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.input.upgrade() else {
            return;
        };
        let clipboard = clipboard_has_text(cx);
        if !input.read(cx).edit_availability(clipboard).enabled(command) {
            return;
        }
        self.controls.restore_menu_focus(window, cx);
        input.update(cx, |input, cx| {
            input.run_edit_command(command, clipboard, window, cx)
        });
        self.controls.close_menu();
        cx.notify();
    }

    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.controls.close_menu();
        self.controls.restore_menu_focus(window, cx);
        cx.notify();
        // The host's root carries on with normal (or modal) tab navigation.
        cx.propagate();
    }
}

impl Render for InputMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let items = self.items.clone();
        let menu = context_menu(
            MENU,
            &items,
            self.palette,
            self,
            cx,
            |menu, command, window, cx| {
                let clipboard = clipboard_has_text(cx);
                let _ = menu.input.update(cx, |input, cx| {
                    input.run_edit_command(command, clipboard, window, cx)
                });
            },
        )
        .map(IntoElement::into_any_element);
        let root = div()
            .key_context("TextInputEditMenu")
            .on_action(
                cx.listener(|this, _: &Undo, window, cx| this.execute(Command::Undo, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &Redo, window, cx| this.execute(Command::Redo, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &Copy, window, cx| this.execute(Command::Copy, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &Cut, window, cx| this.execute(Command::Cut, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &Paste, window, cx| this.execute(Command::Paste, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &Delete, window, cx| {
                    this.execute(Command::Delete, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &SelectAll, window, cx| {
                this.execute(Command::SelectAll, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ShowCharacterPalette, window, cx| {
                this.execute(Command::Characters, window, cx)
            }))
            .on_action(cx.listener(|this, _: &FocusNext, window, cx| this.leave(window, cx)))
            .on_action(cx.listener(|this, _: &FocusPrevious, window, cx| this.leave(window, cx)))
            .children(menu);
        if self.controls.animating()
            || self.controls.menu_opened_at().is_some_and(|opened| {
                opened.elapsed() < self.controls.scaled(crate::state::COMBO_REVEAL)
            })
        {
            window.request_animation_frame();
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full() -> Availability {
        Availability {
            password: false,
            selection: true,
            content: true,
            undo: true,
            redo: true,
            clipboard: true,
        }
    }

    #[test]
    fn context_click_keeps_selection_including_its_trailing_boundary() {
        for index in 2..=8 {
            assert_eq!(context_selection(2..8, index), 2..8);
        }
        assert_eq!(context_selection(2..8, 1), 1..1);
        assert_eq!(context_selection(2..8, 9), 9..9);
        assert_eq!(context_selection(3..3, 5), 5..5);
    }

    #[test]
    fn edit_actions_follow_selection_clipboard_and_history() {
        use Command::*;
        let empty = Availability {
            selection: false,
            content: false,
            undo: false,
            redo: false,
            clipboard: false,
            ..full()
        };
        for command in [Undo, Redo, Cut, Copy, Paste, Delete, SelectAll] {
            assert!(!empty.enabled(command), "{command:?}");
        }
        for command in [Undo, Redo, Cut, Copy, Paste, Delete, SelectAll, Characters] {
            assert!(full().enabled(command), "{command:?}");
        }
    }

    #[test]
    fn passwords_cannot_copy_or_cut_but_can_edit_and_select() {
        let password = Availability {
            password: true,
            ..full()
        };
        assert!(!password.enabled(Command::Copy));
        assert!(!password.enabled(Command::Cut));
        for command in [
            Command::Paste,
            Command::Delete,
            Command::SelectAll,
            Command::Undo,
        ] {
            assert!(password.enabled(command));
        }
    }
}
