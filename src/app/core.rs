use super::notebook_io::{is_ipynb_path, write_nbtokens_sidecar};
use super::{
    App, CompletionState, ContextMenuState, DiffViewState, KeybindEditorState, SearchResultsState,
    SplitDirection,
};
use crate::minimap::{MINIMAP_MIN_PANE_WIDTH, MINIMAP_WIDTH, centered_scroll, lines_per_row};
use ratatui::widgets::ListState;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use arboard::Clipboard;
use notify::{Config, EventKind, EventKindMask, RecommendedWatcher, RecursiveMode, Watcher};
use ratatui::layout::Rect;

use crate::keybinds::{KeyAction, load_keybindings};
use crate::lsp_client::resolve_rust_analyzer_bin;
use crate::persistence::{
    PersistedState, autosave_path_for, load_persisted_state, nbtokens_path_for,
    save_persisted_state,
};
use crate::syntax::SyntaxLang;
use crate::tab::{FoldRange, Tab};
use crate::theme::{Theme, load_themes};
use crate::types::{CommandAction, Focus, PendingAction, PromptMode, PromptState};
use crate::ui::status_bar_rows;
use crate::util::{
    command_action_label, compute_git_change_summary, compute_git_file_statuses,
    compute_tab_fold_ranges, detect_git_branch, relative_path, spawn_git_refresh, text_to_lines,
    to_u16_saturating, wrap_segments_for_line,
};

impl App {
    pub(crate) const INLINE_GHOST_MIN_PREFIX: usize = 3;
    pub(crate) const DEFAULT_GUTTER_WIDTH: u16 = 11;
    pub(crate) const MIN_GUTTER_WIDTH: u16 = 4;
    pub(crate) const MAX_GUTTER_WIDTH: u16 = 20;
    pub(crate) const MIN_FILES_PANE_WIDTH: u16 = 18;
    pub(crate) const MIN_EDITOR_PANE_WIDTH: u16 = 28;
    pub(crate) const FS_REFRESH_DEBOUNCE_MS: u64 = 120;
    pub(crate) const AUTOSAVE_INTERVAL_MS: u64 = 2000;
    pub(crate) const SCROLL_LINES: usize = 3;

    pub(crate) fn new(root: PathBuf) -> io::Result<Self> {
        let mut app = Self::without_workspace(root);
        app.load_workspace()?;
        Ok(app)
    }

    /// An app that has not read `root` yet; see [`Self::load_workspace`].
    pub(crate) fn without_workspace(root: PathBuf) -> Self {
        let themes = load_themes();
        let default_theme_index = themes
            .iter()
            .position(|t| t.name == "One Dark Pro")
            .unwrap_or(0);
        let mut expanded = HashSet::new();
        expanded.insert(root.clone());
        let mut app = Self {
            root,
            tree: Vec::new(),
            selected: 0,
            tree_state: ListState::default(),
            expanded,
            focus: Focus::Tree,
            tabs: Vec::new(),
            active_tab: 0,
            closed_files: Vec::new(),
            last_tree_click: None,
            status: String::new(),
            status_set_at: None,
            pending: PendingAction::None,
            quit: false,
            files_view_open: true,
            workspace_loaded: false,
            files_pane_width: 32,
            divider_dragging: false,
            menu_open: false,
            menu_index: 0,
            menu_query: String::new(),
            menu_results: Vec::new(),
            menu_rect: Rect::default(),
            menu_list: Default::default(),
            theme_list: Default::default(),
            file_picker_list: Default::default(),
            search_results_list: Default::default(),
            theme_browser_open: false,
            theme_browser_rect: Rect::default(),
            theme_index: default_theme_index,
            preview_revert_index: default_theme_index,
            themes,
            active_theme_index: default_theme_index,
            help_open: false,
            help_scroll: 0,
            tree_expand_btn_rect: Rect::default(),
            tree_collapse_btn_rect: Rect::default(),
            tree_rect: Rect::default(),
            editor_rect: Rect::default(),
            divider_rect: Rect::default(),
            tab_rects: Vec::new(),
            tab_bar_rect: Rect::default(),
            split: None,
            other_pane: None,
            focused_pane_first: true,
            split_ratio: Self::DEFAULT_SPLIT_RATIO,
            split_divider_rect: Rect::default(),
            split_dragging: false,
            editor_column_rect: Rect::default(),
            minimap_enabled: true,
            minimap_dragging: false,
            slim_mode: false,
            context_menu: ContextMenuState {
                open: false,
                index: 0,
                target: None,
                pos: (0, 0),
                rect: Rect::default(),
            },
            prompt: None,
            prompt_rect: Rect::default(),
            clipboard: Clipboard::new().ok(),
            editor_context_menu_open: false,
            editor_context_menu_index: 0,
            editor_context_menu_pos: (0, 0),
            editor_context_menu_rect: Rect::default(),
            editor_dragging: false,
            editor_drag_anchor: None,
            gutter_drag_anchor: None,
            editor_gutter_width: Self::DEFAULT_GUTTER_WIDTH,
            gutter_resizing: None,
            mouse_pos: None,
            search_results: SearchResultsState {
                open: false,
                query: String::new(),
                results: Vec::new(),
                index: 0,
            },
            search_results_rect: Rect::default(),
            diff_view: DiffViewState::default(),
            file_picker_open: false,
            file_picker_query: String::new(),
            file_picker_results: Vec::new(),
            file_picker_index: 0,
            file_picker_rect: Rect::default(),
            lsp: None,
            completion: CompletionState {
                open: false,
                items: Vec::new(),
                index: 0,
                rect: Rect::default(),
                ghost: None,
                prefix: String::new(),
            },
            pending_completion_request: None,
            pending_definition_request: None,
            fs_watcher: None,
            fs_rx: None,
            fs_refresh_pending: false,
            fs_full_refresh_pending: false,
            fs_changed_paths: HashSet::new(),
            last_fs_refresh: Instant::now(),
            autosave_last_write: Instant::now(),
            replace_after_find: false,
            git_branch: None,
            enhanced_keys: false,
            word_wrap: false,
            wrap_width_cache: usize::MAX,
            wrap_rebuild_deadline: None,
            keybinds: load_keybindings(),
            keybind_editor: KeybindEditorState {
                open: false,
                index: 0,
                recording: false,
                query: String::new(),
                conflict: None,
                actions: KeyAction::all().to_vec(),
            },
            git_file_statuses: HashMap::new(),
            git_change_summary: Default::default(),
            git_result_rx: None,
            git_refresh_in_flight: false,
            git_thread_handle: None,
            cached_file_list: Vec::new(),
            notebook_runs: Vec::new(),
            last_run_result: Vec::new(),
            jupyter_cmd: vec!["jupyter".to_string()],
        };
        app.restore_persisted_state();
        app
    }

