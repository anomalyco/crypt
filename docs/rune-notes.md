# Rune notes

Facts gathered before building the desktop app. Paths under `rune/` are in the Rune repo at the pinned rev (checked out by Cargo under `~/.cargo/git/checkouts/rune-*/bc05f81`); `rune-desktop/` is OpenCode's Rune app.

## Rev

- Pinned: `bc05f817ed19488a10a6f1a928cc0521c1c70c75` on `dev`, the rev `rune-desktop/Cargo.toml` pins. The `dev` tip was `a538f2c7` on 2026-11-25; the pinned rev was taken because it is known to build with rune-desktop and is already in Cargo's cache.
- Apps must repeat Rune's `[patch.crates-io]` table (winit, wgpu-hal, parley_engine, accesskit_windows, accesskit_macos) at the same rev (`rune/crates/rune/README.md`, "Depending on Rune"). Toolchain 1.99.1 (`rune/rust-toolchain.toml`).

## How an app is structured and started

- State is a plain struct; `fn view(&S, &mut Cx<S>) -> El` builds the tree with `row()`, `col()`, `el()`, `text()`. Handlers (`on_press`, `on_press_tx`, `on_key`) run between frames with `&mut S`; the view runs again and the diff retargets springs (`rune/crates/rune/README.md`, "What exists").
- `AppSpec::new(title, size, init, view)` plus `scenes`, `poll`, `on_key`; `rune::App::new(spec).titlebar(..).chrome(..).run()` (`rune/crates/rune/src/tooling.rs`, `rune/examples/settings/src/main.rs`, `rune/crates/rune-kit/examples/shell.rs`).
- Reactivity: `memo(id, version, || el)` reuses a subtree until its version changes; `region(id, ..)` with `Tracked<T>` fields rebuilds only when a read cell was written (`rune/crates/rune/src/memo.rs`, `rune/crates/rune/src/tracked.rs`).
- Modes are explicit state machines: one `enum`, one `step(&mut State, Event) -> Effects`, timers as events (`rune/AGENTS.md` "State", `rune/crates/rune/README.md` "State machines", `rune-desktop/AGENTS.md`).
- Slow work starts after the first frame (`on_ready`); no file I/O on the UI thread (`rune/AGENTS.md` "Performance").

## rune-kit

- Components read semantic tokens from a `Kit` (`rune/crates/rune-kit/src/kit.rs`): `Palette` (layers, text, icon, border, hover, pressed, accent, status colours), `Type` (13/20 UI, 11 small, 14 body), `Radius`, `Motion` (snappy/default springs, no bounce), `Elevation`.
- Themes: `Kit::neutral(dark)` is Rune's built-in default, derived from `rune::tok` (`rune/crates/rune-kit/src/neutral.rs`; `rune/PLAN.md` §7 "The core ships one plain neutral default"). `rune-theme-opencode` is OpenCode's brand theme (`rune/themes/opencode`), used by rune-desktop and the kit gallery. `Kit::from_palette(PaletteSeed)` derives a kit from three colours.
- Components (`rune/crates/rune-kit/README.md`, `src/lib.rs`): Button (10 variants, `ControlSize` 16 to 36 pt), IconButton, Switch, Checkbox, Radio, SegmentedControl, TextInput, TextArea, Select, Combobox, PopupList, Menu and context menus, Popover, Tooltip, HoverCard, Dialog (modal, focus trap, restores focus), Toast and ToastRegion, ToastStack (a state machine), Keybind (keycaps), Badge, Divider, List, Accordion, Table and Tree (virtualised), Markdown, Diff, and the app shell (`shell::SplitView`, `Sidebar`, `SidebarRow`, `SidebarHeader`, `Toolbar`, `Page`, `WindowTitlebar`, `TabStrip`).
- Rune's own list rows: sidebar 28 pt one line, 40 pt two lines (`src/shell/sidebar.rs`), table 28 pt (`src/table.rs`), tree 24 pt (`src/tree/view.rs`). No density setting in the kit.
- Hover is instant (`hover_motion(INSTANT, INSTANT)`); `Kit::interactive(el)` gives an app's own element the kit rows' hover and press. Selection in a table is the accent at 20 to 24% alpha; a sidebar row's is `c.pressed`.
- Focus: `.focusable`, `.focus_group` (arrow roving), `.focus_ring`, `.modal`, `Tx::focus(key, ring)`. Accessibility through AccessKit on all three platforms, roles and names from the elements.
- Light and dark: `Cx::system_dark()`; the kit is rebuilt per appearance and colours retarget on a spring.
- Fonts: Inter is embedded by default (`embedded-fonts`); `Family::Named("System Font")` is SF on macOS (`rune/crates/rune/src/text/system_fonts/core_text.rs`).

