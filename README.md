# lazyide

[![Version](https://img.shields.io/github/v/release/TysonLabs/lazyide?color=blue&label=version)](https://github.com/TysonLabs/lazyide/releases)
[![License](https://img.shields.io/github/license/TysonLabs/lazyide)](LICENSE)
[![CI](https://img.shields.io/github/actions/workflow/status/TysonLabs/lazyide/ci.yml?label=ci)](https://github.com/TysonLabs/lazyide/actions)
![Platforms](https://img.shields.io/badge/platforms-linux%20%7C%20macos%20%7C%20windows-brightgreen)

A lightweight terminal IDE built with Rust and [ratatui](https://ratatui.rs). File tree, tabbed editing, split panes, LSP, syntax highlighting, code folding, git diff view, minimap, project search, 33 themes, and customizable keybindings — all in a single binary.

A full IDE experience anywhere you have a terminal. SSH into a server, run `lazyide`, and pair with your agentic coding tool.

![demo](demo.gif)

<details>
<summary>Static screenshot</summary>

![screenshot](demo.png)

</details>

## Install

**Linux / macOS / WSL2:**
```bash
curl -fsSL https://tysonlabs.dev/lazyide/install.sh | sh
```
On Alpine and other musl-based distros the installer picks the static musl build automatically.

**Windows (PowerShell):**
```powershell
irm https://tysonlabs.dev/lazyide/install.ps1 | iex
```

<details>
<summary>More install options</summary>

**Homebrew (macOS):**
```bash
brew tap TysonLabs/tap && brew trust TysonLabs/tap && brew install lazyide
```
Homebrew 7 refuses formulae from third-party taps until you trust them once; `brew trust` is a no-op on older Homebrew. Upgrade later with `brew upgrade lazyide`.

**Scoop (Windows):**
```powershell
scoop bucket add lazyide https://github.com/TysonLabs/scoop-bucket
scoop install lazyide
```

**From source:**
```bash
cargo install --git https://github.com/TysonLabs/lazyide
```

**Static musl build (Alpine, or any Linux):**
```bash
rustup target add x86_64-unknown-linux-musl
cargo build --release --target x86_64-unknown-linux-musl
```

**Prebuilt binaries:** [GitHub Releases](https://github.com/TysonLabs/lazyide/releases) (`lazyide-linux-*-musl.tar.gz` are fully static)

**Installer flags:**
```bash
sh install.sh --with-deps          # also install ripgrep + rust-analyzer
sh install.sh --prefix /usr/local/bin
sh install.sh --version v0.3.0
```

</details>

After installing, run `lazyide --setup` to detect and install optional tools (rust-analyzer, ripgrep).

## Features

### Editor
- **LSP integration** — rust-analyzer completions with inline ghost text, diagnostics, go-to-definition
- **Syntax highlighting** — Rust, Python, JS/TS, Go, C/C++, Java, C#, Kotlin, Swift, Scala, Zig, Dart, Ruby, Lua, SQL, PHP, CSS/SCSS, HTML/XML, Shell, JSON/TOML/YAML, Markdown
- **Code folding** — brace-based (Rust, JS, Go), indentation-based (Python), tag-based (HTML/XML). A folded brace block shows `{ ... }` on its header line (other folds show `...`), also with a long header, word wrap, or sideways scroll. The arrow keys (also with `Shift`) skip the hidden lines. A jump to a hidden line (go to line, find, project search result, go to definition, next/previous change, `Ctrl+End`) unfolds the blocks that hide it, and so does an edit that puts the cursor inside a folded block (for example `Enter` at the end of a folded header). Folding a block with the cursor inside it moves the cursor to the block's first line
- **Bracket pair colorization** — `{}` `()` `[]` colored by nesting depth
- **Find & replace** — regex search in file, ripgrep-powered project search. Jupyter notebooks (`.ipynb`, any letter case) are searched by their cell text, so a hit jumps to the matching line of the cell view; outputs and metadata are not searched. A notebook that cannot be shown as cells is searched as raw JSON. At most 500 notebooks are searched per query; the status bar says how many were skipped. If ripgrep reports an error (for example an invalid regex), the status bar shows it
- **Word wrap** — toggle with `Alt+Z`, with full cursor/selection/mouse support
- **Horizontal scrolling** — `Shift+scroll` when word wrap is off

### Git
- **Gutter markers** — added `+`, modified `~`, deleted `-` per line via `git diff`
- **File status** — tree colors files by status (modified, added, untracked) with directory propagation
- **Branch display** — branch name and change summary in the status bar
- **Diff view** — side-by-side working tree vs HEAD for the current file, hunk navigation, jump to hunk
- **Diff baseline** — review only what an agent (or any later step) changed. `F7` (palette: "Git: Mark Diff Baseline") takes a snapshot of the working tree, including uncommitted edits and untracked files. From then on `F5` shows the changes made after the snapshot: edits that were already there are not shown, files created later are shown as new, and files deleted later are shown as removed. Press `F5` inside the diff view to switch between the baseline and HEAD; the header names the active base. `Shift+F7` (palette: "Git: Clear Diff Baseline") removes the baseline.
  - Marking does not change the working tree, the index or the stash list. The snapshot is a commit under `refs/worktree/lazyide/baseline`, so it stays until you clear it or mark again, also across restarts. Each git worktree has its own baseline.
  - The snapshot holds files as they are on disk: save first. Git-ignored files are not in it.
  - With a baseline marked, the diff view also opens for a file with no changes, so that you can switch to HEAD.
  - Gutter markers, tree colors and the status bar summary always compare with HEAD.
  - It needs only `git` (2.20 or later), so it works over SSH.
- **Change navigation** — `Alt+N` / `Alt+P` jump to the next / previous changed region

### Interface
- **33 themes** — dark and light, with live preview browser. Theme credits: Adwaita Dark uses the palette of [adwaita.nvim](https://github.com/Mofiqul/adwaita.nvim) by Mofiqul Islam (MIT), and was proposed for lazyide by [@dxhize](https://github.com/dxhize)
- **Customizable keybindings** — remap ~40 actions via config file or in-app editor
- **Compact layout** — no top banner and no border around the code: one tab row, the code, and a one-row status bar. A 110x32 terminal shows 30 lines of code. With two panes, a thin line between them is the drag handle
- **Slim mode** — `F8` (palette: "Toggle Slim Mode") hides the status bar and the project name, and the code gets the status bar's row. The choice is saved between sessions. A new status message (for example a failed save) brings the status bar back for 3 seconds, then the row returns to the code. Turning slim mode on shows no message
- **Tabbed editing** — dedicated tab row, preview tabs, sticky tabs, dirty indicators. `Ctrl+Shift+W` or `Alt+T` (palette: **Reopen Last Closed File**) restores the most recently closed file as the active tab in the focused pane without replacing another buffer. Repeat to reopen older files (up to 20, current session only). Files reopen from disk; discarded unsaved edits are not recovered. The shortcut is customizable in the keybind editor or as `reopen_closed_file` in `keybinds.json`.
- **Split panes** — two editor panes side by side or stacked, each with its own tab group; move tabs between them, drag the divider
- **Resizable gutter** — drag the line between the line numbers and the code to make the gutter wider or narrower (4 to 20 columns). A `↔` handle shows on that line under the pointer. A narrow gutter shows only the line numbers and hides the fold, diagnostic and git markers; folding by key still works. The gutter never cuts off a line number. The width is saved between sessions and applies to both panes of a split
- **Minimap** — condensed file overview at the editor's right edge with the viewport highlighted and `...` on rows with a folded block; click or drag to scroll, `Alt+I` to toggle
- **Status bar** — one row: focus mode, git branch with +/- counts, file breadcrumbs, cursor position, file format (`Rust`, `Markdown`, `JSON`, `TOML`, `TypeScript`, …), diagnostic counts; on a notebook tab, the cursor's cell (see *Notebook commands*)
- **File tree** — folders-first sorting, expand/collapse, context menus, resizable divider. The header shows the project folder name (shortened with `…` when the pane is narrow) and the `[+]` `[-]` buttons that expand or collapse all folders. A rename that switches an open tab between notebook view and plain text (adding `.ipynb` to a file, or removing it from a notebook shown as cells) reopens that tab; if the tab has unsaved changes, the rename is refused ("Save x.py before renaming"). An `.ipynb` file shown as raw JSON keeps its tab when renamed
- **Command palette** — `Ctrl+P` for quick access to all actions
- **Scrolling pickers** — the command palette, theme picker, Quick Open and search results keep the selected row in view on any terminal height. A scrollbar on the right border shows when a list is longer than its window, and a click selects the row under the pointer
- **Scrolling help** — on a short terminal the help overlay (`F4`) scrolls with `Up`/`Down`, `PgUp`/`PgDn`, `Home`/`End` or the mouse wheel
- **Autosave & recovery** — buffers saved every 2s, crash recovery on reopen

### Notebooks

![notebooks demo](demo/notebooks.gif)

A Jupyter notebook (`.ipynb`, nbformat 4) opens as readable cell text in a normal tab, in the jupytext "percent" format:

```
# %% #k3x9qa
import pandas as pd

# %% [markdown] #p0d7mz
# # Title
# Some *markdown* text.
```

- **Cells** — each cell starts with a `# %%` marker line (`# %% [markdown]`, `# %% [raw]`). Markdown and raw lines carry a `# ` prefix. Type a new `# %%` line to add a cell, delete a cell's lines to remove it. Text above the first marker becomes a code cell (it gets a marker line on save).
- **Cell tokens** — the `#k3x9qa` at the end of a marker is the cell's identity for this tab. It is not saved to the file. Keep it when you edit or move a cell, so the cell keeps its outputs. A cell without a token (or with a token from another notebook, or whose type changed) saves as a new cell. On save, new cells get a token on their marker line; each inserted token is one extra undo step, so undo after a save first removes the tokens, then your edits.
- **What is kept** — saving writes back only the cells you changed. Every other byte stays as it was: cell ids, metadata, outputs, execution counts, number formatting and key order. A save with no edits does not rewrite the file. An edited cell keeps its (now stale) outputs, as in Jupyter.
- **Edited cells are normalized** — a changed cell's source is written with LF line endings, in the list form (unless the cell was a single string), with no trailing newline unless the last line is blank.
- **Malformed markers** — a line that starts with `# %%` but is not a valid marker (for example a half-typed `# %% #`) makes the save fail with "Malformed cell marker at line N"; nothing is written.
- **Reformat prompt** — if the file's JSON whitespace is not Jupyter's own layout (for example indent 2), the first save that changes it asks first. Cell contents and outputs are kept either way. A file with Windows (CRLF) line endings does not count as different, and saves keep them.
- **Fallback** — a file that is not a valid nbformat 4 notebook (or whose cell text contains a `# %%` line) opens as raw JSON, with the reason in the status bar ("Opened x.ipynb as raw JSON: …").
- **Changes on disk** — changes are checked by the watcher and again immediately before a notebook save, so a save cannot race ahead of watcher debounce. A tab without unsaved edits reloads. With unsaved edits, a change of outputs, metadata or execution counts only is adopted without a prompt ("Notebook outputs updated on disk") and the next save keeps both. When the change is the result just written by **Notebook: Run all**, the watcher keeps the run's completion status instead. A notebook tab that was not active when its file changed (for example a run finished while you were in another tab or pane) is checked when you switch back to it. Any other change asks: `R` loads the disk version, `K`/`D`/`Esc` keep your version, and the next save overwrites the notebook on disk.
- **Autosave & recovery** — recovery re-attaches cell outputs only if the notebook file is unchanged since the autosave; otherwise the text is recovered as new cells, and the prompt says outputs will not be re-attached. An autosave written in the other view (cell view vs raw JSON, for example one from before notebook support) is not offered; the status says so and the autosave file is kept (that tab does not autosave its own edits).
- **Reopen as raw JSON** — the palette commands "Reopen as raw JSON" and "Reopen as notebook" switch the current tab between the cell view and the plain JSON text (to edit metadata by hand). Save first; a tab with unsaved changes is not reopened. If an autosave was not recovered because it was written in the other view, reopening in that view offers it.
- **Palette** — the notebook entries ("Notebook: …" and "Reopen as raw JSON") are listed only when the current tab is a notebook, and "Reopen as notebook" only on an `.ipynb` tab shown as raw JSON. "Notebook: Stop run" is also listed while a run is active. Other tabs show the usual palette.

#### Notebook commands

These work on a notebook shown as cells. On any other tab the keys do what they did before.

| Command | Key | Palette entry |
|---|---|---|
| Next cell: the first line after the next marker | `Alt+Down` | Notebook: Next cell |
| Previous cell: the top of the current cell, or of the cell above if already there | `Alt+Up` | Notebook: Previous cell |
| Insert an empty code cell below the current cell | `Alt+C` | Notebook: Insert cell below |
| Toggle the current cell between code and markdown (a raw cell becomes code) | — | Notebook: Toggle markdown/code |
| Clear all outputs | — | Notebook: Clear all outputs |

- Inserts and toggles are normal edits: `Ctrl+Z` undoes them (a toggle takes two undo steps). An inserted cell gets its token on save, like any new cell.
- A toggled cell changes type, so it saves as a new cell and a code cell's outputs are dropped. A toggle is refused when a line would become a cell marker (for example the `%%time` magic).
- **Clear all outputs** marks the tab dirty. On the next save every code cell gets `outputs: []` and `execution_count: null`; markdown and raw cells are unchanged. Reload the file to cancel. `Ctrl+Z` does not cancel it.
- **Status bar:** the breadcrumbs end with the cursor's cell, numbered as on disk: `analysis.ipynb › cell 4/12 · [7] · text, image/png` (execution count and output types), `cell 5/12 · [8] · error: KeyError`, `cell 6/12 · edited, outputs stale` (the cell changed since it ran), or `new cell` (not saved yet, or its type changed). A status message shows first, as for any tab.
- **macOS Terminal:** `Alt+Up`, `Alt+Down` and `Alt+C` need "Use Option as Meta key" (Settings > Profiles > Keyboard). Without it, use the palette entries. The keys can be remapped as `next_cell`, `prev_cell` and `insert_cell_below`.

#### Run notebook

- **Notebook: Run all (nbconvert)** (command palette only) runs the whole notebook in the current tab with `jupyter nbconvert --to notebook --execute --allow-errors`, in the notebook's directory, with the notebook's own kernel. It needs `jupyter nbconvert` and `ipykernel` (`pip install nbconvert ipykernel`). There is no single-cell run and no live kernel.
- Save first: a tab with unsaved changes is refused ("Save before running"). One run per notebook at a time; the status bar shows "Running x.ipynb…" while it runs.
- `--allow-errors` keeps going after a failing cell and writes its traceback, so the status reports the first failing cell ("Run finished: cell 5 raised KeyError") or "Run finished in 12s". A run that fails to start (for example a missing kernel) shows the error and leaves the notebook unchanged.
- The result replaces the notebook on disk, and the open tab picks up the new outputs. If the notebook changed on disk during the run, it is not overwritten: the result is saved as `x.executed.ipynb` next to it (or `x.executed-2.ipynb`, `-3`, ... if that file exists; an earlier result is never overwritten).
- **Notebook: Stop run** kills the run of the current notebook (or the only active run) and discards its partial result. With several runs active, open the notebook to stop first. A run continues if its tab is closed, and its result is still applied and reported. Quitting lazyide stops active runs.

## Keyboard

<details>
<summary>Global</summary>

| Key | Action |
|-----|--------|
| `Ctrl+P` | Command palette |
| `Ctrl+O` | Quick open (fuzzy search) |
| `Ctrl+S` | Save |
| `Ctrl+W` | Close tab |
| `Ctrl+Shift+W` / `Alt+T` | Reopen last closed file in focused pane (`Alt+T` for terminals that send `Ctrl+Shift+W` as `Ctrl+W`) |
| `Ctrl+Q` | Quit (press twice if unsaved) |
| `Ctrl+B` | Toggle file tree |
| `Ctrl+F` | Find in file |
| `Ctrl+H` | Find and replace |
| `Ctrl+Shift+F` / `Alt+F` | Search project (ripgrep) |
| `F5` | Git diff of current file (inside the diff view: switch between baseline and HEAD) |
| `F7` / `Shift+F7` | Mark / clear the diff baseline |
| `Alt+V` / `Alt+S` | Split editor vertically / horizontally |
| `Alt+W` | Focus other pane |
| `Alt+M` | Move tab to other pane |
| `Alt+X` | Close pane |
| `Alt+I` | Toggle minimap |
| `F8` | Toggle slim mode (hide the status bar and the project name; a new message shows the status bar for 3 seconds) |
| `Ctrl+N` | New file |
| `Ctrl+R` | Refresh tree |
| `Alt+Z` | Toggle word wrap |
| `F1` / `F2` | Previous / next tab |
| `F4` | Help |
| `Tab` / `Shift+Tab` | Focus tree / editor |

</details>

<details>
<summary>Editor</summary>

| Key | Action |
|-----|--------|
| `Ctrl+Space` | LSP completion |
| `Ctrl+D` | Go to definition |
| `Ctrl+G` | Go to line |
| `Ctrl+J` | Toggle fold |
| `Ctrl+U` | Toggle fold all |
| `Ctrl+Z` / `Ctrl+Y` | Undo / redo |
| `Ctrl+/` | Toggle comment |
| `Ctrl+C` / `Ctrl+X` / `Ctrl+V` | Copy / cut / paste |
| `Ctrl+A` | Select all |
| `Shift+Alt+Down` / `Up` | Duplicate line |
| `F3` / `Shift+F3` | Find next / previous |
| `Alt+N` / `Alt+P` | Next / previous git change |
| `Alt+Down` / `Alt+Up` | Next / previous notebook cell (notebook tabs only) |
| `Alt+C` | Insert notebook cell below (notebook tabs only) |
| `PageUp` / `PageDown` | Scroll page |
| `Ctrl+Home` / `Ctrl+End` | Start / end of file |

</details>

<details>
<summary>Tree</summary>

| Key | Action |
|-----|--------|
| `Up` / `Down` / `K` / `J` | Navigate |
| `Right` / `L` / `Enter` | Open / expand |
| `Left` / `H` | Collapse / parent |
| `Delete` | Delete (with confirmation) |

</details>

<details>
<summary>Mouse</summary>

- Click file/folder in tree to open
- Drag divider to resize panes
- Right-click tree for context menu (New File, New Folder, Rename, Move to, Delete)
- Click + drag in editor to select text
- Right-click editor for edit menu
- Click gutter fold icons to toggle folds
- Drag the gutter line (between line numbers and code) to resize the gutter
- Shift+scroll to pan horizontally

</details>

<details>
<summary>Custom keybindings</summary>

Override any shortcut in `~/.config/lazyide/keybinds.json`:

```json
{
  "save": "ctrl+s",
  "redo": ["ctrl+shift+z", "ctrl+y"],
  "reopen_closed_file": ["ctrl+shift+w", "alt+t"],
  "fold_toggle": "ctrl+j"
}
```

Or use the in-app keybind editor: `Ctrl+P` > "Keybind Editor"

</details>

## Open a directory or files

```bash
lazyide                       # Start with a blank Untitled buffer
lazyide .                     # Open the current directory
lazyide -n                    # Open the current directory with a new Untitled buffer
lazyide -n /path/to/project   # Open that directory with a new Untitled buffer
lazyide /path/to/project      # Open a project directory
lazyide README.md             # Open an existing file in an editor tab
lazyide "notes/my notes.md"    # Filenames containing spaces work too
lazyide first.md second.txt    # Open two files in separate tabs
lazyide first.md second.txt -vsplit  # First file left, second file right
```

With no arguments, lazyide starts with a blank Untitled buffer kept in memory until you save it. The Files pane is hidden and the current directory is not read or watched until you show the pane with `Ctrl+B`. Until then, a file you saved from the buffer is not reloaded when another program changes it, but a save still checks the disk first. Before 0.6.1, plain `lazyide` opened the current directory; use `lazyide .` for that.

With `-n` (or `--new`), lazyide opens the directory (default: the current one) with the Files pane, plus a focused Untitled buffer. `-n` takes no files.

`Ctrl+S` asks for a filename in a field at the bottom-left of the status bar; it remains visible while naming even in slim mode. If the status bar is already visible, its contents shift right temporarily. Enter saves, Esc cancels, and closing a buffer with unsaved edits uses the normal save/discard/cancel confirmation. Relative save paths use the opened directory (the current one after a blank start); absolute paths are supported. First save refuses to overwrite an existing file. Untitled buffers are not autosaved to disk; normal autosave/recovery starts after a successful named save.

Opening files uses the first file's parent directory for the Files pane and focuses the editor. Relative and absolute paths are supported, including files in different directories. A second file outside the first file's directory has no Files pane entry or git gutter and is not reloaded when it changes on disk; a save still checks the disk first and opens the conflict prompt instead of overwriting an external change. Each launch accepts one directory or up to two existing, different files; missing files are reported without creating them. With two files, the second is focused. Add `-vsplit` after both filenames to open them side by side instead of in one tab group; the existing pane-focus shortcut (`Alt+W`) switches between them.

## Build from source

```bash
cargo build --release
cargo run -- /path/to/project
cargo run -- README.md
cargo test
```

Requires Rust 1.91 or newer (2024 edition).

## Optional tools

| Tool | Purpose | Install |
|------|---------|---------|
| [rust-analyzer](https://rust-analyzer.github.io/manual.html#installation) | LSP completions, diagnostics, go-to-definition | `lazyide --setup` |
| [ripgrep](https://github.com/BurntSushi/ripgrep#installation) | Project-wide search | `lazyide --setup` |
| git | Branch display, gutter markers | System package manager |
| jupyter nbconvert + ipykernel | Run notebook | `pip install nbconvert ipykernel` |

## Documentation

- [Architecture](docs/ARCHITECTURE.md) — module structure, data flow, rendering pipeline
- [Notebook design](docs/notebooks-design.md) — how `.ipynb` files are projected, saved and kept safe
- [Demos](demo/README.md) — recorded demos (GIF/MP4) and how to re-record them
- [Contributing](CONTRIBUTING.md) — themes, bug reports, code contributions

## Acknowledgements

- [lazygit](https://github.com/jesseduffield/lazygit) and [lazyssh](https://github.com/Adembc/lazyssh) — inspiration for the terminal-native approach
- [ratatui](https://ratatui.rs) — TUI framework
- [rust-analyzer](https://rust-analyzer.github.io) — LSP server
- [ripgrep](https://github.com/BurntSushi/ripgrep) — project search engine
