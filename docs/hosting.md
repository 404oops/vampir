# Hosting the toolkit

This page covers the responsibilities of the view that renders Vampir controls. Most controls are simple functions. The host provides one `ControlState`, puts the toolkit's handlers on its root, and asks for frames while something animates.

For application composition, start with [App recipes](app-recipes.md): choose the controls, columns, window limits and scroll structure before wiring the host. The gallery demonstrates the mechanics; its theme pickers and Last action footer serve the demonstration.

## Start the application

Launch through `vampir::run`, not `Application::run`:

```rust
fn main() {
    vampir::run(gpui_ce_platform::application(), |cx| {
        vampir::bind_keys(cx);
        // the app's own bindings, actions and menus, then cx.open_window(..)
    });
}
```

gpui-ce 0.3.0 as published calls the launch closure on macOS while holding the platform's lock, and `open_window` and `set_menus` take the same lock, so an app launched with `Application::run` hangs with no window. `vampir::run` runs the closure on the next turn of the main thread, after the lock is released; elsewhere it is a plain `run`. With it, an app needs only the registry crates; the `[patch.crates-io]` section in this repository's manifest is only for the optional `command-bar-window` feature, below.

## Set up a host

Three things, once:

```rust
use gpui::{Context, Point, Window, div, prelude::*};
use vampir::{ControlHost, ControlState};

struct Editor {
    controls: ControlState,
    // ... the rest of the app
}

impl ControlHost for Editor {
    fn control_state(&self) -> &ControlState { &self.controls }
    fn control_state_mut(&mut self) -> &mut ControlState { &mut self.controls }

    // Only if you use sliders, splits or the colour pad.
    fn track_dragged(&mut self, id: vampir::ComboId, at: Point<f32>, cx: &mut Context<Self>) {
        match id {
            "zoom" => self.set_zoom(at.x, cx),
            "sidebar-split" => self.sidebar_fraction = at.x,
            _ => {}
        }
    }

    // Only if you use the tab bar.
    fn tabs_reordered(&mut self, bar: vampir::ComboId, from: usize, to: usize, cx: &mut Context<Self>) {
        match bar {
            "documents" => vampir::reorder(&mut self.documents, &mut self.current, from, to),
            _ => return,
        }
        cx.notify();
    }
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.controls.palette();
        let body = self.body(palette, window, cx);
        let root = vampir::root(div().id("root"), self, cx)
            .size_full()
            .font(vampir::ui_font_face())
            .bg(vampir::ground(palette.backdrop))
            .child(body);
        if self.controls.animating() {
            window.request_animation_frame();
        }
        root
    }
}
```

Only the first two methods of `ControlHost` are required. `track_dragged` and `tabs_reordered` have empty defaults, and you add them when you add the widget that needs them. `vampir::reorder` moves the item and keeps the selection on the item it was on.

Call `self.controls.focus_root(window, cx)` once in the host's constructor too: with nothing focused a keystroke has no route, so the first Tab only starts walking once the root has the keyboard.

`vampir::root` is `handle_keys` and `handle_mouse` together. It puts the toolkit's key handlers on the root (see [Keyboard and focus](keyboard.md#what-the-host-has-to-do)), the mouse handlers its drags need, and the root focus handle the keyboard falls back to when whatever had it has gone. Put `vampir::handle_mouse` on every `.occlude()`d surface of your own as well: an occluding panel swallows the move stream a drag underneath it depends on.

## Drags

A slider handle, a split divider, a tab or a scrollbar thumb is let go of long after the pointer has left it, so the toolkit tracks the gesture from the root, and `handle_mouse` is all that takes. It also handles the release that never comes: a pointer released outside the window sends nothing, and a move with no button held is taken as that release.

A host that tracks drags of its own at the root has two things to do. Call `vampir::mouse_moved(self, event, cx)` from its own mouse-move handler and `vampir::end_drags(self, cx)` from its mouse-up, instead of using `handle_mouse`. And override `forwarded_mouse_move` and `forwarded_mouse_up` on `ControlHost` to route into the same place: a surface that blocks the mouse, such as a scrollbar track, forwards its moves and releases through those, and the defaults only know about the toolkit's drags.

## Request frames for animations

Ask `ControlState::animating()` **after** building the entire root, including its header, scroll area, footer and overlays. A switch, disclosure or menu notices its own state change while it renders — that is what lets a change made by a menu item or a shortcut slide exactly as a click does — so a check made before the controls run cannot see the slide one of them is about to start, and the frame that starts it never asks for the frame that would continue it.

