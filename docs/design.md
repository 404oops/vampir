# The design

This guide explains the visual and interaction decisions behind Vampir. Use it when adding or changing a control so the toolkit continues to feel like a coherent set of parts.

For whole-window composition, follow [App recipes](app-recipes.md). It covers control selection, side-by-side sections, window sizing and persistent chrome; the rules below cover the surfaces and interactions inside that structure.

## Light comes from above

Everything reads as a physical surface lit from the top. That is the entire visual thesis, and `lighting` is the whole vocabulary:

- `lit(fill, lift)` — the vertical gradient. Every filled control gets one.
- `raised(dark)` — inner top highlight, outer drop shadow. Buttons, pop-up buttons, active segments, tabs.
- `recessed(dark)` — inner top shadow. Fields, tracks, wells, anything you can type or drag into.
- `panel(dark)` — lit top edge and a wide soft shadow. Floating things.
- `rim(fill, dark)` — a control's border, derived from its own fill.
- `glow(color, alpha, radius)` — focus rings and current-item halos.
- `shade(color, amount)` — toward white or black.
- `faded(shadows, t)` — the same shadows at `t` strength, for fades.
- `ground(backdrop)` — the window's own ground, lit less than anything on it. `ground_at` is its colour at a height, for anything that has to blend into it.

**Raised means you press it. Recessed means you put something in it.** If a new control is neither, work out which it is before drawing it.

Never hard-code a shadow or a gradient. If a recipe does not exist for what you need, add it to `lighting` where the next control can find it.

## Patterns to avoid

These patterns have been tried and do not fit the toolkit's visual language:

- A coloured accent bar down the side of a selected row. Use a lit accent fill across the whole row.
- Underlined text tabs. Tabs are raised surfaces.
- Tiny uppercase micro-captions. Use `caption`, sentence case.
- Monospace for values and labels. Proportional type everywhere; mono is for identifiers, hashes and paths only.
- Dots, pills and chips as status indicators. `badge` exists for counts and states; a status is usually better said in words.
- Uniform rounded cards nested inside uniform rounded cards.
- Hairline dividers between every row of a list.
- Flat, shadowless surfaces.

If a new control genuinely needs one of these patterns, explain the reason and the trade-off in the pull request.

## Metrics

`CONTROL_HEIGHT` (30) and `CONTROL_RADIUS` (6) are shared so a row of mixed controls lines up with no per-control tuning. Use them.

`CHIP_HEIGHT` (26) is the one deliberate exception: a wrapping field of thirty full-height controls reads as a wall rather than as a set of choices.

Nested radii step down by 1 or 2, never up.

Text is 12.5px for controls, 11.5px for secondary text, 14px for a dialog title — `TEXT_SIZE`, `SMALL_TEXT_SIZE` and `TITLE_TEXT_SIZE` in `typography`. Do not introduce a fourth size without a reason you can write down.

## Colour

Only the roles in `Palette`. If a control needs a colour that is not there, either it is one of the existing roles under another name, or the palette is missing a role — and adding one means adding it to `from_hue_and_saturation` for every hue, saturation and both schemes, to `mix`, and checking the result. `backdrop` is the window's ground and the one role no control paints: it is there so a host's ground and the toolkit's panels follow the same theme.

Choose the app's hue and saturation in code to fit its purpose and visual identity. This is part of the developer's or coding agent's design work; it should not require asking the end user to choose a palette. A restrained editing surface and an expressive creative tool can use different colour strengths while sharing the same widgets. Expose theme pickers only when appearance customization is a product feature. The gallery's App theme section demonstrates the available controls for evaluation.

Saturation scales palette chroma: `0.0` is greyscale across every role, `DEFAULT_SATURATION` (`1.0`) is the original restrained palette, and `MAX_SATURATION` (`3.0`) is more vivid. Above one, control chroma grows gently while backgrounds gain more colour, including light panel surfaces. Hue changes the colour family; saturation changes its strength. Keep text legible against the fills it labels at every supported setting, and retain non-colour cues for meaning in a greyscale theme.

**Both schemes always.** A light-mode-only or dark-mode-only path is a bug; the `is_dark` flag exists so one code path covers both.

![The same page in light mode](light.png)

Palette tests cover hues, saturation levels and both schemes, including greyscale and colours staying in gamut; extend them when you add a role.

## Interaction

