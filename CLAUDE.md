# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

Lazyide is a lightweight, simple terminal-native IDE built in Rust using ratatui. The goal is to be a little more than bare bones — keep things minimal and avoid over-engineering. Don't add heavy features or abstractions. It provides file tree navigation, text editing, LSP integration (rust-analyzer), syntax highlighting, code folding, project search (via ripgrep), and a theme system.

## Build & Run

```bash
cargo build            # Debug build
cargo build --release  # Release build
cargo run              # Start with a blank Untitled buffer (directory not read)
cargo run -- .         # Open the current directory
cargo run -- -n [dir]  # Open a directory with a new Untitled buffer
cargo run -- <path>    # Open a directory, or one or two files (add -vsplit for side by side)
```

Rust 2024 edition. No custom build scripts. CI (`.github/workflows/ci.yml`) runs `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` on Linux, `cargo test` on Windows, and a static musl build.

Dependabot (`.github/dependabot.yml`) opens grouped weekly update PRs for Cargo and GitHub Actions. Review them like any other PR; never auto-merge.

## Architecture

The app is now modular (library + thin binary launcher):

- `src/main.rs` — minimal entrypoint (`lazyide::run()`)
- `src/lib.rs` — runtime entry (`run`, setup flow, terminal lifecycle) and crate wiring
- `src/app.rs` + `src/app/*` — `App` state + split impls:
  - `core.rs` (constructor, persistence/autosave/fs poll, folding core helpers)
  - `input.rs` (top-level key/mouse dispatch)
  - `input_handlers.rs` (modal/menu/context/keybind handlers + key action routing)
  - `editor.rs` (editor ops, file open/save/close, clipboard, paging/selection helpers)
  - `file_tree.rs` (tree build/navigation/context actions)
  - `search.rs` (find/replace/project search)
  - `git_diff.rs` (diff view keys, base toggle HEAD/baseline, mark/clear baseline, next/previous change jumps)
  - `panes.rs` (two-pane split: focus swap, split/close/move tab, layout, divider drag)
  - `notebook_cmds.rs` (notebook commands: cell navigation/insert, toggle code/markdown, clear outputs)
  - `lsp.rs` (LSP lifecycle, diagnostics, completion, definition handling)
  - `notebook_io.rs` (notebook tabs: save with token insertion, watcher reload/adopt/conflict, autosave token sidecar, reopen as raw/notebook)
  - `notebook_run.rs` (Run notebook / Stop run: `jupyter nbconvert` child process, polled in the event loop)
- `src/ui/mod.rs` + `src/ui/overlays.rs` + `src/ui/helpers.rs` — drawing and overlays
- Shared domain/util modules:
  - `src/types.rs`, `src/tab.rs`, `src/tree_item.rs`
  - `src/theme.rs`, `src/syntax.rs`, `src/persistence.rs`, `src/lsp_client.rs`, `src/keybinds.rs`, `src/diff.rs`, `src/minimap.rs`, `src/util.rs`
  - `src/baseline.rs` — diff baseline: snapshot commit of the working tree under `refs/worktree/lazyide/baseline` (built through a temporary index), so F5 can show only what changed after the mark
  - `src/notebook.rs` — pure Jupyter `.ipynb` projection: notebook JSON <-> percent-format cell text with identity tokens; saves splice only changed cells into the original JSON (raw values, never re-serialized). Design: `docs/notebooks-design.md`

Core model remains the same:

- **App struct** — central application state (tree/editor/theme/LSP/fs watcher/UI state)
- **Main event loop** (`run_app`) — poll LSP/fs/autosave, draw, then process events
- **Focus model** — `Focus::{Tree, Editor}` controls key handling paths
- **Keybinding system** — `KeyAction`, `KeyBind`, `KeyBindings` with user overrides at `~/.config/lazyide/keybinds.json`

## External Tool Dependencies

- **rust-analyzer** — LSP server (resolved from multiple known paths including rustup and brew)
- **ripgrep (`rg`)** — Powers project-wide search (Ctrl+Shift+F)
- **System clipboard** — Via `arboard` crate
- **jupyter nbconvert + ipykernel** (optional) — Run notebook (palette "Notebook: Run all (nbconvert)")

## File Tree

- The root directory is implicit — its children appear directly at the top level of the Files pane
- The tree header shows the project folder name, shortened so it never covers the buttons
- **[+]/[-] buttons** in the tree header bar (right-aligned) expand/collapse all folders via mouse click
- **Keyboard shortcuts** (when tree is focused):
  - `Up/Down/K/J` — navigate
  - `Right/L/Enter` — expand dir or open file
  - `Left/H` — collapse dir or jump to parent
  - `Shift+Right` — recursively expand selected dir and all descendants
  - `Shift+Left` — recursively collapse selected dir and all descendants
  - `Ctrl+Shift+E` — expand all folders globally
  - `Ctrl+Shift+C` — collapse all folders globally
  - `Delete` — delete selected item

## Editor Features

- **Gutter line selection** — click the gutter to select a line, drag to select multiple lines
- **Resizable gutter** — drag the gutter line (`│`) to resize; `editor_gutter_width` in `state.json`. Never use a fixed gutter width: `App::gutter_layout()` gives (width, line-number width, markers shown) for the focused pane's file, and a narrow gutter has no fold marker cells
- **Cut line** — Ctrl+K cuts the entire current line
- **Auto-pair insertion** — automatically pairs `()`, `[]`, `{}`, `""`, `''`
- **Bracketed paste** — multi-line paste without auto-pair doubling
- **Inline ghost completion** — LSP ghost text shown inline, Tab to accept

## Layout

- Compact by default: no top banner, no border or padding around the code, a one-row status bar. Each pane is a tab row plus code.
- The status bar shows the file format after `Ln/Col` (`Tab::file_format`).
- **Slim mode** (`F8`, palette "Toggle Slim Mode", `slim_mode` in `state.json`) hides the status bar and the project name; the code gets the freed row. A new status message shows the status bar for 3 seconds (`status_bar::status_bar_rows(app, now)`, decided in `draw()` from `status_set_at`; no timer). Code that runs on every loop pass must not replace a live message or reset the same one in slim mode (`update_status_for_cursor`).
- **Folds and the cursor** — the cursor is never on a hidden line: `draw()` calls `App::reveal_cursor()`, which unfolds what hides the cursor, so a new jump needs no fold code. Fold commands move the cursor to the fold's header (`move_cursor_to_fold_header`).
- Tests must not call handlers that write `state.json` (`App::persist_state`): set the field, or use `App::persisted_state` / `App::apply_persisted_state`.

## Themes

`themes/*.json` — Each file defines background, foreground, accent, selection, border, and UI element colors. Parsed via `ThemeFile` struct with serde. Fallback to built-in dark theme if no files found.

## Key Constants

```
INLINE_GHOST_MIN_PREFIX: 3      // Min chars before showing inline completion
DEFAULT_GUTTER_WIDTH: 11        // Line numbers + markers + separator, until the user drags it
MIN_GUTTER_WIDTH: 4              // Drag limits; gutter_layout() also fits the digits
MAX_GUTTER_WIDTH: 20
MIN_FILES_PANE_WIDTH: 18
MIN_EDITOR_PANE_WIDTH: 28
FS_REFRESH_DEBOUNCE_MS: 120
AUTOSAVE_INTERVAL_MS: 2000
```
