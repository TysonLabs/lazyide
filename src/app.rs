use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::thread::JoinHandle;
use std::time::Instant;

use arboard::Clipboard;
use notify::RecommendedWatcher;
use ratatui::layout::Rect;
use ratatui::widgets::ListState;

use crate::keybinds::{KeyAction, KeyBind, KeyBindings};
use crate::lsp_client::{LspClient, LspCompletionItem};
use crate::tab::{GitChangeSummary, GitFileStatus, GitLineStatus, ProjectSearchHit, Tab};
use crate::theme::Theme;
use crate::tree_item::TreeItem;
use crate::types::{CommandAction, Focus, PendingAction, PromptState};

pub(crate) struct GitResult {
    pub branch: Option<String>,
    pub file_statuses: HashMap<PathBuf, GitFileStatus>,
    pub change_summary: GitChangeSummary,
    pub line_statuses: Vec<(PathBuf, Vec<GitLineStatus>)>,
}

mod core;
mod editor;
mod file_tree;
mod git_diff;
mod input;
mod input_handlers;
mod lsp;
mod notebook_cmds;
mod notebook_io;
mod notebook_run;
mod panes;
#[cfg(test)]
mod reopen_tests;
mod search;
#[cfg(test)]
mod untitled_tests;
#[cfg(test)]
mod watcher_tests;