Fades and slides are `Instant`-driven, so they finish on their own and stop asking for frames. The theme crossing over, a dialog arriving or leaving, a menu or a palette revealing are all counted. Fold `ControlState::animating()` into whatever decides:

```rust
if self.controls.animating() || self.my_own_transitions_running() {
    window.request_animation_frame();
}
```

`spinner` requests its own frames while it intersects the visible area, so the host needs no special frame loop for it. Scrolling it outside a clipped container stops those requests, and bringing it back starts them again. It stays still when GPUI's reduced-motion preference is enabled. Do not request frames just because a page contains a spinner: that keeps rebuilding the page even while its spinner is out of sight.

Do not drive hover from an `Instant`. Scrolling a list re-fires hover on every row and will pin the display link at 60Hz. Use GPUI's `.hover()`.

`animating()` is also the end of a frame's bookkeeping: it counts the frame, and retires the records of anything that has not rendered for two of them — what each control showed, where each value was on its way to, where each track and tab painted. That is what lets a row that leaves a list and comes back count as new, it is what keeps `ControlState` the size of the screen rather than of the session, and it is why it wants to be called exactly once per render, after everything else.

## Animating your own state

The same machinery the controls use is there for the host:

- **A two-state look:** `self.controls.blend((id, "on"), on, SWITCH_SLIDE)` is 0 to 1, eased, from wherever it was when `on` last changed.
- **A value going somewhere:** `self.controls.tween("key", target, MOVE)` glides from its current value to the target and is at the target the first time it is asked. `table_row` uses it to slide a row to its sorted place rather than redealing the table; `tween_angle` does the same for degrees, the short way round.
- **Content arriving:** `vampir::arriving("page", page as u64, &self.controls, body)` fades the body in and settles it up into place each time the key changes. The gallery wraps each page in one.
- **Text changing:** `vampir::fading_text("status", text, &self.controls)` fades new words in over the old ones, because words cannot be interpolated. The gallery's footer is one.
- **A scheme crossing over** is the theme's job; see below.

