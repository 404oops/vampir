# App recipes

This is the app design and layout standard for applications built with Vampir. Read it before composing a window, alongside [Hosting](hosting.md) for the host implementation and [Design](design.md) for the visual rules. The gallery demonstrates the toolkit; copy its layout mechanics and choose the content and controls for the application's task.

## Build a proper app, not a generic stack

Coding agents often default to the safest-looking web pattern: a single vertical column of full-width cards, a dropdown (`combo`) for every exclusive choice, a row of switches, and a decorative header or footer. That produces cramped, scroll-heavy windows that waste desktop width and hide the choices the user needs to compare.

Start from the desktop workflow instead:

1. **Model the real work first.** Keep domain state, validation, persistence and background jobs in the host model outside `render`. Every visible button, shortcut and menu item should run a real operation.
2. **Use the width of the window.** Lay independent or complementary sections side by side in columns, a master–detail layout, or an asymmetric workspace (a fixed-width sidebar or inspector beside a growing working surface, or a `split_area` + `split_handle` when the user benefits from resizing). Reserve a single narrow column for genuinely small utility windows.
3. **Reach directly for the right control — do not hesitate on “unconventional” ones.** Desktop toolkits exist so you do not have to force every decision into a dropdown or a button. Use `radio_group` (with `Choice::detail`) whenever 2–5 exclusive options should stay visible or need explanation; use `chip_group` for visible filter bars or sets of 5–20 compact options; use `spinbox` for bounded integers, `collapsible` for secondary settings, `tab_bar_layout` (`Vertical` or `HorizontalUniform`) for dense navigation, and `selectable_list`, `tree_row`, `table_header`/`table_row`, `shortcut_recorder` or `color_pad` whenever the task calls for them.
4. **Wire the full host lifecycle.** Start with `vampir::run`, register `vampir::bind_keys(cx)`, wrap the root in `vampir::root`, call `controls.focus_root(window, cx)` at startup and before unmounting focused views, choose an intentional `Theme::hue` and `Theme::saturation` in the constructor, and follow the desktop scheme with `observe_appearance`.
5. **Finish the edges and verify on screen.** Design empty, pending, invalid-input and failure states that preserve user data, then exercise the real binary in both light and dark schemes at its minimum, initial and larger window sizes.

## Define the recipe before drawing

Choose the main task, the window structure, the controls and the resize behaviour before writing the element tree. Record these decisions briefly in the implementation description; they do not need to become text in the interface. Use these questions for a new app or a substantial layout change; they guide design judgment rather than prescribe one arrangement:

| Decision | What to specify |
|---|---|
| Task | The complete path from input to useful result, the primary action, and how the user continues afterward. |
| Behaviour | Where data lives, when edits apply, what persists, and how loading, failure and recovery work. |
| Structure | The arrangement that fits this task; which sections share a column and which sit beside one another. |
| Choices | Which values are exclusive, which are independent, and why their controls fit. |
| Window | Initial size, minimum usable size, what grows, what scrolls, and the policy at large sizes. |
| Chrome | Necessary navigation and actions; whether there is a real reason for a footer. |
| Appearance | Hue and saturation chosen for the app, following the desktop's scheme by default. |
| Verification | The real states and window sizes to exercise in light and dark. |

Do not fill a window with every available widget. Do use radio buttons and columns when the task calls for them. Do not add a tagline under the app name by habit: a window should lead into the work. Add explanatory text next to a decision when it helps the user make that decision, rather than a generic slogan at the top.

## Give each app its own composition

The agent is responsible for making design decisions from the app's purpose, even when the request does not spell out every layout detail. Infer a sensible workflow from the domain, the user's priorities and the actual content. Choose and briefly explain a direction, then implement it; do not wait for the user to specify every column, label and dimension.