    /// Read the root directory: file tree, git state and the recursive
    /// watcher. A blank start defers this, because `root` may be the home
    /// directory and the watcher visits every directory below it on Linux.
    pub(crate) fn load_workspace(&mut self) -> io::Result<()> {
        self.rebuild_tree()?;
        self.git_branch = detect_git_branch(&self.root);
        self.git_file_statuses = compute_git_file_statuses(&self.root);
        self.git_change_summary = compute_git_change_summary(&self.root);
        self.start_fs_watcher();
        self.workspace_loaded = true;
        let has_ra = resolve_rust_analyzer_bin().is_some();
        let has_rg = Command::new("rg").arg("--version").output().is_ok();
        if !has_ra || !has_rg {
            let mut missing = Vec::new();
            if !has_ra {
                missing.push("rust-analyzer");
            }
            if !has_rg {
                missing.push("rg");
            }
            self.set_status(format!(
                "Missing tools: {}. Run `lazyide --setup` to install.",
                missing.join(", ")
            ));
        } else {
            self.set_status(format!("Root: {}", self.root.display()));
        }
        Ok(())
    }

    /// Show or hide the Files pane, loading the workspace the first time it
    /// is shown after a blank start.
    pub(crate) fn toggle_files_view(&mut self) -> io::Result<()> {
        if self.files_view_open {
            self.files_view_open = false;
            self.focus = Focus::Editor;
            self.set_status("Files view hidden");
            return Ok(());
        }
        if self.workspace_loaded {
            self.set_status("Files view shown");
        } else {
            self.load_workspace()?;
        }
        self.files_view_open = true;
        Ok(())
    }

    pub(crate) fn start_fs_watcher(&mut self) {
        let (tx, rx) = mpsc::channel::<super::FsChangeEvent>();
        let mut watcher = match RecommendedWatcher::new(
            move |res: Result<notify::Event, notify::Error>| {
                if let Ok(event) = res {
                    let full_refresh = matches!(event.kind, EventKind::Any | EventKind::Other);
                    let _ = tx.send(super::FsChangeEvent {
                        paths: event.paths,
                        full_refresh,
                    });
                }
            },
            // No open events: a refresh opens files and directories itself, so on
            // Linux each refresh would trigger the next one.
            Config::default()
                .with_poll_interval(Duration::from_millis(250))
                .with_event_kinds(EventKindMask::CORE | EventKindMask::ACCESS_CLOSE),
        ) {
            Ok(w) => w,
            Err(err) => {
                self.set_status(format!("Filesystem watch unavailable: {err}"));
                return;
            }
        };
        if let Err(err) = watcher.watch(&self.root, RecursiveMode::Recursive) {
            self.set_status(format!("Filesystem watch unavailable: {err}"));
            return;
        }
        self.fs_rx = Some(rx);
        self.fs_watcher = Some(watcher);
        self.fs_refresh_pending = false;
        self.fs_full_refresh_pending = false;
        self.fs_changed_paths.clear();
        self.last_fs_refresh = Instant::now();
    }

    pub(crate) fn poll_fs_changes(&mut self) -> io::Result<()> {
        let mut saw_event = false;
        if let Some(rx) = self.fs_rx.as_ref() {
            while let Ok(change) = rx.try_recv() {
                saw_event = true;
                if change.full_refresh {
                    self.fs_full_refresh_pending = true;
                }
                for path in change.paths {
                    let abs = if path.is_absolute() {
                        path
                    } else {
                        self.root.join(path)
                    };
                    if abs.starts_with(self.root.join(".git")) {
                        self.fs_full_refresh_pending = true;
                    }
                    self.fs_changed_paths.insert(abs);
                }
            }
        }
        if saw_event {
            self.fs_refresh_pending = true;
        }
        if self.fs_refresh_pending
            && self.last_fs_refresh.elapsed() >= Duration::from_millis(Self::FS_REFRESH_DEBOUNCE_MS)
        {
            self.rebuild_tree()?;
            if self.file_picker_open {
                self.refresh_file_picker_results();
            }
            if let Some(path) = self.open_path().cloned() {
                if !path.exists() {
                    if self.is_dirty() {
                        self.set_status(
                            "Open file was removed externally (unsaved buffer preserved)",
                        );
                    } else {
                        self.close_tab_without_history(self.active_tab);
                        self.set_status("Open file was removed externally");
                    }
                } else if !self.is_dirty() {
                    self.reload_open_file_from_disk_if_pristine()?;
                } else {
                    self.maybe_flag_external_conflict()?;
                }
            }
            // Dispatch async git refresh if not already in flight
            if !self.git_refresh_in_flight {
                // Join the previous thread (prevents handle accumulation)
                if let Some(handle) = self.git_thread_handle.take()
                    && handle.join().is_err()
                {
                    self.set_status("Git refresh thread panicked");
                }
                let root = self.root.clone();
                let tab_paths: Vec<(PathBuf, usize, bool)> = self
                    .all_tabs()
                    .filter(|tab| !tab.untitled)
                    .map(|tab| {
                        let lines = tab.editor.lines().len();
                        (tab.path.clone(), lines, tab.is_notebook())
                    })
                    .collect();
                let (tx, rx) = mpsc::channel();
                self.git_result_rx = Some(rx);
                self.git_refresh_in_flight = true;
                self.git_thread_handle = Some(spawn_git_refresh(root, tab_paths, tx));
            }
            self.fs_refresh_pending = false;
            self.fs_full_refresh_pending = false;
            self.fs_changed_paths.clear();
            self.last_fs_refresh = Instant::now();
        }
        Ok(())
    }

    pub(crate) fn poll_git_results(&mut self) {
        let result = self
            .git_result_rx
            .as_ref()
            .and_then(|rx| rx.try_recv().ok());
        let Some(result) = result else {
            return;
        };
        self.git_refresh_in_flight = false;
        self.git_branch = result.branch;
        self.git_file_statuses = result.file_statuses;
        self.git_change_summary = result.change_summary;
        for (path, line_status) in result.line_statuses {
            if let Some(tab) = self.all_tabs_mut().find(|t| t.path == path) {
                tab.git_line_status = line_status;
            }
        }
    }

    pub(crate) fn reload_open_file_from_disk_if_pristine(&mut self) -> io::Result<()> {
        let Some(path) = self.open_path().cloned() else {
            return Ok(());
        };
        if self.is_dirty() || !path.exists() {
            return Ok(());
        }
        if self.tabs[self.active_tab].is_notebook() {
            return self.reload_pristine_notebook(&path);
        }
        let bytes = fs::read(&path)?;
        let disk_text = String::from_utf8_lossy(&bytes).to_string();
        let current_text = self.tabs[self.active_tab].editor.lines().join("\n");
        if disk_text == current_text
            || self.tabs[self.active_tab].open_disk_snapshot.as_deref() == Some(disk_text.as_str())
        {
            // Our save may add a final newline on disk. Don't reload the
            // just-saved editor and discard its cursor/undo history.
            return Ok(());
        }
        let lines = text_to_lines(&disk_text);
        let (row, col) = self.tabs[self.active_tab].editor.cursor();
        let clamped_row = row.min(lines.len().saturating_sub(1));
        let line_len = lines[clamped_row].chars().count();
        let clamped_col = col.min(line_len);
        self.replace_editor_text(lines, (clamped_row, clamped_col));
        if let Some(tab) = self.active_tab_mut() {
            tab.dirty = false;
            tab.open_disk_snapshot = Some(disk_text);
        }
        self.notify_lsp_did_change();
        self.set_status(format!(
            "Reloaded {} from disk",
            relative_path(&self.root, &path).display()
        ));
        Ok(())
    }