pub(crate) struct ContextMenuState {
    pub(crate) open: bool,
    pub(crate) index: usize,
    pub(crate) target: Option<PathBuf>,
    pub(crate) pos: (u16, u16),
    pub(crate) rect: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SplitDirection {
    Vertical,
    Horizontal,
}

/// The unfocused editor pane. See `app/panes.rs`.
#[derive(Default)]
pub(crate) struct Pane {
    pub(crate) tabs: Vec<Tab>,
    pub(crate) active_tab: usize,
    pub(crate) editor_rect: Rect,
    pub(crate) tab_bar_rect: Rect,
    pub(crate) tab_rects: Vec<(Rect, Rect)>,
    pub(crate) wrap_width_cache: usize,
}

#[derive(Default)]
pub(crate) struct DiffViewState {
    pub(crate) open: bool,
    pub(crate) path: Option<PathBuf>,
    pub(crate) diff: crate::diff::FileDiff,
    /// What `diff` was computed against.
    pub(crate) base: crate::diff::DiffBase,
    /// A baseline was marked when the view was loaded: the header then
    /// offers the base toggle.
    pub(crate) has_baseline: bool,
    /// The user switched to HEAD while a baseline is marked. A marked
    /// baseline is otherwise the default base.
    pub(crate) prefer_head: bool,
    /// Shown in place of the rows when there is no text diff.
    pub(crate) notice: Option<String>,
    pub(crate) scroll: usize,
    pub(crate) hunk_index: usize,
    pub(crate) rect: Rect,
}

pub(crate) struct SearchResultsState {
    pub(crate) open: bool,
    pub(crate) query: String,
    pub(crate) results: Vec<ProjectSearchHit>,
    pub(crate) index: usize,
}

pub(crate) struct CompletionState {
    pub(crate) open: bool,
    pub(crate) items: Vec<LspCompletionItem>,
    pub(crate) index: usize,
    pub(crate) rect: Rect,
    pub(crate) ghost: Option<String>,
    pub(crate) prefix: String,
}

impl CompletionState {
    pub(crate) fn reset(&mut self) {
        self.open = false;
        self.ghost = None;
        self.prefix.clear();
    }
}

pub(crate) struct KeybindEditorState {
    pub(crate) open: bool,
    pub(crate) index: usize,
    pub(crate) recording: bool,
    pub(crate) query: String,
    pub(crate) conflict: Option<(KeyBind, KeyAction)>,
    pub(crate) actions: Vec<KeyAction>,
}

pub(crate) struct FsChangeEvent {
    pub(crate) paths: Vec<PathBuf>,
    pub(crate) full_refresh: bool,
}

pub(crate) struct App {
    pub(crate) root: PathBuf,
    pub(crate) tree: Vec<TreeItem>,
    pub(crate) selected: usize,
    pub(crate) tree_state: ListState,
    pub(crate) expanded: HashSet<PathBuf>,
    pub(crate) focus: Focus,
    pub(crate) tabs: Vec<Tab>,
    pub(crate) active_tab: usize,
    /// Most recent explicit file closes, oldest first; session-only paths.
    pub(crate) closed_files: Vec<PathBuf>,
    pub(crate) last_tree_click: Option<(Instant, usize)>,
    pub(crate) status: String,
    pub(crate) status_set_at: Option<Instant>,
    pub(crate) pending: PendingAction,
    pub(crate) quit: bool,
    pub(crate) files_view_open: bool,
    /// False after a blank start until the Files pane is first shown.
    pub(crate) workspace_loaded: bool,
    pub(crate) files_pane_width: u16,
    pub(crate) divider_dragging: bool,
    pub(crate) menu_open: bool,
    pub(crate) menu_index: usize,
    pub(crate) menu_query: String,
    pub(crate) menu_results: Vec<CommandAction>,
    pub(crate) menu_rect: Rect,
    /// Scroll position of the four picker lists (selection kept in view).
    pub(crate) menu_list: ListState,
    pub(crate) theme_list: ListState,
    pub(crate) file_picker_list: ListState,
    pub(crate) search_results_list: ListState,
    pub(crate) theme_browser_open: bool,
    pub(crate) theme_browser_rect: Rect,
    pub(crate) theme_index: usize,
    pub(crate) preview_revert_index: usize,
    pub(crate) themes: Vec<Theme>,
    pub(crate) active_theme_index: usize,
    pub(crate) help_open: bool,
    /// First visible line of the help text. Keys move it freely;
    /// `render_help` clamps it to the text each draw.
    pub(crate) help_scroll: u16,
    pub(crate) tree_expand_btn_rect: Rect,
    pub(crate) tree_collapse_btn_rect: Rect,
    pub(crate) tree_rect: Rect,
    pub(crate) editor_rect: Rect,
    pub(crate) divider_rect: Rect,
    pub(crate) tab_rects: Vec<(Rect, Rect)>,
    pub(crate) tab_bar_rect: Rect,
    pub(crate) split: Option<SplitDirection>,
    pub(crate) other_pane: Option<Pane>,
    /// Whether the focused pane occupies the first (left/top) slot.
    pub(crate) focused_pane_first: bool,
    pub(crate) split_ratio: u16,
    pub(crate) split_divider_rect: Rect,
    pub(crate) split_dragging: bool,
    pub(crate) editor_column_rect: Rect,
    pub(crate) minimap_enabled: bool,
    pub(crate) minimap_dragging: bool,
    /// Slim mode: the status bar and the project name are hidden.
    pub(crate) slim_mode: bool,
    pub(crate) context_menu: ContextMenuState,
    pub(crate) prompt: Option<PromptState>,
    pub(crate) prompt_rect: Rect,
    pub(crate) clipboard: Option<Clipboard>,
    pub(crate) editor_context_menu_open: bool,
    pub(crate) editor_context_menu_index: usize,
    pub(crate) editor_context_menu_pos: (u16, u16),
    pub(crate) editor_context_menu_rect: Rect,
    pub(crate) editor_dragging: bool,
    pub(crate) editor_drag_anchor: Option<(usize, usize)>,
    pub(crate) gutter_drag_anchor: Option<usize>,
    /// Preferred gutter width, saved in `state.json`. `gutter_layout` clamps
    /// it for the pane and file being drawn.
    pub(crate) editor_gutter_width: u16,
    /// `Some(width at press)` while the gutter line is being dragged.
    pub(crate) gutter_resizing: Option<u16>,
    /// Last mouse position, for the resize handle on the gutter line.
    pub(crate) mouse_pos: Option<(u16, u16)>,
    pub(crate) search_results: SearchResultsState,
    pub(crate) diff_view: DiffViewState,
    pub(crate) search_results_rect: Rect,
    pub(crate) file_picker_open: bool,
    pub(crate) file_picker_query: String,
    pub(crate) file_picker_results: Vec<PathBuf>,
    pub(crate) file_picker_index: usize,
    pub(crate) file_picker_rect: Rect,
    pub(crate) lsp: Option<LspClient>,
    pub(crate) completion: CompletionState,
    pub(crate) pending_completion_request: Option<i64>,
    pub(crate) pending_definition_request: Option<i64>,
    pub(crate) fs_watcher: Option<RecommendedWatcher>,
    pub(crate) fs_rx: Option<Receiver<FsChangeEvent>>,
    pub(crate) fs_refresh_pending: bool,
    pub(crate) fs_full_refresh_pending: bool,
    pub(crate) fs_changed_paths: HashSet<PathBuf>,
    pub(crate) last_fs_refresh: Instant,
    pub(crate) autosave_last_write: Instant,
    pub(crate) replace_after_find: bool,
    pub(crate) git_branch: Option<String>,
    pub(crate) enhanced_keys: bool,
    pub(crate) word_wrap: bool,
    pub(crate) wrap_width_cache: usize,
    pub(crate) wrap_rebuild_deadline: Option<Instant>,
    pub(crate) keybinds: KeyBindings,
    pub(crate) keybind_editor: KeybindEditorState,
    pub(crate) git_file_statuses: HashMap<PathBuf, GitFileStatus>,
    pub(crate) git_change_summary: GitChangeSummary,
    pub(crate) git_result_rx: Option<Receiver<GitResult>>,
    pub(crate) git_refresh_in_flight: bool,
    pub(crate) git_thread_handle: Option<JoinHandle<()>>,
    pub(crate) cached_file_list: Vec<PathBuf>,
    pub(crate) notebook_runs: Vec<notebook_run::NotebookRun>,
    /// (path, digest) pairs that successful runs wrote but the watcher has not
    /// observed yet, so picking up those outputs keeps the run status message.
    pub(crate) last_run_result: Vec<(PathBuf, u64)>,
    /// Program and leading args for Run notebook (`["jupyter"]`); a seam so
    /// tests run a fake script instead of Jupyter.
    pub(crate) jupyter_cmd: Vec<String>,
}

impl Drop for App {
    fn drop(&mut self) {
        self.kill_notebook_runs();
        if let Some(handle) = self.git_thread_handle.take() {
            let _ = handle.join();
        }
    }
}
