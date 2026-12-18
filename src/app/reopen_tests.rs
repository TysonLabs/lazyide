use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::{fs, path::PathBuf};
use tempfile::TempDir;

use super::{App, SplitDirection};
use crate::{
    keybinds::{KeyAction, KeyBind, KeyBindings, KeyScope},
    types::{CommandAction, Focus, PendingAction, PromptMode},
};

fn setup() -> (TempDir, App, [PathBuf; 3]) {
    let dir = tempfile::tempdir().unwrap();
    let files = [
        dir.path().join("a.txt"),
        dir.path().join("b.md"),
        dir.path().join("c.txt"),
    ];
    for file in &files {
        fs::write(file, "saved contents\n").unwrap();
    }
    let mut app = App::new(dir.path().to_path_buf()).unwrap();
    app.keybinds = KeyBindings::defaults();
    (dir, app, files)
}

fn reopen_key(app: &mut App) {
    app.handle_key(KeyEvent::new(
        KeyCode::Char('w'),
        KeyModifiers::CONTROL | KeyModifiers::SHIFT,
    ))
    .unwrap();
}

fn close_key(app: &mut App) {
    app.handle_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL))
        .unwrap();
}

#[test]
fn default_shortcut_reopens_last_closed_file_even_after_last_tab_closes() {
    let (_dir, mut app, [a, _, _]) = setup();
    for c in ['w', 'W'] {
        app.open_file(a.clone()).unwrap();
        close_key(&mut app);
        assert!(app.tabs.is_empty());
        assert_eq!(app.focus, Focus::Tree);
        assert_eq!(app.closed_files.as_slice(), std::slice::from_ref(&a));
        app.handle_key(KeyEvent::new(
            KeyCode::Char(c),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT,
        ))
        .unwrap();
        assert_eq!(app.open_path(), Some(&a));
        assert_eq!(app.focus, Focus::Editor);
        assert_eq!(app.tabs.len(), 1);
        assert!(app.closed_files.is_empty());
    }
}

#[test]
fn repeated_shortcut_restores_files_in_reverse_close_order() {
    let (_dir, mut app, [a, b, c]) = setup();
    for file in [&a, &b, &c] {
        app.open_file(file.clone()).unwrap();
    }
    for _ in 0..3 {
        close_key(&mut app);
    }
    for (i, file) in [&a, &b, &c].into_iter().enumerate() {
        reopen_key(&mut app);
        assert_eq!(app.open_path(), Some(file));
        assert_eq!(app.tabs.len(), i + 1);
    }
    assert!(app.closed_files.is_empty());
}

#[test]
fn reopen_preserves_current_dirty_buffer_and_does_not_duplicate_open_files() {
    let (_dir, mut app, [a, b, _]) = setup();
    app.open_file(a.clone()).unwrap();
    app.close_file();
    app.open_file(b.clone()).unwrap();
    app.active_tab_mut().unwrap().editor.insert_str("unsaved ");
    app.on_editor_content_changed();
    let original = app.active_tab().unwrap().editor.lines().to_vec();
    reopen_key(&mut app);
    assert_eq!(app.open_path(), Some(&a));
    let b_tab = app.tabs.iter().find(|tab| tab.path == b).unwrap();
    assert_eq!(b_tab.editor.lines(), original);
    assert!(b_tab.dirty);
    app.close_file();
    app.open_file(a.clone()).unwrap(); // Manually reopened: it remains in history.
    reopen_key(&mut app);
    assert_eq!(app.tabs.iter().filter(|tab| tab.path == a).count(), 1);
}

#[test]
fn background_tab_close_is_remembered_and_empty_history_is_harmless() {
    let (_dir, mut app, [a, b, _]) = setup();
    app.open_file(a.clone()).unwrap();
    app.open_file(b.clone()).unwrap();
    app.close_tab_at(0);
    assert_eq!(app.open_path(), Some(&b));
    reopen_key(&mut app);
    assert_eq!(app.open_path(), Some(&a));
    reopen_key(&mut app);
    assert_eq!(app.status, "No recently closed files");
    assert_eq!(app.tabs.len(), 2);
    app.close_tab_at(99);
    assert!(app.closed_files.is_empty());
}

#[test]
fn preview_replacement_is_not_a_close_but_explicit_preview_close_is() {
    let (_dir, mut app, [a, b, c]) = setup();
    app.open_file(c.clone()).unwrap();
    app.close_file();
    app.open_file_as(a, true).unwrap();
    app.open_file_as(b.clone(), true).unwrap();
    assert_eq!(app.closed_files, [c]);
    app.close_file();
    assert_eq!(app.closed_files.last(), Some(&b));
    reopen_key(&mut app);
    assert_eq!(app.open_path(), Some(&b));
    assert!(!app.active_tab().unwrap().is_preview);
}