Before settling on a layout, consider a couple of plausible arrangements and choose the one that makes the frequent task easiest. This is a short design judgment, not a deliverable requiring approval. Identify what deserves most space and attention: a preview, a queue, a document, a comparison, a set of settings, or something else specific to this app. Let that determine proportions, density, grouping, action placement and what stays visible.

For example, a batch converter might centre a file queue with output settings beside it and progress attached to the active job. A comparison tool might give two documents equal panes with shared navigation. A writing app might give most space to the document, reveal an outline when useful, and keep formatting controls quiet. All three can use the same Vampir controls and still have distinctly different compositions. Changing only the title, accent hue and icons does not make a reused layout appropriate to another app.

Treat the recipes below as ingredients that can be combined, adapted or omitted. They are not an exhaustive menu of permitted layouts. Radio groups and columns are available when they improve a decision or relationship; there is no quota to satisfy. A header, sidebar, card grid and footer are each choices to justify through usefulness, not a standard set of slots to fill. The code fragments demonstrate sizing mechanics, not a mandatory visual template.

Preserve the toolkit's typography, lighting, interaction and accessibility conventions while composing freely around the task. Distinctiveness should come from useful structure, content and behaviour. Do not invent ornamental chrome or unfamiliar controls merely to make an app look different. Existing product identity and established workflows should inform the result when present.

## Design the complete task

Start with a concrete scenario using realistic data: what the user brings in, what they inspect or change, what action produces the result, and how they use that result afterward. Implement that path before adding secondary screens. For a converter, “Export” means producing a file at a known destination, showing the outcome and making that file accessible. Changing a status label to “Exported” is not completion. If the scope is a prototype, make simulated behaviour explicit in the implementation description and UI where it affects user decisions.

Choose sensible defaults from the task and keep the frequent path short. Preserve context when the user changes a setting, opens details or returns from another page. Avoid making the user repeatedly select the same source, reconstruct a filter or dismiss an explanation. Put occasional options behind disclosure when helpful, while keeping consequential choices visible before the action they affect. Do not add a dashboard, onboarding flow, account screen or preferences page unless the requested workflow needs one.

Use this table to catch common app-building mistakes and make the corresponding design decision:

| Common mistake | Required direction |
|---|---|
| A polished screen with inert controls | Every visible action must perform its named operation. Wire search, filters, sorting and navigation to real state. Omit out-of-scope features; disable temporarily unavailable operations with an understandable reason. |
| Happy-path-only behaviour | Design the relevant empty, loading, no-results, invalid-input, partial-success and failure states. Distinguish “nothing exists yet” from “nothing matches this filter”; offer the appropriate next action. |
| Scattered or contradictory state | Keep application data in the host or its model, interaction state in `ControlState`. Use stable item identities for selection and edits; a sort or filter must not silently select a different item at the same index. |
| Edits that disappear or apply unexpectedly | Decide whether settings apply immediately or are staged. Staged changes need coherent Apply/Cancel behaviour. Define what survives navigation, window closure and restart; do not imply saved data when it exists only in memory. |
| Blocking the window during work | Run expensive I/O and computation outside render and the UI thread. Show actual pending state, prevent duplicate submissions, and provide cancellation when the operation supports it. Do not fake progress or success. |
| Generic errors and destructive surprises | Preserve entered data on failure, explain what failed and how to recover, and keep retry available when useful. Choose undo or a targeted confirmation for consequential destructive operations; avoid routine confirmation dialogs for harmless actions. |
| Buttons, menus and shortcuts that disagree | Route each entry point through the same application operation and availability rules. Follow [Keyboard and focus](keyboard.md); restore focus after closing a surface or removing its focused item. |
| Placeholder copy driving the design | Use domain-specific verbs, units, filenames and representative data. Label fields persistently; placeholders alone do not identify them. Account for long names, large values and plural counts. |
| A colourful UI with unclear meaning | Keep states understandable through text, shape or selection as well as colour. Check contrast and keyboard operation in both schemes; do not make a hover-only control the sole route to an essential action. |
| Copied web chrome in a desktop app | Use the platform's file dialogs, menus, window behaviour and shortcut conventions where appropriate. Follow [Shipping a macOS app](macos-apps.md) for the menu bar and lifecycle; choose what closing the last window means for this app. |

