# Architecture

This document describes the internal architecture of lazyide for contributors who want to understand or modify the codebase.

## Module Structure

```
src/
  main.rs              Entry point (3 lines, calls lazyide::run())
  lib.rs               Terminal lifecycle, main event loop, setup command
  app.rs               App struct definition (all application state)
  app/
    core.rs            Constructor, persistence, autosave, fs polling, fold helpers
    input.rs           Top-level key/mouse event dispatch
    input_handlers.rs  Modal/menu/context handlers, run_key_action() dispatcher
    editor.rs          File open/save/close, clipboard, fold, scroll, comment, dedent
    file_tree.rs       Tree build, navigation, file create/rename/delete
    lsp.rs             LSP lifecycle, completion, diagnostics, go-to-definition
    search.rs          Find/replace in file, project search (ripgrep; notebooks searched by projected cell text)
    git_diff.rs        Diff view open/scroll/hunk keys, base toggle, mark/clear baseline, next/previous change jumps
    panes.rs           Two-pane split: swap-based focus, split/close/move, layout, divider drag
    notebook_cmds.rs   Notebook commands: next/previous cell, insert cell, toggle code/markdown, clear outputs
    notebook_io.rs     Notebook tabs: save (rebuild + token insertion), watcher reload/adopt/conflict, autosave token sidecar, reopen as raw/notebook
    notebook_run.rs    Run notebook / Stop run: nbconvert child process, result classification
  ui/
    mod.rs             Main draw() function (layout, tree pane, tab row, editor pane)
    status_bar.rs      Structured status bar (mode, branch, breadcrumbs + notebook cell summary, cursor, diagnostics)
    overlays.rs        Overlays: command palette, theme browser, help, prompts, etc.
    helpers.rs         UI utilities (centered_rect, label helpers, indent guides, horizontal span clipping, render_scroll_list for the picker lists)
  keybinds.rs          KeyAction enum, KeyBind, KeyBindings, JSON load/save
  baseline.rs          Diff baseline: working-tree snapshot commit under refs/worktree/lazyide/baseline (mark/clear/exists)
  diff.rs              Unified diff -> side-by-side rows (FileDiff/DiffRow), diff vs HEAD or baseline (DiffBase), change-jump helper
  minimap.rs           Minimap math: lines per row, bar width, centered scroll
  notebook.rs          Jupyter .ipynb projection to percent-format cell text, identity tokens, raw-value writer (fixtures in notebook/testdata/)
  types.rs             Focus, PendingAction, PromptMode, CommandAction enums
  tab.rs               Tab struct (incl. editor_scroll_col for horizontal scroll), FoldRange, ProjectSearchHit, GitLineStatus, GitFileStatus, GitChangeSummary
  tree_item.rs         TreeItem struct
  theme.rs             Theme structs, color parsing, theme loading
  syntax.rs            SyntaxLang, highlight_line(), keyword lists
  lsp_client.rs        LspClient (JSON-RPC over stdin/stdout), rust-analyzer spawning
  persistence.rs       PersistedState, state file paths, autosave paths (+ notebook `.nbtokens` sidecar)
  util.rs              Fold computation, fuzzy scoring, path helpers, geometry, git diff/status parsing
```

## Key Design Decisions

**Single App struct, split `impl` blocks.** All application state lives in one `App` struct defined in `app.rs`. Methods are spread across `app/*.rs` files using Rust's multiple-impl-block feature. This avoids borrow checker issues that arise when sub-state structs have their own `&mut self` methods needing cross-access.

