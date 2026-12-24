use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::{
    Terminal,
    backend::{Backend, TestBackend},
    layout::Rect,
};
use std::{
    fs, io,
    path::PathBuf,
    time::{Duration, Instant},
};
use tempfile::TempDir;
use unicode_width::UnicodeWidthStr;

use super::App;
use crate::{
    keybinds::{KeyAction, KeyBindings},
    syntax::SyntaxLang,
    types::{Focus, PendingAction, PromptMode, SAVE_AS_PREFIX, SaveOutcome},
};

fn setup() -> (TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = crate::startup_new_buffer(None, dir.path()).unwrap();
    app.keybinds = KeyBindings::defaults();
    app.slim_mode = false;
    app.minimap_enabled = false;
    app.word_wrap = false;
    app.status.clear();
    app.status_set_at = None;
    (dir, app)
}

fn press(app: &mut App, code: KeyCode, modifiers: KeyModifiers) -> io::Result<()> {
    app.handle_key(KeyEvent::new(code, modifiers))
}
fn save_prompt(app: &mut App) {
    press(app, KeyCode::Char('s'), KeyModifiers::CONTROL).unwrap();
}
fn enter(app: &mut App) -> io::Result<()> {
    press(app, KeyCode::Enter, KeyModifiers::NONE)
}
fn text(app: &App) -> String {
    app.active_tab().unwrap().editor.lines().join("\n")
}
fn submit(app: &mut App, name: &str) -> io::Result<()> {
    app.handle_paste(name.to_string());
    enter(app)
}
fn draw(app: &mut App, term: &mut Terminal<TestBackend>) {
    term.draw(|f| crate::ui::draw(app, f)).unwrap();
}
fn row(term: &Terminal<TestBackend>, y: u16) -> String {
    let b = term.backend().buffer();
    (0..b.area.width).map(|x| b[(x, y)].symbol()).collect()
}