These are decisions to resolve where they apply, not a demand to add every state or feature to every app. An offline calculator needs no invented network spinner; a read-only viewer needs no Save button. Keep the implementation proportional to the task. Reuse the toolkit's existing controls and host integration; put app-specific workflow and persistence in the host, and keep reusable widget behaviour in the crate.

For implementation quality and resource use, follow [Writing efficient Rust apps](rust-practices.md): ownership, render costs, background jobs and retained memory are part of completing the app.

## Meet the completion standard

A small app can be complete. A broad app with superficial implementations of its essential features is unfinished. Match the depth to the requested purpose: identify the capabilities without which the app cannot do its job, implement them fully, and finish their interaction details before expanding the feature list. Do not silently replace a requested editor with a preview, a real operation with a simulation, or persistence with session-only state. When an essential capability is blocked, report the concrete blocker and continue independent work; do not describe the substitute as complete.

Build the model and operations so they remain correct beyond the first click. Keep validation, transformations and file operations outside drawing code, where their logic can be exercised directly. Use a clear source of truth rather than maintaining separate copies for each screen. Handle expected input and I/O failures explicitly; do not panic on an ordinary invalid file, missing path or failed save. Prefer straightforward structure that supports the real workflow; speculative frameworks and layers do not compensate for missing behaviour.

Check repeated use and transitions between operations. A second run must work; changing or removing the active item must leave a valid selection; a background result must not overwrite newer input or a different document. Pending work must have an owner and a defined outcome when the user navigates away or closes the window. Where writes can replace user data, preserve the previous valid data until the replacement succeeds. Choose recovery appropriate to the operation rather than leaving a partially changed model behind an error message.

Review against concrete completion criteria before handing the app back:

| Area | Evidence of completion |
|---|---|
| Core capability | A representative task produces a useful, inspectable result using the real implementation. Each essential requirement has a working path. |
| Continued use | Repeating the task, editing inputs and switching context work without stale results, stuck busy state or inconsistent selection. |
| Data integrity | Validation, cancellation and a relevant failure preserve the intended data; save and reopen work when persistence is part of the task. |
| Interaction | Controls have meaningful labels and availability, keyboard and focus behave coherently, and feedback reflects the actual operation. |
| Presentation | The app-specific hierarchy works with real content, both schemes and supported window sizes; no clipped essential actions or accidental empty regions remain. |
| Implementation | Relevant model logic is tested, required repository checks pass, and temporary stubs, fake outputs and debug UI do not remain in the delivered workflow. |

These criteria are an agent's working review, not another checklist screen to add to the app or an approval step for the user. Resolve defects found during that review within the authorized scope. Report unverified behaviour and remaining limitations plainly; do not use a polished screenshot or a passing build to imply evidence you do not have.

## Prove the workflow, not just the screen

Exercise the main task end to end with realistic input and inspect the actual result: reopen the saved document, inspect the exported file, or verify the changed records. Try a relevant failure and recover without losing the user's work. Check that changing selection, sorting, navigating away and returning preserves the intended context. When persistence is promised, restart and verify it. Test meaningful model logic separately from rendering; screenshots establish appearance and visible interaction, not durable correctness.

A useful handoff states what works, how it was verified, and any material limits. Do not call an app finished because it compiles or resembles the reference screenshot. Do not claim unimplemented integrations, persistence, cancellation or accessibility support.

## Choose the window structure

These are common starting points. Use a different arrangement when the task benefits from it.