## Long lists

- `El::virtual_rows(count, estimated_height, key, build)` on a `.growth(GrowthSpec)` stack that is the first child of a `.scroll(..)` viewport builds only rows near the viewport; rows need unique keys and padding instead of gaps (`rune/crates/rune/src/el/virtual_rows.rs`). `memo` inside a row keeps it across commits. `Tx::scroll_into_view(key)` reaches unbuilt rows. Table/Tree/Sidebar use it (100,000 rows at 0.4 ms a frame per the kit README).
- Hover via `El::hover` styles, not handlers, so a scroll commits nothing ("Smooth scrolling").

## Keyboard shortcuts and a command menu

- Key routing (`rune/crates/rune/README.md`, "Key routing"): IME, default button, `AppSpec::on_key` when nothing has focus, the focused field, focus navigation, the field's editor, then `on_key` again with `tx.focused()` naming the focused element. `El::on_key` handles keys inside a focused subtree.
- `Chord::parse("mod+k")` resolves ⌘ on macOS and Ctrl elsewhere; `KeyEvent::is_command('k')`; `Keybind` draws keycaps.
- There is no command-palette component in rune-kit at this rev (`rune/PLAN.md` §7 lists it as a component still to grow); rune-desktop builds its own over its command registry (`rune-desktop/apps/desktop/src/commands.rs`). A palette is a modal panel (`El::modal`) with a `TextInput` and rows.

## Title bars

- `App::titlebar(Titlebar::new(h))` (`rune/crates/rune/src/window/titlebar.rs`): macOS gets a full-size content view with the traffic lights in the band (or `Chrome::traffic_lights`); Windows loses the native caption and Rune draws minimize, maximize and close (46 pt each) over the trailing edge, with snap layouts; Linux keeps the native frame (`ChromeInsets` is zero). `Cx::chrome_insets()` and `Cx::titlebar_inset()` say what to keep clear; `.window_drag()` marks drag regions. Example: `rune/crates/rune/examples/custom_titlebar.rs`.
- On Linux Rune builds winit with `wayland-csd-adwaita-notitle` (`rune/crates/rune/Cargo.toml`): on Wayland the window gets an Adwaita-style client-side frame; on X11 the window manager's. rune-desktop keeps the native frame on Linux too (`rune-desktop/apps/desktop/src/view/chrome.rs`).
- `rune_kit::shell::SplitView` and `Toolbar` draw a 48 pt band that drags the window and clears the traffic lights.

## Running and capturing

- Run: `cargo run -p <app>`. rune-desktop's dev loop: `apps/desktop/scripts/dev.sh` (build, bundle with `scripts/mac-app`, relaunch), hot reload with `apps/desktop/scripts/hot.sh` over `scripts/rune-hot` and Rune's `hot` feature.
- Debug builds always take Rune's headless tooling (release builds need the `tooling` feature) (`rune/crates/rune/README.md`, "Agent tooling"): `--snap out.png --scene NAME --theme light|dark --size WxH --scale 2` renders a frame with the same renderer and no window; `--list-scenes`; `--script s.json` replays `tap`, `key`, `type` events on a virtual clock, combined with `--snap --at T`; `--tree` dumps elements and the accessibility tree. Scenes are `AppSpec::scenes`, named closures over the initial state. `App::playground` adds a story book (⌘⇧D).

