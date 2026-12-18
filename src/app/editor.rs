use super::App;
use std::collections::HashSet;
use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::style::Style;
use ratatui_textarea::TextArea;
use serde_json::json;

use super::notebook_io::is_ipynb_path;
use crate::keybinds::{KeyAction, KeyScope};
use crate::notebook;
use crate::persistence::{autosave_path_for, nbtokens_path_for};
use crate::tab::{Tab, tab_syntax_lang};
use crate::types::{
    EditorContextAction, Focus, PendingAction, PromptMode, PromptState, SaveOutcome,
};
use crate::util::{
    compute_git_line_status, compute_tab_fold_ranges, editor_context_actions, inside,
    leading_indent_bytes, normalize_lexically, relative_path, text_to_lines, to_u16_saturating,
};

impl App {
    pub(crate) fn duplicate_current_line(&mut self, above: bool) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let (row, col) = tab.editor.cursor();
        let mut lines = tab.editor.lines().to_vec();
        if lines.is_empty() || row >= lines.len() {
            self.set_status("No line to duplicate");
            return;
        }
        let line = lines[row].clone();
        let insert_at = if above { row } else { row + 1 };
        lines.insert(insert_at, line);
        let new_row = if above { row + 1 } else { row };
        self.replace_editor_text(lines, (new_row, col));
        self.on_editor_content_changed();
        if above {
            self.set_status("Duplicated line above");
        } else {
            self.set_status("Duplicated line below");
        }
    }

    pub(crate) fn toggle_comment(&mut self) {
        let Some(tab) = self.active_tab() else {
            self.set_status("No file open");
            return;
        };
        let Some(prefix) = tab.comment_prefix() else {
            self.set_status("No comment style for file type");
            return;
        };
        let mut lines = tab.editor.lines().to_vec();
        let (start_row, end_row) = match tab.editor.selection_range() {
            Some(((s, _), (e, _))) => (s.min(e), s.max(e)),
            None => {
                let (row, _) = tab.editor.cursor();
                (row, row)
            }
        };
        if lines.is_empty() || start_row >= lines.len() {
            return;
        }
        let end_row = end_row.min(lines.len().saturating_sub(1));
        let mut all_commented = true;
        for line in lines.iter().take(end_row + 1).skip(start_row) {
            if line.trim().is_empty() {
                continue;
            }
            let indent = leading_indent_bytes(line);
            let rest = &line[indent..];
            if !rest.starts_with(prefix) {
                all_commented = false;
                break;
            }
        }
        for line in lines.iter_mut().take(end_row + 1).skip(start_row) {
            if line.trim().is_empty() {
                continue;
            }
            let indent = leading_indent_bytes(line);
            if all_commented {
                let rest = &line[indent..];
                let new_rest = if let Some(stripped) = rest.strip_prefix(&format!("{prefix} ")) {
                    stripped.to_string()
                } else if let Some(stripped) = rest.strip_prefix(prefix) {
                    stripped.to_string()
                } else {
                    rest.to_string()
                };
                *line = format!("{}{}", &line[..indent], new_rest);
            } else {
                *line = format!("{}{} {}", &line[..indent], prefix, &line[indent..]);
            }
        }
        let cursor = self.tabs[self.active_tab].editor.cursor();
        self.replace_editor_text(lines, cursor);
        self.on_editor_content_changed();
        self.set_status("Toggled comment");
    }

    pub(crate) fn dedent_lines(&mut self) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let mut lines = tab.editor.lines().to_vec();
        let (start_row, end_row) = match tab.editor.selection_range() {
            Some(((s, _), (e, _))) => (s.min(e), s.max(e)),
            None => {
                let (row, _) = tab.editor.cursor();
                (row, row)
            }
        };
        if lines.is_empty() || start_row >= lines.len() {
            return;
        }
        let end_row = end_row.min(lines.len().saturating_sub(1));
        let mut changed = false;
        for line in lines.iter_mut().take(end_row + 1).skip(start_row) {
            if line.starts_with("    ") {
                *line = line[4..].to_string();
                changed = true;
            } else if line.starts_with('\t') {
                *line = line[1..].to_string();
                changed = true;
            } else {
                // Remove any leading spaces (less than 4)
                let spaces = line.len() - line.trim_start_matches(' ').len();
                if spaces > 0 {
                    *line = line[spaces..].to_string();
                    changed = true;
                }
            }
        }
        if changed {
            let (row, col) = self.tabs[self.active_tab].editor.cursor();
            let new_col = col.saturating_sub(4);
            self.replace_editor_text(lines, (row, new_col));
            self.on_editor_content_changed();
            self.set_status("Dedented");
        }
    }

    pub(crate) fn replace_editor_text(&mut self, lines: Vec<String>, cursor: (usize, usize)) {
        let mut ta = TextArea::from(lines);
        ta.set_cursor_line_style(Style::default().bg(self.active_theme().bg_alt));
        ta.set_selection_style(Style::default().bg(self.active_theme().selection));
        ta.move_cursor(ratatui_textarea::CursorMove::Jump(
            to_u16_saturating(cursor.0),
            to_u16_saturating(cursor.1),
        ));
        if let Some(tab) = self.active_tab_mut() {
            tab.editor = ta;
        }
        self.recompute_folds();
        self.sync_editor_scroll_guess();
    }

    pub(crate) fn copy_selection_to_clipboard(&mut self) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        if tab.editor.selection_range().is_none() {
            self.set_status("No selection to copy");
            return;
        }
        self.tabs[self.active_tab].editor.copy();
        let copied = self.tabs[self.active_tab].editor.yank_text();
        if copied.is_empty() {
            self.set_status("No selection to copy");
        } else if let Some(clipboard) = self.clipboard.as_mut() {
            match clipboard.set_text(copied) {
                Ok(()) => self.set_status("Copied"),
                Err(_) => self.set_status("Copied (internal clipboard only)"),
            }
        } else {
            self.set_status("Copied (internal clipboard only)");
        }
    }

    pub(crate) fn cut_line(&mut self) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let (row, _col) = tab.editor.cursor();
        let lines = tab.editor.lines();
        if lines.is_empty() || row >= lines.len() {
            self.set_status("No line to cut");
            return;
        }
        let line_text = lines[row].to_string();
        let total_lines = lines.len();
        let is_last_line = row == total_lines - 1;

        // Select the entire line including its trailing newline, then cut via
        // TextArea so the deletion is recorded in the undo history.
        let tab = &mut self.tabs[self.active_tab];
        if is_last_line && row > 0 {
            // Last line: select from end of previous line through end of this line
            tab.editor.move_cursor(ratatui_textarea::CursorMove::Jump(
                to_u16_saturating(row - 1),
                u16::MAX,
            ));
            tab.editor.start_selection();
            tab.editor.move_cursor(ratatui_textarea::CursorMove::Jump(
                to_u16_saturating(row),
                u16::MAX,
            ));
        } else if total_lines == 1 {
            // Only one line: select all text on it
            tab.editor.move_cursor(ratatui_textarea::CursorMove::Jump(
                to_u16_saturating(row),
                0,
            ));
            tab.editor.start_selection();
            tab.editor.move_cursor(ratatui_textarea::CursorMove::End);
        } else {
            // Select from start of this line to start of next line
            tab.editor.move_cursor(ratatui_textarea::CursorMove::Jump(
                to_u16_saturating(row),
                0,
            ));
            tab.editor.start_selection();
            tab.editor.move_cursor(ratatui_textarea::CursorMove::Jump(
                to_u16_saturating(row + 1),
                0,
            ));
        }
        tab.editor.cut();

        // Overwrite yank buffer and system clipboard with the clean line text
        if let Some(clipboard) = self.clipboard.as_mut() {
            let _ = clipboard.set_text(line_text.clone());
        }
        self.tabs[self.active_tab].editor.set_yank_text(line_text);
        self.on_editor_content_changed();
        self.set_status("Cut line");
    }

    pub(crate) fn cut_selection_to_clipboard(&mut self) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        if tab.editor.selection_range().is_none() {
            self.set_status("No selection to cut");
            return;
        }
        let modified = self.tabs[self.active_tab].editor.cut();
        if modified {
            self.on_editor_content_changed();
        }
        let cut = self.tabs[self.active_tab].editor.yank_text();
        if cut.is_empty() {
            self.set_status("No selection to cut");
        } else if let Some(clipboard) = self.clipboard.as_mut() {
            match clipboard.set_text(cut) {
                Ok(()) => self.set_status("Cut"),
                Err(_) => self.set_status("Cut (internal clipboard only)"),
            }
        } else {
            self.set_status("Cut (internal clipboard only)");
        }
    }

    /// Handle a bracketed paste event from the terminal. Inserts text
    /// directly into the editor, bypassing auto-pair logic.
    pub(crate) fn handle_paste(&mut self, text: String) {
        if text.is_empty() {
            return;
        }
        if let Some(prompt) = self.prompt.as_mut() {
            let text = text.replace(['\r', '\n'], "");
            prompt.value.insert_str(prompt.cursor, &text);
            prompt.cursor += text.len();
            return;
        }
        if self.active_tab_mut().is_none() {
            return;
        }
        let inserted = self
            .active_tab_mut()
            .is_some_and(|t| t.editor.insert_str(&text));
        if inserted {
            self.on_editor_content_changed();
            self.set_status("Pasted");
        }
    }

    pub(crate) fn paste_from_clipboard(&mut self) {
        let mut from_system = false;
        if let Some(clipboard) = self.clipboard.as_mut()
            && let Ok(text) = clipboard.get_text()
            && !text.is_empty()
        {
            if let Some(tab) = self.active_tab_mut() {
                tab.editor.set_yank_text(text);
            }
            from_system = true;
        }
        if self.active_tab_mut().is_some_and(|t| t.editor.paste()) {
            self.on_editor_content_changed();
            if from_system {
                self.set_status("Pasted");
            } else {
                self.set_status("Pasted (internal clipboard)");
            }
        } else {
            self.set_status("Clipboard empty");
        }
    }

    pub(crate) fn open_untitled_buffer(&mut self) {
        let mut tab = Tab {
            untitled: true,
            visible_rows_map: vec![0],
            visible_row_starts: vec![0],
            visible_row_ends: vec![0],
            ..Tab::default()
        };
        tab.editor
            .set_cursor_line_style(Style::default().bg(self.active_theme().bg_alt));
        tab.editor
            .set_selection_style(Style::default().bg(self.active_theme().selection));
        self.tabs.push(tab);
        self.active_tab = self.tabs.len() - 1;
        self.focus = Focus::Editor;
        self.completion.reset();
    }

    pub(crate) fn save_untitled_as(&mut self, name: String, then_close: bool) -> io::Result<()> {
        let tab = self
            .active_tab()
            .filter(|tab| tab.untitled)
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "No untitled buffer to save")
            })?;
        if name.trim().is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Name cannot be empty",
            ));
        }
        let mut content = tab.editor.lines().join("\n");
        if !content.ends_with('\n') {
            content.push('\n');
        }
        let path = self.root.join(name);
        if self.all_tabs().any(|tab| {
            !tab.untitled && normalize_lexically(&tab.path) == normalize_lexically(&path)
        }) {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "File is already open in another tab",
            ));
        }
        // Never silently overwrite an existing file on a buffer's first save.
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|err| {
                io::Error::new(err.kind(), format!("Cannot save {}: {err}", path.display()))
            })?;
        if let Err(err) = file.write_all(content.as_bytes()) {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(err);
        }
        let tab = self.active_tab_mut().expect("untitled tab remains active");
        tab.path = path.clone();
        tab.untitled = false;
        tab.dirty = false;
        tab.open_disk_snapshot = Some(content);
        tab.git_line_status = vec![crate::tab::GitLineStatus::None; tab.editor.lines().len()];
        self.prompt = None;
        self.recompute_folds();
        self.ensure_lsp_for_path(&path);
        self.after_save(&path);
        if then_close {
            self.close_file();
        }
        Ok(())
    }

    pub(crate) fn open_file(&mut self, path: PathBuf) -> io::Result<()> {
        self.open_file_as(path, false)
    }

    pub(crate) fn open_file_as(&mut self, path: PathBuf, as_preview: bool) -> io::Result<()> {
        // If file is already open in a tab, just switch to it
        if let Some(idx) = self.tabs.iter().position(|t| t.path == path) {
            self.switch_to_tab(idx);
            if !as_preview {
                self.tabs[idx].is_preview = false;
            }
            self.set_status(format!(
                "Switched to {}",
                relative_path(&self.root, &path).display()
            ));
            return Ok(());
        }
        // Already open in the other pane: go there instead of opening twice.
        if let Some(idx) = self.other_pane_tab_index(&path) {
            self.focus_other_pane();
            self.switch_to_tab(idx);
            if !as_preview {
                self.tabs[idx].is_preview = false;
            }
            self.set_status(format!(
                "Switched to {} (other pane)",
                relative_path(&self.root, &path).display()
            ));
            return Ok(());
        }

        let bytes = fs::read(&path)?;
        if bytes.iter().take(8192).any(|&b| b == 0) {
            self.set_status(format!(
                "Cannot open binary file: {}",
                relative_path(&self.root, &path).display()
            ));
            return Ok(());
        }
        let text = String::from_utf8_lossy(&bytes).to_string();
        // A `.ipynb` opens as projected cell text; one that does not project
        // opens as raw JSON (`notebook: None`), exactly like any text file.
        let (notebook, raw_reason) = if is_ipynb_path(&path) {
            match notebook::project(&text) {
                Ok(doc) => (Some(doc), None),
                Err(e) => (None, Some(e.to_string())),
            }
        } else {
            (None, None)
        };
        let shown = notebook
            .as_ref()
            .map_or(text.as_str(), |d| d.projected_text());
        let mut ta = TextArea::from(text_to_lines(shown));
        ta.set_cursor_line_style(Style::default().bg(self.active_theme().bg_alt));
        ta.set_selection_style(Style::default().bg(self.active_theme().selection));

        let lang = tab_syntax_lang(&path, notebook.as_ref());
        let (fold_ranges, bracket_depths) =
            compute_tab_fold_ranges(ta.lines(), lang, notebook.is_some());
        let mut visible_rows_map = Vec::new();
        let mut visible_row_starts = Vec::new();
        let mut visible_row_ends = Vec::new();
        for row in 0..ta.lines().len() {
            visible_rows_map.push(row);
            visible_row_starts.push(0);
            visible_row_ends.push(ta.lines()[row].chars().count());
        }
        if visible_rows_map.is_empty() {
            visible_rows_map.push(0);
            visible_row_starts.push(0);
            visible_row_ends.push(0);
        }

        let git_line_status =
            compute_git_line_status(&self.root, &path, ta.lines().len(), notebook.is_some());

        let tab = Tab {
            untitled: false,
            path: path.clone(),
            is_preview: as_preview,
            editor: ta,
            dirty: false,
            open_disk_snapshot: Some(text),
            editor_scroll_row: 0,
            editor_scroll_col: 0,
            fold_ranges,
            bracket_depths,
            folded_starts: HashSet::new(),
            visible_rows_map,
            visible_row_starts,
            visible_row_ends,
            open_doc_uri: None,
            open_doc_version: 0,
            diagnostics: Vec::new(),
            conflict_prompt_open: false,
            conflict_disk_text: None,
            recovery_prompt_open: false,
            recovery_text: None,
            git_line_status,
            notebook,
            reformat_confirmed: false,
            recovery_tokens_stale: false,
            keep_autosave: false,
        };

        // If opening as preview, replace existing preview tab
        if as_preview {
            if let Some(idx) = self.tabs.iter().position(|t| t.is_preview) {
                self.close_tab_without_history(idx);
                // Insert new tab at the same position
                self.tabs.insert(idx, tab);
                self.active_tab = idx;
            } else {
                self.tabs.push(tab);
                self.active_tab = self.tabs.len() - 1;
            }
        } else {
            self.tabs.push(tab);
            self.active_tab = self.tabs.len() - 1;
        }

        self.focus = Focus::Editor;
        self.completion.reset();
        self.ensure_lsp_for_path(&path);
        let rel = relative_path(&self.root, &path).display().to_string();
        match raw_reason {
            Some(reason) => self.set_status(format!("Opened {rel} as raw JSON: {reason}")),
            None => self.set_status(format!("Opened {rel}")),
        }
        // After the open status, so a recovery-mismatch status stays visible.
        self.check_recovery_for_open_file();
        Ok(())
    }

    /// Save the active tab. `Saved` means the buffer is on disk; `Deferred`
    /// means a prompt now asks first; `Failed` (incl. "No file open") means
    /// nothing was written. Callers close a tab only on `Saved`.
    pub(crate) fn save_file(&mut self) -> io::Result<SaveOutcome> {
        let Some(tab) = self.active_tab_mut() else {
            self.set_status("No file open");
            return Ok(SaveOutcome::Failed);
        };
        if tab.untitled {
            self.prompt = Some(PromptState {
                title: "Save as".to_string(),
                value: String::new(),
                cursor: 0,
                mode: PromptMode::SaveUntitled { then_close: false },
            });
            return Ok(SaveOutcome::Deferred);
        }
        let path = tab.path.clone();
        if tab.is_notebook() {
            let outcome = self.save_notebook()?;
            if outcome == SaveOutcome::Saved {
                self.after_save(&path);
            }
            return Ok(outcome);
        }
        let mut content = tab.editor.lines().join("\n");
        // Ensure file ends with a trailing newline (POSIX convention)
        if !content.ends_with('\n') {
            content.push('\n');
        }
        // The watcher covers only the root, and it is debounced, so an
        // external edit may not be reconciled yet (always the case for a file
        // outside the root). Re-check the disk so a save never silently
        // overwrites it. A version kept via the conflict prompt is already
        // recorded in open_disk_snapshot and is overwritten as intended.
        if let Ok(bytes) = fs::read(&path) {
            let disk = String::from_utf8_lossy(&bytes).into_owned();
            let known = tab
                .open_disk_snapshot
                .as_deref()
                .is_none_or(|snapshot| snapshot == disk);
            if !known && disk != content {
                if tab.dirty {
                    tab.conflict_prompt_open = true;
                    tab.conflict_disk_text = Some(disk);
                    self.set_status("File changed on disk; resolve the conflict before saving");
                } else {
                    // Nothing of ours to write: show the disk version.
                    self.reload_open_file_from_disk_if_pristine()?;
                    self.set_status("File changed on disk; reloaded instead of saving");
                }
                return Ok(SaveOutcome::Failed);
            }
        }
        fs::write(&path, &content)?;
        tab.dirty = false;
        tab.open_disk_snapshot = Some(content);
        tab.conflict_prompt_open = false;
        tab.conflict_disk_text = None;
        self.after_save(&path);
        Ok(SaveOutcome::Saved)
    }

    /// Steps shared by every completed save: drop the autosave, refresh git
    /// promptly and report.
    fn after_save(&mut self, path: &std::path::Path) {
        self.clear_autosave_for_open_file();
        // Trigger an immediate async git refresh so the gutter updates promptly
        self.fs_refresh_pending = true;
        self.fs_full_refresh_pending = true;
        self.last_fs_refresh = Instant::now()
            .checked_sub(Duration::from_millis(Self::FS_REFRESH_DEBOUNCE_MS + 1))
            .unwrap_or_else(Instant::now);
        self.set_status(format!(
            "Saved {}",
            relative_path(&self.root, path).display()
        ));
    }

    /// Save the active tab and close it only if the save completed. A
    /// deferred save marks its reformat prompt to close after the answer `y`.
    pub(crate) fn save_and_close_file(&mut self) -> io::Result<()> {
        match self.save_file()? {
            SaveOutcome::Saved => self.close_file(),
            SaveOutcome::Deferred => {
                if let PendingAction::NotebookReformat { then_close } = &mut self.pending {
                    *then_close = true;
                }
                if let Some(PromptState {
                    mode: PromptMode::SaveUntitled { then_close },
                    ..
                }) = self.prompt.as_mut()
                {
                    *then_close = true;
                }
            }
            SaveOutcome::Failed => {}
        }
        Ok(())
    }

    pub(crate) fn close_file(&mut self) {
        if self.tabs.is_empty() {
            return;
        }
        self.close_tab_at(self.active_tab);
    }

    pub(crate) fn reopen_last_closed_file(&mut self) -> io::Result<()> {
        let Some(path) = self.closed_files.pop() else {
            self.set_status("No recently closed files");
            return Ok(());
        };
        let focused_first = self.focused_pane_first;
        self.open_file(path)?;
        // Normal open focuses an existing tab in the other pane. Bring that
        // tab back here instead of duplicating it or replacing another buffer.
        if self.focused_pane_first != focused_first {
            self.move_tab_to_other_pane();
        }
        Ok(())
    }

    pub(crate) fn close_tab_at(&mut self, idx: usize) {
        let Some(tab) = self.tabs.get(idx) else {
            return;
        };
        if tab.untitled {
            self.close_tab_without_history(idx);
            return;
        }
        let path = tab.path.clone();
        self.closed_files.retain(|closed| closed != &path);
        self.closed_files.push(path);
        if self.closed_files.len() > 20 {
            self.closed_files.remove(0);
        }
        self.close_tab_without_history(idx);
    }

    /// Internal replacement/deletion is not a user closing an editor tab.
    pub(crate) fn close_tab_without_history(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        // Close LSP document for this tab
        let tab = &self.tabs[idx];
        if let (Some(uri), Some(lsp)) = (tab.open_doc_uri.clone(), self.lsp.as_ref()) {
            let _ = lsp.send_notification(
                "textDocument/didClose",
                json!({
                    "textDocument": { "uri": uri }
                }),
            );
        }
        // Clear autosave (unless it is a kept other-view autosave)
        if !self.tabs[idx].untitled && !self.tabs[idx].keep_autosave {
            let _ = fs::remove_file(autosave_path_for(&self.tabs[idx].path));
            let _ = fs::remove_file(nbtokens_path_for(&self.tabs[idx].path));
        }
        self.tabs.remove(idx);
        if self.tabs.is_empty() {
            self.active_tab = 0;
            self.focus = if self.files_view_open {
                Focus::Tree
            } else {
                Focus::Editor
            };
            self.completion.reset();
            self.set_status("Closed file");
        } else {
            if self.active_tab >= self.tabs.len() {
                self.active_tab = self.tabs.len() - 1;
            } else if self.active_tab > idx {
                self.active_tab -= 1;
            }
            self.reconcile_activated_notebook();
        }
    }
    pub(crate) fn handle_help_key(&mut self, key: KeyEvent) -> io::Result<()> {
        let is_help_key = self.keybinds.lookup(&key, KeyScope::Global) == Some(KeyAction::Help);
        match (key.modifiers, key.code) {
            (_, KeyCode::Esc) => {
                self.help_open = false;
            }
            _ if is_help_key => {
                self.help_open = false;
            }
            (_, KeyCode::Down) | (_, KeyCode::Char('j')) => self.scroll_help(1),
            (_, KeyCode::Up) | (_, KeyCode::Char('k')) => self.scroll_help(-1),
            (_, KeyCode::PageDown) => self.scroll_help(10),
            (_, KeyCode::PageUp) => self.scroll_help(-10),
            (_, KeyCode::Home) => self.help_scroll = 0,
            (_, KeyCode::End) => self.help_scroll = u16::MAX,
            _ => {}
        }
        Ok(())
    }

    pub(crate) fn open_help(&mut self) {
        self.help_open = true;
        self.help_scroll = 0;
    }

    /// Move the help text by `lines` (negative is up). The end of the text
    /// is not known here; `render_help` clamps the position each draw.
    pub(crate) fn scroll_help(&mut self, lines: i16) {
        self.help_scroll = self.help_scroll.saturating_add_signed(lines);
    }

    pub(crate) fn handle_editor_context_menu_key(&mut self, key: KeyEvent) -> io::Result<()> {
        match (key.modifiers, key.code) {
            (_, KeyCode::Esc) => {
                self.editor_context_menu_open = false;
            }
            (_, KeyCode::Down) | (_, KeyCode::Char('j')) => {
                if self.editor_context_menu_index < editor_context_actions().len().saturating_sub(1)
                {
                    self.editor_context_menu_index += 1;
                }
            }
            (_, KeyCode::Up) | (_, KeyCode::Char('k')) => {
                if self.editor_context_menu_index > 0 {
                    self.editor_context_menu_index -= 1;
                }
            }
            (_, KeyCode::Enter) => {
                let action = editor_context_actions()[self.editor_context_menu_index];
                self.apply_editor_context_action(action);
            }
            _ => {}
        }
        Ok(())
    }

    pub(crate) fn apply_editor_context_action(&mut self, action: EditorContextAction) {
        self.editor_context_menu_open = false;
        self.focus = Focus::Editor;
        match action {
            EditorContextAction::Copy => self.copy_selection_to_clipboard(),
            EditorContextAction::Cut => self.cut_selection_to_clipboard(),
            EditorContextAction::Paste => self.paste_from_clipboard(),
            EditorContextAction::SelectAll => {
                if let Some(tab) = self.active_tab_mut() {
                    tab.editor.select_all();
                }
                self.set_status("Selected all");
            }
            EditorContextAction::Cancel => {}
        }
    }

    pub(crate) fn sync_editor_scroll_guess(&mut self) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let (cursor_row, cursor_col) = tab.editor.cursor();
        let inner_height = self.editor_inner_rect().height as usize;
        if inner_height == 0 {
            if let Some(tab) = self.active_tab_mut() {
                tab.editor_scroll_row = 0;
            }
            return;
        }
        if self
            .active_tab()
            .is_some_and(|t| t.visible_rows_map.is_empty())
        {
            self.rebuild_visible_rows();
        }
        let cursor_visible = self.visible_index_of_source_position(cursor_row, cursor_col);
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        if cursor_visible < tab.editor_scroll_row {
            tab.editor_scroll_row = cursor_visible;
        } else if cursor_visible >= tab.editor_scroll_row + inner_height {
            tab.editor_scroll_row = cursor_visible.saturating_sub(inner_height.saturating_sub(1));
        }
        self.sync_editor_scroll_col();
    }

    pub(crate) fn sync_editor_scroll_col(&mut self) {
        if self.word_wrap {
            return;
        }
        let Some(tab) = self.active_tab() else {
            return;
        };
        let (cursor_row, cursor_col) = tab.editor.cursor();
        let content_width = self
            .editor_inner_rect()
            .width
            .saturating_sub(self.gutter_width()) as usize;
        if content_width == 0 {
            return;
        }
        // On a folded header the fold marker takes the right-hand columns, so
        // keep the cursor to the left of it.
        let content_width = if tab.folded_starts.contains(&cursor_row) {
            content_width
                .saturating_sub(crate::ui::FOLD_MARKER_WIDTH)
                .max(1)
        } else {
            content_width
        };
        // Compute cursor's display-width offset from start of line
        let line = tab
            .editor
            .lines()
            .get(cursor_row)
            .map(|l| l.replace('\t', "    "))
            .unwrap_or_default();
        let chars: Vec<char> = line.chars().collect();
        let mut cursor_display_col = 0usize;
        for &ch in &chars[..cursor_col.min(chars.len())] {
            cursor_display_col += unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
        }
        let scroll_col = tab.editor_scroll_col;
        if cursor_display_col < scroll_col {
            if let Some(tab) = self.active_tab_mut() {
                tab.editor_scroll_col = cursor_display_col;
            }
        } else if cursor_display_col >= scroll_col + content_width
            && let Some(tab) = self.active_tab_mut()
        {
            tab.editor_scroll_col =
                cursor_display_col.saturating_sub(content_width.saturating_sub(1));
        }
    }

    /// After a scroll event, ensure the cursor stays within the visible
    /// viewport. This prevents `sync_editor_scroll_guess` from snapping
    /// the viewport back to the old cursor position on the next action.
    pub(crate) fn clamp_cursor_to_viewport(&mut self) {
        let inner_height = self.editor_inner_rect().height as usize;
        if inner_height == 0 {
            return;
        }
        let Some(tab) = self.active_tab() else {
            return;
        };
        let (cursor_row, cursor_col) = tab.editor.cursor();
        let cursor_vis = self.visible_index_of_source_row(cursor_row);
        let Some(tab) = self.active_tab() else {
            return;
        };
        let scroll = tab.editor_scroll_row;
        let viewport_end = scroll + inner_height;

        // Cursor is already in the viewport — nothing to do.
        if cursor_vis >= scroll && cursor_vis < viewport_end {
            return;
        }

        // Pick the closest viewport edge.
        let target_vis = if cursor_vis < scroll {
            scroll
        } else {
            viewport_end.saturating_sub(1)
        };

        let target_row = tab
            .visible_rows_map
            .get(target_vis)
            .copied()
            .unwrap_or(cursor_row);

        if let Some(tab) = self.active_tab_mut() {
            tab.editor.move_cursor(ratatui_textarea::CursorMove::Jump(
                to_u16_saturating(target_row),
                to_u16_saturating(cursor_col),
            ));
        }
    }

    fn page_move(&mut self, down: bool) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let inner_height = self.editor_inner_rect().height as usize;
        if inner_height == 0 {
            return;
        }
        let (cursor_row, cursor_col) = tab.editor.cursor();
        let visible_rows = &tab.visible_rows_map;
        if visible_rows.is_empty() {
            return;
        }
        let cursor_vis = self.visible_index_of_source_position(cursor_row, cursor_col);
        let target_vis = if down {
            (cursor_vis + inner_height).min(visible_rows.len().saturating_sub(1))
        } else {
            cursor_vis.saturating_sub(inner_height)
        };
        let target_row = visible_rows[target_vis];
        let target_start_col = tab.visible_row_starts.get(target_vis).copied().unwrap_or(0);
        let target_end_col = tab
            .visible_row_ends
            .get(target_vis)
            .copied()
            .unwrap_or(target_start_col);
        let target_lines = self.active_tab().map_or(0, |t| {
            t.editor
                .lines()
                .get(target_row)
                .map_or(0, |l| l.chars().count())
        });
        let col = cursor_col
            .min(target_end_col)
            .max(target_start_col)
            .min(target_lines);
        if let Some(tab) = self.active_tab_mut() {
            tab.editor.move_cursor(ratatui_textarea::CursorMove::Jump(
                to_u16_saturating(target_row),
                to_u16_saturating(col),
            ));
        }
        self.sync_editor_scroll_guess();
    }

    /// Move the cursor one displayed row up or down. Displayed rows come from
    /// `visible_rows_map`, so lines hidden inside a fold are skipped. `select`
    /// extends the selection (Shift); otherwise any selection is dropped.
    pub(crate) fn move_cursor_visual(&mut self, down: bool, select: bool) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        if tab.visible_rows_map.is_empty() {
            return;
        }
        let (cursor_row, cursor_col) = tab.editor.cursor();
        let cursor_vis = self.visible_index_of_source_position(cursor_row, cursor_col);
        let target_vis = if down {
            (cursor_vis + 1).min(tab.visible_rows_map.len().saturating_sub(1))
        } else {
            cursor_vis.saturating_sub(1)
        };
        let cursor_start = tab.visible_row_starts.get(cursor_vis).copied().unwrap_or(0);
        let visual_col = cursor_col.saturating_sub(cursor_start);
        let target_row = tab
            .visible_rows_map
            .get(target_vis)
            .copied()
            .unwrap_or(cursor_row);
        let target_start = tab.visible_row_starts.get(target_vis).copied().unwrap_or(0);
        let target_end = tab
            .visible_row_ends
            .get(target_vis)
            .copied()
            .unwrap_or(target_start);
        let line_len = tab
            .editor
            .lines()
            .get(target_row)
            .map_or(0, |l| l.chars().count());
        // The end column of a wrapped row that is not the line's last row is
        // the first column of the next row, so stop one column before it.
        // Without this, Up never leaves a wrapped row.
        let last_col = if target_end < line_len {
            target_end.saturating_sub(1).max(target_start)
        } else {
            target_end
        };
        let target_col = target_start
            .saturating_add(visual_col)
            .min(last_col)
            .min(line_len);
        if let Some(tab) = self.active_tab_mut() {
            if !select {
                tab.editor.cancel_selection();
            } else if !tab.editor.is_selecting() {
                tab.editor.start_selection();
            }
            tab.editor.move_cursor(ratatui_textarea::CursorMove::Jump(
                to_u16_saturating(target_row),
                to_u16_saturating(target_col),
            ));
        }
        self.sync_editor_scroll_guess();
    }

    /// After a text-area cursor move (Left, Right, word moves) from `before`:
    /// if the cursor is now on a line hidden inside a fold, carry on in the
    /// same direction to the next displayed line. With no displayed line that
    /// way, go back to `before`.
    pub(crate) fn move_cursor_out_of_fold(&mut self, before: (usize, usize)) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        let (row, col) = tab.editor.cursor();
        if (row, col) == before
            || tab.folded_starts.is_empty()
            || tab.visible_rows_map.binary_search(&row).is_ok()
        {
            return;
        }
        let shown = &tab.visible_rows_map;
        let target = if (row, col) > before {
            shown.iter().find(|r| **r > row).map(|r| (*r, 0))
        } else {
            let line_len = |r: usize| tab.editor.lines().get(r).map_or(0, |l| l.chars().count());
            shown
                .iter()
                .rfind(|r| **r < row)
                .map(|r| (*r, line_len(*r)))
        };
        let (row, col) = target.unwrap_or(before);
        tab.editor.move_cursor(ratatui_textarea::CursorMove::Jump(
            to_u16_saturating(row),
            to_u16_saturating(col),
        ));
    }

    pub(crate) fn page_down(&mut self) {
        self.page_move(true);
    }

    pub(crate) fn page_up(&mut self) {
        self.page_move(false);
    }

    pub(crate) fn editor_pos_from_mouse(&self, x: u16, y: u16) -> Option<(usize, usize)> {
        if !inside(x, y, self.editor_rect) {
            return None;
        }
        let tab = self.active_tab()?;
        let inner = self.editor_inner_rect();
        let inner_x = x.saturating_sub(inner.x) as usize;
        let inner_y = y.saturating_sub(inner.y) as usize;
        let lines = tab.editor.lines();
        if lines.is_empty() {
            return Some((0, 0));
        }
        let visible_idx = tab.editor_scroll_row + inner_y;
        let row = tab
            .visible_rows_map
            .get(visible_idx)
            .copied()
            .unwrap_or_else(|| *tab.visible_rows_map.last().unwrap_or(&0));
        let seg_start = tab
            .visible_row_starts
            .get(visible_idx)
            .copied()
            .unwrap_or(0);
        let seg_end = tab
            .visible_row_ends
            .get(visible_idx)
            .copied()
            .unwrap_or(seg_start);
        let text_x = inner_x.saturating_sub(self.gutter_width() as usize);
        let max_col = lines[row].chars().count();
        // text_x is in screen columns; map to char index within the segment
        // by walking chars and accumulating display width.
        let display_line = lines[row].replace('\t', "    ");
        let chars: Vec<char> = display_line.chars().collect();
        // When not wrapping, offset text_x by editor_scroll_col so clicks
        // land on the correct character in the horizontally-scrolled view.
        let effective_text_x = if !self.word_wrap {
            text_x + tab.editor_scroll_col
        } else {
            text_x
        };
        let mut col = seg_start;
        let mut width_acc = 0usize;
        for (i, &ch) in chars
            .iter()
            .enumerate()
            .take(seg_end.min(chars.len()))
            .skip(seg_start)
        {
            let cw = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
            if width_acc + cw > effective_text_x {
                break;
            }
            width_acc += cw;
            col = i + 1;
        }
        let col = col.min(seg_end).min(max_col);
        Some((row, col))
    }
    pub(crate) fn select_line(&mut self, row: usize) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let lines = tab.editor.lines();
        let total = lines.len();
        if total == 0 || row >= total {
            return;
        }
        let line_len = lines[row].chars().count();
        // Start selection from end and move cursor to start, so the cursor
        // ends up at the beginning of the line rather than the next line.
        if let Some(tab) = self.active_tab_mut() {
            if row + 1 < total {
                tab.editor.move_cursor(ratatui_textarea::CursorMove::Jump(
                    to_u16_saturating(row + 1),
                    0,
                ));
            } else {
                tab.editor.move_cursor(ratatui_textarea::CursorMove::Jump(
                    to_u16_saturating(row),
                    to_u16_saturating(line_len),
                ));
            }
            tab.editor.start_selection();
            tab.editor.move_cursor(ratatui_textarea::CursorMove::Jump(
                to_u16_saturating(row),
                0,
            ));
        }
        self.sync_editor_scroll_guess();
    }

    pub(crate) fn select_line_range(&mut self, from: usize, to: usize) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let lines = tab.editor.lines();
        let total = lines.len();
        if total == 0 {
            return;
        }
        let start = from.min(to).min(total.saturating_sub(1));
        let end = from.max(to).min(total.saturating_sub(1));
        // Select from start of first line to start of line after last (or end of last line)
        if let Some(tab) = self.active_tab_mut() {
            if end + 1 < total {
                tab.editor.move_cursor(ratatui_textarea::CursorMove::Jump(
                    to_u16_saturating(end + 1),
                    0,
                ));
            } else {
                let line_len = tab.editor.lines().get(end).map_or(0, |l| l.chars().count());
                tab.editor.move_cursor(ratatui_textarea::CursorMove::Jump(
                    to_u16_saturating(end),
                    to_u16_saturating(line_len),
                ));
            }
            tab.editor.start_selection();
            tab.editor.move_cursor(ratatui_textarea::CursorMove::Jump(
                to_u16_saturating(start),
                0,
            ));
        }
        self.sync_editor_scroll_guess();
    }

    pub(crate) fn gutter_row_from_mouse(&self, y: u16) -> Option<usize> {
        let tab = self.active_tab()?;
        let inner_y = y.saturating_sub(self.editor_inner_rect().y) as usize;
        let visible_idx = tab.editor_scroll_row + inner_y;
        tab.visible_rows_map.get(visible_idx).copied()
    }

    pub(crate) fn extend_mouse_selection(&mut self, x: u16, y: u16) {
        if let (Some((anchor_row, anchor_col)), Some((row, col))) =
            (self.editor_drag_anchor, self.editor_pos_from_mouse(x, y))
            && let Some(tab) = self.active_tab_mut()
        {
            tab.editor.move_cursor(ratatui_textarea::CursorMove::Jump(
                to_u16_saturating(anchor_row),
                to_u16_saturating(anchor_col),
            ));
            tab.editor.start_selection();
            tab.editor.move_cursor(ratatui_textarea::CursorMove::Jump(
                to_u16_saturating(row),
                to_u16_saturating(col),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::SyntaxLang;
    use crate::util::compute_fold_ranges;
    use std::fs;
    use tempfile::tempdir;

    fn new_app(root: &std::path::Path) -> App {
        App::new(root.to_path_buf()).expect("app should initialize")
    }

    /// Raw tabs (incl. a `.ipynb` that is not a notebook tab) keep the
    /// path-based language at every `Tab::syntax_lang` call site, and get no
    /// cell folds on `# %%` lines.
    #[test]
    fn raw_tabs_keep_path_language_folds_comment_and_keywords() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let ipynb = root.join("nb.ipynb");
        fs::write(&ipynb, "{\n  \"cells\": [\n  ]\n}\n# %%\nx\ny\n").expect("write");
        let py = root.join("a.py");
        fs::write(&py, "x = 1\n").expect("write");
        let rs = root.join("a.rs");
        fs::write(&rs, "let x = 1;\n").expect("write");
        let mut app = new_app(root);

        app.open_file(ipynb).expect("open");
        let tab = app.active_tab().expect("tab");
        assert!(!tab.is_notebook());
        assert_eq!(tab.syntax_lang(), SyntaxLang::Plain);
        assert_eq!(app.active_syntax_lang(), SyntaxLang::Plain);
        let (want, _) = compute_fold_ranges(tab.editor.lines(), SyntaxLang::Plain);
        let spans = |t: &Tab| -> Vec<(usize, usize)> {
            t.fold_ranges
                .iter()
                .map(|r| (r.start_line, r.end_line))
                .collect()
        };
        let want: Vec<(usize, usize)> = want.iter().map(|r| (r.start_line, r.end_line)).collect();
        assert_eq!(spans(tab), want);
        assert!(!want.iter().any(|r| r.0 == 4), "no cell fold on a raw tab");
        app.recompute_folds();
        assert_eq!(spans(app.active_tab().expect("tab")), want);
        app.toggle_comment();
        assert_eq!(app.status, "No comment style for file type");

        app.open_file(py).expect("open");
        app.toggle_comment();
        assert_eq!(app.active_tab().expect("tab").editor.lines()[0], "# x = 1");
        assert!(
            app.fallback_completion_items()
                .iter()
                .any(|i| i.label == "def")
        );

        app.open_file(rs).expect("open");
        app.toggle_comment();
        assert_eq!(
            app.active_tab().expect("tab").editor.lines()[0],
            "// let x = 1;"
        );
        assert!(
            app.fallback_completion_items()
                .iter()
                .any(|i| i.label == "fn")
        );
    }

    #[test]
    fn cpp_fallback_completion_keeps_c_keywords() {
        let tmp = tempdir().expect("tempdir");
        let file = tmp.path().join("main.cpp");
        fs::write(&file, "in").expect("write");
        let mut app = new_app(tmp.path());

        app.open_file(file).expect("open");
        app.active_tab_mut()
            .expect("tab")
            .editor
            .move_cursor(ratatui_textarea::CursorMove::Jump(0, 2));

        assert!(
            app.fallback_completion_items()
                .iter()
                .any(|item| item.label == "int" && item.detail.as_deref() == Some("keyword"))
        );
    }

    /// With a baseline marked, the diff view opens against it, the diff key
    /// inside the view switches base, and the view opens even when the file
    /// has no changes against the baseline (so HEAD stays reachable).
    #[test]
    fn diff_key_toggles_between_baseline_and_head() {
        use crate::diff::DiffBase;
        use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        if crate::baseline::tests::init_repo(root).is_none() {
            return; // git not available
        }
        let file = root.join("tracked.txt");
        fs::write(&file, "a\nMINE\nc\n").expect("write");
        let mut app = new_app(root);
        app.open_file(file.clone()).expect("open");
        let f5 = KeyEvent::new(KeyCode::F(5), KeyModifiers::NONE);
        let screen = |app: &mut App| -> String {
            use ratatui::Terminal;
            use ratatui::backend::TestBackend;
            let mut term = Terminal::new(TestBackend::new(160, 45)).expect("terminal");
            term.draw(|f| crate::ui::draw(app, f)).expect("draw");
            let buf = term.backend().buffer();
            buf.content().iter().map(|c| c.symbol()).collect()
        };

        // No baseline: the diff is against HEAD and the diff key in the view
        // has nothing to switch to.
        app.open_diff_view();
        assert!(app.diff_view.open);
        assert_eq!(app.diff_view.base, DiffBase::Head);
        assert!(!app.diff_view.has_baseline);
        let shown = screen(&mut app);
        assert!(shown.contains("Diff vs HEAD: tracked.txt"), "{shown}");
        assert!(
            !shown.contains("F5 vs"),
            "no toggle hint without a baseline"
        );
        app.handle_diff_view_key(f5).expect("key");
        assert_eq!(app.diff_view.base, DiffBase::Head);
        assert!(app.status.contains("No baseline marked"), "{}", app.status);
        app.diff_view.open = false;

        app.mark_diff_baseline();
        assert!(app.status.starts_with("Baseline marked"), "{}", app.status);

        // Nothing changed since the mark: the view opens with a notice.
        app.open_diff_view();
        assert!(app.diff_view.open);
        assert_eq!(app.diff_view.base, DiffBase::Baseline);
        assert!(app.diff_view.diff.is_empty());
        assert_eq!(
            app.diff_view.notice.as_deref(),
            Some("No changes against baseline")
        );
        let shown = screen(&mut app);
        assert!(shown.contains("Diff vs baseline: tracked.txt"), "{shown}");
        assert!(shown.contains("F5 vs HEAD"), "{shown}");
        assert!(shown.contains("No changes against baseline"), "{shown}");
        // The pre-existing edit is still there against HEAD.
        app.handle_diff_view_key(f5).expect("key");
        assert_eq!(app.diff_view.base, DiffBase::Head);
        assert_eq!(
            (app.diff_view.diff.added, app.diff_view.diff.removed),
            (1, 1)
        );
        let shown = screen(&mut app);
        assert!(shown.contains("Diff vs HEAD: tracked.txt"), "{shown}");
        assert!(shown.contains("F5 vs baseline"), "{shown}");
        app.handle_diff_view_key(f5).expect("key");
        assert_eq!(app.diff_view.base, DiffBase::Baseline);
        app.diff_view.open = false;

        // A change after the mark is the only thing the baseline diff shows.
        fs::write(&file, "a\nMINE\nc\nAGENT\n").expect("write");
        app.open_diff_view();
        assert_eq!(app.diff_view.base, DiffBase::Baseline);
        assert_eq!(
            (app.diff_view.diff.added, app.diff_view.diff.removed),
            (1, 0)
        );
        assert!(app.diff_view.notice.is_none());
        // The switch to HEAD is remembered for the next open.
        app.handle_diff_view_key(f5).expect("key");
        app.diff_view.open = false;
        app.open_diff_view();
        assert_eq!(app.diff_view.base, DiffBase::Head);
        assert!(app.diff_view.has_baseline);
        app.diff_view.open = false;

        // A second app on the same root finds the baseline: it is stored in
        // the repository, not in the session.
        let mut restarted = new_app(root);
        restarted.open_file(file).expect("open");
        restarted.open_diff_view();
        assert_eq!(restarted.diff_view.base, DiffBase::Baseline);
        assert_eq!(restarted.diff_view.diff.added, 1);

        app.clear_diff_baseline();
        assert_eq!(app.status, "Baseline cleared: diff is against HEAD");
        app.open_diff_view();
        assert_eq!(app.diff_view.base, DiffBase::Head);
        assert!(!app.diff_view.has_baseline);
        app.clear_diff_baseline();
        assert_eq!(app.status, "No baseline to clear");
    }

    /// Diff view Enter on a raw tab still jumps to the hunk.
    #[test]
    fn diff_view_enter_jumps_on_raw_tab() {
        use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .arg("-C")
                .arg(root)
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(args)
                .status()
                .is_ok_and(|s| s.success())
        };
        let file = root.join("a.txt");
        fs::write(&file, "a\nb\nc\nd\ne\n").expect("write");
        if !(git(&["init", "-q"]) && git(&["add", "."]) && git(&["commit", "-qm", "x"])) {
            return; // git not available
        }
        fs::write(&file, "a\nb\nc\nd\nE\n").expect("write");
        let mut app = new_app(root);
        app.open_file(file).expect("open");
        app.open_diff_view();
        assert!(app.diff_view.open);
        app.handle_diff_view_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
            .expect("key");
        assert!(!app.diff_view.open);
        let row = app.active_tab().expect("tab").editor.cursor().0;
        assert!(row > 0, "jumped into the hunk, row {row}");
    }

    #[test]
    fn click_line_number_selects_line() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let file = root.join("test.txt");
        fs::write(&file, "line 0\nline 1\nline 2\n").expect("write");
        let mut app = new_app(root);
        app.open_file(file).expect("open");

        app.select_line(1);

        let tab = app.active_tab().expect("tab");
        let sel = tab.editor.selection_range().expect("should have selection");
        assert_eq!(sel, ((1, 0), (2, 0)));
        // Cursor should be at the start of the selected line
        assert_eq!(tab.editor.cursor(), (1, 0));
    }

    #[test]
    fn click_line_number_selects_last_line() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let file = root.join("test.txt");
        fs::write(&file, "line 0\nline 1\nlast line").expect("write");
        let mut app = new_app(root);
        app.open_file(file).expect("open");

        app.select_line(2);

        let tab = app.active_tab().expect("tab");
        let sel = tab.editor.selection_range().expect("should have selection");
        assert_eq!(sel, ((2, 0), (2, 9)));
    }

    #[test]
    fn click_line_number_selects_first_line() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let file = root.join("test.txt");
        fs::write(&file, "first\nsecond\n").expect("write");
        let mut app = new_app(root);
        app.open_file(file).expect("open");

        app.select_line(0);

        let tab = app.active_tab().expect("tab");
        let sel = tab.editor.selection_range().expect("should have selection");
        assert_eq!(sel, ((0, 0), (1, 0)));
    }

    #[test]
    fn cut_line_removes_middle_line() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let file = root.join("test.txt");
        fs::write(&file, "aaa\nbbb\nccc\n").expect("write");
        let mut app = new_app(root);
        app.open_file(file).expect("open");
        // Move cursor to line 1 (bbb)
        app.tabs[app.active_tab]
            .editor
            .move_cursor(ratatui_textarea::CursorMove::Jump(1, 0));
        app.cut_line();
        let lines = app.tabs[app.active_tab].editor.lines().to_vec();
        assert_eq!(lines, vec!["aaa", "ccc", ""]);
    }

    #[test]
    fn cut_line_removes_last_line() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let file = root.join("test.txt");
        fs::write(&file, "aaa\nbbb\n").expect("write");
        let mut app = new_app(root);
        app.open_file(file).expect("open");
        // Move cursor to last content line (index 2 is the empty trailing line)
        app.tabs[app.active_tab]
            .editor
            .move_cursor(ratatui_textarea::CursorMove::Jump(2, 0));
        app.cut_line();
        let lines = app.tabs[app.active_tab].editor.lines().to_vec();
        assert_eq!(lines, vec!["aaa", "bbb"]);
        // Cursor should be clamped, not out of bounds
        let (row, _) = app.tabs[app.active_tab].editor.cursor();
        assert!(row < lines.len());
    }

    fn key(code: ratatui::crossterm::event::KeyCode) -> ratatui::crossterm::event::KeyEvent {
        ratatui::crossterm::event::KeyEvent::new(
            code,
            ratatui::crossterm::event::KeyModifiers::NONE,
        )
    }

    /// Open `a.txt` (on-disk "old") and type an unsaved edit into it.
    fn dirty_app(root: &std::path::Path) -> (App, std::path::PathBuf) {
        let file = root.join("a.txt");
        fs::write(&file, "old\n").expect("write");
        let mut app = new_app(root);
        app.open_file(file.clone()).expect("open");
        let tab = &mut app.tabs[app.active_tab];
        tab.editor.insert_str("new ");
        tab.dirty = true;
        (app, file)
    }

    #[test]
    fn save_file_reports_outcome() {
        let tmp = tempdir().expect("tempdir");
        let mut app = new_app(tmp.path());
        assert_eq!(app.save_file().expect("save"), SaveOutcome::Failed);
        assert_eq!(app.status, "No file open");

        let (mut app, file) = dirty_app(tmp.path());
        assert_eq!(app.save_file().expect("save"), SaveOutcome::Saved);
        assert_eq!(fs::read_to_string(&file).expect("read"), "new old\n");
        assert!(!app.tabs[app.active_tab].dirty);
    }

    /// A file outside the root gets no watcher events, so only the save-time
    /// disk check stands between an external edit and a silent overwrite.
    #[test]
    fn save_refuses_to_overwrite_external_change_outside_root() {
        let root = tempdir().expect("root");
        let other = tempdir().expect("other");
        let file = other.path().join("todo.md");
        fs::write(&file, "old\n").expect("write");
        let mut app = new_app(root.path());
        app.open_file(file.clone()).expect("open");
        let tab = &mut app.tabs[app.active_tab];
        tab.editor.insert_str("mine ");
        tab.dirty = true;
        fs::write(&file, "agent\n").expect("external write");

        assert_eq!(app.save_file().expect("save"), SaveOutcome::Failed);
        assert_eq!(fs::read_to_string(&file).expect("read"), "agent\n");
        let tab = &app.tabs[app.active_tab];
        assert!(tab.conflict_prompt_open);
        assert_eq!(tab.conflict_disk_text.as_deref(), Some("agent\n"));
        assert!(tab.dirty);

        // "Keep mine" acknowledges the disk version; the next save writes.
        app.handle_key(key(KeyCode::Char('k'))).expect("keep");
        assert_eq!(app.save_file().expect("save"), SaveOutcome::Saved);
        assert_eq!(fs::read_to_string(&file).expect("read"), "mine old\n");
    }

    #[test]
    fn save_of_clean_buffer_reloads_external_change_instead_of_reverting_it() {
        let root = tempdir().expect("root");
        let other = tempdir().expect("other");
        let file = other.path().join("todo.md");
        fs::write(&file, "old\n").expect("write");
        let mut app = new_app(root.path());
        app.open_file(file.clone()).expect("open");
        fs::write(&file, "agent\n").expect("external write");

        assert_eq!(app.save_file().expect("save"), SaveOutcome::Failed);
        assert_eq!(fs::read_to_string(&file).expect("read"), "agent\n");
        assert_eq!(app.tabs[app.active_tab].editor.lines()[0], "agent");
    }

    #[test]
    fn clean_save_acknowledges_external_removal_of_trailing_newline() {
        let root = tempdir().expect("root");
        let other = tempdir().expect("other");
        let file = other.path().join("todo.md");
        fs::write(&file, "old\n").expect("write");
        let mut app = new_app(root.path());
        app.open_file(file.clone()).expect("open");
        fs::write(&file, "old").expect("external write");

        assert_eq!(app.save_file().expect("reload"), SaveOutcome::Failed);
        assert_eq!(
            app.tabs[app.active_tab].open_disk_snapshot.as_deref(),
            Some("old")
        );
        assert_eq!(app.save_file().expect("save"), SaveOutcome::Saved);
        assert_eq!(fs::read_to_string(&file).expect("read"), "old\n");
    }

    #[test]
    fn close_prompt_enter_saves_then_closes() {
        let tmp = tempdir().expect("tempdir");
        let (mut app, file) = dirty_app(tmp.path());
        app.pending = PendingAction::ClosePrompt;
        app.handle_pending_key(key(ratatui::crossterm::event::KeyCode::Enter))
            .expect("enter");
        assert_eq!(fs::read_to_string(&file).expect("read"), "new old\n");
        assert!(app.tabs.is_empty());
    }

    #[test]
    fn notebook_reformat_yes_saves_and_keeps_tab() {
        let tmp = tempdir().expect("tempdir");
        let (mut app, file) = dirty_app(tmp.path());
        app.pending = PendingAction::NotebookReformat { then_close: false };
        app.handle_pending_key(key(ratatui::crossterm::event::KeyCode::Char('y')))
            .expect("y");
        assert!(matches!(app.pending, PendingAction::None));
        assert_eq!(fs::read_to_string(&file).expect("read"), "new old\n");
        assert_eq!(app.tabs.len(), 1);
        assert!(!app.tabs[0].dirty);
        assert!(app.tabs[0].reformat_confirmed);
    }

    #[test]
    fn notebook_reformat_yes_with_then_close_saves_and_closes() {
        let tmp = tempdir().expect("tempdir");
        let (mut app, file) = dirty_app(tmp.path());
        app.pending = PendingAction::NotebookReformat { then_close: true };
        app.handle_pending_key(key(ratatui::crossterm::event::KeyCode::Char('y')))
            .expect("y");
        assert!(matches!(app.pending, PendingAction::None));
        assert_eq!(fs::read_to_string(&file).expect("read"), "new old\n");
        assert!(app.tabs.is_empty());
    }

    #[test]
    fn notebook_reformat_no_or_esc_keeps_tab_dirty() {
        use ratatui::crossterm::event::KeyCode;
        for code in [KeyCode::Char('n'), KeyCode::Esc] {
            let tmp = tempdir().expect("tempdir");
            let (mut app, file) = dirty_app(tmp.path());
            app.pending = PendingAction::NotebookReformat { then_close: true };
            app.handle_pending_key(key(code)).expect("answer");
            assert!(matches!(app.pending, PendingAction::None));
            assert_eq!(app.status, "Save canceled");
            assert_eq!(fs::read_to_string(&file).expect("read"), "old\n");
            assert_eq!(app.tabs.len(), 1);
            assert!(app.tabs[0].dirty);
            assert!(!app.tabs[0].reformat_confirmed);
        }
    }

    #[test]
    fn notebook_reformat_click_outside_cancels() {
        use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
        let tmp = tempdir().expect("tempdir");
        let (mut app, file) = dirty_app(tmp.path());
        app.pending = PendingAction::NotebookReformat { then_close: true };
        app.handle_mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 0,
            row: 0,
            modifiers: ratatui::crossterm::event::KeyModifiers::NONE,
        })
        .expect("click");
        assert!(matches!(app.pending, PendingAction::None));
        assert_eq!(app.status, "Save canceled");
        assert_eq!(fs::read_to_string(&file).expect("read"), "old\n");
        assert!(app.tabs[0].dirty);
    }

    #[test]
    fn notebook_reformat_prompt_renders() {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;
        let tmp = tempdir().expect("tempdir");
        let (mut app, _) = dirty_app(tmp.path());
        app.pending = PendingAction::NotebookReformat { then_close: false };
        let mut term = Terminal::new(TestBackend::new(140, 45)).expect("terminal");
        term.draw(|f| crate::ui::draw(&mut app, f)).expect("draw");
        let screen: String = term
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(screen.contains("Reformat Notebook"));
        assert!(screen.contains("JSON whitespace"));
        assert!(screen.contains("Y: Save"));
    }
}