#[test]
fn new_buffer_startup_is_empty_editable_untitled_and_does_not_create_a_file() {
    let (dir, mut app) = setup();
    let tab = app.active_tab().unwrap();
    assert!(tab.untitled);
    assert!(tab.path.as_os_str().is_empty());
    assert_eq!(text(&app), "");
    assert_eq!(app.focus, Focus::Editor);
    assert!(app.files_view_open);
    assert!(app.open_path().is_none());
    assert_eq!(tab.syntax_lang(), SyntaxLang::Plain);
    assert!(!tab.dirty);
    for ch in "hello".chars() {
        press(&mut app, KeyCode::Char(ch), KeyModifiers::NONE).unwrap();
    }
    assert_eq!(text(&app), "hello");
    assert!(app.is_dirty());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn first_save_is_deferred_until_a_filename_is_submitted() {
    let (dir, mut app) = setup();
    app.handle_paste("# Hello\ncontent".into());
    assert_eq!(app.save_file().unwrap(), SaveOutcome::Deferred);
    assert!(matches!(
        app.prompt.as_ref().unwrap().mode,
        PromptMode::SaveUntitled { then_close: false }
    ));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    submit(&mut app, "notes.md").unwrap();
    assert!(app.prompt.is_none());
    let tab = app.active_tab().unwrap();
    assert!(!tab.untitled);
    assert!(!tab.dirty);
    assert_eq!(tab.path, dir.path().join("notes.md"));
    assert_eq!(tab.syntax_lang(), SyntaxLang::Markdown);
    assert_eq!(fs::read_to_string(&tab.path).unwrap(), "# Hello\ncontent\n");
    assert_eq!(app.focus, Focus::Editor);
    app.handle_paste("more".into());
    assert_eq!(app.save_file().unwrap(), SaveOutcome::Saved);
    assert!(app.prompt.is_none());
}

#[test]
fn empty_buffer_can_be_saved_and_cancelling_name_entry_creates_nothing() {
    let (dir, mut app) = setup();
    save_prompt(&mut app);
    app.handle_paste("cancelled.txt".into());
    press(&mut app, KeyCode::Esc, KeyModifiers::NONE).unwrap();
    assert!(app.prompt.is_none());
    assert!(app.active_tab().unwrap().untitled);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    save_prompt(&mut app);
    submit(&mut app, "empty.txt").unwrap();
    assert_eq!(
        fs::read_to_string(dir.path().join("empty.txt")).unwrap(),
        "\n"
    );
}

#[test]
fn save_then_close_confirmation_waits_for_name_before_closing() {
    let (dir, mut app) = setup();
    app.handle_paste("keep this".into());
    press(&mut app, KeyCode::Char('w'), KeyModifiers::CONTROL).unwrap();
    assert!(matches!(app.pending, PendingAction::ClosePrompt));
    enter(&mut app).unwrap();
    assert!(matches!(
        app.prompt.as_ref().unwrap().mode,
        PromptMode::SaveUntitled { then_close: true }
    ));
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    submit(&mut app, "saved.txt").unwrap();
    assert!(app.tabs.is_empty());
    assert!(app.prompt.is_none());
    assert_eq!(
        fs::read_to_string(dir.path().join("saved.txt")).unwrap(),
        "keep this\n"
    );
    assert_eq!(app.closed_files, [dir.path().join("saved.txt")]);
    app.reopen_last_closed_file().unwrap();
    assert!(!app.active_tab().unwrap().untitled);
}

#[test]
fn cancelling_close_or_its_filename_prompt_preserves_unsaved_buffer() {
    let (_dir, mut app) = setup();
    app.handle_paste("unsaved".into());
    press(&mut app, KeyCode::Char('w'), KeyModifiers::CONTROL).unwrap();
    press(&mut app, KeyCode::Char('c'), KeyModifiers::NONE).unwrap();
    assert_eq!(text(&app), "unsaved");
    assert!(app.is_dirty());
    press(&mut app, KeyCode::Char('w'), KeyModifiers::CONTROL).unwrap();
    enter(&mut app).unwrap();
    press(&mut app, KeyCode::Esc, KeyModifiers::NONE).unwrap();
    assert!(app.prompt.is_none());
    assert!(app.is_dirty());
    assert_eq!(text(&app), "unsaved");
    assert!(app.closed_files.is_empty());
}

#[test]
fn discard_closes_temporary_buffer_without_creating_file_or_history_entry() {
    let (dir, mut app) = setup();
    app.handle_paste("discard this".into());
    press(&mut app, KeyCode::Esc, KeyModifiers::NONE).unwrap();
    assert!(matches!(app.pending, PendingAction::ClosePrompt));
    press(&mut app, KeyCode::Esc, KeyModifiers::NONE).unwrap();
    assert!(app.tabs.is_empty());
    assert!(app.closed_files.is_empty());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn existing_destination_and_io_errors_leave_filename_prompt_and_buffer_intact() {
    let (dir, mut app) = setup();
    let existing = dir.path().join("existing.txt");
    fs::write(&existing, "original").unwrap();
    app.handle_paste("new contents".into());
    save_prompt(&mut app);
    let err = submit(&mut app, "existing.txt").unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(&existing).unwrap(), "original");
    assert_eq!(app.prompt.as_ref().unwrap().value, "existing.txt");
    assert!(app.active_tab().unwrap().untitled);
    assert!(app.is_dirty());
    assert_eq!(text(&app), "new contents");
    press(&mut app, KeyCode::Esc, KeyModifiers::NONE).unwrap();
    save_prompt(&mut app);
    assert_eq!(
        submit(&mut app, "missing-parent/file.txt")
            .unwrap_err()
            .kind(),
        io::ErrorKind::NotFound
    );
    assert!(app.prompt.is_some());
    assert!(app.active_tab().unwrap().untitled);
    assert!(!dir.path().join("missing-parent").exists());
}

#[test]
fn save_to_another_open_tab_path_is_rejected_even_if_removed_on_disk() {
    let (dir, mut app) = setup();
    let path = dir.path().join("open.txt");
    fs::write(&path, "other tab").unwrap();
    app.open_file(path.clone()).unwrap();
    fs::remove_file(&path).unwrap();
    app.open_untitled_buffer();
    app.handle_paste("untitled".into());
    save_prompt(&mut app);
    assert_eq!(
        submit(&mut app, "./open.txt").unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert!(!path.exists());
    assert!(
        app.all_tabs()
            .any(|tab| !tab.untitled && tab.editor.lines()[0] == "other tab")
    );
    assert_eq!(text(&app), "untitled");
}

#[test]
fn absolute_save_path_and_extension_use_normal_file_syntax() {
    let (_dir, mut app) = setup();
    let destination = tempfile::tempdir().unwrap();
    let path = destination.path().join("new.c");
    app.handle_paste("int main(void) {}".into());
    save_prompt(&mut app);
    submit(&mut app, &path.to_string_lossy()).unwrap();
    assert_eq!(app.open_path(), Some(&path));
    assert_eq!(app.active_tab().unwrap().syntax_lang(), SyntaxLang::C);
    assert_eq!(app.active_tab().unwrap().file_format(), "C");
}

#[test]
fn filename_paste_and_unicode_editing_never_modify_code_buffer() {
    let (dir, mut app) = setup();
    app.handle_paste("body".into());
    save_prompt(&mut app);
    for ch in "项目🚀.md".chars() {
        press(&mut app, KeyCode::Char(ch), KeyModifiers::NONE).unwrap();
    }
    assert_eq!(text(&app), "body");
    press(&mut app, KeyCode::Home, KeyModifiers::NONE).unwrap();
    press(&mut app, KeyCode::Right, KeyModifiers::NONE).unwrap();
    press(&mut app, KeyCode::Backspace, KeyModifiers::NONE).unwrap();
    assert_eq!(app.prompt.as_ref().unwrap().value, "目🚀.md");
    press(&mut app, KeyCode::Delete, KeyModifiers::NONE).unwrap();
    app.handle_paste("笔记".into());
    assert_eq!(app.prompt.as_ref().unwrap().value, "笔记🚀.md");
    assert_eq!(text(&app), "body");
    enter(&mut app).unwrap();
    assert_eq!(
        fs::read_to_string(dir.path().join("笔记🚀.md")).unwrap(),
        "body\n"
    );
}

#[test]
fn blank_filename_is_rejected_without_dismissing_the_prompt() {
    let (_dir, mut app) = setup();
    save_prompt(&mut app);
    enter(&mut app).unwrap();
    assert!(app.prompt.is_some());
    assert!(app.active_tab().unwrap().untitled);
    assert_eq!(app.status, "Name cannot be empty");
}

#[test]
fn temporary_buffers_skip_disk_recovery_and_survive_filesystem_polling() {
    let (_dir, mut app) = setup();
    app.handle_paste("temporary".into());
    let autosave = crate::persistence::autosave_path_for(&PathBuf::new());
    let before = fs::metadata(&autosave)
        .ok()
        .map(|m| (m.len(), m.modified().ok()));
    app.autosave_last_write = Instant::now() - Duration::from_millis(App::AUTOSAVE_INTERVAL_MS + 1);
    app.poll_autosave().unwrap();
    app.check_recovery_for_open_file();
    let after = fs::metadata(&autosave)
        .ok()
        .map(|m| (m.len(), m.modified().ok()));
    assert_eq!(before, after);
    assert!(!app.active_tab().unwrap().recovery_prompt_open);
    app.fs_refresh_pending = true;
    app.last_fs_refresh = Instant::now() - Duration::from_millis(App::FS_REFRESH_DEBOUNCE_MS + 1);
    app.git_refresh_in_flight = true;
    app.poll_fs_changes().unwrap();
    assert_eq!(text(&app), "temporary");
    assert!(app.is_dirty());
}

#[test]
fn own_first_save_watcher_does_not_reset_undo_history() {
    let (_dir, mut app) = setup();
    app.handle_paste("typed text".into());
    save_prompt(&mut app);
    submit(&mut app, "undo.txt").unwrap();
    app.reload_open_file_from_disk_if_pristine().unwrap();
    app.run_key_action(KeyAction::Undo).unwrap();
    assert_eq!(text(&app), "");
    assert!(app.is_dirty());
}

#[test]
fn find_replace_and_pane_moves_work_for_untitled_buffers() {
    let (_dir, mut app) = setup();
    app.handle_paste("hello hello".into());
    app.search_in_open_file("hello");
    app.replace_in_open_file("hello", "world");
    assert_eq!(text(&app), "world world");
    app.split_pane(super::SplitDirection::Vertical);
    app.move_tab_to_other_pane();
    assert!(app.active_tab().unwrap().untitled);
    assert!(app.open_path().is_none());
    assert_eq!(text(&app), "world world");
}

#[test]
fn filename_field_occupies_bottom_left_and_shifts_existing_status_contents() {
    let (_dir, mut app) = setup();
    let mut term = Terminal::new(TestBackend::new(120, 30)).unwrap();
    draw(&mut app, &mut term);
    let height = app.editor_inner_rect().height;
    assert!(row(&term, 0).contains("Untitled"));
    save_prompt(&mut app);
    draw(&mut app, &mut term);
    let rect = app.prompt_rect;
    assert_eq!(rect.x, 0);
    assert_eq!(rect.y, 29);
    assert_eq!(rect.height, 1);
    assert!(row(&term, 29).starts_with(SAVE_AS_PREFIX));
    let b = term.backend().buffer();
    let shifted: String = (rect.right()..120).map(|x| b[(x, 29)].symbol()).collect();
    assert!(shifted.starts_with(" EDIT "));
    assert_eq!(app.editor_inner_rect().height, height);
    let cursor = term.backend_mut().get_cursor_position().unwrap();
    assert_eq!(cursor.y, 29);
    assert_eq!(usize::from(cursor.x), SAVE_AS_PREFIX.len());
    assert!((1..29).all(|y| !row(&term, y).contains("Save as:")));
    press(&mut app, KeyCode::Esc, KeyModifiers::NONE).unwrap();
    draw(&mut app, &mut term);
    assert!(row(&term, 29).starts_with(" EDIT "));
}

#[test]
fn filename_field_stays_visible_in_slim_mode_without_revealing_normal_status() {
    let (_dir, mut app) = setup();
    app.slim_mode = true;
    let mut term = Terminal::new(TestBackend::new(120, 30)).unwrap();
    draw(&mut app, &mut term);
    let height = app.editor_inner_rect().height;
    save_prompt(&mut app);
    app.status_set_at = Some(Instant::now() - Duration::from_secs(60));
    draw(&mut app, &mut term);
    assert_eq!(app.editor_inner_rect().height, height - 1);
    assert!(row(&term, 29).starts_with(SAVE_AS_PREFIX));
    assert!(!row(&term, 29).contains("Ln 1"));
    assert!(!row(&term, 29).contains(" EDIT "));
    assert_eq!(
        crate::ui::status_bar_rows(&app, Instant::now() + Duration::from_secs(600)),
        1
    );
}

#[test]
fn long_filename_scrolling_and_mouse_cursor_are_unicode_safe() {
    let (_dir, mut app) = setup();
    save_prompt(&mut app);
    app.handle_paste(format!("{}notes.md", "项目".repeat(20)));
    let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
    draw(&mut app, &mut term);
    assert!(row(&term, 29).contains("notes.md"));
    let cursor = term.backend_mut().get_cursor_position().unwrap();
    assert!(cursor.x < app.prompt_rect.right() - 1);
    let prompt = app.prompt.as_mut().unwrap();
    prompt.value = "项目.txt".into();
    prompt.cursor = prompt.value.len();
    draw(&mut app, &mut term);
    let x = app.prompt_rect.x + SAVE_AS_PREFIX.len() as u16 + "项".width() as u16;
    app.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x,
        row: 29,
        modifiers: KeyModifiers::NONE,
    })
    .unwrap();
    assert_eq!(app.prompt.as_ref().unwrap().cursor, "项".len());
    press(&mut app, KeyCode::Backspace, KeyModifiers::NONE).unwrap();
    assert_eq!(app.prompt.as_ref().unwrap().value, "目.txt");
}