## What Rune can't do yet that a mail client needs

- Render sender HTML: no HTML or CSS engine. rune-desktop embeds Chromium through a CEF sidecar (`rune-desktop/crates/browser-pane`, `apps/browser-engine`), which is out of scope here.
- A merged GNOME header bar on Linux: the native frame stays, so the app's toolbar sits below it.
- Native pop-up menus only on macOS and Windows (`popup_menu_supported()`); tooltips are drawn by Rune off macOS.
- No command palette or density setting in the kit (see above).

## For upstream (found building the Mac app; each can be filed as it stands)

Paths are in `rune/crates/rune/` at the revision in Cargo.lock (bc05f81).

- **A shown window whose drawable is refused polls every 2 s.** On a locked screen (and while the displays sleep), each draw gets no drawable. `Host::missed_frame` (`src/window/draw.rs`) backs off to `OCCLUDED_MAX` (2 s, `src/window/pacing.rs`) and on every retry runs `covered_step` → `Runtime::covered_wake` → `hidden_wake` → `poll_hidden` (`src/runtime/frame.rs`), so the app's `poll` runs every 2 s with nothing due. Measured on the Mac Studio: `poll` every 2.0 s while locked; once a minute (the app's own clock timer) with the window closed. The change, in `missed_frame`, run the step only when this frame had a reason beyond the retry itself:
  ```rust
  // was: if !stepped { covered_step(&mut self.rt); }
  let woken = self.rt.has_pending_input() || self.rt.timer_due(now) || self.rt.take_wake();
  if !stepped && (missed != Missed::Occluded || woken) { covered_step(&mut self.rt); }
  ```
  The three accessors are what the frame already knows: queued input, a `wake_at`/`wake_after` deadline passed, and an `AppHandle::wake` since the last step. Better still on macOS, stop retrying on `NSWorkspaceScreensDidSleepNotification` and the distributed `com.apple.screenIsLocked`, and draw once on `…DidWake`/`com.apple.screenIsUnlocked`.
- **A quit that can be held back.** `should_terminate` (`src/quit/mac.rs`) always answers `NSTerminateNow`, so an app can't ask "Your draft couldn't be saved: Keep Writing / Quit Anyway" when the Dock, logout or shutdown quits it (only its own ⌘Q item can). The change:
  - An `App::on_quit_request(|s, tx| -> QuitReply)` hook. `should_terminate` returns `NSTerminateLater` (2) when it says `Later`, or `NSTerminateCancel` (0) when it says `Cancel`.
  - `AppHandle::reply_to_quit(bool)` calls `[NSApp replyToApplicationShouldTerminate:]` once the app has asked.
  - With no hook, `NSTerminateNow` as today.
- **Services on selected text.** The Services menu (Look Up, Translate, a note, a search) acts on the first responder, the window's `WinitView`. `hook_view_class` (`src/native_menu/standard_macos.rs`) adds only the standard Edit actions. The change, in the same place:
  - Add `validRequestorForSendType:returnType:`, returning the view when the send type is `NSPasteboardTypeString`, the return type is nil, and the focused selection is non-empty (`Selectable::selected_text`, `src/runtime/selection/selectable.rs`); otherwise nil.
  - Add `writeSelectionToPasteboard:types:`, writing that text and returning YES.
  - Call `[NSApp registerServicesMenuSendTypes:@[NSPasteboardTypeString] returnTypes:@[]]` once at startup.
