use super::App;
use std::io;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};

use crate::keybinds::KeyScope;
use crate::types::{Focus, PendingAction, PromptMode, SAVE_AS_PREFIX};
use crate::util::{inside, to_u16_saturating};

impl App {
    pub(crate) fn handle_key(&mut self, key: KeyEvent) -> io::Result<()> {
        if key.kind != KeyEventKind::Press {
            return Ok(());
        }

        if self.keybind_editor.open {
            return self.handle_keybind_editor_key(key);
        }
        if self.file_picker_open {
            return self.handle_file_picker_key(key);
        }
        if self.active_tab().is_some_and(|t| t.recovery_prompt_open) {
            return self.handle_recovery_prompt_key(key);
        }
        if self.active_tab().is_some_and(|t| t.conflict_prompt_open) {
            return self.handle_conflict_prompt_key(key);
        }
        if self.prompt.is_some() {
            return self.handle_prompt_key(key);
        }
        if self.completion.open {
            return self.handle_completion_key(key);
        }
        if self.diff_view.open {
            return self.handle_diff_view_key(key);
        }
        if self.search_results.open {
            return self.handle_search_results_key(key);
        }
        if self.editor_context_menu_open {
            return self.handle_editor_context_menu_key(key);
        }
        if self.context_menu.open {
            return self.handle_context_menu_key(key);
        }
        if self.theme_browser_open {
            return self.handle_theme_browser_key(key);
        }
        if self.menu_open {
            return self.handle_menu_key(key);
        }
        if self.help_open {
            return self.handle_help_key(key);
        }

        if self.handle_pending_key(key)? {
            return Ok(());
        }

        // Global keybind lookup
        if let Some(action) = self.keybinds.lookup(&key, KeyScope::Global) {
            return self.run_key_action(action);
        }

        // Non-remappable keys
        match (key.modifiers, key.code) {
            (_, KeyCode::Esc) => {
                if self.active_tab().is_some() && self.is_dirty() {
                    self.pending = PendingAction::ClosePrompt;
                    self.set_status("Unsaved changes: Enter save+close | Esc discard | C cancel");
                    return Ok(());
                }
                if self.focus == Focus::Editor && self.active_tab().is_some() {
                    self.close_file();
                    return Ok(());
                }
            }
            (KeyModifiers::NONE, KeyCode::Tab) => {
                if self.focus == Focus::Editor {
                    // Keep Tab in editor so inline/popup completion can work.
                } else if self.files_view_open {
                    self.focus = Focus::Tree;
                    self.set_status("Focus: files");
                } else {
                    self.focus = Focus::Editor;
                    self.set_status("Files view is hidden");
                }
                if self.focus != Focus::Editor {
                    return Ok(());
                }
            }
            (KeyModifiers::NONE, KeyCode::Delete) if self.focus == Focus::Tree => {
                if let Some(item) = self.selected_item().cloned() {
                    if item.path == self.root {
                        self.set_status("Cannot delete project root");
                        return Ok(());
                    }
                    self.pending = PendingAction::Delete(item.path.clone());
                    self.set_status(format!(
                        "Delete {} ? Press Enter to confirm, Esc to cancel.",
                        item.name,
                    ));
                }
                return Ok(());
            }
            _ => {}
        }

        match self.focus {
            Focus::Tree => self.handle_tree_key(key),
            Focus::Editor => self.handle_editor_key(key),
        }
    }
    pub(crate) fn handle_mouse(&mut self, mouse: MouseEvent) -> io::Result<()> {
        // A minimap drag ends on any left-button release, wherever it lands,
        // before any modal, tree, or pane branch can return early.
        if matches!(mouse.kind, MouseEventKind::Up(MouseButton::Left)) {
            self.minimap_dragging = false;
        }
        // A gutter drag stays captured wherever the pointer goes, and ends on
        // any left-button release. A click without movement saves nothing.
        self.mouse_pos = Some((mouse.column, mouse.row));
        if self.gutter_resizing.is_some() {
            if matches!(
                mouse.kind,
                MouseEventKind::Drag(MouseButton::Left) | MouseEventKind::Moved
            ) {
                self.drag_gutter_to(mouse.column);
            } else if matches!(mouse.kind, MouseEventKind::Up(MouseButton::Left))
                && self.end_gutter_resize()
            {
                self.persist_state();
                self.set_status(format!("Gutter width: {}", self.gutter_width()));
            }
            return Ok(());
        }
        if self.help_open {
            match mouse.kind {
                MouseEventKind::Down(MouseButton::Left) => self.help_open = false,
                MouseEventKind::ScrollDown => self.scroll_help(3),
                MouseEventKind::ScrollUp => self.scroll_help(-3),
                _ => {}
            }
            return Ok(());
        }

        // Modal states: handle prompt clicks or dismiss on click outside
        if self.prompt.is_some()
            || matches!(
                self.pending,
                PendingAction::ClosePrompt
                    | PendingAction::Delete(_)
                    | PendingAction::NotebookReformat { .. }
            )
            || self
                .active_tab()
                .is_some_and(|t| t.recovery_prompt_open || t.conflict_prompt_open)
        {
            if matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left)) {
                // If prompt is open and click is inside the input area, move cursor
                if self.prompt.is_some() && inside(mouse.column, mouse.row, self.prompt_rect) {
                    if let Some(prompt) = self.prompt.as_mut() {
                        use unicode_width::UnicodeWidthChar;
                        let prefix = if matches!(prompt.mode, PromptMode::SaveUntitled { .. }) {
                            SAVE_AS_PREFIX.len() as u16
                        } else {
                            1
                        };
                        let width = self.prompt_rect.width.saturating_sub(prefix + 1);
                        let col = usize::from(
                            mouse
                                .column
                                .saturating_sub(self.prompt_rect.x.saturating_add(prefix)),
                        ) + prompt.input_scroll(width);
                        let mut used = 0;
                        prompt.cursor = prompt.value.len();
                        for (index, ch) in prompt.value.char_indices() {
                            if used >= col {
                                prompt.cursor = index;
                                break;
                            }
                            used += ch.width().unwrap_or(0);
                        }
                    }
                    return Ok(());
                }
                // Dismiss the modal on click outside (Esc-equivalent)
                if self.prompt.is_some() {
                    self.prompt = None;
                } else if matches!(self.pending, PendingAction::Delete(_)) {
                    self.pending = PendingAction::None;
                    self.set_status("Delete cancelled");
                } else if matches!(self.pending, PendingAction::ClosePrompt) {
                    self.pending = PendingAction::None;
                    self.set_status("Close cancelled");
                } else if matches!(self.pending, PendingAction::NotebookReformat { .. }) {
                    self.pending = PendingAction::None;
                    self.set_status("Save canceled");
                } else if let Some(tab) = self.active_tab_mut() {
                    if tab.recovery_prompt_open {
                        tab.recovery_prompt_open = false;
                    } else if tab.conflict_prompt_open {
                        tab.conflict_prompt_open = false;
                    }
                }
            }
            return Ok(());
        }

        if self.diff_view.open {
            return self.handle_diff_view_mouse(mouse);
        }
        if self.search_results.open {
            return self.handle_search_results_mouse(mouse);
        }
        if self.completion.open {
            return self.handle_completion_mouse(mouse);
        }

        if self.editor_context_menu_open {
            return self.handle_editor_context_menu_mouse(mouse);
        }

        if self.context_menu.open {
            return self.handle_context_menu_mouse(mouse);
        }

        if self.menu_open {
            return self.handle_menu_mouse(mouse);
        }

        if self.theme_browser_open {
            return self.handle_theme_browser_mouse(mouse);
        }

        if self.files_view_open {
            match mouse.kind {
                MouseEventKind::Down(MouseButton::Left) => {
                    if inside(mouse.column, mouse.row, self.divider_rect) {
                        self.divider_dragging = true;
                        return Ok(());
                    }
                }
                MouseEventKind::Drag(MouseButton::Left) | MouseEventKind::Moved => {
                    if self.divider_dragging {
                        // Convert absolute X to pane width by using content frame start.
                        let desired = mouse.column.saturating_sub(self.tree_rect.x);
                        self.files_pane_width = desired.max(Self::MIN_FILES_PANE_WIDTH);
                        self.clamp_files_pane_width(
                            // The divider column lives inside the editor column,
                            // which may be split into two panes.
                            self.editor_column_rect.width + self.tree_rect.width,
                        );
                        return Ok(());
                    }
                }
                MouseEventKind::Up(MouseButton::Left) if self.divider_dragging => {
                    self.divider_dragging = false;
                    self.persist_state();
                    self.set_status(format!("Files pane width: {}", self.files_pane_width));
                    return Ok(());
                }
                _ => {}
            }
        }

        if inside(mouse.column, mouse.row, self.tree_rect) {
            match mouse.kind {
                MouseEventKind::Down(MouseButton::Left) => {
                    if inside(mouse.column, mouse.row, self.tree_expand_btn_rect) {
                        self.tree_expand_all()?;
                        self.set_status("Expanded all folders");
                        return Ok(());
                    }
                    if inside(mouse.column, mouse.row, self.tree_collapse_btn_rect) {
                        self.tree_collapse_all()?;
                        self.set_status("Collapsed all folders");
                        return Ok(());
                    }
                    if let Some(idx) = self.tree_index_from_mouse(mouse.row) {
                        self.selected = idx;
                        let path = self.tree[idx].path.clone();
                        if path.is_dir() {
                            self.tree_activate_selected()?;
                            self.focus = Focus::Tree;
                        } else {
                            // Double-click detection (400ms threshold)
                            let is_double_click =
                                self.last_tree_click.as_ref().is_some_and(|(t, prev_idx)| {
                                    *prev_idx == idx && t.elapsed() < Duration::from_millis(400)
                                });
                            self.last_tree_click = Some((Instant::now(), idx));
                            if is_double_click {
                                // Double-click opens as sticky
                                self.open_file_as(path, false)?;
                            } else {
                                // Single-click opens as preview
                                self.open_file_as(path, true)?;
                            }
                        }
                    }
                }
                MouseEventKind::Down(MouseButton::Right) => {
                    self.open_tree_context_menu_at(mouse.column, mouse.row);
                }
                MouseEventKind::ScrollDown => {
                    self.selected =
                        (self.selected + Self::SCROLL_LINES).min(self.tree.len().saturating_sub(1));
                }
                MouseEventKind::ScrollUp => {
                    self.selected = self.selected.saturating_sub(Self::SCROLL_LINES);
                }
                _ => {}
            }
            return Ok(());
        }

        // Split divider: drag to resize the two panes.
        if self.is_split() {
            match mouse.kind {
                MouseEventKind::Down(MouseButton::Left)
                    if inside(mouse.column, mouse.row, self.split_divider_rect) =>
                {
                    self.split_dragging = true;
                    return Ok(());
                }
                MouseEventKind::Drag(MouseButton::Left) | MouseEventKind::Moved
                    if self.split_dragging =>
                {
                    self.drag_split_to(mouse.column, mouse.row);
                    return Ok(());
                }
                MouseEventKind::Up(MouseButton::Left) if self.split_dragging => {
                    self.split_dragging = false;
                    return Ok(());
                }
                _ => {}
            }
            // Interacting with the other pane focuses it; the rects swap, so the
            // handlers below then operate on it as the focused pane.
            let in_other = self.other_pane.as_ref().is_some_and(|p| {
                inside(mouse.column, mouse.row, p.editor_rect)
                    || inside(mouse.column, mouse.row, p.tab_bar_rect)
            });
            if in_other
                && matches!(
                    mouse.kind,
                    MouseEventKind::Down(_) | MouseEventKind::ScrollDown | MouseEventKind::ScrollUp
                )
            {
                self.focus_other_pane();
            }
        }

        // Tab bar click detection (its own row above the editor block)
        if inside(mouse.column, mouse.row, self.tab_bar_rect) {
            match mouse.kind {
                MouseEventKind::Down(MouseButton::Left) => {
                    for (i, (name_rect, close_rect)) in self.tab_rects.iter().enumerate() {
                        if inside(mouse.column, mouse.row, *close_rect) {
                            // Click on [x] — close this tab
                            if self.tabs[i].dirty {
                                self.switch_to_tab(i);
                                self.pending = PendingAction::ClosePrompt;
                                self.set_status(
                                    "Unsaved changes: Enter save+close | Esc discard | C cancel",
                                );
                            } else {
                                self.close_tab_at(i);
                            }
                            return Ok(());
                        }
                        if inside(mouse.column, mouse.row, *name_rect) {
                            // Click on tab name — switch to it
                            self.switch_to_tab(i);
                            return Ok(());
                        }
                    }
                    return Ok(());
                }
                // Scroll events on the tab bar are forwarded to the editor below
                MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {}
                _ => return Ok(()),
            }
        }

        let scroll_over_tabs = inside(mouse.column, mouse.row, self.tab_bar_rect)
            && matches!(
                mouse.kind,
                MouseEventKind::ScrollDown | MouseEventKind::ScrollUp
            );
        if inside(mouse.column, mouse.row, self.editor_rect) || scroll_over_tabs {
            // Minimap: click or drag to scroll the editor to that region.
            if let Some(mm) = self.minimap_rect() {
                let in_minimap = inside(mouse.column, mouse.row, mm);
                match mouse.kind {
                    MouseEventKind::Down(MouseButton::Left) if in_minimap => {
                        self.focus = Focus::Editor;
                        self.minimap_dragging = true;
                        self.scroll_to_minimap_row(mouse.row.saturating_sub(mm.y) as usize);
                        return Ok(());
                    }
                    MouseEventKind::Drag(MouseButton::Left) | MouseEventKind::Moved
                        if self.minimap_dragging =>
                    {
                        let row = mouse.row.clamp(mm.y, mm.bottom().saturating_sub(1));
                        self.scroll_to_minimap_row((row - mm.y) as usize);
                        return Ok(());
                    }
                    _ => {}
                }
            }
            match mouse.kind {
                MouseEventKind::Down(MouseButton::Left) => {
                    self.focus = Focus::Editor;
                    let inner_x = mouse.column.saturating_sub(self.editor_inner_rect().x);
                    let (gutter_width, number_width, markers) = self.gutter_layout();
                    if inner_x < gutter_width {
                        if inner_x == gutter_width - 2 {
                            // Gutter line → drag to resize the gutter
                            self.gutter_resizing = Some(self.editor_gutter_width);
                        } else if inner_x < number_width {
                            // Line number area → select full line
                            if let Some(row) = self.gutter_row_from_mouse(mouse.row) {
                                self.select_line(row);
                                self.gutter_drag_anchor = Some(row);
                                self.editor_dragging = true;
                            }
                        } else if markers && inner_x < number_width + 4 {
                            // Fold/marker area → toggle fold
                            if let Some(row) = self.gutter_row_from_mouse(mouse.row) {
                                self.toggle_fold_at_row(row);
                            }
                        }
                        return Ok(());
                    }
                    if let Some((row, col)) = self.editor_pos_from_mouse(mouse.column, mouse.row) {
                        if let Some(tab) = self.active_tab_mut() {
                            tab.editor.move_cursor(ratatui_textarea::CursorMove::Jump(
                                to_u16_saturating(row),
                                to_u16_saturating(col),
                            ));
                            tab.editor.cancel_selection();
                        }
                        self.editor_dragging = true;
                        self.editor_drag_anchor = Some((row, col));
                    }
                }
                MouseEventKind::Drag(MouseButton::Left) => {
                    if let Some(anchor) = self.gutter_drag_anchor {
                        if let Some(target) = self.gutter_row_from_mouse(mouse.row) {
                            self.select_line_range(anchor, target);
                        }
                    } else {
                        self.extend_mouse_selection(mouse.column, mouse.row);
                    }
                }
                MouseEventKind::Moved => {
                    if self.editor_dragging {
                        if let Some(anchor) = self.gutter_drag_anchor {
                            if let Some(target) = self.gutter_row_from_mouse(mouse.row) {
                                self.select_line_range(anchor, target);
                            }
                        } else {
                            self.extend_mouse_selection(mouse.column, mouse.row);
                        }
                    } else {
                        return Ok(());
                    }
                }
                MouseEventKind::Up(MouseButton::Left) => {
                    self.editor_dragging = false;
                    self.editor_drag_anchor = None;
                    self.gutter_drag_anchor = None;
                    return Ok(());
                }
                MouseEventKind::Down(MouseButton::Right) => {
                    self.focus = Focus::Editor;
                    self.editor_context_menu_pos = (mouse.column, mouse.row);
                    self.editor_context_menu_index = 0;
                    self.editor_context_menu_open = true;
                    return Ok(());
                }
                MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                    if self
                        .active_tab()
                        .is_some_and(|t| t.visible_rows_map.is_empty())
                    {
                        self.rebuild_visible_rows();
                    }
                    let viewport_h = self.editor_inner_rect().height as usize;
                    if let Some(tab) = self.active_tab_mut() {
                        let max_scroll =
                            tab.visible_rows_map.len().saturating_sub(viewport_h.max(1));
                        match mouse.kind {
                            MouseEventKind::ScrollDown => {
                                tab.editor_scroll_row = tab
                                    .editor_scroll_row
                                    .saturating_add(Self::SCROLL_LINES)
                                    .min(max_scroll)
                            }
                            MouseEventKind::ScrollUp => {
                                tab.editor_scroll_row =
                                    tab.editor_scroll_row.saturating_sub(Self::SCROLL_LINES)
                            }
                            _ => {}
                        }
                    }
                    // Move cursor to stay within the visible viewport so that
                    // subsequent actions don't snap the scroll back to the old
                    // cursor position.
                    self.clamp_cursor_to_viewport();
                    return Ok(());
                }
                MouseEventKind::ScrollLeft | MouseEventKind::ScrollRight => {
                    if !self.word_wrap
                        && let Some(tab) = self.active_tab_mut()
                    {
                        match mouse.kind {
                            MouseEventKind::ScrollLeft => {
                                tab.editor_scroll_col =
                                    tab.editor_scroll_col.saturating_sub(Self::SCROLL_LINES);
                            }
                            MouseEventKind::ScrollRight => {
                                tab.editor_scroll_col =
                                    tab.editor_scroll_col.saturating_add(Self::SCROLL_LINES);
                            }
                            _ => {}
                        }
                    }
                    return Ok(());
                }
                _ => return Ok(()),
            }
            self.sync_editor_scroll_guess();
            self.refresh_inline_ghost();
            return Ok(());
        }

        Ok(())
    }
}
