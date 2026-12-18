use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Focus {
    Tree,
    Editor,
}

#[derive(Debug, Clone)]
pub(crate) enum PendingAction {
    None,
    Quit,
    ClosePrompt,
    Delete(PathBuf),
    /// Saving a notebook would change its JSON whitespace; ask first.
    /// `then_close` closes the tab after a confirmed save.
    NotebookReformat {
        then_close: bool,
    },
}

/// Result of `App::save_file`. `Err` is reserved for I/O errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveOutcome {
    /// The buffer was written to disk.
    Saved,
    /// Nothing was written yet; a filename or notebook-reformat prompt asks first.
    Deferred,
    /// Nothing was written (no file open, or the buffer could not be saved); the status says why.
    Failed,
}

#[derive(Debug, Clone)]
pub(crate) enum PromptMode {
    SaveUntitled { then_close: bool },
    NewFile { parent: PathBuf },
    NewFolder { parent: PathBuf },
    Rename { target: PathBuf },
    Move { target: PathBuf },
    FindInFile,
    FindInProject,
    ReplaceInFile { search: String },
    GoToLine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommandAction {
    Theme,
    Help,
    QuickOpen,
    FindInFile,
    FindInProject,
    SaveFile,
    ReopenClosedFile,
    RefreshTree,
    ToggleFiles,
    GotoDefinition,
    ReplaceInFile,
    GoToLine,
    Keybinds,
    ToggleWordWrap,
    GitDiff,
    GitMarkBaseline,
    GitClearBaseline,
    SplitVertical,
    SplitHorizontal,
    FocusOtherPane,
    MoveTabToOtherPane,
    ClosePane,
    ToggleMinimap,
    ToggleSlimMode,
    NotebookNextCell,
    NotebookPrevCell,
    NotebookInsertCellBelow,
    NotebookToggleCellType,
    NotebookClearOutputs,
    ReopenAsRawJson,
    ReopenAsNotebook,
    NotebookRunAll,
    NotebookStopRun,
}

pub(crate) const SAVE_AS_PREFIX: &str = "[Save as: ";

#[derive(Debug, Clone)]
pub(crate) struct PromptState {
    pub(crate) title: String,
    pub(crate) value: String,
    pub(crate) cursor: usize,
    pub(crate) mode: PromptMode,
}

impl PromptState {
    pub(crate) fn input_scroll(&self, width: u16) -> usize {
        if matches!(self.mode, PromptMode::SaveUntitled { .. }) {
            use unicode_width::UnicodeWidthStr;
            self.value
                .get(..self.cursor)
                .unwrap_or(&self.value)
                .width()
                .saturating_sub(usize::from(width.saturating_sub(1)))
        } else {
            0
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ContextAction {
    Open,
    NewFile,
    NewFolder,
    Rename,
    Move,
    Delete,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditorContextAction {
    Copy,
    Cut,
    Paste,
    SelectAll,
    Cancel,
}