- **The share picker.** No `NSSharingServicePicker`. The ask: `Tx::share(items, anchor_key)` with items of text, URLs or file paths, shown from the element's frame (`showRelativeToRect:ofView:preferredEdge:` on the content view), on macOS; elsewhere false. A mail app would share a message as an `.eml` file or a link.
- **File promises for `drag_out`.** `DragItem::file` (`src/drag_out/mod.rs`) needs the file to exist when the drag starts, since `pasteboard_items` in `src/drag_out/macos.rs` writes file URLs. The ask: `DragItem::promise(name, uti, |dir| -> io::Result<PathBuf>)`, backed by an `NSFilePromiseProvider` whose delegate writes the file into the drop folder Finder or Notes chooses, on a background queue. A conversation dragged to Finder then becomes `.eml` files written only on drop.
- **A painted tile is held twice on the CPU.** `Pixels::set` keeps the frame's RGBA in `Frame.rgba` (`src/image/pixels.rs`). `ImageAtlas::place` then copies it into an atlas page's CPU buffer (`ImageAtlas.pages[].data`). `Renderer::upload_images` (`src/render/upload.rs`) writes the dirty rows of that buffer to the GPU texture and keeps it, only to upload again after a lost device. A formatted message's 512 pt tile at 2× is about 5 MB, so each visible tile costs 10 MB on the CPU and 5 on the GPU (the HTML agent's profile: about 25 MB of the open conversation's tiles in the atlas and Metal buffers, besides the `Pixels`). The change: after `write_rows` has uploaded a page's dirty rows, free `page.data` (keep its size), and on `staging.lost()` rebuild the page from the `Pixels` it holds (each slot knows its `Pixels` id and frame generation). Or the other way round, let `Pixels` drop its `rgba` once every atlas holding it has the current generation. Either removes one copy per tile.
- **A headless run carries about 430 MB of graphics with HTML off.** Measured on the Mac Studio (release build, Rune tooling, `--realtime --fps 120 --size 1280x820`, `INBOX_HTML_OFF=1`, demo-sized mail, 15 s in): RSS 59 MB but `phys_footprint` 473 MB, of which `footprint` puts 340 MB in "Owned physical footprint (unmapped) (graphics)" and 93 MB in "IOAccelerator (graphics)". The HTML agent saw 359 MB the same way. A 1280×820 window at 2× is 8 MB per BGRA surface, so this is dozens of surfaces' worth, held while nothing draws. The ask: find the owner (a Metal capture of one headless frame, or `footprint -v` against the allocations headless makes: the offscreen targets in `src/tooling/headless.rs`, the readback buffers for `--snap`/`--trace`, the staging belt in `src/render/upload.rs`, the layer caches). A native window should hold its drawables and atlas, nothing near this. Until then, a headless run's footprint can't be compared with an app's, and memory tests should read RSS and malloc's regions (`vmmap --summary`) instead.
- **Menu actions dropped while the bar changes.** In `crates/rune/src/native_menu/mod.rs`, `enqueue` drops a menu item's action without a word in two places. When the item fired from a bar older than the app's current items (`if expected.is_some_and(|r| r != revision) { return Ok(()); }`, l. 218), and when `set_menu` ran again between the press and the action's turn (`|| state.revision.current() != revision { return; }` in the queued update, l. 226). The `keys_first` path goes through the same `enqueue` after the window passes on the key (`standard_macos::defer_key` from `MenuTarget::perform` in `native_menu/macos.rs`). An app that rebuilds its bar as its state changes loses whatever key or click lands in that moment: in Inbox, ⌘Q right after a bulk archive did nothing (Mac round 11), and so could ⌘W, ⌘P or ⌘, after a sync page or a selection change. The change, in `enqueue`:
  - drop neither check;
  - at the action's turn, look the item up by its `id` in the current items, and run its action if it is there and enabled;
  - if it is gone or disabled, call a new `App::on_menu_refused(|s, tx, id|)` (default: `NSBeep()`, what AppKit does for a dimmed item's key), never return silently.
  - Ids are stable across `set_menu` (the app gives them), so a revision isn't needed to find the right item; what it protected against, running an item that no longer exists, is the "gone" case above.

  Until then Inbox keeps its own key equivalents from the menu bar (`crates/inbox-mac/src/keys.rs`, `apps/desktop/src/native/keys.rs`, Mac round 12): a local key-down monitor takes each ⌘ or ⌃ chord the menus own while the app's window has the keys, and runs it on the app's queue (`AppHandle::update`). At its turn the chord goes to the window's key handling, then to the item as built at that turn, else a beep. Clicks on menu items still go through `enqueue`.

- **A third ⌃⌘F during one full-screen animation undoes itself.** `toggle_full_screen` (`src/window/chrome.rs`) asks for the opposite of `window.fullscreen()`. During an animation winit's macOS delegate (`vendor/winit/src/platform_impl/macos/window_delegate.rs`, `set_fullscreen`) keeps the request as `target_fullscreen` and applies it at `windowDidEnter/ExitFullScreen`, but `fullscreen()` still answers the state before the animation. So a second press is right (it asks for the opposite of where the window is going), and a third repeats the second instead of toggling back. The change: toggle against the target while one is pending (Rune keeping the last state it asked for until the window reports it, or winit exposing `target_fullscreen`). Seen in Mac round 13 reading the code; two presses, the common case, end where the person asked.

## What a keystroke costs in a long message (round 13)

Measured on the Mac Studio: release build with `--features rune/tooling,rune/frame-profile`, `RUNE_FRAME_LOG`, `--realtime --fps 120 --scale 2`, 150 characters typed at the end of a pasted draft (`qa/wire/keycost.py`). Paths are in `rune/crates/rune/src/` at bc05f81.

- **The body is already laid out one paragraph at a time.** The composer's body calls `El::dir_by_paragraph`, so a multi-line field takes `TextSystem::layout_text` → `lay_out_paragraphs` (`text/paragraphs.rs`) and a keystroke shapes only the paragraph it's in (`shaped` is 0.6 a typing frame at any length). One editor, one caret, one selection across paragraphs.
- **The cost follows the length of the paragraph being edited, not the message.** 20,000 characters in 97 paragraphs: p95 1.7 ms a keystroke. In one paragraph: 1,000 → 1.5 ms, 2,000 → 2.0, 5,000 → 3.8, 10,000 → 6.1, 20,000 → 10.2. About 0.5 ms per 1,000 characters of the edited paragraph; a 120 Hz frame (8.33 ms) is first missed at about 15,000 characters in one paragraph, a 60 Hz frame not by 20,000.
- **Where the time goes** (`sample` during typing, 20,000 characters in one paragraph): taffy's leaf measure → `text::paragraphs::TextSystem::layout_text` → `text::TextSystem::layout_keyed` (`text.rs`) → Parley `RangedBuilder::build` → `shape_text` → harfrust `shape_with_plan` → `GlyphMetrics::populate_advance_widths` → read-fonts `Hvar::advance_width_delta` → `ItemVariationStore::compute_delta`. About 40% of the layout's samples (248 of 651) are the variable font's advance-width deltas, worked out again for every glyph of the paragraph on every keystroke.
- **What an incremental layout needs, for Rune's owner:**
  - In `layout_keyed`, shape a changed paragraph by segment: keep the shaped runs before and after the edit (Parley's `shape_text` takes the whole paragraph today) and break lines again from the first changed line.
  - Or, cheaper and wider: cache HVAR advance deltas per glyph for a font instance (location), so `populate_advance_widths` stops recomputing them for each shape.
- **Meanwhile, without touching Rune:** nothing is needed for ordinary mail. Paragraphs in mail are short, and the composer already gets per-paragraph layout with selection across paragraphs intact. A field per paragraph would add nothing. The case that is felt is one paragraph past about 15,000 characters (a pasted log), and only on a 120 Hz display.
- **Correction to round 12:** round 12 reported that every keystroke laid out the whole message because the layout cache is keyed by a hash of the whole text. That was wrong. Its long draft (`frames.py`) had only 3 paragraphs of about 7,000 characters each, because its paragraph break almost never fired, so it measured paragraph length.

## Found while building

- The cyan rectangle around the traffic lights in headless captures is Rune's capture harness, not the app: `--chrome` paints the three lights where macOS puts them and outlines in cyan, 4 pt outside them, the zone it checks for overlapping elements (`paint_traffic_lights` in `rune/crates/rune/src/tooling/headless.rs`), on every frame it writes, `--snap` and `--video` alike. There's no switch for the outline alone: leave `--chrome` off for demo captures (no lights are drawn then) or crop the top-left corner; keep it for layout checks, where it also lists elements overlapping the lights.
- A window can't be screen-captured while the Mac's display sleeps (`screencapture -l` fails, and the display link logs -6661); Rune's headless `--snap` and `--script` were used for every image and keyboard check instead.
- `Tx::scroll_into_view` key paths start at the nearest keyed ancestor: a virtual row under `message-rows` is `message-rows/t0042`, not `message-list/t0042`.
- `TextArea` defaults to 280 pt wide; `.width(None)` lets it fill.
- In `Kit::neutral`'s light theme the compact `Switch` draws a white knob on a white track when off, so the settings use a segmented control for on and off.
- A `memo` whose id differs from its root's key renames the root (debug builds warn); give them the same name.

## A panic boundary per subtree (for Rune's owner; reader round 17)

**Why:** a mail client draws text and pages that strangers wrote. The app now catches a panic in its own per-message work and shows that one message as "This message couldn't be shown":
- building a message's elements;
- find, print and preparing its HTML;
- since round 17, the HTML view's tile painting, layout, hit testing, selection and keys, all guarded where the app registers them.

**What only Rune can catch:**
- its own layout (taffy, `runtime/anchor.rs`, `runtime/frame.rs` `Runtime::frame`);
- text shaping and line breaking of an element's string (parley, `runtime/font_families.rs`, `text.rs`);
- glyph and path paint (`runtime/paint/`);
- the dispatch of input to handlers (`runtime/input/`, `runtime/interaction.rs`);
- virtual-row builders, called during the commit (`runtime/commit.rs`).

A panic in any of these from a message's content closes the app. Two panics of that class have been found in the reader's own code already (byte slices inside a character, a Kelvin sign), so Rune's text code meeting the same strings is a real exposure.

**What would close it:** an opt-in boundary on an element, for example `El::panic_boundary(id, fallback: fn() -> El)`. For that subtree, Rune would:
1. **Catch** (`catch_unwind`) around everything it does for the subtree in a frame: build-time builders (virtual rows, lazy children), layout of its nodes, text shaping of its text, paint of its instances, and each handler call (press, key, drag, pointer, scroll, layout callbacks) whose target is inside it.
2. **Leave its own state whole when it catches:** drop the subtree's nodes, cached layout, text layouts, paint instances, memo entries and layer caches, and leave its tree, layout tree, `SCOPES` stack (already popped on unwind: `memo.rs` test `a_view_panicking_inside_a_memo_leaves_no_scope_for_the_next_build`), focus, hover and drag state as if the subtree had been removed. That needs the commit, layout and paint passes to hold no borrow or half-written buffer across the subtree's work, or to do that work in a scratch area merged on success.
3. **Replace it with the fallback:** draw `fallback()` in its place from the next frame, at the same key, without asking the app to rebuild. Keep the fallback until the app gives the boundary a new id (a new message), so a subtree that panics in layout isn't laid out again every frame.
4. **Tell the app:** a callback `on_panic(id, place)` (or a value the app reads after the frame), so it can mark the message ("couldn't be shown", Show original) and write its report.
5. **Leave the panic hook to the app:** set nothing global except a "caught" flag the hook can read (as the app does with its own `catching()`), so the app's hook can tell a caught panic from a real one and show no alert. A second panic while one unwinds must not count as caught.
6. **Make it testable:** a debug-only way to inject a panic into a boundary's layout, shaping, paint and handlers, so an app can prove its fallback headless.

**Out of scope:** panics in Rune's own frame loop outside any boundary, and GPU or driver failures, still end the app as now.