Key everything by what it *is* rather than where it is — a row by its id, not its index — or a row shifting down one place inherits the animation of whatever was there before. Build the key as a tuple, `(id, "shown", &row.id)`, not with `format!`: see [Ids](#ids).

## Ids

`ComboId` is `&'static str`. It is both the element id and the widget's identity in `ControlState`, so **two widgets of the same kind in one view must not share one**. There is no enum to keep in step, which is the point.

The same string is what comes back to `track_dragged` and `tabs_reordered`, so the `match` in those methods is the whole dispatch table for your drags.

Everything a control remembers between frames — `blend`, `tween`, `present`, its focus handle, where it painted — is filed under a `Tag`, which is the hash of whatever it was built from: a `&str`, a `SharedString`, an `ElementId`, or a tuple of them. Name a moving part with a tuple, `(id, "pill-x")` or `(id, "shown", &row.id)`, and building the key costs nothing; a `format!` string costs two allocations per part per frame and buys nothing over it, since text hashes as text whichever type carries it. One tag can hold one record of each kind at once, so a list may be `present`, have a keyboard row and have painted somewhere all under its own id.

## Themes

Every `ControlState` carries a `Theme`: a hue, a saturation, and a `Scheme` that is `System`, `Light` or `Dark`. `self.controls.palette()` is the palette to hand every control this frame, and it follows the theme rather than jumping to it. A scheme change crosses over through `Palette::mix` over `SCHEME_FADE`; hue glides the short way round and saturation changes smoothly. A theme slider under the hand follows the pointer directly. Every control is a function of the palette it is handed, so one transition at the root carries the whole interface.

Choose the app's hue and saturation in code as part of its design, based on its purpose and existing visual identity. A quiet editing tool might use a restrained saturation; an expressive creative tool might use more. These are defaults for the developer or coding agent to choose, without requiring the end user to configure a theme. Add theme controls only when customization serves the product. The gallery's App theme controls on the Colour page demonstrate the APIs for evaluation.

Saturation is a theme intensity from `0.0` to `MAX_SATURATION` (`3.0`): zero makes every palette role grey, `DEFAULT_SATURATION` (`1.0`) preserves the toolkit's original colour strength, and three is the vividness limit. Above one, strong fills and text gain chroma gently while backgrounds gain more; light panels pick up a tint rather than staying white. Zero remains neutral and one preserves the original palette. Values outside the range are clamped; NaN uses the default. `Palette::from_hue(hue, dark)` retains saturation one; `Palette::from_hue_and_saturation(hue, saturation, dark)` sets it explicitly, and `Palette::neutral(dark)` is greyscale.

Follow the desktop's scheme with `self.controls.observe_appearance(window, cx)` in the view's constructor. `Scheme::System` means the desktop's choice; `Light` and `Dark` are explicit overrides if the product needs them. Configure the app's colours before the first render:

```rust
self.controls.theme.hue = 210.0;
self.controls.theme.saturation = 0.55;
self.controls.observe_appearance(window, cx);
```

If the app offers theme customization, `scheme_picker`, `hue_picker` and `saturation_picker` bind directly to `ControlState::theme`; the toolkit handles their drags. The generic `saturation_slider` takes a saturation in `0.0..=3.0` and reports a normalized `0.0..=1.0` track position through `ControlHost::track_dragged`, like other sliders. Convert that position with `Theme::saturation_from_track(at.x)` before storing it.

The window's own ground is `palette.backdrop`, lit with `vampir::ground(palette.backdrop)` on the root; `scroll_area` fades scrolling content into it at the right height. `.font(vampir::ui_font_face())` on the root sets text in the system's interface face, with the platform's symbol faces behind it: GPUI-CE's text system falls back only to a few text faces, and draws a stand-in for a symbol none of them has, such as ▣ or ✕ in a menu icon. `ui_font()` is the face's name alone.

A host with a richer theme of its own can build `Palette` directly. It is a plain public struct of `Copy` colour roles: use `Palette::from_hue_and_saturation` or fill it field by field, then pass it, **by value**, into every control. See [Design](design.md#colour) for what the roles mean and when adding one is justified.

Text inputs hold their own colours, because they are GPUI entities rather than functions. Style them with `InputStyle::from_palette(palette, size)`, and the field that holds one — `text_field`, `text_area`, `search_field`, `spinbox` — keeps it in step with whatever palette it is handed, so a theme crossing over carries the text with it. A style written out by hand is left alone. A highlighter that wants the accent uses `Span::accent()`, which reads the colour when the text paints rather than when the closure was written.

## Overlays

Which pop-up is open lives in `ControlState`, and so do the two overlays a host opens itself:

- `self.controls.open_dialog("confirm")` opens the `dialog` with that id. It takes the keyboard, and its buttons, Enter, Escape and the scrim hand the keyboard back and close it before the host's callback runs.
- `self.controls.toggle_palette("commands", &self.query, window, cx)` is what the shortcut for the `command_palette` does; `open_palette` and `close_palette` are the two halves. The palette puts the keyboard in the query, and gives it back where it was when it closes.

### Over a native view

A native view embedded in the host window — a web view, a video player — is composited over everything GPUI draws there, so the in-window palette is hidden wherever the view is. `vampir::open_command_bar(self, "commands", commands, palette, CommandBarOptions::default(), window, cx, on_done)` shows the same palette panel in a small window of its own, owned by the host's: above it and no other application's, following it, the native view visible and live underneath. Opening an open bar brings it back with the keyboard rather than making a second; Escape, a choice, a click elsewhere and a switch to another application close it; `on_done` hears how, once, after the window has gone. `CommandBarOptions { dim: true }` darkens the host window, native view included, while it is open. The host window stays the active one while the bar has the keyboard, and gets it back when the bar closes from inside itself. It is behind the `command-bar-window` feature because it needs the `AnchoredPopup` support of the GPUI-CE vendored in this repository — see [`vendor/LOCAL_PATCHES.md`](../vendor/LOCAL_PATCHES.md) — which a host enables by patching GPUI-CE as this repository's manifest does. On a backend without that support it returns an error rather than opening a palette the view would cover.

A host that removes whatever has focus — switching pages, say — calls `self.controls.focus_root(window, cx)` first. GPUI dispatches nothing from a handle that is no longer in the tree, not even the root's own shortcuts, so a shortcut that "stopped working" is almost always focus left on something that has gone.

## Key bindings and menus

The keys that are the same in every application are the toolkit's. `vampir::bind_keys(cx)`, once at start-up, binds Tab, Shift-Tab and Escape to the toolkit's `FocusNext`, `FocusPrevious` and `Dismiss` actions, and the text-editing keymap (`Backspace`, `SelectAll`, `Copy`, …) in the `"TextInput"` context, in the dialect the platform expects. `vampir::root` puts the handlers on the root; see [Keyboard and focus](keyboard.md#what-the-host-has-to-do). `standard_bindings()` is the list on its own, for a host that wants to leave some out — [The default keymap, and taking it over](keyboard.md#the-default-keymap-and-taking-it-over) covers the four ways to override it.

Which key opens your command palette is your application's business, not a widget's, so everything else the toolkit leaves to you: it ships the actions and binds none of them. `shortcut_recorder` hands back a `Chord` with a `keystroke` ready for `KeyBinding`. Bind your own after `bind_keys`; a later binding for the same key wins.

Write bindings with `secondary` for the platform's primary modifier — it is ⌘ on macOS and Ctrl everywhere else, so `"secondary-k"` is one binding that is right on all three. Label shortcuts with `vampir::display("secondary-k")`, which renders `⌘K` or `Ctrl+K` as the platform writes it; a `⌘` shown on a Windows machine is a symbol with no key behind it.

On macOS the menu bar is not optional. `vampir::edit_menu()` is the Edit menu, wired to the text input's actions with the OS actions macOS needs to route them to the focused text; the rest of the bar is yours. See [Shipping a macOS app](macos-apps.md).

## Text inputs and forms

Create and retain each `Entity<TextInput>` in the host constructor. `TextInput::new` takes a placeholder, not initial content; use `set_text` to load a value without emitting a change. Give it `InputStyle::from_palette` and render through `text_field`, `text_area` or `search_field`, which supply the field surface, focus handling and palette updates. Bind `vampir::bind_keys(cx)` once and use `vampir::root` on the host root for editing and Tab/Shift-Tab navigation.

`on_change` and `on_submit` run after the input update completes, with a snapshot of the triggering text, so a callback may update a weak host entity and the host operation may read its retained inputs. Route Enter and the submit button through that same operation. Avoid strong host captures, which form a reference cycle when the host owns the input. Preserve entered values on validation or operation failure. Dialog Tab navigation includes body fields and dropdowns as well as enabled footer buttons. When switching tabs or pages removes the focused element, call `controls.focus_root(window, cx)` before removal.

The gallery exercises a submit callback that reads its own input through the host ([submission](input-submit.png)), and a dialog with a text field and a working dropdown above the panel in [dark](dialog-dropdown-dark.png) and [light](dialog-dropdown-light.png) schemes. Tab and Shift-Tab visit the field, dropdown and footer buttons without leaving the modal.

For passwords, create a normal single-line `TextInput` and render `password_field(&input, palette, window, cx)`. It arms masking on the first render and shapes one bullet per grapheme, mapping displayed byte positions back to source positions for editing, selection, caret placement, scrolling and IME geometry. A transparent highlighter plus a separate bullet overlay uses two different sets of glyph advances, so its caret drifts from the visible text. The eye button inside the well reveals or re-masks the text: it is a tab stop, Space or Enter toggles it like a click, and it hands the keyboard back to the field. Masking is not forced on later renders, so the toggle persists; a host wanting its own reveal UI calls `set_password(false, cx)` and renders `text_field`, and `set_password(true, cx)` masks again. Read the original value with `text()` or `shared_text()`; callbacks receive the original text. Password mode ignores highlighters and disables copy/cut while masked while allowing paste. The original value and undo history remain in the input, as with other text fields. The caret snaps to whole device pixels so its width does not change with the text length, blinks at rest and stays solid while typing, moving or with reduced motion enabled.

The gallery's password example is shown after Unicode paste and submission in [dark](password-field-dark.png) and [light](password-field-light.png) schemes; the caret sits immediately after the last bullet.

Every `TextInput` includes a right-click edit menu, including fields inside search lists, numeric controls and dialogs. Hosts need no menu wiring. The field preserves a context-clicked selection, returns focus after menu activation or dismissal, and routes Undo, Redo, Cut, Copy, Paste, Delete and Select All through its normal editing operations. Menu actions follow selection, undo/redo history, clipboard text and password restrictions. A disabled field opens no menu and leaves the press to the host. Keyboard shortcuts work while the menu is open; Escape closes it and Tab/Shift-Tab return to normal host navigation. macOS also accepts Control-click, and Windows/Linux bind Shift-F10 and the Menu key. macOS and Windows expose their native character picker through Emoji & Symbols. These are plain text editors: Paste inserts clipboard text without rich formatting.

The gallery shows the working field menu in [dark](field-menu-dark.png) and [light](field-menu-light.png) schemes, and [above a modal dialog](field-menu-dialog.png). Its Copy/Cut/Paste and Undo/Redo operations change the real input and clipboard; Escape closes only the menu and leaves the dialog open.