#[test]
fn filename_field_handles_tiny_terminals_and_resize_without_panicking() {
    let (_dir, mut app) = setup();
    save_prompt(&mut app);
    app.handle_paste("很长的文件名🚀-notes.md".into());
    let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
    for (files, width) in [false, true]
        .into_iter()
        .flat_map(|files| [0, 1, 5, 10, 12, 24, 60, 100].map(|width| (files, width)))
    {
        // The Files pane itself panics in a 0-column terminal (on main too);
        // no real terminal has 0 columns.
        if files && width == 0 {
            continue;
        }
        app.files_view_open = files;
        for height in [0, 1, 2, 5, 30] {
            term.backend_mut().resize(width, height);
            term.resize(Rect::new(0, 0, width, height)).unwrap();
            draw(&mut app, &mut term);
        }
    }
}

#[test]
fn keys_after_closing_last_buffer_do_not_drive_the_hidden_files_tree() {
    let (_dir, mut app) = setup();
    app.files_view_open = false; // as after Ctrl+B
    press(&mut app, KeyCode::Esc, KeyModifiers::NONE).unwrap();
    assert!(app.tabs.is_empty());
    press(&mut app, KeyCode::Char('j'), KeyModifiers::NONE).unwrap();
    assert_eq!(app.focus, Focus::Editor);
    assert!(app.status.contains("Ctrl+B"));
}

#[test]
fn failed_save_error_is_readable_beside_the_filename_field_at_80_columns() {
    let (dir, mut app) = setup();
    fs::write(dir.path().join("taken.md"), "x").unwrap();
    save_prompt(&mut app);
    app.handle_paste("taken.md".into());
    // The event loop reports an action error as a status message.
    let err = enter(&mut app).unwrap_err();
    app.set_status(format!("Action failed: {err}"));
    let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
    draw(&mut app, &mut term);
    let buf = term.backend().buffer().clone();
    let row: String = (0..80).map(|x| buf[(x, 23)].symbol().to_string()).collect();
    assert!(row.contains("Save as:"), "{row}");
    // Windows words it "The file exists."
    assert!(row.to_lowercase().contains("file exists"), "{row}");
}

#[test]
fn surrounding_spaces_in_the_typed_name_are_not_saved() {
    let (dir, mut app) = setup();
    save_prompt(&mut app);
    app.handle_paste("  notes.md ".into());
    enter(&mut app).unwrap();
    assert!(dir.path().join("notes.md").is_file());
    assert_eq!(app.active_tab().unwrap().path, dir.path().join("notes.md"));
}