- **Select on release, not on press.** Pressing is also how a drag starts, and a drag must not leave a trail of selections behind it. `tab_bar` does this; anything draggable must.
- **A press that never moved is a click.** That is the `moved` flag on every drag.
- **Handle the release that never comes.** A pointer released outside the window sends nothing. A move with no button held is that release.
- **Blocking the mouse blocks hover too.** Anything with `.block_mouse_except_scroll()` or `.occlude()` must forward moves and releases, or drags underneath it stall.
- **Disable, do not remove.** A control at its limit greys out and stays put. Removing it shifts its neighbour under the pointer.
- **Full width is a decision, not a default.** `button` fills its slot, which is right for a dialog footer and wrong for a list of twenty choices. When the options are a set rather than a sequence of actions, use `chip`.
- **Pop-up triggers toggle their pop-up.** Pressing an open menu or pop-up button closes it. Dismiss-on-press-outside must ignore the trigger; otherwise it closes on press and reopens on click. `context_menu` and `combo` both check the trigger before dismissing.
- **Pop-up lists open over their button.** The current option lands on the button, so the pointer is already on it and every other option is one row away; a list too long to show whole starts scrolled so that row is in view. `anchored` shifts the list back inside the window when that would put it over an edge. A menu picks an action rather than shows a value, so it drops below its button instead.
- **Menu symbols trail the label.** Checkmarks, shortcuts, submenu arrows and the back arrow sit on the right. Checked and unchecked actions share the same left inset.
- **Deferred priorities:** context menus 200, command palette 180, dialogs 150, pop-up lists 100. Keep new overlays inside that ordering.

## Motion

Nothing on screen changes in a single frame. A state that flips slides between its two looks; a thing that moves slides to where it is going; a colour that changes crosses over. This is not decoration. A change that lands in one frame has to be noticed after the fact and worked out; a change that is seen happening is understood as it happens, and the eye is carried to where it went.

- **Three speeds, and only three.** `SWITCH_SLIDE` (140ms) for a state flipping: a switch, a tick drawing in, a highlight moving to another row, a chevron turning. `MOVE` (180ms) for something going somewhere: the pill under a segmented control or a tab bar, a row taking its sorted place, a page arriving, a theme hue or saturation set in code. `SCHEME_FADE` (240ms) for the whole scheme changing from light to dark or back. Pop-ups and menus reveal over `COMBO_REVEAL`. A new control picks one of these; it does not invent a fourth.
- **Ease out to arrive, ease in to leave.** Fast start, settling into the end value, for anything coming in; the reverse for anything going, so both ends of a motion sit against the control rather than drifting from it.
- **Animate the state, not the click.** A control notices its value changed while it renders — `ControlState::transition` and `blend` for two states, `tween` for a continuous value — so a change from a shortcut, a menu item, the command palette, the host's own code or the desktop switching to dark at sunset moves exactly as a click does. The same goes for what a host shows: `arriving` for content that changes, `fading_text` for words that do, `ControlState::palette` for the whole scheme.
- **Nothing animates in from nowhere.** The first time an element is seen it paints its end state. Rows joining a list that is already up fade in at their place; a list that has just appeared arrives whole, with whatever brought it — `ControlState::present` tells the two apart.
- **A slide that changes its mind bends.** A new target sets off from wherever the value is now, never from either end, so a toggle mid-turn reverses smoothly.
- **The hand is the motion.** A value under the pointer — a slider being dragged, a colour-pad marker, a tab being reordered — snaps to it (`ControlState::snap`). Only a value set from elsewhere glides. A thumb trailing the pointer reads as lag, not as polish; a dragged tab that lags the hand reads as a tab that will not come. The tab rides under the pointer from the point where it was grabbed, the others slide out of its way, and on release it slides the last few pixels home.
- **Cross-fade in sRGB.** `Palette::mix` and the blends inside controls use `color::lerp`, not the gamma-correct `color::mix`: half way between a light and a dark palette in linear light is a washed-out grey brighter than either, and the whole window flashes on its way from one to the other.
- **What can be measured unfolds; what cannot, fades.** A disclosure knows how tall its body was last time it was open, so it grows to that height and what is below moves down with it. A body that has never been open fades in, because a height that is guessed is worse than none.
- **Motion has to stop.** Everything is `Instant`-driven and finishes on its own. `ControlState::animating()` is how the host knows to keep asking for frames, and it is also where the frame is counted — see [Hosting](hosting.md#request-frames-for-animations). Nothing loops except `spinner`, which is indeterminate by definition and therefore the host's decision to keep on screen.
- **Look at it slowed down.** A slide is faster than a screenshot. `VAMPIR_SLOW_MOTION=8 tools/gallery.sh launch` runs the gallery with every animation eight times slower, and the footer says so; see [Contributing](../CONTRIBUTING.md#checks-and-expectations).