#[test]
fn dirty_close_is_recorded_only_after_confirmation_and_reopens_saved_contents() {
    let (_dir, mut app, [a, _, _]) = setup();
    app.open_file(a.clone()).unwrap();
    app.active_tab_mut()
        .unwrap()
        .editor
        .insert_str("discard me ");
    app.on_editor_content_changed();
    close_key(&mut app);
    assert!(matches!(app.pending, PendingAction::ClosePrompt));
    assert!(app.closed_files.is_empty());
    app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE))
        .unwrap();
    assert!(app.closed_files.is_empty());
    assert_eq!(app.tabs.len(), 1);
    close_key(&mut app);
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
        .unwrap();
    assert_eq!(app.closed_files, [a]);
    reopen_key(&mut app);
    assert_eq!(
        app.active_tab().unwrap().editor.lines()[0],
        "saved contents"
    );
    assert!(!app.active_tab().unwrap().dirty);
}

#[test]
fn save_and_close_reopens_the_saved_version() {
    let (_dir, mut app, [a, _, _]) = setup();
    app.open_file(a).unwrap();
    app.active_tab_mut().unwrap().editor.insert_str("keep me ");
    app.on_editor_content_changed();
    close_key(&mut app);
    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
        .unwrap();
    assert!(app.tabs.is_empty());
    reopen_key(&mut app);
    assert_eq!(
        app.active_tab().unwrap().editor.lines()[0],
        "keep me saved contents"
    );
}

#[test]
fn split_reopen_targets_focused_pane_not_original_pane() {
    let (_dir, mut app, [a, b, _]) = setup();
    app.open_file(a.clone()).unwrap();
    app.split_pane(SplitDirection::Vertical);
    app.focus_other_pane();
    app.open_file(b.clone()).unwrap();
    app.close_file();
    app.focus_other_pane();
    assert!(app.focused_pane_first);
    reopen_key(&mut app);
    assert!(app.focused_pane_first);
    assert_eq!(app.open_path(), Some(&b));
    assert!(app.tabs.iter().any(|tab| tab.path == a));
    assert!(app.other_pane.as_ref().unwrap().tabs.is_empty());
}

#[test]
fn existing_tab_in_other_pane_is_moved_without_losing_unsaved_contents() {
    let (_dir, mut app, [a, b, _]) = setup();
    app.open_file(a.clone()).unwrap();
    app.split_pane(SplitDirection::Vertical);
    app.focus_other_pane();
    app.open_file(b.clone()).unwrap();
    app.close_file();
    app.open_file(b.clone()).unwrap();
    app.active_tab_mut().unwrap().editor.insert_str("unsaved ");
    app.on_editor_content_changed();
    app.focus_other_pane();
    reopen_key(&mut app);
    assert!(app.focused_pane_first);
    assert_eq!(app.open_path(), Some(&b));
    assert_eq!(app.all_tabs().count(), 2);
    assert_eq!(
        app.active_tab().unwrap().editor.lines()[0],
        "unsaved saved contents"
    );
    assert!(app.active_tab().unwrap().dirty);
    assert!(app.tabs.iter().any(|tab| tab.path == a));
}

#[test]
fn missing_or_binary_file_reports_failure_without_overwriting_current_tab() {
    let (_dir, mut app, [a, b, c]) = setup();
    app.open_file(a.clone()).unwrap();
    app.close_file();
    app.open_file(b.clone()).unwrap();
    app.close_file();
    app.open_file(c.clone()).unwrap();
    fs::remove_file(b).unwrap();
    assert!(app.reopen_last_closed_file().is_err());
    assert_eq!(app.open_path(), Some(&c));
    assert_eq!(app.closed_files.as_slice(), std::slice::from_ref(&a));
    fs::write(&a, b"binary\0data").unwrap();
    app.reopen_last_closed_file().unwrap();
    assert!(app.status.contains("Cannot open binary file"));
    assert_eq!(app.open_path(), Some(&c));
    assert_eq!(app.tabs.len(), 1);
}

#[test]
fn history_is_bounded_deduplicated_and_not_persisted() {
    let (dir, mut app, _) = setup();
    for i in 0..25 {
        let file = dir.path().join(format!("history-{i}.txt"));
        fs::write(&file, "history").unwrap();
        app.open_file(file).unwrap();
        app.close_file();
    }
    assert_eq!(app.closed_files.len(), 20);
    assert_eq!(app.closed_files[0], dir.path().join("history-5.txt"));
    let last = app.closed_files.last().unwrap().clone();
    app.open_file(last.clone()).unwrap();
    app.close_file();
    assert_eq!(app.closed_files.len(), 20);
    assert_eq!(
        app.closed_files
            .iter()
            .filter(|path| **path == last)
            .count(),
        1
    );
    let fresh = App::new(dir.path().to_path_buf()).unwrap();
    assert!(fresh.closed_files.is_empty());
}