**Picker lists scroll through one helper.** The command palette, theme picker, Quick Open and search results each keep a ratatui `ListState` on `App` (`menu_list`, `theme_list`, `file_picker_list`, `search_results_list`). `ui/helpers.rs::render_scroll_list` selects the current row (ratatui then keeps it in view), clamps a stale offset when the list shrank, and draws a `Scrollbar` on the block's right border when the list is longer than its window. The scrollbar only shows position; it takes no mouse input. Mouse handlers map a click with `App::clicked_list_row`, which adds the list's scroll offset and ignores the border rows and columns (so a click on the scrollbar selects nothing). The keybind editor has its own older scrolling. The help overlay is a wrapped `Paragraph`, not a list: it scrolls by wrapped lines (`App::help_scroll`; keys move it freely and `render_help` clamps it each draw with `Paragraph::line_count`, which needs ratatui's `unstable-rendered-line-info` feature).

**Two editor panes via state swap.** The focused pane's tab group is `App::tabs` / `App::active_tab` plus its geometry (`editor_rect`, `tab_bar_rect`, `tab_rects`, `wrap_width_cache`). The other pane keeps the same fields in `App::other_pane: Option<Pane>`. `focus_other_pane()` swaps them, so the 180+ call sites that operate on "the active tab" never learn about panes. Rendering draws the other pane through the same `render_editor_pane()` by swapping in, drawing with `focused = false`, and swapping back. A file is open in one pane at a time; the few paths that must see every tab (autosave, git refresh, LSP diagnostics, rename retargeting, dirty check, wrap rebuild) use `all_tabs()` / `all_tabs_mut()`.

**UI never mutates state.** The `draw()` function and all `render_*` functions in `ui/` take `&App` (or clone data from it) and only write to the `Frame`. State mutations happen exclusively in `app/` methods.

**Keybindings are data-driven.** ~40 actions are defined in the `KeyAction` enum. Default key mappings are in `KeyBindings::defaults()`. User overrides layer on top from `~/.config/lazyide/keybinds.json`. The `lookup()` method resolves a `KeyEvent` to a `KeyAction` in two passes: first requiring modifiers (including Shift on character keys) to match exactly, then falling back to a lenient match that ignores Shift, so `ctrl+shift+f` and `ctrl+f` stay distinct in terminals that report Shift while a stray uppercase still hits the plain binding.

## Untitled buffers and first save

`Tab::untitled` distinguishes memory-only buffers from named files; its `path` remains empty and `App::open_path` returns None until first save. Editing/find/replace use tab presence instead of path presence. Filesystem reload, Git refresh, autosave/recovery and recently-closed-file history skip untitled buffers.

Saving returns `SaveOutcome::Deferred` and opens `PromptMode::SaveUntitled { then_close }`. This prompt is rendered inline at the bottom-left, not as a centered overlay. `status_bar_rows` reserves its row until it is dismissed, even after the slim-mode message TTL expires. A visible status bar renders in the remaining space to the right; in hidden/slim mode only the input is shown. Prompt cursor positions are UTF-8 byte boundaries; rendering/mouse placement uses display columns and horizontal scrolling for long filenames. Bracketed paste goes into the prompt rather than the editor buffer.

`save_untitled_as` creates a new file without overwriting, writes the buffer, then adopts the path, updates syntax/LSP and normal save state, and closes only when `then_close` was requested. Errors keep both the buffer and the entered name intact. No temporary disk file or state-file setting is created. The normal close confirmation handles unsaved edits; discard/cancel never creates a file.

## Saving text files

`save_file` re-reads the disk before a plain-text write. If the disk differs from both `open_disk_snapshot` (the last text we loaded, saved or acknowledged) and the content about to be written, it does not write: a dirty tab gets the conflict prompt (`conflict_disk_text`), and a clean tab reloads the disk version. The watcher covers only `root` (and does not run after a blank start until the Files pane is shown) and is debounced, so this check is the only guard for a file outside the root (a second startup file in another directory, or an Untitled buffer saved to an absolute path). `K`/`D`/`Esc` on the conflict prompt record the disk text in `open_disk_snapshot`, so the next save overwrites it as chosen. Notebook saves do the same check in `save_notebook()`.

## Recently closed files

`App::closed_files` is a session-only, deduplicated stack of up to 20 paths from explicit tab closes. `close_tab_at` records the path, then delegates to `close_tab_without_history`; preview replacement, deletion, external-removal cleanup and rename-induced mode reloads use the latter directly. File-tree renames/moves retarget history paths. The global `ReopenClosedFile` action (defaults `Ctrl+Shift+W` and `Alt+T`, the latter for terminals that report `Ctrl+Shift+W` as `Ctrl+W`; configurable as `reopen_closed_file`, also in the palette) pops a path and reuses `open_file`, restoring the saved disk contents as an active regular tab. An existing tab is reused, moving it from the other pane if needed so the currently focused pane remains focused. Unavailable entries report the normal open error and are consumed, so another invocation can reach older entries. No buffers, discarded edits, or undo histories are retained.

## Startup paths

`lib.rs::run()` accepts one directory or up to two existing files; no arguments starts blank: `startup_blank` builds the app with `App::without_workspace`, hides the Files pane and adds a focused Untitled buffer. The current directory becomes `root` (the base for relative save names) but is not read. `App::toggle_files_view` calls `App::load_workspace` (tree, git state, recursive watcher, missing-tool check) the first time the pane is shown; `App::new` calls it at once for every other launch. Until then `run_key_action` refuses New File and the tree actions, and there is no watcher, so the disk check in `save_file` is the only guard against external changes. The first save still triggers one refresh of the top-level tree and git state. `-n`/`--new` must come first and takes at most one directory: `startup_new_buffer` opens that directory (default: the current one) with the Files pane and adds a focused Untitled buffer; a file argument is refused. The opened directory is the root for relative save paths. OS-native arguments keep non-UTF-8 filenames usable. `parse_startup_args` returns the paths, the `-vsplit` flag and the `-n` flag, and accepts `-vsplit` only after exactly two filenames. `resolve_startup_path` makes a relative path absolute without resolving symlinks. Directories become the app root; files use the first file's parent as root and open through normal `App::open_file` calls, retaining syntax, notebook/recovery handling and editor focus. Two paths must be different files (canonical paths reject aliases of the same file). They open in argument order with the second focused. For `-vsplit`, `split_pane(Vertical)` and `move_tab_to_other_pane` place the first file on the left and the second on the right. Resolution and initial file I/O happen before terminal setup, and a rejected binary in a two-file launch fails instead of leaving a partial layout. Missing paths are errors, not requests to create files.

## Event Loop

```
lib.rs: run_app()
  loop {
    app.poll_lsp()          // Check for LSP responses (non-blocking)
    app.poll_fs_changes()   // Check file watcher (debounced 120ms)
    app.poll_autosave()     // Write dirty buffers every 2s
    terminal.draw(|f| draw(&mut app, f))  // Render frame
    if app.quit { break }
    event::poll(100ms)      // Wait for terminal event
      Key  -> app.handle_key(key)
      Mouse -> app.handle_mouse(mouse)
  }
```

## Input Routing

`handle_key()` in `app/input.rs` routes events top-to-bottom by priority:

1. **Modal overlays** (keybind editor, file picker, prompts, completion, search results, context menus, theme browser, command palette, help) — first open modal wins
2. **Pending actions** (`PendingAction`: quit confirmation, close prompt, delete confirmation, notebook reformat prompt)
3. **Global keybinds** — `keybinds.lookup(key, Global)` -> `run_key_action()`
4. **Non-remappable keys** (Esc, Tab for focus switch, Delete in tree)
5. **Focus-specific** — `Focus::Tree` -> `handle_tree_key()`, `Focus::Editor` -> `handle_editor_key()`

The notebook keys (`KeyAction::is_notebook_only()`: next/previous cell, insert cell) run only on a notebook tab. On any other tab `handle_editor_key()` skips them and the key goes on to the textarea, as if unbound. They are last in `KeyAction::all()`, so a user binding on the same key wins the lookup.

Every pending action has key handling in `handle_pending_key()` (`app/input_handlers.rs`) and a status hint in `util::pending_hint`. The modal ones (close prompt, delete, notebook reformat) also have a dialog in `ui/overlays.rs` and are mouse modals in `handle_mouse()` (a click outside cancels them). Quit is status-only: no dialog and no mouse modal.

**Save flow.** `save_file()` returns `SaveOutcome`: `Saved` (the buffer is on disk), `Deferred` (nothing written yet; a prompt asks first) or `Failed` (nothing written, including "No file open"; the status says why). I/O errors stay `Err`. The Save key and the palette Save only save. The close prompt (Enter / Ctrl+S) goes through `save_and_close_file()`, which closes the tab only on `Saved`; on `Deferred` it sets `then_close` on the pending `NotebookReformat` prompt. That prompt asks before a save changes a notebook's JSON whitespace: `y` sets the tab's `reformat_confirmed` (kept for the tab's lifetime), saves, and closes only if `then_close` and the save returned `Saved`; `n` / Esc leaves the tab open and dirty.

**Run notebook.** `run_notebook()` (palette only) refuses a non-notebook or dirty tab and a second run for the same path, records the disk digest, and spawns `nbconvert_command()` (program from `App::jupyter_cmd`, `["jupyter"]` by default; tests swap in a fake script). The `Child` lives in `App::notebook_runs`, not on the tab, so a run outlives its tab; a thread drains stderr. `poll_notebook_runs()` in the event loop calls `try_wait()` and classifies the exit: stopped (delete the temp file), non-zero (last stderr line, delete the temp file), success with an unchanged disk digest (rename `.<name>.lazyide-run.ipynb` over the notebook; the fs watcher then reloads it), or success with a changed digest (atomically keep it at the first name that can be created without replacement: `<name>.executed.ipynb`, `<name>.executed-2.ipynb`, ...; `keep_as_unused_executed()`). `stop_notebook_run()` stops the active tab's run, or the only run; with several runs and none for the active tab it only reports that. File-tree rename and move retarget active runs (`retarget_notebook_runs()`). The success status reads `error_cells()` from the written file, never the exit code. `App::drop` kills active runs.

**Rename and notebook mode.** A tab's notebook mode (`tab.notebook.is_some()`) is decided when the file opens. Before a tree rename touches disk, `tabs_changing_notebook_mode()` finds open tabs (both panes) at or under the target whose mode the new name would change (to or from an `.ipynb` extension, case-insensitive; `.ipynb` to `.ipynb` keeps the mode). If any is dirty, the rename is refused with "Save <name> before renaming". After the rename, the affected clean tabs are closed and reopened in the same pane and slot, keeping the active tab and focus. Move keeps the file name, so it never changes the mode.

**Notebook data flow.** `notebook.rs` is pure (no `App`, no filesystem); `app/notebook_io.rs` wires it in, and every branch is gated on `tab.notebook.is_some()`, never on the extension.
- *Open*: `open_file_as` calls `notebook::project()` for a `.ipynb`. `Ok(doc)` puts `doc.projected_text()` in the editor and the doc on the tab; `Err` opens the raw JSON with the status "Opened x.ipynb as raw JSON: <reason>". For a notebook tab, `open_disk_snapshot` holds the raw file text (the conflict paths compare raw bytes, not buffer text).
- *Save*: `save_file` -> `save_notebook()` first repeats the watcher reconciliation against the current disk bytes, so a save during watcher debounce adopts an outputs-only update or opens the structural conflict prompt instead of overwriting it. It then runs `notebook::rebuild(doc, buffer)`. A malformed marker returns `Failed`. A real save of a notebook whose layout is not canonical returns `Deferred` with the `NotebookReformat` prompt unless `reformat_confirmed`. Otherwise it writes the bytes (a no-op rebuild is written only when the user already chose to keep the local version of different disk bytes), calls `doc.commit_save()`, and puts tokens on the marker lines of new cells (`new_tokens` appended, `replaced_tokens` for later copies of a duplicated token, a marker line for text above the first marker) through the `TextArea` editing API, restoring cursor and selection. Undo history is kept.
- *Watcher*: change detection uses the raw-bytes digest (`doc.disk_digest()`), so our own save never reloads or conflicts. A pristine tab re-projects the disk; if the text is the same (only outputs/metadata changed) it keeps the buffer and its tokens. A dirty tab adopts an outputs-only change (`outputs_only_change` / `adopt_disk_outputs`), otherwise it raises the conflict prompt with the raw disk JSON in `conflict_disk_text`. An outputs-only result just written by **Notebook: Run all** keeps the run completion status instead of replacing it with the generic disk-update status. `R` re-projects it with fresh tokens; `K`/`D`/`Esc` keep the old doc as the save base and record the disk text in `open_disk_snapshot`, so that version does not prompt again and the next save overwrites it. Because `poll_fs_changes()` reconciles only the active tab, `reconcile_activated_notebook()` repeats it when a notebook tab becomes active (`switch_to_tab`, `focus_other_pane`, `close_tab_at`, `close_pane`); it is a no-op on raw tabs.
- *Autosave*: next to `<autosave>` a notebook tab writes `<autosave>.nbtokens` (`{disk_digest, tokens}`), removed with the autosave. Recovery adopts those tokens when the digest matches the file; otherwise it runs `strip_tokens()` on the recovered text (all cells new) and sets `recovery_tokens_stale`, which the recovery prompt shows. The sidecar also marks the autosave's view: `check_recovery_for_open_file()` offers an autosave only when sidecar presence matches the tab (notebook tab: sidecar; raw tab: none); on a mismatch it sets a status, keeps both files and sets `Tab::keep_autosave`, so that tab never autosaves, clears or deletes them. A raw autosave of an `.ipynb` removes a stale sidecar.
- *Search*: project search lists notebooks case-insensitively with `rg --files --iglob '*.ipynb'`; when that list is non-empty, the ordinary search excludes them with `--iglob '!*.ipynb'` and searches each projected notebook separately. Generated marker rows are blanked and any hits on those rows are discarded. If the list is empty, the pre-notebook search command runs unchanged.
- *Reopen*: the palette commands "Reopen as raw JSON" / "Reopen as notebook" switch a clean tab's mode in place.
- *Palette*: `refresh_menu_results()` lists the notebook commands and "Reopen as raw JSON" only on a notebook tab, "Reopen as notebook" only on a raw tab with an `.ipynb` path (`notebook_io::is_ipynb_path`), and "Notebook: Stop run" also while a run is active. On any other tab the palette is the pre-notebook list.

Inside `handle_editor_key()`, editor-scoped keybinds are checked before falling through to `tui_textarea::Input` for basic text editing (arrow keys, typing characters, etc.).

Up and Down (plain or with Shift) are the exception when word wrap is on or the tab has a folded block: `App::move_cursor_visual(down, select)` moves one displayed row through `Tab::visible_rows_map`, the same map the renderer draws from, so the cursor skips lines hidden inside a fold. It keeps the cursor's column within the displayed row, so a move between wrapped rows of one line goes straight up or down. Plain Up/Down run before the keybind lookup; Shift+Up/Down run only when no keybind claims the key. With no fold and wrap off, the keys go to the text area as before. A cursor move the text area makes itself (Left, Right, word moves) is followed by `App::move_cursor_out_of_fold(before)`: if the cursor landed on a hidden line, it carries on in the same direction to the next displayed line. On a folded header `sync_editor_scroll_col()` keeps the cursor left of the fold marker (`ui::FOLD_MARKER_WIDTH`).

**The cursor is never on a hidden line.** Three rules keep this true:

- Arrow keys and other text-area moves skip folds (above). They never unfold.
- A fold command that would hide the cursor moves it to the fold's header: `toggle_fold_at_row` (gutter click), `fold_current_block` and `fold_all` call `move_cursor_to_fold_header()` after `rebuild_visible_rows()`. The header is the nearest displayed line above the cursor in `visible_rows_map`, so with nested folds it is the outermost folded header.
- Everything else is caught by `App::reveal_cursor()`, the first call in `draw()`: if a folded range hides the cursor's line, it unfolds every such range (nested ones too; other folds stay), rebuilds the row map and scrolls to the cursor. This covers moves that jump to a given line (go to line, find and find next, project search result, go to definition, diff change jumps, `Ctrl+End`, undo/redo, notebook cell jumps) and edits that put the cursor inside a folded block (Enter at the end of a folded header, Backspace at the start of the line after a fold). A new jump needs no fold code. A jump to a folded header itself keeps the fold.

`reveal_cursor()` acts on the focused pane's active tab only: the cursor of the other pane, or of a background tab, moves only while that tab is active.

## Rendering Pipeline

`draw()` in `ui/mod.rs` builds the frame in layers:

```
1. Layout         2-row vertical: main content | status bar. The status bar's
                  height is `status_bar::status_bar_rows(app, now)`: 1, or in
                  slim mode (`App::slim_mode`, F8, persisted in state.json as
                  `slim_mode`) 0 unless a status message is younger than
                  `SLIM_MESSAGE_TTL` (3 s). There is no top bar.
2. Main split     If file tree open: [tree | editor], else [editor]. The first
                  column of the editor column is the draggable divider
                  (`divider_rect`), drawn as the tree's right border in the
                  tree's focus color. When split, the editor column is divided
                  by `App::pane_layout` (ratio in `split_ratio`) and each pane
                  renders its own tab row + code. The panes have no border, so
                  `draw()` draws the drag handle (`split_divider_rect`): the
                  second pane's first column (vertical split) or a row of its
                  own under the upper pane (horizontal split).
3. Files header   The tree block's top border: the project folder name
                  ("Files" in slim mode or for a root with no name), cut with
                  `status_bar::fit_end` to the cells left of the `[+][-]`
                  buttons. The cut is computed in `draw()` from the pane width.
4. File tree      ListWidget with TreeItem names, indent by depth. Borders on
                  the top and left only; rows fill the pane below the header
                  Files colored by git status (theme git_modified/git_added,
                  untracked=muted), directories inherit highest child status
5. Tab bar        Its own row above the code: active tab underlined in
                  the accent color, × close buttons, ● dirty marker, click rects
                  stored in app.tab_rects / app.tab_bar_rect
6. Editor         Line-by-line rendering with no border and no padding.
                  `App::editor_inner_rect` is the pane minus its first column
                  (the divider, or a blank margin) and minus the minimap
                  column when App::minimap_shown(). Handlers read the viewport
                  height from it. The gutter is `App::gutter_layout()`
                  wide (11 cells by default):
                    - Line number (right-aligned in the cells left over)
                    - Fold indicator (triangle, 2 chars)
                    - Diagnostic marker (colored dot, 1 char)
                    - Git marker (+/~/-, 1 char, theme git_added/modified/deleted)
                    - Gutter separator │ + space (2 chars)
                    - Syntax-highlighted text with indent guides (│ at 4-space tab stops)
                    - Horizontal scroll clipping (when word wrap off, via clip_spans_by_columns)
                    - Cursor row highlight, selection highlight
                    - Fold marker after a folded header's last segment:
                      "{ ... }" for a brace block (header ends with "{",
                      last hidden line starts with "}"; it replaces the
                      trailing "{"), " ..." for other folds; dots in bg-on-accent
                      (fold_marker_style). The text is clipped to leave
                      room, so the marker stays on screen with a long
                      header, word wrap or horizontal scroll. Draw only:
                      the buffer and cursor columns do not change.
                  The user drags the separator to resize the gutter
                  (`App::editor_gutter_width`, persisted in state.json as
                  `editor_gutter_width`, one value for both panes). Handlers
                  store the dragged width (4 to 20); `gutter_layout()` clamps
                  it on every use: at most half the pane, and never less than
                  the file's line-number digits + 1 padding cell + separator.
                  The four marker cells are drawn (and clickable) only when
                  they fit next to the digits. `App::gutter_resizing` holds
                  the drag, captured at the top of `handle_mouse`; the release
                  saves the width if it changed. A `↔` handle is drawn on the
                  separator under the pointer (`App::mouse_pos`).
                  Minimap (render_minimap): 12-column strip at the right edge,
                  one ━ bar per row sized by the longest line it covers, viewport
                  rows on bg_alt, cursor row in accent; a row that holds a
                  visible folded header shows "..." in the fold marker
                  style in place of its bar; click/drag scrolls
                  (App::scroll_to_minimap_row). Hidden under 70 columns or via
                  Alt+I (persisted in state.json as `minimap`).
7. Status bar     ui/status_bar.rs — left: focus chip + git branch +/-; center:
                  status message (5s TTL) > breadcrumbs of open file > keybind
                  hints; right: Ln/Col, ● errors ▲ warnings, file format
                  (`Tab::file_format`, e.g. Rust / TOML / TypeScript; more
                  exact than `SyntaxLang`), UTF-8, Wrap. One row, no border.
                  In slim mode it is drawn only while a message is younger
                  than 3 s (see below).
8. Overlays       Modals rendered last (on top): menus, prompts, help, etc.
                  Each gets a 1-cell drop shadow (helpers::clear_with_shadow).
```

**Messages in slim mode.** `set_status()` stores the message and the time (`App::status_set_at`); there is no severity, so every new message counts. `draw()` asks `status_bar_rows(app, Instant::now())` for the status bar's height. The event loop redraws at least every 100 ms (`event::poll` timeout in `run_app`), so the row returns to the editor about 3 s after the message with no timer or thread. Tests pass their own `now`, or set `status_set_at` in the past. Details:

- The editor rect is one row shorter while the message shows. The mouse uses the rects of the last draw, so the last code row and the status row both hit-test correctly. If the cursor was on the row the status bar takes, `render_editor_pane` scrolls one row (focused pane only) so the cursor's line stays on screen.
- Turning slim mode on sets no message and clears a pending one (`App::set_slim_mode`): a "Slim mode on" message would keep the status bar on screen as if the key did nothing.
- `update_status_for_cursor()` runs on every loop pass and sets the diagnostic under the cursor. In slim mode it neither resets the same diagnostic nor replaces another live message: resetting would keep the row forever, while replacing a new action or error status would hide it before the event loop could draw it. The diagnostic appears after the current message's 3 s have elapsed.
- A pending prompt that is status-only (the quit confirmation) is a message like any other: after 3 s the hint is gone while the prompt still waits for its key. Outside slim mode the same hint leaves after 5 s.

## LSP Integration

`lsp_client.rs` manages a rust-analyzer child process:

- **Spawn**: `LspClient::new_rust_analyzer()` starts the process, initializes JSON-RPC
- **Background reader**: A thread reads stdout, parses `Content-Length` headers, sends parsed `LspInbound` messages to a channel
- **Polling**: `app.poll_lsp()` calls `rx.try_recv()` each frame, matching response IDs to pending requests
- **Requests**: `send_request()` returns an ID; the response is matched later via `pending_completion_request` / `pending_definition_request` fields

Supported LSP methods: `initialize`, `textDocument/didOpen`, `textDocument/didChange`, `textDocument/didSave`, `textDocument/completion`, `textDocument/definition`, `textDocument/publishDiagnostics`.

## Theme System

Themes are JSON files with color definitions. Loading priority:
1. `themes/` directory (local, for development)
2. System paths (`/opt/homebrew/share/lazyide/themes/`, etc.)
3. Embedded themes via `include_dir!("$CARGO_MANIFEST_DIR/themes")` (fallback, always available)

Each theme defines: background, foreground, accent, selection, border colors + syntax colors (comment, string, number, tag, attribute) + bracket pair colors (yellow, purple, cyan) + git colors (green/yellow/red from `colors`, falling back to the `terminal` palette, then ANSI defaults).

## Syntax Highlighting

Lightweight, line-at-a-time highlighting in `highlight_line()`. No AST — just keyword matching, string/comment detection, and bracket depth tracking. Supports 11 language families detected by file extension.

The language is a property of the tab: `Tab::syntax_lang()` returns the notebook's kernel language for a notebook tab (`tab.notebook.is_some()`) and `syntax_lang_for_path()` otherwise. Highlighting, folds, keyword completion and toggle comment (`Tab::comment_prefix()`) all read it, and `open_file_as` uses the same `tab_syntax_lang()` helper before the tab exists. On notebook tabs, `compute_tab_fold_ranges()` adds one fold per cell (`compute_cell_fold_ranges()`: marker line to the line before the next marker), and cell marker lines draw in the accent colour, bold. A `.ipynb` opened as raw JSON is a normal text tab.

Bracket colorization uses a depth counter computed per-file in `compute_fold_ranges()`, cycling through 3 theme-defined colors.

## File Tree

The tree is a flat `Vec<TreeItem>` built by `walk_dir()` (depth-first). Each item stores its `depth` for indentation. Expanded state is tracked in a `HashSet<PathBuf>`. The tree is rebuilt on file system changes (via `notify` crate watcher with 120ms debounce). The watcher ignores file-open events: a refresh opens files itself, so on Linux each refresh would trigger the next one.

## Git Integration

Git status is computed by shelling out to `git` (no libgit2 dependency):

- **Branch**: `git rev-parse --abbrev-ref HEAD` → top bar display
- **File statuses**: `git status --porcelain -z` → NUL-separated parsing for safe handling of paths with spaces/special characters. Statuses propagate up to parent directories (Modified > Added > Untracked priority, matching VS Code behavior).
- **Line statuses**: `git diff HEAD -- <file>` → unified diff hunk parsing. Falls back to `git status --porcelain` for untracked files (all lines marked Added). Stored per-tab in `Tab.git_line_status`. Notebook tabs get an all-`None` gutter (the diff is of the raw JSON, not the projected cell text); a `.ipynb` opened as raw JSON keeps the normal gutter.
- **Change summary**: `GitChangeSummary` counts (modified/added/untracked) shown in top bar as `Δ: ~M +A ?U`.
- **Diff view**: `diff::git_diff_for_file` takes a `DiffBase`. For `Head` it runs `git diff HEAD -- <file>` (untracked files become all-added) and `parse_unified_diff` pairs removed/added runs into `DiffRow`s; `ui/overlays.rs::render_diff_view` draws them side by side with hunk headers. `app/git_diff.rs` owns the keys (n/p hunks, Enter jumps; on a notebook tab Enter shows a status instead of jumping) and `Alt+N`/`Alt+P` change jumps via `diff::next_change_row` over the gutter statuses.
- **Diff baseline**: `baseline::mark_baseline` snapshots the working tree into a commit without touching the working tree, the index or the stash: it copies the index to a temporary file in the git directory, runs `git add -A` and `git write-tree` with `GIT_INDEX_FILE` set to the copy, then `git commit-tree` (fixed `lazyide` identity, parent HEAD when there is one) and `git update-ref refs/worktree/lazyide/baseline`. The temporary index is removed on every exit path. The ref is per worktree and keeps the commit safe from `git gc`; it is the only stored state, so a restart finds it again. For `DiffBase::Baseline` the diff is `git diff <ref>:./<file> -- <file>` (blob against working file). `git diff <commit> -- <file>` is not used: it reads the index and shows a file that is still untracked as deleted. A file that is not in the snapshot is all-added, or `DiffOutcome::Ignored` when git ignores it. A snapshot file that is gone from disk is shown with every line removed (`git show` of the blob). `open_diff_view` picks the baseline when the ref exists, unless the user switched to HEAD in this session (`DiffViewState::prefer_head`); the `GitDiff` key inside the view toggles the base. With a baseline the view opens even with no text diff and shows `DiffViewState::notice`. Gutter statuses, tree statuses and the change summary stay against HEAD.
- **Refresh triggers**: file open, file save, and FS change events. FS refresh uses path-aware event coalescing — only affected tabs recompute line status, with full fallback for `.git/` changes or ambiguous events.

## Testing

Tests are inline with source using `#[cfg(test)] mod tests`. Run with:

```bash
cargo test              # all tests
cargo test keybind      # tests matching "keybind"
cargo test syntax       # tests matching "syntax"
```

Tests cover keybindings, syntax detection, highlighting, folding, theme loading, LSP message parsing, git diff/status parsing, indent guides, notebook projection and save, notebook tab open/save/watcher/recovery wiring, and utilities. Notebook fixtures in `src/notebook/testdata/` are generated by real Jupyter writers (see its README).

## Adding a New Feature

1. Add any new types to `types.rs` (or the relevant domain module)
2. Add state fields to `App` in `app.rs`
3. Implement logic in the appropriate `app/` submodule
4. If it needs a keybind: add a `KeyAction` variant, wire it in `run_key_action()`, add a default in `KeyBindings::defaults()`
5. Add UI rendering in `ui/mod.rs` or `ui/overlays.rs`
6. Write tests in the same file under `#[cfg(test)]`
7. Update `README.md` keyboard shortcuts if applicable