| Recipe | Layout | Resize behaviour |
|---|---|---|
| Utility or settings | Related fields in a column; independent sections beside one another when there is room; a clear action area if changes need applying. | Keep fields readable, let the body scroll vertically, keep commit actions reachable. |
| Workspace | Compact toolbar above the working surface; navigation or inspector beside it when needed. | Give spare space to the document, canvas, list or table. Use a split only when users benefit from adjusting pane sizes. |
| Master–detail | List or tree beside the selected item's details. | Set a usable width for navigation and let detail grow; constrain the split so neither pane collapses. Define the empty selection state. |

A tall stack of full-width cards is not the default app layout. Put related settings together, use side-by-side columns for independent groups, and reserve cards for meaningful sections. Avoid nested cards and a card around every field. A small form need not stretch across a large window; cap its content width and leave the working surface free to grow where the task benefits.

Use `row()`, `column()` and `labelled()` for shared spacing. Both `row()` and `column()` use `flex_none()` to preserve content size inside scrolling bodies. They do not automatically divide the available width or become a window-filling shell. Use an explicit flex container for the shell, and flexible wrappers for columns:

```rust
row()
    .items_start()
    .child(div().flex_1().min_w_0().child(left_section))
    .child(div().flex_1().min_w_0().child(right_section))
```

`left_section` and `right_section` are already-built elements here. Top-align sections of different heights. Equal widths suit peer sections; give an inspector or navigation pane a deliberate width rather than splitting every layout in half. Use `split_area` and `split_handle` for an adjustable boundary, following the Data page in `examples/gallery.rs`; the host stores and clamps the fraction in `track_dragged`.

Decide how columns behave at the minimum width: either they still fit, or the host changes to a stacked layout. Do not let flex compression silently crush labels and controls. Keep keyboard order consistent with the visual reading order when rearranging sections.

## Choose controls by the decision

| User decision | Control | Rule |
|---|---|---|
| One of a few choices that need to stay visible | `radio_group` | Do not hesitate to use it. Prefer it over `combo` whenever comparing options matters, options need explanation (`Choice::detail`), or labels are too long for `segmented`. |
| One of two or three short, closely related modes | `segmented` | Labels must fit comfortably together. Do not turn prose into wide segments. |
| One value from a long or space-constrained list | `combo` | The closed control shows the current value; hiding alternatives is a deliberate trade-off, not the default for every exclusive choice. |
| Independent options | `checkbox` | Each choice stands on its own; several can be checked. |
| An immediately applied on/off setting | `switch` | Label the state or setting clearly. |
| Compact selectable tags or many visible choices | `chip_group` | Ideal for filter bars, tags, or 5–20 compact options worth seeing at once. Choose single or multiple selection to match the task. |
| Bounded integer value | `spinbox` | Better than a raw text field or slider when exact stepping and direct typing both matter. |
| Secondary or advanced settings | `collapsible` | Keeps occasional controls out of the primary flow without inventing a separate preferences window. |
| An operation | `button` or `icon_button` | Use a verb; a row of action buttons is not a substitute for a radio group. |
| Navigation between pages or documents | `tab_bar` / `tab_bar_layout` or a navigation list | Use `TabBarLayout::Vertical` for a sidebar rail or `HorizontalUniform` for dense closable tabs. Keep navigation distinct from a setting's value. |

Radio buttons and multi-column layouts are normal first choices for desktop apps, not outdated fallbacks to avoid. For example, an export form can put Destination fields in the left column and a Format `radio_group` with `Choice::detail` explanations in the right, while a batch tool can put a `selectable_list` or `table_row` queue on the left and its active job settings in a column beside it. The primary action button belongs in the action area; selecting a radio option changes the value rather than starting the operation. A `radio_group` is one tab stop with arrow-key navigation, and the toolkit draws the ring on the current choice. Use the existing widget rather than building selection and focus handling in the host.

## Set window limits and growth