#[test]
fn file_and_directory_renames_retarget_closed_file_history() {
    let (dir, mut app, [a, _, _]) = setup();
    app.open_file(a.clone()).unwrap();
    app.close_file();
    app.apply_prompt(PromptMode::Rename { target: a }, "renamed.txt".into())
        .unwrap();
    let renamed = dir.path().join("renamed.txt");
    assert_eq!(app.closed_files.as_slice(), std::slice::from_ref(&renamed));
    reopen_key(&mut app);
    assert_eq!(app.open_path(), Some(&renamed));
    let folder = dir.path().join("folder");
    fs::create_dir(&folder).unwrap();
    let nested = folder.join("nested.txt");
    fs::write(&nested, "nested").unwrap();
    app.open_file(nested).unwrap();
    app.close_file();
    app.apply_prompt(PromptMode::Rename { target: folder }, "moved".into())
        .unwrap();
    reopen_key(&mut app);
    assert_eq!(app.open_path(), Some(&dir.path().join("moved/nested.txt")));
}

#[test]
fn deletion_mode_reopen_and_pane_moves_do_not_pollute_history() {
    let (dir, mut app, [a, b, c]) = setup();
    app.open_file(c.clone()).unwrap();
    app.close_file();
    app.open_file(a.clone()).unwrap();
    app.close_tabs_for_path_prefix(&a);
    assert_eq!(app.closed_files.as_slice(), std::slice::from_ref(&c));
    let notebook_json = include_str!("../notebook/testdata/v44_no_ids.ipynb");
    fs::write(&b, notebook_json).unwrap();
    app.open_file(b.clone()).unwrap();
    app.apply_prompt(PromptMode::Rename { target: b }, "renamed.ipynb".into())
        .unwrap();
    assert!(app.active_tab().unwrap().is_notebook());
    assert_eq!(app.closed_files.as_slice(), std::slice::from_ref(&c));
    app.split_pane(SplitDirection::Vertical);
    app.move_tab_to_other_pane();
    app.close_pane();
    assert_eq!(app.closed_files, [c]);
    assert!(dir.path().join("renamed.ipynb").exists());
}

#[test]
fn external_removal_does_not_replace_last_explicit_close_in_history() {
    let (_dir, mut app, [a, _, c]) = setup();
    app.open_file(c.clone()).unwrap();
    app.close_file();
    app.open_file(a.clone()).unwrap();
    fs::remove_file(a).unwrap();
    app.fs_rx = None;
    app.fs_refresh_pending = true;
    app.last_fs_refresh = std::time::Instant::now()
        - std::time::Duration::from_millis(App::FS_REFRESH_DEBOUNCE_MS + 1);
    app.git_refresh_in_flight = true;
    app.poll_fs_changes().unwrap();
    assert!(app.tabs.is_empty());
    assert_eq!(app.closed_files.as_slice(), std::slice::from_ref(&c));
    reopen_key(&mut app);
    assert_eq!(app.open_path(), Some(&c));
}

#[test]
fn notebook_file_reopens_through_normal_projection() {
    let (dir, mut app, _) = setup();
    let file = dir.path().join("closed.ipynb");
    fs::write(&file, include_str!("../notebook/testdata/v44_no_ids.ipynb")).unwrap();
    app.open_file(file.clone()).unwrap();
    app.close_file();
    reopen_key(&mut app);
    assert_eq!(app.open_path(), Some(&file));
    assert!(app.active_tab().unwrap().is_notebook());
}

#[test]
fn reopen_binding_is_global_remappable_serializable_and_available_in_palette() {
    let (_dir, mut app, [a, _, _]) = setup();
    assert!(KeyAction::ReopenClosedFile.is_global());
    assert!(KeyAction::all().contains(&KeyAction::ReopenClosedFile));
    assert_eq!(
        serde_json::to_string(&KeyAction::ReopenClosedFile).unwrap(),
        "\"reopen_closed_file\""
    );
    assert_eq!(
        app.keybinds.lookup(
            &KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL),
            KeyScope::Global
        ),
        Some(KeyAction::CloseTab)
    );
    app.keybinds.set(
        KeyAction::ReopenClosedFile,
        vec![KeyBind::parse("ctrl+alt+r").unwrap()],
    );
    app.open_file(a.clone()).unwrap();
    app.close_file();
    app.handle_key(KeyEvent::new(
        KeyCode::Char('r'),
        KeyModifiers::CONTROL | KeyModifiers::ALT,
    ))
    .unwrap();
    assert_eq!(app.open_path(), Some(&a));
    app.close_file();
    app.open_command_palette();
    app.menu_query = "reopen last closed".into();
    app.refresh_menu_results();
    assert_eq!(app.menu_results, [CommandAction::ReopenClosedFile]);
    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
        .unwrap();
    assert_eq!(app.open_path(), Some(&a));
}

#[test]
fn alt_t_reopens_for_terminals_that_send_ctrl_shift_w_as_ctrl_w() {
    let (_dir, mut app, [a, _, _]) = setup();
    app.open_file(a.clone()).unwrap();
    close_key(&mut app);
    assert!(app.tabs.is_empty());
    app.handle_key(KeyEvent::new(KeyCode::Char('t'), KeyModifiers::ALT))
        .unwrap();
    assert_eq!(app.active_tab().unwrap().path, a);
}
