# Vampir repository guide

Vampir is a widget toolkit for [GPUI](https://www.gpui.rs). It is a plain library crate with no application inside it: `gpui` and `unicode-segmentation` are the only dependencies, and it builds anywhere GPUI does. `gpui` is the crates.io [gpui-ce](https://github.com/gpui-ce/gpui-ce) release (the community edition of GPUI, Apache-2.0, notice in `THIRD_PARTY.md`) renamed in `Cargo.toml`; do not change it back to a git dependency, that is what makes the crate publishable.

This is a short working guide for contributors and coding tools. The detailed documentation is in [`docs/`](docs/); use the relevant page when you need more context.

| | |
|---|---|
| [`docs/rust-practices.md`](docs/rust-practices.md) | Rust ownership, efficient rendering, bounded memory, background work and performance measurement. |
| [`docs/app-recipes.md`](docs/app-recipes.md) | App layout standard: control choices, columns, window limits, scrolling and persistent chrome. |
| [`docs/hosting.md`](docs/hosting.md) | Wiring the toolkit into a view: the `ControlHost` impl, pumping drags, asking for frames, ids, themes. |
| [`docs/widgets.md`](docs/widgets.md) | Every widget in the crate and what each is for. |
| [`docs/keyboard.md`](docs/keyboard.md) | Keyboard and focus: what the controls handle themselves, what the host binds, where the ring goes. |
| [`docs/design.md`](docs/design.md) | Why it looks the way it does, and the rules that keep it coherent. |
| [`docs/writing-a-control.md`](docs/writing-a-control.md) | The shape a control has to keep, the traps, the checklist. |
| [`docs/macos-apps.md`](docs/macos-apps.md) | The menu bar, the shortcuts and the bundle — what macOS does not give you for free. |
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | How a change gets in, and the bar it has to clear. |

---

## The basic model

**A control is a function of the data it is handed.** It takes a value, a `Palette`, and a `Context<V>`, and returns an element. It owns nothing.

What cannot be a pure function is small, always the same shape, and lives in one place: `ControlState`. That is which pop-up is open and how far into its fade, when each animated control last changed, and whatever is being dragged. Nothing else.

This keeps controls generic over the host view rather than tying them to one application. The host owns application data and callbacks.

**Nothing changes in a single frame.** Every visible change of state animates, with one of the three durations in [design.md › Motion](docs/design.md#motion), and it is noticed from the value during render (`ControlState::blend`, `tween`) rather than started by the click, so a shortcut or a menu item moves a control exactly as the pointer does. A control that animates takes a `WidgetContext` — the palette, the host and the GPUI context in one parameter — so it can read `ControlState`; one that does not takes a `Palette` and a `cx`.

---

## Core conventions

Keep these conventions in mind when changing the library. Each is explained in more detail in the linked documentation.

**Shape** — every control is a free function generic over `V: ControlHost`, taking `Palette` by value, inside a `WidgetContext` when it also needs the host's state. No structs with builders, no trait objects, no `RootView` anywhere. State that has to survive a frame belongs to the host, not to the control. → [writing-a-control.md](docs/writing-a-control.md)

**Light comes from above.** Raised means you press it; recessed means you put something in it. Never hard-code a shadow or a gradient — add a recipe to `lighting` instead. → [design.md](docs/design.md#light-comes-from-above)

**Both colour schemes, always.** A light-only or dark-only path is a bug; the `is_dark` flag exists so one code path covers both. Only the roles in `Palette`; adding a role means covering every hue, saturation and both schemes in palette generation. → [design.md](docs/design.md#colour)

**Choose the app's colours as part of its design.** The developer or coding agent chooses `Theme::hue` and `Theme::saturation` for the app's purpose and existing brand, and sets them in the host's constructor. Use saturation `0.0` for grey, values below `1.0` for a muted tool, `1.0` for the standard palette, and up to `3.0` for a vivid app. Make and briefly explain that design decision; do not routinely ask the user to pick a hue or saturation. Do not add hue or saturation sliders to every app: expose them only when theme editing or personalisation is part of that app's requirements. The gallery's Colour page demonstrates the optional pickers; it is not a template for app chrome. Keep following the desktop's light/dark scheme unless the app's requirements say otherwise, and check text contrast at the chosen saturation in both schemes. → [hosting.md](docs/hosting.md#themes)

**Design the composition for this app.** Before building a host UI, read [app-recipes.md](docs/app-recipes.md). Infer a useful workflow from the app's purpose and content, consider plausible arrangements, and choose its hierarchy, proportions, controls, initial and minimum window sizes, and resize behaviour. Recipes are starting points, not templates; changing a title and hue on the same shell is insufficient. Make these design decisions without waiting for the user to prescribe every detail. Do not default to a single vertical stack of full-width cards or hide every choice inside a dropdown: reach confidently for side-by-side columns, asymmetric splits (`split_area` + `split_handle`), `radio_group` with `Choice::detail` for visible exclusive choices, `chip_group`, `spinbox`, `collapsible`, vertical tab rails (`TabBarLayout::Vertical`), and data views whenever they fit the task. Omit routine taglines and decorative footers. A necessary footer stays outside the growing scroll body, at the window's bottom. Verify short and overflowing content at the minimum and a larger size in both schemes.

**Finish the task behind the screen.** Follow [App recipes › Design the complete task](docs/app-recipes.md#design-the-complete-task): visible actions perform real operations, edits have a clear commit and persistence model, and relevant empty, pending and failure states give the user a next step. Preserve selection by identity and user input on failure. Keep expensive work off the UI thread and route buttons, menus and shortcuts through the same application operation. Verify the actual result end to end; compilation and screenshots alone do not establish completion. Keep this proportional to the app rather than inventing extra features.

**Complete the essential capabilities.** Apply [App recipes › Meet the completion standard](docs/app-recipes.md#meet-the-completion-standard) before handoff. Implement the requested core workflow to useful depth, check repeated use and state transitions, and protect user data through failures. Do not silently reduce scope or substitute stubs, simulations or session-only storage for requested behaviour. Review and fix the result yourself; report concrete blockers and unverified limits accurately.

**Write efficient Rust with clear ownership.** Read [Rust practices](docs/rust-practices.md). Borrow for synchronous reads, move when transferring ownership, and capture IDs or small shared values rather than whole models in callbacks. Keep expensive work out of render and off the UI thread: derive per-part `ElementId`s with `Tag::element_id` instead of per-frame `format!` or `Arc` allocations, avoid dead allocations before early returns or unused helper returns, invalidate derived caches correctly, bound retained data and queued work, and release resources with their owner. Fix lints rather than leaving stale or suppressive `#[allow(...)]` attributes on internal helpers, prefer pattern matching over `.expect()` in library code, put a `// SAFETY:` comment on every `unsafe` block and impl, and do not leave orphaned files in `src/`. Do not use cloning, locks or unsafe code as automatic borrow-checker fixes. Measure representative optimized workloads before claiming a speed or memory improvement.

**Shared metrics.** `CONTROL_HEIGHT` (30) and `CONTROL_RADIUS` (6), so a row of mixed controls lines up without tuning. `CHIP_HEIGHT` (26) is the one deliberate exception. → [design.md](docs/design.md#metrics)

**Select on release, not on press**, because pressing is also how a drag starts. Handle the release that never comes. Anything that blocks the mouse must forward moves and releases. Disable rather than remove. → [design.md](docs/design.md#interaction)

**Ring the active element, and if it holds options, the current option inside it.** A group is one tab stop; the ring goes on the chosen dot, the active tab, the slider's thumb — never around the container. Clicking an option puts the keyboard on it, so Tab carries on from there. Tab, Shift-Tab, Escape and text editing are the toolkit's to bind (`bind_keys`, `root`); a host binds only its own shortcuts. Give the root the keyboard at startup with `controls.focus_root(window, cx)` — with nothing focused, a keystroke has no route. Anything that takes the keyboard hands it back when it closes, or to the root when there is nowhere to hand it back to. → [keyboard.md](docs/keyboard.md)

**The gallery shows widgets; the crate does the work.** Anything the gallery would have to implement to demonstrate a widget — focus return, key routing, a fade, a theme, a layout helper — belongs in the crate, so the next host gets it too. A host-side pattern in the gallery that runs to more than a few lines is a missing API, not an example. → [hosting.md](docs/hosting.md)

**Ids are `&'static str`,** and are both the element id and the widget's identity in `ControlState`. Two widgets of the same kind in one view must not share one. → [hosting.md](docs/hosting.md#ids)

**Comments say why, not what. Test the logic, not the pixels.** Keep drawing thin and put the thinking somewhere a test can reach. → [writing-a-control.md](docs/writing-a-control.md#comments-and-tests)

**Visual patterns.** A coloured bar down the side of a selected row, underlined text tabs, uppercase micro-captions, monospace labels, status dots, nested rounded cards, a hairline between every row, flat surfaces. See the design guide for the reasoning behind these choices. → [design.md](docs/design.md#patterns-to-avoid)

---

## Working in the repository

```bash
cargo run --example gallery      # every widget, one window (add --features command-bar-window for the Native view page's bar)
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

CI runs exactly those three checks and then builds the gallery. The first build is slow, because GPUI is large.

`examples/gallery.rs` is the closest thing to a manual test suite. A change that is visible should be visible there, in both schemes. It is also the smallest complete host, so it is where host-side patterns get demonstrated rather than only described.

Avoid adding dependencies. The crate currently has two, which keeps it easy to integrate with projects that already use GPUI.

When you add a control, the checklist at the end of [writing-a-control.md](docs/writing-a-control.md#checklist) lists everywhere it has to be registered — `lib.rs`, the docs table, the README list, the gallery and a test.

**Anything added to the toolkit must be added to the gallery and shown working in a screenshot, or the pull request is rejected.** Not a mock-up and not a widget sitting inert: the behaviour, on screen, from the real binary. The next section is how to produce that without a hand on the mouse.

Prose in the docs is one paragraph per line. Do not hard-wrap it at a column; editors soft-wrap, and hard breaks only make diffs noisy.

## Verifying on screen

`tools/gallery.sh` drives the gallery from a script. It is macOS-only — AppleScript for the keyboard, CoreGraphics for the pointer, `screencapture` for the pixels — and it is how every screenshot in `docs/` was made.

```bash
tools/gallery.sh launch                 # builds dist/Vampir gallery.app and opens it
tools/gallery.sh key cmd-3              # keystrokes in GPUI's own syntax: cmd-shift-s, escape, tab, enter
tools/gallery.sh type "sync"            # text
tools/gallery.sh click 120 300          # window-relative points; also right, double
tools/gallery.sh drag 100 300 400 300
tools/gallery.sh scroll 500 400 0 -40   # dx dy, a trackpad-style scroll at a point
tools/gallery.sh shot out.png           # the window at 1x; or a region: shot out.png X Y W H
tools/gallery.sh ink out.png Y0 Y1 X0 X1   # first and last inked column, for measuring alignment
tools/gallery.sh screenshots            # regenerate docs/*.png from a fresh launch
tools/gallery.sh quit
```

A verification pass is: `launch`, drive to the state, `shot`, then *look at the image* — read it back and check the thing you meant to check is there. Compare a before and an after when the change is subtle; `md5 -q` on two shots of the same region tells you whether anything moved at all, and `ink` tells you where.

Things that will otherwise cost you an hour:

- **Keystrokes go to the frontmost window.** Every `key`, `type` and pointer command brings the gallery to the front first and fails loudly if it cannot. Do not send keystrokes any other way.
- **A keystroke that matches a binding never reaches a key listener.** GPUI dispatches it as the action and stops. If you are adding key handling to a control, listen for the action, or make sure nothing binds the key first.
- **Focus on an element that has gone dispatches nothing** — not even the window's own shortcuts. If ⌘K "stopped working", something removed the focused element and did not re-home the keyboard.
- **A double-click is `clickState`, not timing.** `tools/gallery.sh double` sets it; two `click`s in a row are two single clicks.
- **The ring only shows for keyboard input.** After a click, press Tab once to reveal focus before judging where it is. Capture it with `shot --no-park out.png`: the default `shot` moves the pointer, which GPUI treats as mouse input and hides the ring.
- **The spinner animates**, so two shots of the Controls page are never byte-identical. Crop it out when comparing.
- **Coordinates are window-relative.** `bounds` prints where the window is; the docs screenshots were taken at the default 980×752.
- **Animations are faster than the shutter.** A `shot` takes over a second from the command to the capture, so it never catches a 140ms slide. To see one half way, `VAMPIR_SLOW_MOTION=8 tools/gallery.sh launch`, then drive the pointer with `target/tools/input` and capture with `screencapture -x -o -R` against `bounds` directly, about a third of a second after the click. The footer shows a "slow motion" badge while it is on; never take a docs screenshot that way.

Check both schemes for anything visual. The gallery opens in whatever scheme the desktop is in, so set the scheme rather than assume it: the System | Light | Dark segment sits at the right of the header, and for a window `W` wide the three are `click $((W - 280)) 67`, `click $((W - 208)) 67` and `click $((W - 136)) 67`.

## Scope

The library is independent of any particular application. App-specific features such as a menu bar, key bindings and windows belong in the host, which is why [macos-apps.md](docs/macos-apps.md) is written as guidance for hosts and demonstrated in the gallery rather than built into the crate. The Edit menu is the one exception (`edit_menu`), because its items are the toolkit's own text actions.

## Quick API reference

Use these exact signatures and field names rather than guessing; see [docs/widgets.md](docs/widgets.md) and [docs/hosting.md](docs/hosting.md) for the full list.

- **Launch, `ControlHost` & root:** `vampir::run(gpui_ce_platform::application(), |cx| { vampir::bind_keys(cx); ... })`. Implement `ControlHost` with `fn control_state(&self) -> &ControlState` and `fn control_state_mut(&mut self) -> &mut ControlState` (plus `track_dragged` if using sliders/splits). In the view constructor: set `controls.theme.hue`, `controls.theme.saturation`, call `controls.observe_appearance(window, cx)` and `controls.focus_root(window, cx)`. In `Render::render`: `let palette = self.controls.palette();`, wrap the root with `vampir::root(div().id("root"), self, cx).size_full().font(vampir::ui_font_face()).text_size(px(vampir::TEXT_SIZE)).text_color(palette.text_primary).bg(vampir::ground(palette.backdrop))`, and check `if self.controls.animating() { window.request_animation_frame(); }` **after** building the entire tree.
- **`Palette` fields:** `is_dark`, `accent`, `backdrop`, `text_primary`, `text_secondary`, `field_surface`, `field_border`, `field_border_strong`, `area_surface`, `area_border`, `row_hover`, `control_fill`, `control_label`, `soft_fill`, `soft_fill_hover`, `soft_label`, `primary_fill`, `primary_fill_hover`, `primary_label`, `danger_fill`, `danger_fill_hover`, `danger_label`.
- **Core controls (pass a fresh `WidgetContext::new(palette, self, cx)` per control — it is not `Copy`):**
  - `button(id, text, ButtonVariant::{Soft, Primary, Danger}, enabled, palette, cx, |this, window, cx| ...)`
  - `icon_button(id, icon, label, size: f32, active, enabled, palette, cx, |this, window, cx| ...)`
  - `caption(palette, text)` · `fading_text(id, text, &self.controls)` · `badge(text, BadgeTone::{Neutral, Accent, Danger}, palette)` · `separator(vertical, palette)` · `progress_bar(fraction: f32, palette)` · `spinner(size: f32, palette)`
  - `switch(id, checked, label: Option<&str>, enabled, ctx, |this, on, window, cx| ...)`
  - `checkbox(id, checked, label: Option<&str>, enabled, ctx, |this, on, window, cx| ...)`
  - `radio_group(id, choices: &[Choice], selected: usize, enabled, ctx, |this, index, window, cx| ...)` (`Choice::new(label).detail(text).disabled()`)
  - `segmented(id, options: &[String], selected: usize, enabled, ctx, |this, index, window, cx| ...)`
  - `chip_group(id, options: &[String], ChipSelection::{One(Option<usize>), Many(&[bool])}, enabled, ctx, |this, index, window, cx| ...)`
  - `combo(id, current_index: usize, options: &[String], width: Option<f32>, ctx, |this, index, window, cx| ...)`
  - `slider(id, ratio: f32, SliderTrack::{Continuous, Stepped { stops }}, ctx)` — drag arrives in `ControlHost::track_dragged(&mut self, id, at, cx)` (`at.x` in `0.0..=1.0`).
  - `spinbox(id_prefix, value: i32, min, max, enabled, &edit_input, palette, cx, |this, val, window, cx| ...)` — takes a host-retained `Entity<TextInput>`.
  - `text_field(&input, palette, window, cx)` · `password_field(&input, palette, window, cx)` · `text_area(&input, height: Option<f32>, enabled, palette, window, cx)` · `search_field(id, &input, palette, window, cx)` — create each input once with `cx.new(|cx| TextInput::new(cx, placeholder, multi_line, InputStyle::from_palette(palette, TEXT_SIZE)))` and load initial text via `input.update(cx, |i, cx| i.set_text(value, cx))`.
- **Layout & lists:** `card(palette, title, body)` · `labelled(palette, label, control)` · `row()` · `column()` · `scroll_area(id, &scroll, ScrollAxis::Vertical, ctx, window, body)` · `selectable_list(id, order: &[SharedString], &selection, start: Rgba, end: Rgba, ctx, window, rows: impl IntoIterator<Item = E>, |this, order, intent, window, cx| this.selection.apply(order, intent))` (`start`/`end` are fade colours such as `lit_stops(palette.area_surface, CARD_LIFT)`; `ListSelection` has `new`, `apply`, `retain_visible`, `contains`, `active`, `selected_in`, `len`, `is_empty`; mutate via `SelectionIntent::{Choose { id, extend, toggle }, All, Clear, Activate(id)}`). `split_area(id, cx)` is an invisible probe child inside a `.relative()` flex container, paired with `split_handle(id, fraction, vertical, ctx)` (fraction updated in `ControlHost::track_dragged`).

## Starting a host app

Start every host with `vampir::run(application(), |cx| { .. })`, never `Application::run`. Published gpui-ce 0.3.0 calls the macOS launch closure while holding the platform lock that `open_window` and `set_menus` take, so a host started with `Application::run` hangs before its first window. `vampir::run` defers the closure to the next main-thread turn on macOS. A host app needs no `[patch.crates-io]` section; the vendored GPUI-CE is only for the `command-bar-window` feature, and this repository's own patch hides the hang from the gallery, so check startup changes in a crate outside this workspace.

## Wiring text inputs and forms

Create each `Entity<TextInput>` once in the host constructor and retain it on the host; `TextInput::new` takes placeholder text, so load an initial value with `set_text`. Render it with `text_field`, `text_area` or `search_field` and `InputStyle::from_palette`, rather than rendering the entity directly or rebuilding it in render. Call `vampir::bind_keys(cx)` at startup and wrap the host root with `vampir::root`; this supplies editing actions, Tab, Shift-Tab and Escape. Do not bind Tab again in the host. A tab bar is one tab stop with arrow navigation; before removing a page's focused fields, call `controls.focus_root(window, cx)` so shortcuts still reach the new page.

Wire `on_change` to live edits and `on_submit` to the same host operation used by the form's submit button. Capture a weak host entity in callbacks and call `host.update`; read the retained input entities inside that operation. Vampir delivers input callbacks after releasing the input update, with a snapshot of the triggering text. Avoid retaining a strong host reference from an input the host owns. `set_text` loads content without firing `on_change`. Keep validation failures and pending operations visible, preserve entered values on failure, and disable submission while pending. Dialog bodies can contain fields and dropdowns: Tab and Shift-Tab must visit the body as well as enabled footer buttons and stay inside the modal; dropdown lists must appear above its panel. Verify typing, selection, paste, repeated Enter submission, forward/reverse Tab and dropdown selection in both schemes in the real gallery.

Use `password_field(&input, palette, window, cx)` for passwords. It masks the actual text layout, so the caret, selection, scrolling and clicks track the bullets. Do not hide text with a transparent highlighter and paint a separate bullet overlay: the original glyph widths still position the caret. Masking is armed on the first render only, and the eye button inside the well toggles it (`set_password`), a tab stop that returns focus to the field — no host wiring needed. For a custom reveal control, call `input.set_password(false, cx)` and render with `text_field`; `set_password(true, cx)` masks again. The host reads the original value from the input; do not log it. Copy and cut are disabled in password mode, no undo history is kept, and double-click and alt-arrow word movement treat the whole password as one word so its word lengths stay hidden. A host's `set_password` before the first render stands. The caret snaps to whole device pixels, so its width does not vary with text length, and blinks at rest on a 500 ms half-period — solid while typing, moving or editing, never blinking with reduced motion, and not shown at all while the window is inactive. The blink task stops by itself when the field is no longer drawn.

Text inputs provide their own right-click edit menu; hosts should not recreate it. It covers text, password, multiline, search and numeric fields, preserves a context-clicked selection, and uses the same operations as keyboard shortcuts. Unavailable actions stay visible but disabled, including Copy/Cut in password mode. A disabled field opens no menu and leaves the press to whatever is underneath it. Use `bind_keys` for menu keyboard navigation and editing shortcuts; non-macOS hosts also get Shift-F10 and the Menu key to open it.