Every window needs explicit initial bounds and a minimum usable size. Derive the minimum from the actual layout: navigation width, field widths, column gaps, padding, header and any action area. At that size every essential control must remain reachable, with scrolling where necessary. The gallery starts at 980 × 720 content points and sets a 720 × 520 minimum; those are its choices, not universal app dimensions.

The window setup uses GPUI's existing options:

```rust
let bounds = Bounds::centered(None, size(px(980.0), px(720.0)), cx);
let options = WindowOptions {
    window_bounds: Some(WindowBounds::Windowed(bounds)),
    window_min_size: Some(size(px(720.0), px(520.0))),
    ..Default::default()
};
```

These names come from `gpui`; see the gallery's startup for imports and `open_window`. Define the large-window policy too: which panes expand, which form columns have a maximum content width, and where surplus space goes. A content width cap is different from an OS window maximum. Do not invent a `window_max_size` field: the current GPUI `WindowOptions` has a minimum-size option, not a corresponding maximum. If the product requires a fixed or maximum window size, verify platform support and implement that host policy explicitly.

## Keep persistent chrome at the window edge

Omit the footer unless it serves a persistent purpose: document status, progress, or actions that must remain available while the body scrolls. Do not add a version, copyright, slogan or a decorative “ready” line to fill space. The gallery's Last action footer is feedback for demonstrating controls; an app does not need to reproduce it.

When a footer is needed, it is a non-shrinking sibling of the growing body, outside the scrolling content. It stays at the bottom with both a short body and a long one. A footer appended to the body's `column()` merely follows the last field. Do not repair that with absolute positioning or a guessed spacer height.

The following is a render-body fragment using already-built `header`, `body` and `footer` elements and a host-owned `ScrollHandle` named `scroll`:

```rust
let palette = self.controls.palette();
let root = vampir::root(div().id("root"), self, cx)
    .size_full()
    .flex()
    .flex_col()
    .font(vampir::ui_font_face())
    .text_size(px(vampir::TEXT_SIZE))
    .text_color(palette.text_primary)
    .bg(vampir::ground(palette.backdrop))
    .child(div().flex_none().child(header))
    .child(
        vampir::scroll_area(
            "body",
            &self.scroll,
            vampir::ScrollAxis::Vertical,
            vampir::WidgetContext::new(palette, self, cx),
            window,
            div().p(px(20.0)).child(body),
        )
        .flex_1()
        .min_h_0(),
    )
    .child(div().flex_none().child(footer));
if self.controls.animating() {
    window.request_animation_frame();
}
root
```

Build the content with this frame's palette before this fragment, and build overlays before checking `animating()` as described in [Hosting](hosting.md#request-frames-for-animations). Omit the footer child when there is no persistent status or action area. The same shell works with a workspace in place of `scroll_area`; give that workspace the remaining height and put scrolling in the panes that need it. Do not put the whole shell inside a scroll area.

## Review the recipe on screen

For an app layout, verify the real binary at the initial size, the minimum size and a substantially larger size, in both schemes. Check short or empty content as well as overflowing content: the first exposes a floating footer, the second exposes missing scroll constraints. Long labels and disabled options must remain readable and reachable. For columns, check alignment and usable widths at the minimum; for a split, drag it to both limits. Tab through the form, operate radios with arrow keys, and confirm primary actions stay reachable while scrolling.

Review the composition as well as the mechanics: does the main task dominate, do the proportions fit the actual content, and has generic chrome displaced useful space? If this is a new app, could its layout have been copied unchanged from an unrelated app? If so, revisit the workflow and hierarchy before calling it finished.

Capture and inspect screenshots of those meaningful states. Use [the gallery tooling](../AGENTS.md#verifying-on-screen) when working on the gallery; another host needs equivalent verification of its own window. Documentation-only recipe changes do not add toolkit behaviour; a new widget or layout helper still has to meet [the gallery requirement](../CONTRIBUTING.md#every-addition-ships-in-the-gallery).