    pub(crate) fn active_theme(&self) -> &Theme {
        &self.themes[self.active_theme_index]
    }

    pub(crate) fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active_tab)
    }

    pub(crate) fn active_tab_mut(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active_tab)
    }

    pub(crate) fn open_path(&self) -> Option<&PathBuf> {
        self.active_tab().filter(|t| !t.untitled).map(|t| &t.path)
    }

    /// Syntax language of the active tab (Plain with no tab open).
    pub(crate) fn active_syntax_lang(&self) -> SyntaxLang {
        self.active_tab()
            .map_or(SyntaxLang::Plain, Tab::syntax_lang)
    }

    pub(crate) fn is_dirty(&self) -> bool {
        self.active_tab().is_some_and(|t| t.dirty)
    }

    pub(crate) fn any_tab_dirty(&self) -> bool {
        self.all_tabs().any(|t| t.dirty)
    }

    pub(crate) fn mark_dirty(&mut self) {
        if let Some(tab) = self.active_tab_mut() {
            tab.dirty = true;
            tab.is_preview = false;
        }
    }

    pub(crate) fn switch_to_tab(&mut self, idx: usize) {
        if idx < self.tabs.len() {
            self.active_tab = idx;
            self.completion.reset();
            self.focus = Focus::Editor;
            self.reconcile_activated_notebook();
        }
    }

    pub(crate) fn restore_persisted_state(&mut self) {
        if let Some(saved) = load_persisted_state() {
            self.apply_persisted_state(saved);
        }
    }

    pub(crate) fn apply_persisted_state(&mut self, saved: PersistedState) {
        if let Some(word_wrap) = saved.word_wrap {
            self.word_wrap = word_wrap;
        }
        if let Some(minimap) = saved.minimap {
            self.minimap_enabled = minimap;
        }
        if let Some(slim_mode) = saved.slim_mode {
            self.slim_mode = slim_mode;
        }
        if let Some(width) = saved.files_pane_width {
            self.files_pane_width = width.max(Self::MIN_FILES_PANE_WIDTH);
        }
        if let Some(width) = saved.editor_gutter_width {
            self.editor_gutter_width = width;
        }
        if let Some(idx) = self
            .themes
            .iter()
            .position(|t| t.name.eq_ignore_ascii_case(&saved.theme_name))
        {
            self.active_theme_index = idx;
            self.theme_index = idx;
            self.preview_revert_index = idx;
        }
    }

    pub(crate) fn persisted_state(&self) -> PersistedState {
        PersistedState {
            theme_name: self.active_theme().name.clone(),
            files_pane_width: Some(self.files_pane_width),
            editor_gutter_width: Some(self.editor_gutter_width),
            word_wrap: Some(self.word_wrap),
            minimap: Some(self.minimap_enabled),
            slim_mode: Some(self.slim_mode),
        }
    }

    pub(crate) fn persist_state(&mut self) {
        if save_persisted_state(&self.persisted_state()).is_err() {
            self.set_status("Failed to persist app state");
        }
    }

    pub(crate) fn persist_theme_selection(&mut self) {
        self.persist_state();
    }

    pub(crate) fn toggle_word_wrap(&mut self) {
        self.word_wrap = !self.word_wrap;
        if self.word_wrap {
            // Reset horizontal scroll for all tabs when wrapping takes over
            for tab in self.all_tabs_mut() {
                tab.editor_scroll_col = 0;
            }
        }
        self.wrap_width_cache = self.editor_wrap_width_chars();
        self.rebuild_all_visible_rows_all_panes();
        self.sync_editor_scroll_guess();
        self.persist_state();
        if self.word_wrap {
            self.set_status("Word wrap enabled");
        } else {
            self.set_status("Word wrap disabled");
        }
    }

    pub(crate) fn on_editor_content_changed(&mut self) {
        self.mark_dirty();
        self.notify_lsp_did_change();
        self.recompute_folds();
    }

    pub(crate) fn open_find_prompt(&mut self) {
        self.prompt = Some(PromptState {
            title: "Find in file (regex)".to_string(),
            value: String::new(),
            cursor: 0,
            mode: PromptMode::FindInFile,
        });
    }

    pub(crate) fn open_project_search_prompt(&mut self) {
        self.prompt = Some(PromptState {
            title: "Search in files (ripgrep)".to_string(),
            value: String::new(),
            cursor: 0,
            mode: PromptMode::FindInProject,
        });
    }

    pub(crate) fn open_go_to_line_prompt(&mut self) {
        self.prompt = Some(PromptState {
            title: "Go to line".to_string(),
            value: String::new(),
            cursor: 0,
            mode: PromptMode::GoToLine,
        });
    }

    pub(crate) fn open_replace_prompt(&mut self) {
        self.open_find_prompt();
        self.replace_after_find = true;
    }

    pub(crate) fn open_command_palette(&mut self) {
        self.menu_open = true;
        self.menu_query.clear();
        self.menu_index = 0;
        self.refresh_menu_results();
    }

    pub(crate) fn refresh_menu_results(&mut self) {
        let all = [
            CommandAction::Theme,
            CommandAction::Help,
            CommandAction::QuickOpen,
            CommandAction::FindInFile,
            CommandAction::FindInProject,
            CommandAction::SaveFile,
            CommandAction::ReopenClosedFile,
            CommandAction::RefreshTree,
            CommandAction::ToggleFiles,
            CommandAction::GotoDefinition,
            CommandAction::ReplaceInFile,
            CommandAction::GoToLine,
            CommandAction::Keybinds,
            CommandAction::ToggleWordWrap,
            CommandAction::GitDiff,
            CommandAction::GitMarkBaseline,
            CommandAction::GitClearBaseline,
            CommandAction::SplitVertical,
            CommandAction::SplitHorizontal,
            CommandAction::FocusOtherPane,
            CommandAction::MoveTabToOtherPane,
            CommandAction::ClosePane,
            CommandAction::ToggleMinimap,
            CommandAction::ToggleSlimMode,
            CommandAction::NotebookNextCell,
            CommandAction::NotebookPrevCell,
            CommandAction::NotebookInsertCellBelow,
            CommandAction::NotebookToggleCellType,
            CommandAction::NotebookClearOutputs,
            CommandAction::ReopenAsRawJson,
            CommandAction::ReopenAsNotebook,
            CommandAction::NotebookRunAll,
            CommandAction::NotebookStopRun,
        ];
        // Notebook entries only where they apply, so a user who never opens a
        // notebook sees the same palette as before notebooks existed.
        let notebook_tab = self.active_tab().is_some_and(Tab::is_notebook);
        let raw_ipynb_tab = self
            .active_tab()
            .is_some_and(|t| !t.is_notebook() && is_ipynb_path(&t.path));
        // Every whitespace-separated word must appear in the label, so
        // "split vert" finds "Split Editor Vertically".
        let words: Vec<String> = self
            .menu_query
            .split_whitespace()
            .map(|w| w.to_ascii_lowercase())
            .collect();
        self.menu_results = all
            .into_iter()
            .filter(|a| match a {
                CommandAction::NotebookNextCell
                | CommandAction::NotebookPrevCell
                | CommandAction::NotebookInsertCellBelow
                | CommandAction::NotebookToggleCellType
                | CommandAction::NotebookClearOutputs
                | CommandAction::NotebookRunAll
                | CommandAction::ReopenAsRawJson => notebook_tab,
                // A run outlives its tab, so Stop stays reachable while one runs.
                CommandAction::NotebookStopRun => notebook_tab || !self.notebook_runs.is_empty(),
                CommandAction::ReopenAsNotebook => raw_ipynb_tab,
                _ => true,
            })
            .filter(|a| {
                let label = command_action_label(*a).to_ascii_lowercase();
                words.iter().all(|w| label.contains(w.as_str()))
            })
            .collect();
        self.menu_index = self
            .menu_index
            .min(self.menu_results.len().saturating_sub(1));
    }

    pub(crate) fn run_command_action(&mut self, action: CommandAction) -> io::Result<()> {
        match action {
            CommandAction::Theme => {
                self.theme_browser_open = true;
                self.theme_index = self.active_theme_index;
                self.preview_revert_index = self.active_theme_index;
                self.set_status("Theme browser: arrows preview, Enter keep, Esc revert");
            }
            CommandAction::Help => self.open_help(),
            CommandAction::QuickOpen => {
                self.file_picker_open = true;
                self.file_picker_query.clear();
                self.file_picker_index = 0;
                self.refresh_file_picker_results();
            }
            CommandAction::FindInFile => {
                self.open_find_prompt();
            }
            CommandAction::FindInProject => {
                self.open_project_search_prompt();
            }
            CommandAction::SaveFile => {
                self.save_file()?;
            }
            CommandAction::ReopenClosedFile => self.reopen_last_closed_file()?,
            CommandAction::RefreshTree => self.run_key_action(KeyAction::RefreshTree)?,
            CommandAction::ToggleFiles => self.toggle_files_view()?,
            CommandAction::GotoDefinition => self.request_lsp_definition(),
            CommandAction::ReplaceInFile => {
                self.open_replace_prompt();
            }
            CommandAction::GoToLine => {
                self.open_go_to_line_prompt();
            }
            CommandAction::Keybinds => {
                self.keybind_editor.open = true;
                self.keybind_editor.index = 0;
                self.keybind_editor.recording = false;
                self.keybind_editor.query.clear();
                self.keybind_editor.conflict = None;
                self.refresh_keybind_editor_actions();
            }
            CommandAction::ToggleWordWrap => self.toggle_word_wrap(),
            CommandAction::GitDiff => self.open_diff_view(),
            CommandAction::GitMarkBaseline => self.mark_diff_baseline(),
            CommandAction::GitClearBaseline => self.clear_diff_baseline(),
            CommandAction::SplitVertical => self.split_pane(SplitDirection::Vertical),
            CommandAction::SplitHorizontal => self.split_pane(SplitDirection::Horizontal),
            CommandAction::FocusOtherPane => self.focus_other_pane(),
            CommandAction::MoveTabToOtherPane => self.move_tab_to_other_pane(),
            CommandAction::ClosePane => self.close_pane(),
            CommandAction::ToggleMinimap => self.toggle_minimap(),
            CommandAction::ToggleSlimMode => self.toggle_slim_mode(),
            CommandAction::NotebookNextCell => self.notebook_next_cell(),
            CommandAction::NotebookPrevCell => self.notebook_prev_cell(),
            CommandAction::NotebookInsertCellBelow => self.notebook_insert_cell_below(),
            CommandAction::NotebookToggleCellType => self.notebook_toggle_cell_type(),
            CommandAction::NotebookClearOutputs => self.notebook_clear_outputs(),
            CommandAction::ReopenAsRawJson => self.reopen_active_tab(false)?,
            CommandAction::ReopenAsNotebook => self.reopen_active_tab(true)?,
            CommandAction::NotebookRunAll => self.run_notebook(),
            CommandAction::NotebookStopRun => self.stop_notebook_run(),
        }
        Ok(())
    }

    pub(crate) fn update_status_for_cursor(&mut self) {
        if self.focus == Focus::Editor
            && let Some(tab) = self.active_tab()
        {
            let cursor_row = tab.editor.cursor().0;
            if let Some(diag) = tab.diagnostics.iter().find(|d| d.line == cursor_row + 1) {
                let message = format!("[{}] {}", diag.severity, diag.message);
                if self.slim_mode {
                    // This runs before every draw. Repeating the diagnostic
                    // would keep the row on screen forever, while replacing a
                    // newer action/error message would prevent that message
                    // from ever being drawn by the event loop.
                    let message_shown = status_bar_rows(self, Instant::now()) > 0;
                    if self.status == message || message_shown {
                        return;
                    }
                }
                self.set_status(message);
            }
        }
    }

    pub(crate) fn poll_autosave(&mut self) -> io::Result<()> {
        if self.autosave_last_write.elapsed() < Duration::from_millis(Self::AUTOSAVE_INTERVAL_MS) {
            return Ok(());
        }
        for tab in self.all_tabs() {
            if tab.untitled || !tab.dirty || tab.keep_autosave {
                continue;
            }
            let autosave = autosave_path_for(&tab.path);
            if let Some(parent) = autosave.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&autosave, tab.editor.lines().join("\n"))?;
            if let Some(doc) = &tab.notebook {
                write_nbtokens_sidecar(&tab.path, doc)?;
            } else if is_ipynb_path(&tab.path) {
                // A raw-JSON autosave replaced any projected one: drop its
                // sidecar so recovery sees the raw view.
                let _ = fs::remove_file(nbtokens_path_for(&tab.path));
            }
        }
        self.autosave_last_write = Instant::now();
        Ok(())
    }

    pub(crate) fn check_recovery_for_open_file(&mut self) {
        let Some(tab) = self.active_tab().filter(|tab| !tab.untitled) else {
            return;
        };
        let path = tab.path.clone();
        let autosave = autosave_path_for(&path);
        let Ok(mut recovered) = fs::read_to_string(autosave) else {
            return;
        };
        // A notebook tab autosaves projected cell text plus a `.nbtokens`
        // sidecar; a raw tab autosaves the buffer alone. Offer an autosave only
        // to a tab in the same view, and keep both files on a mismatch.
        let notebook_tab = self.tabs[self.active_tab].is_notebook();
        if nbtokens_path_for(&path).exists() != notebook_tab {
            self.tabs[self.active_tab].keep_autosave = true;
            self.set_status(format!(
                "Autosave for {} was written in a different view; not recovered",
                relative_path(&self.root, &path).display()
            ));
            return;
        }
        if notebook_tab {
            recovered = self.recover_notebook_tokens(recovered);
        }
        let current = self.tabs[self.active_tab].editor.lines().join("\n");
        if recovered != current
            && let Some(tab) = self.active_tab_mut()
        {
            tab.recovery_prompt_open = true;
            tab.recovery_text = Some(recovered);
        }
    }

    pub(crate) fn clear_autosave_for_open_file(&mut self) {
        if let Some(tab) = self
            .active_tab()
            .filter(|t| !t.untitled && !t.keep_autosave)
        {
            let _ = fs::remove_file(autosave_path_for(&tab.path));
            let _ = fs::remove_file(nbtokens_path_for(&tab.path));
        }
    }

    pub(crate) fn maybe_flag_external_conflict(&mut self) -> io::Result<()> {
        let Some(tab) = self.active_tab() else {
            return Ok(());
        };
        if tab.untitled || !tab.dirty || !tab.path.exists() || tab.conflict_prompt_open {
            return Ok(());
        }
        let path = tab.path.clone();
        if tab.is_notebook() {
            return self.flag_notebook_conflict(&path);
        }
        let disk = fs::read_to_string(&path)?;
        let current = self.tabs[self.active_tab].editor.lines().join("\n");
        let snapshot = self.tabs[self.active_tab]
            .open_disk_snapshot
            .clone()
            .unwrap_or_default();
        if disk != snapshot
            && disk != current
            && let Some(tab) = self.active_tab_mut()
        {
            tab.conflict_prompt_open = true;
            tab.conflict_disk_text = Some(disk);
        }
        Ok(())
    }
    pub(crate) fn clamp_files_pane_width(&mut self, total_width: u16) {
        let min_files = Self::MIN_FILES_PANE_WIDTH.min(total_width.saturating_sub(1));
        let max_files = total_width
            .saturating_sub(Self::MIN_EDITOR_PANE_WIDTH)
            .max(min_files);
        self.files_pane_width = self.files_pane_width.clamp(min_files, max_files);
    }

    pub(crate) fn recompute_folds(&mut self) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let (fold_ranges, bracket_depths) =
            compute_tab_fold_ranges(tab.editor.lines(), tab.syntax_lang(), tab.is_notebook());
        let tab = &mut self.tabs[self.active_tab];
        tab.fold_ranges = fold_ranges;
        tab.bracket_depths = bracket_depths;
        tab.folded_starts
            .retain(|start| tab.fold_ranges.iter().any(|r| r.start_line == *start));
        self.rebuild_visible_rows();
    }

    pub(crate) fn rebuild_visible_rows(&mut self) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let lines = tab.editor.lines().to_vec();
        let num_lines = lines.len();
        let wrap_width = self.editor_wrap_width_chars();
        let word_wrap = self.word_wrap;
        // Precompute hidden rows via HashSet for O(1) lookup per row
        let mut hidden: HashSet<usize> = HashSet::new();
        let tab = &self.tabs[self.active_tab];
        for fr in &tab.fold_ranges {
            if tab.folded_starts.contains(&fr.start_line) {
                for row in (fr.start_line + 1)..=fr.end_line {
                    hidden.insert(row);
                }
            }
        }
        let tab = &mut self.tabs[self.active_tab];
        tab.visible_rows_map.clear();
        tab.visible_row_starts.clear();
        tab.visible_row_ends.clear();
        tab.visible_rows_map
            .reserve(num_lines.saturating_sub(hidden.len()));
        tab.visible_row_starts
            .reserve(num_lines.saturating_sub(hidden.len()));
        tab.visible_row_ends
            .reserve(num_lines.saturating_sub(hidden.len()));
        for (row, line) in lines.iter().enumerate().take(num_lines) {
            if !hidden.contains(&row) {
                let segments = if word_wrap {
                    wrap_segments_for_line(line, wrap_width)
                } else {
                    vec![(0, line.chars().count())]
                };
                for (start, end) in segments {
                    tab.visible_rows_map.push(row);
                    tab.visible_row_starts.push(start);
                    tab.visible_row_ends.push(end);
                }
            }
        }
        if tab.visible_rows_map.is_empty() {
            tab.visible_rows_map.push(0);
            tab.visible_row_starts.push(0);
            tab.visible_row_ends.push(0);
        }
        let max_scroll = tab.visible_rows_map.len().saturating_sub(1);
        tab.editor_scroll_row = tab.editor_scroll_row.min(max_scroll);
    }

    pub(crate) fn rebuild_all_visible_rows(&mut self) {
        let prev = self.active_tab;
        for i in 0..self.tabs.len() {
            self.active_tab = i;
            self.rebuild_visible_rows();
        }
        self.active_tab = prev.min(self.tabs.len().saturating_sub(1));
    }

    /// Called from the main loop to flush any pending wrap rebuild after a
    /// resize has settled.
    pub(crate) fn poll_wrap_rebuild(&mut self) {
        if let Some(deadline) = self.wrap_rebuild_deadline
            && Instant::now() >= deadline
        {
            self.wrap_rebuild_deadline = None;
            self.rebuild_all_visible_rows_all_panes();
        }
    }

    /// Content area of the editor: everything right of the pane's first
    /// column (the divider, or a blank margin), minus the minimap column
    /// when it is shown. The editor has no border.
    pub(crate) fn editor_inner_rect(&self) -> Rect {
        let r = self.editor_rect;
        let minimap_cols = if self.minimap_shown() {
            MINIMAP_WIDTH + 1
        } else {
            0
        };
        Rect::new(
            r.x.saturating_add(1),
            r.y,
            r.width.saturating_sub(1).saturating_sub(minimap_cols),
            r.height,
        )
    }

    /// Gutter of the focused pane: (total width, line-number width, markers
    /// shown). The total is the saved width, limited to half the pane and to
    /// `MAX_GUTTER_WIDTH`, but never less than the file's largest line number
    /// plus one padding cell and the 2-cell separator. The fold, diagnostic
    /// and git markers (4 cells) are shown when they fit next to the digits.
    pub(crate) fn gutter_layout(&self) -> (u16, u16, bool) {
        let lines = self.active_tab().map_or(1, |t| t.editor.lines().len());
        let digits = lines.max(1).ilog10() as u16 + 1;
        let max = Self::MAX_GUTTER_WIDTH.min(self.editor_inner_rect().width / 2);
        let width = self.editor_gutter_width.min(max).max(digits + 3);
        let markers = width >= digits + 6;
        (width, width - if markers { 6 } else { 2 }, markers)
    }

    pub(crate) fn gutter_width(&self) -> u16 {
        self.gutter_layout().0
    }

    /// Move the gutter line to screen column `column` (a gutter drag).
    pub(crate) fn drag_gutter_to(&mut self, column: u16) {
        let desired = column.saturating_sub(self.editor_inner_rect().x) + 2;
        self.editor_gutter_width = desired.clamp(Self::MIN_GUTTER_WIDTH, Self::MAX_GUTTER_WIDTH);
    }

    /// End a gutter drag. Returns true when the width changed and must be saved.
    pub(crate) fn end_gutter_resize(&mut self) -> bool {
        self.gutter_resizing
            .take()
            .is_some_and(|start| start != self.editor_gutter_width)
    }

    /// The minimap is drawn when enabled and the pane is wide enough.
    pub(crate) fn minimap_shown(&self) -> bool {
        self.minimap_enabled && self.editor_rect.width >= MINIMAP_MIN_PANE_WIDTH
    }

    /// Screen rect of the minimap column at the editor's right edge.
    pub(crate) fn minimap_rect(&self) -> Option<Rect> {
        if !self.minimap_shown() {
            return None;
        }
        let r = self.editor_rect;
        let x = r.right().saturating_sub(MINIMAP_WIDTH);
        Some(Rect::new(x, r.y, MINIMAP_WIDTH, r.height))
    }

    /// Slim mode hides the status bar and the project name; the editor gets
    /// the status bar's row, except while a new status message is shown
    /// (`status_bar::status_bar_rows`).
    pub(crate) fn toggle_slim_mode(&mut self) {
        self.set_slim_mode(!self.slim_mode);
        self.persist_state();
    }

    /// `toggle_slim_mode` without the write to `state.json`.
    pub(crate) fn set_slim_mode(&mut self, on: bool) {
        self.slim_mode = on;
        if on {
            // No message: it would keep the status bar on screen, as if the
            // key did nothing. A message set just before goes too.
            self.status.clear();
            self.status_set_at = None;
        } else {
            self.set_status("Slim mode off");
        }
    }

    pub(crate) fn toggle_minimap(&mut self) {
        self.minimap_enabled = !self.minimap_enabled;
        self.wrap_width_cache = 0;
        self.rebuild_all_visible_rows_all_panes();
        self.sync_editor_scroll_guess();
        self.persist_state();
        self.set_status(if self.minimap_enabled {
            "Minimap shown"
        } else {
            "Minimap hidden"
        });
    }

    /// Scroll so the source lines summarized by minimap row `row` are centered.
    pub(crate) fn scroll_to_minimap_row(&mut self, row: usize) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let height = self.minimap_rect().map(|r| r.height as usize).unwrap_or(0);
        if height == 0 {
            return;
        }
        let lpr = lines_per_row(tab.editor.lines().len(), height);
        let target_line = (row * lpr).min(tab.editor.lines().len().saturating_sub(1));
        if tab.visible_rows_map.is_empty() {
            self.rebuild_visible_rows();
        }
        let target_visible = self.visible_index_of_source_row(target_line);
        let viewport_h = self.editor_inner_rect().height as usize;
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        tab.editor_scroll_row =
            centered_scroll(target_visible, viewport_h, tab.visible_rows_map.len());
    }

    fn editor_wrap_width_chars(&self) -> usize {
        let inner_width = self.editor_inner_rect().width;
        let content_width = inner_width.saturating_sub(self.gutter_width());
        if content_width == 0 {
            usize::MAX
        } else {
            content_width as usize
        }
    }

    pub(crate) fn visible_index_of_source_row(&self, row: usize) -> usize {
        let Some(tab) = self.active_tab() else {
            return 0;
        };
        tab.visible_rows_map
            .iter()
            .position(|r| *r == row)
            .unwrap_or_else(|| {
                tab.visible_rows_map
                    .iter()
                    .position(|r| *r > row)
                    .unwrap_or(tab.visible_rows_map.len().saturating_sub(1))
            })
    }

    pub(crate) fn visible_index_of_source_position(&self, row: usize, col: usize) -> usize {
        let Some(tab) = self.active_tab() else {
            return 0;
        };
        let mut fallback = None;
        for idx in 0..tab.visible_rows_map.len() {
            if tab.visible_rows_map[idx] != row {
                continue;
            }
            fallback.get_or_insert(idx);
            let start = tab.visible_row_starts.get(idx).copied().unwrap_or(0);
            let end = tab.visible_row_ends.get(idx).copied().unwrap_or(start);
            if col >= start && col < end {
                return idx;
            }
            if col >= end {
                fallback = Some(idx);
            }
        }
        fallback.unwrap_or_else(|| self.visible_index_of_source_row(row))
    }

    /// After a fold command: if the cursor's line is now hidden, move the
    /// cursor to the header of the fold that hides it, which is the nearest
    /// displayed line above. Needs a fresh `visible_rows_map`.
    fn move_cursor_to_fold_header(&mut self) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        let (row, col) = tab.editor.cursor();
        if tab.visible_rows_map.binary_search(&row).is_ok() {
            return;
        }
        if let Some(header) = tab.visible_rows_map.iter().rfind(|r| **r < row) {
            tab.editor.move_cursor(ratatui_textarea::CursorMove::Jump(
                to_u16_saturating(*header),
                to_u16_saturating(col),
            ));
        }
    }

    /// Unfold every fold that hides the cursor's line. `ui::draw` calls this
    /// first, so no jump (go to line, search, definition, diff, end of file)
    /// and no edit can leave the cursor on a line that is not displayed.
    /// Moves that must not unfold (arrow keys, fold commands) put the cursor
    /// on a displayed line themselves before the next draw.
    pub(crate) fn reveal_cursor(&mut self) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        if tab.folded_starts.is_empty() {
            return;
        }
        let row = tab.editor.cursor().0;
        let hiding: Vec<usize> = tab
            .fold_ranges
            .iter()
            .filter(|fr| fr.start_line < row && row <= fr.end_line)
            .map(|fr| fr.start_line)
            .filter(|start| tab.folded_starts.contains(start))
            .collect();
        if hiding.is_empty() {
            return;
        }
        for start in hiding {
            tab.folded_starts.remove(&start);
        }
        self.rebuild_visible_rows();
        self.sync_editor_scroll_guess();
    }

    pub(crate) fn fold_range_starting_at(&self, row: usize) -> Option<&FoldRange> {
        let tab = self.active_tab()?;
        tab.fold_ranges.iter().find(|fr| fr.start_line == row)
    }

    pub(crate) fn toggle_fold_at_row(&mut self, row: usize) {
        if let Some(fr) = self.fold_range_starting_at(row) {
            let start_line = fr.start_line;
            let end_line = fr.end_line;
            let tab = &mut self.tabs[self.active_tab];
            if tab.folded_starts.contains(&start_line) {
                tab.folded_starts.remove(&start_line);
                self.set_status(format!(
                    "Unfolded lines {}-{}",
                    start_line + 1,
                    end_line + 1
                ));
            } else {
                tab.folded_starts.insert(start_line);
                self.set_status(format!("Folded lines {}-{}", start_line + 1, end_line + 1));
            }
            self.rebuild_visible_rows();
            self.move_cursor_to_fold_header();
            self.sync_editor_scroll_guess();
        }
    }

    pub(crate) fn fold_current_block(&mut self) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let (cursor_row, _) = tab.editor.cursor();
        let mut candidate: Option<(usize, usize)> = None;
        for fr in &tab.fold_ranges {
            if fr.start_line == cursor_row {
                candidate = Some((fr.start_line, fr.end_line));
                break;
            }
            if fr.start_line <= cursor_row && cursor_row <= fr.end_line {
                candidate = Some((fr.start_line, fr.end_line));
            }
        }
        if let Some((start_line, end_line)) = candidate {
            self.tabs[self.active_tab].folded_starts.insert(start_line);
            self.rebuild_visible_rows();
            self.move_cursor_to_fold_header();
            self.sync_editor_scroll_guess();
            self.set_status(format!("Folded lines {}-{}", start_line + 1, end_line + 1));
        } else {
            self.set_status("No foldable block at cursor");
        }
    }

    pub(crate) fn unfold_current_block(&mut self) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let (cursor_row, _) = tab.editor.cursor();
        let mut unfolded = false;
        let starts: Vec<usize> = tab.folded_starts.iter().copied().collect();
        for start in starts {
            if let Some(fr) = tab.fold_ranges.iter().find(|fr| fr.start_line == start)
                && (fr.start_line == cursor_row
                    || (fr.start_line <= cursor_row && cursor_row <= fr.end_line))
            {
                self.tabs[self.active_tab].folded_starts.remove(&start);
                unfolded = true;
                break;
            }
        }
        if unfolded {
            self.rebuild_visible_rows();
            self.sync_editor_scroll_guess();
            self.set_status("Unfolded block");
        } else {
            self.set_status("No folded block at cursor");
        }
    }

    pub(crate) fn fold_all(&mut self) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let starts: Vec<usize> = tab.fold_ranges.iter().map(|fr| fr.start_line).collect();
        let tab = &mut self.tabs[self.active_tab];
        for start in starts {
            tab.folded_starts.insert(start);
        }
        let count = tab.folded_starts.len();
        self.rebuild_visible_rows();
        self.move_cursor_to_fold_header();
        self.sync_editor_scroll_guess();
        self.set_status(format!("Folded {} blocks", count));
    }

    pub(crate) fn unfold_all(&mut self) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        if tab.folded_starts.is_empty() {
            self.set_status("No folded blocks");
            return;
        }
        self.tabs[self.active_tab].folded_starts.clear();
        self.rebuild_visible_rows();
        self.sync_editor_scroll_guess();
        self.set_status("Unfolded all blocks");
    }

    pub(crate) fn toggle_fold_at_cursor(&mut self) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let (cursor_row, _) = tab.editor.cursor();
        // Check if cursor is on/in a folded block
        let mut is_folded = false;
        for &start in &tab.folded_starts {
            if let Some(fr) = tab.fold_ranges.iter().find(|fr| fr.start_line == start)
                && (fr.start_line == cursor_row
                    || (fr.start_line <= cursor_row && cursor_row <= fr.end_line))
            {
                is_folded = true;
                break;
            }
        }
        if is_folded {
            self.unfold_current_block();
        } else {
            self.fold_current_block();
        }
    }

    pub(crate) fn toggle_fold_all(&mut self) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        if tab.folded_starts.is_empty() {
            self.fold_all();
        } else {
            self.unfold_all();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn palette_matches_every_query_word_as_substring() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = App::new(tmp.path().to_path_buf()).unwrap();
        app.menu_query = "split vert".to_string();
        app.refresh_menu_results();
        assert_eq!(
            app.menu_results,
            vec![crate::types::CommandAction::SplitVertical]
        );
        app.menu_query = "pane".to_string();
        app.refresh_menu_results();
        assert!(app.menu_results.len() >= 3);
        app.menu_query = "zzz".to_string();
        app.refresh_menu_results();
        assert!(app.menu_results.is_empty());
        app.menu_query.clear();
        app.refresh_menu_results();
        assert!(app.menu_results.len() > 10);
    }

    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn new_app(root: &std::path::Path) -> App {
        App::new(root.to_path_buf()).expect("app should initialize")
    }

    #[test]
    fn rebuild_visible_rows_no_folds_shows_all() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let file = root.join("test.rs");
        fs::write(&file, "line 0\nline 1\nline 2\nline 3\nline 4\n").expect("write");
        let mut app = new_app(root);
        app.open_file(file).expect("open");
        app.rebuild_visible_rows();
        let tab = app.active_tab().expect("should have tab");
        assert_eq!(tab.visible_rows_map, vec![0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn rebuild_visible_rows_with_fold_hides_interior() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let file = root.join("test.rs");
        fs::write(&file, "fn main() {\n    line 1\n    line 2\n}\nline 4\n").expect("write");
        let mut app = new_app(root);
        app.open_file(file).expect("open");
        // Fold the block starting at line 0 (fn main)
        app.tabs[app.active_tab].folded_starts.insert(0);
        app.rebuild_visible_rows();
        let tab = app.active_tab().expect("should have tab");
        // Lines 1, 2, 3 should be hidden (inside fold 0..3)
        assert!(!tab.visible_rows_map.contains(&1));
        assert!(!tab.visible_rows_map.contains(&2));
        assert!(!tab.visible_rows_map.contains(&3));
        // Line 0 (fold start) and line 4+ should be visible
        assert!(tab.visible_rows_map.contains(&0));
        assert!(tab.visible_rows_map.contains(&4));
    }

    #[test]
    fn rebuild_visible_rows_multiple_folds() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let file = root.join("test.rs");
        fs::write(&file, "fn a() {\n    body a\n}\nfn b() {\n    body b\n}\n").expect("write");
        let mut app = new_app(root);
        app.open_file(file).expect("open");
        // Fold both functions
        app.tabs[app.active_tab].folded_starts.insert(0);
        app.tabs[app.active_tab].folded_starts.insert(3);
        app.rebuild_visible_rows();
        let tab = app.active_tab().expect("should have tab");
        // Lines 1, 2 (inside first fold) and 4, 5 (inside second fold) should be hidden
        assert!(!tab.visible_rows_map.contains(&1));
        assert!(!tab.visible_rows_map.contains(&2));
        assert!(!tab.visible_rows_map.contains(&4));
        assert!(!tab.visible_rows_map.contains(&5));
        // Lines 0, 3, 6 should be visible
        assert!(tab.visible_rows_map.contains(&0));
        assert!(tab.visible_rows_map.contains(&3));
    }

    #[test]
    fn git_result_fields_initialized() {
        let tmp = tempdir().expect("tempdir");
        let app = new_app(tmp.path());
        assert!(!app.git_refresh_in_flight);
        assert!(app.git_result_rx.is_none());
    }

    #[test]
    fn poll_git_results_noop_when_no_receiver() {
        let tmp = tempdir().expect("tempdir");
        let mut app = new_app(tmp.path());
        // Should not panic when there's no receiver
        app.poll_git_results();
        assert!(!app.git_refresh_in_flight);
    }

    #[test]
    fn poll_git_results_applies_received_result() {
        let tmp = tempdir().expect("tempdir");
        let mut app = new_app(tmp.path());
        let (tx, rx) = std::sync::mpsc::channel();
        app.git_result_rx = Some(rx);
        app.git_refresh_in_flight = true;
        // Send a mock result
        let result = crate::app::GitResult {
            branch: Some("test-branch".to_string()),
            file_statuses: HashMap::new(),
            change_summary: crate::tab::GitChangeSummary {
                files_changed: 3,
                insertions: 10,
                deletions: 5,
            },
            line_statuses: vec![],
        };
        tx.send(result).expect("send");
        app.poll_git_results();
        assert_eq!(app.git_branch.as_deref(), Some("test-branch"));
        assert_eq!(app.git_change_summary.files_changed, 3);
        assert_eq!(app.git_change_summary.insertions, 10);
        assert_eq!(app.git_change_summary.deletions, 5);
        assert!(!app.git_refresh_in_flight);
    }

    #[test]
    fn poll_git_results_applies_line_statuses_to_matching_tabs() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let file = root.join("test.rs");
        fs::write(&file, "line 0\nline 1\n").expect("write");
        let mut app = new_app(root);
        app.open_file(file.clone()).expect("open");
        let (tx, rx) = std::sync::mpsc::channel();
        app.git_result_rx = Some(rx);
        app.git_refresh_in_flight = true;
        let result = crate::app::GitResult {
            branch: None,
            file_statuses: HashMap::new(),
            change_summary: Default::default(),
            line_statuses: vec![(
                file.clone(),
                vec![
                    crate::tab::GitLineStatus::Added,
                    crate::tab::GitLineStatus::Modified,
                ],
            )],
        };
        tx.send(result).expect("send");
        app.poll_git_results();
        let tab = app.active_tab().expect("tab");
        assert_eq!(tab.git_line_status[0], crate::tab::GitLineStatus::Added);
        assert_eq!(tab.git_line_status[1], crate::tab::GitLineStatus::Modified);
    }

    // ── Word wrap rebuild tests ──

    #[test]
    fn rebuild_visible_rows_with_word_wrap_creates_segments() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let file = root.join("test.txt");
        // A line that's wider than a small wrap width
        fs::write(&file, "hello world this is a long line\nshort\n").expect("write");
        let mut app = new_app(root);
        app.open_file(file).expect("open");
        app.word_wrap = true;
        // Simulate a narrow editor (wrap_width ~ 10 chars)
        app.editor_rect = Rect::new(0, 0, 22, 20); // 21 inner columns - 11 gutter = 10 content columns
        app.rebuild_visible_rows();
        let tab = app.active_tab().expect("tab");
        // The long line should produce multiple segments (source row 0 appears more than once)
        let row0_count = tab.visible_rows_map.iter().filter(|&&r| r == 0).count();
        assert!(
            row0_count > 1,
            "long line should wrap into multiple segments"
        );
        // The short line should produce a single segment
        let row1_count = tab.visible_rows_map.iter().filter(|&&r| r == 1).count();
        assert_eq!(row1_count, 1, "short line should be a single segment");
        // Segment arrays should all be the same length
        assert_eq!(tab.visible_rows_map.len(), tab.visible_row_starts.len());
        assert_eq!(tab.visible_rows_map.len(), tab.visible_row_ends.len());
    }

    #[test]
    fn rebuild_visible_rows_wrap_disabled_no_segments() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let file = root.join("test.txt");
        fs::write(&file, "hello world this is a long line\nshort\n").expect("write");
        let mut app = new_app(root);
        app.open_file(file).expect("open");
        app.word_wrap = false;
        app.rebuild_visible_rows();
        let tab = app.active_tab().expect("tab");
        // Without wrap, each source line maps to exactly one visual row
        let row0_count = tab.visible_rows_map.iter().filter(|&&r| r == 0).count();
        assert_eq!(row0_count, 1);
    }

    #[test]
    fn rebuild_all_visible_rows_updates_inactive_tabs() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let file1 = root.join("a.txt");
        let file2 = root.join("b.txt");
        fs::write(&file1, "hello world this is long\n").expect("write");
        fs::write(&file2, "another long line here too\n").expect("write");
        let mut app = new_app(root);
        app.open_file(file1).expect("open");
        app.open_file(file2).expect("open");
        app.word_wrap = true;
        app.editor_rect = Rect::new(0, 0, 22, 20); // wrap_width ~ 10
        // Only active tab (tab 1) should have been rebuilt by previous opens
        // Now rebuild all:
        app.rebuild_all_visible_rows();
        // Both tabs should have valid visible_rows_map
        assert!(!app.tabs[0].visible_rows_map.is_empty());
        assert!(!app.tabs[1].visible_rows_map.is_empty());
        // Segment arrays should be consistent for both tabs
        for tab in &app.tabs {
            assert_eq!(tab.visible_rows_map.len(), tab.visible_row_starts.len());
            assert_eq!(tab.visible_rows_map.len(), tab.visible_row_ends.len());
        }
    }

    #[test]
    fn rebuild_visible_rows_fold_plus_wrap_interaction() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let file = root.join("test.rs");
        // 6 lines (0-5): fold range covers lines 0-3, so folding hides 1,2,3
        fs::write(
            &file,
            "fn main() {\n    a very long body line that should wrap\n    short\n}\nfn other() {}\nextra\n",
        )
        .expect("write");
        let mut app = new_app(root);
        app.open_file(file).expect("open");
        app.word_wrap = true;
        app.editor_rect = Rect::new(0, 0, 22, 20); // wrap_width ~ 10
        // Fold the function body (lines 1-3 hidden, fold range 0..3)
        app.tabs[app.active_tab].folded_starts.insert(0);
        app.rebuild_visible_rows();
        let tab = app.active_tab().expect("tab");
        // Folded interior lines should NOT appear
        assert!(!tab.visible_rows_map.contains(&1));
        assert!(!tab.visible_rows_map.contains(&2));
        assert!(!tab.visible_rows_map.contains(&3));
        // Fold header (line 0) and lines after fold (4, 5) should appear
        assert!(tab.visible_rows_map.contains(&0));
        assert!(tab.visible_rows_map.contains(&4));
        assert!(tab.visible_rows_map.contains(&5));
    }

    #[test]
    fn wrap_rebuild_deadline_initialized_none() {
        let tmp = tempdir().expect("tempdir");
        let app = new_app(tmp.path());
        assert!(app.wrap_rebuild_deadline.is_none());
    }

    #[test]
    fn poll_wrap_rebuild_fires_after_deadline() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let file = root.join("test.txt");
        fs::write(&file, "content\n").expect("write");
        let mut app = new_app(root);
        app.open_file(file).expect("open");
        app.word_wrap = true;
        // Set deadline in the past so it fires immediately
        app.wrap_rebuild_deadline =
            Some(std::time::Instant::now() - std::time::Duration::from_millis(1));
        app.poll_wrap_rebuild();
        assert!(
            app.wrap_rebuild_deadline.is_none(),
            "deadline should be cleared"
        );
    }

    #[test]
    fn poll_wrap_rebuild_skips_before_deadline() {
        let tmp = tempdir().expect("tempdir");
        let mut app = new_app(tmp.path());
        // Set deadline far in the future
        app.wrap_rebuild_deadline =
            Some(std::time::Instant::now() + std::time::Duration::from_secs(60));
        app.poll_wrap_rebuild();
        assert!(
            app.wrap_rebuild_deadline.is_some(),
            "deadline should NOT be cleared yet"
        );
    }
}
