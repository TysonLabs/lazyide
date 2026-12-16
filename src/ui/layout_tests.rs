use std::fs;
use std::path::PathBuf;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend, layout::Rect};
use tempfile::TempDir;

use crate::{
    app::{App, SplitDirection},
    keybinds::{KeyAction, KeyBindings, KeyScope},
    types::{CommandAction, Focus},
    util::command_action_label,
};

pub(super) fn setup() -> (TempDir, App, Terminal<TestBackend>) {
    let dir = tempfile::tempdir().unwrap();
    let source: String = (0..150).map(|i| format!("code_row_{i:03}\n")).collect();
    fs::write(dir.path().join("main.txt"), source).unwrap();
    for i in 0..60 {
        fs::write(dir.path().join(format!("file-{i:02}.txt")), "file\n").unwrap();
    }
    let mut app = App::new(dir.path().to_path_buf()).unwrap();
    app.open_file(dir.path().join("main.txt")).unwrap();
    app.focus = Focus::Editor;
    app.minimap_enabled = false;
    app.project_path_visible = true;
    app.status_bar_visible = true;
    app.editor_gutter_width = App::DEFAULT_EDITOR_GUTTER_WIDTH;
    app.git_branch = None;
    app.status.clear();
    app.status_set_at = None;
    let term = Terminal::new(TestBackend::new(140, 30)).unwrap();
    (dir, app, term)
}

pub(super) fn draw(app: &mut App, term: &mut Terminal<TestBackend>) {
    term.draw(|f| super::draw(app, f)).unwrap();
}

pub(super) fn row(term: &Terminal<TestBackend>, y: u16) -> String {
    let b = term.backend().buffer();
    (0..b.area.width).map(|x| b[(x, y)].symbol()).collect()
}

#[test]
fn compact_layout_uses_all_rows_except_tabs_and_single_status_line() {
    let (_dir, mut app, mut term) = setup();
    draw(&mut app, &mut term);
    assert_eq!(app.tab_bar_rect.y, 0);
    assert_eq!(app.tab_bar_rect.height, 1);
    let inner = app.editor_inner_rect();
    assert_eq!(inner.y, 1);
    assert_eq!(inner.height, 28);
    assert_eq!(inner.bottom(), 29);
    assert_eq!(inner.x, app.editor_rect.x + 1); // Reserved tree/split divider column.
    assert!(row(&term, 1).contains("code_row_000"));
    assert!(row(&term, 28).contains("code_row_027"));
    assert!(row(&term, 29).contains("Ln 1, Col 1"));
    assert!(!row(&term, 0).contains("root:"));
    assert!(!row(&term, 0).contains("lazyide"));
}

#[test]
fn project_name_is_in_files_header_and_never_in_status_bar() {
    let (_dir, mut app, mut term) = setup();
    app.root = PathBuf::from("/work/project");
    app.set_status("Z".repeat(200));
    draw(&mut app, &mut term);
    let visible = row(&term, 29);
    assert!(!visible.contains("/work/project"));
    assert!(row(&term, 0).contains("project"));
    assert!(!row(&term, 0).contains("/work/"));
    assert!(row(&term, 0).contains("[+][-]"));
    app.project_path_visible = false;
    draw(&mut app, &mut term);
    let hidden = row(&term, 29);
    assert!(!hidden.contains("/work/project"));
    assert_eq!(hidden.matches('Z').count(), visible.matches('Z').count());
    assert!(row(&term, 0).contains("Files"));
    assert!(hidden.contains("Ln 1, Col 1"));
    assert_eq!(app.editor_inner_rect().height, 28);
}

#[test]
fn long_unicode_project_paths_do_not_displace_cursor_metrics() {
    let (_dir, mut app, mut term) = setup();
    app.root = PathBuf::from("/very/long/path/项目/another/directory/🚀project");
    for width in [40, 60, 80, 140] {
        term.resize(Rect::new(0, 0, width, 30)).unwrap();
        draw(&mut app, &mut term);
        let text = row(&term, 29);
        assert!(text.contains("Ln 1, Col 1"), "{text:?}");
        assert!(text.contains("UTF-8"), "{text:?}");
    }
}

#[test]
fn first_and_last_editor_rows_have_correct_mouse_and_gutter_coordinates() {
    let (_dir, mut app, mut term) = setup();
    draw(&mut app, &mut term);
    let inner = app.editor_inner_rect();
    let text_x = inner.x + app.editor_gutter_width();
    assert_eq!(app.editor_pos_from_mouse(text_x, inner.y), Some((0, 0)));
    assert_eq!(
        app.editor_pos_from_mouse(text_x, inner.bottom() - 1),
        Some((27, 0))
    );
    assert_eq!(app.gutter_row_from_mouse(inner.y), Some(0));
    assert_eq!(app.gutter_row_from_mouse(inner.bottom() - 1), Some(27));
    assert_eq!(app.gutter_row_from_mouse(inner.y - 1), None);
    assert_eq!(app.gutter_row_from_mouse(inner.bottom()), None);
}

#[test]
fn tree_last_row_is_usable_and_title_is_not_a_file() {
    let (_dir, mut app, mut term) = setup();
    draw(&mut app, &mut term);
    let tree = app.tree_rect;
    assert_eq!(tree.y, 0);
    assert_eq!(app.tree_index_from_mouse(tree.y), None);
    assert_eq!(app.tree_index_from_mouse(tree.y + 1), Some(0));
    assert_eq!(app.tree_index_from_mouse(tree.bottom() - 1), Some(27));
    assert_eq!(app.tree_index_from_mouse(tree.bottom()), None);
}

#[test]
fn paging_and_scroll_clamping_use_full_editor_height() {
    let (_dir, mut app, mut term) = setup();
    draw(&mut app, &mut term);
    let height = usize::from(app.editor_inner_rect().height);
    app.run_key_action(KeyAction::PageDown).unwrap();
    assert_eq!(app.active_tab().unwrap().editor.cursor().0, height);
    app.run_key_action(KeyAction::PageUp).unwrap();
    assert_eq!(app.active_tab().unwrap().editor.cursor().0, 0);
    app.active_tab_mut().unwrap().editor_scroll_row = 20;
    app.clamp_cursor_to_viewport();
    assert_eq!(app.active_tab().unwrap().editor.cursor().0, 20);
    app.active_tab_mut()
        .unwrap()
        .editor
        .move_cursor(ratatui_textarea::CursorMove::Jump(100, 0));
    app.clamp_cursor_to_viewport();
    assert_eq!(app.active_tab().unwrap().editor.cursor().0, 20 + height - 1);
}

#[test]
fn minimap_and_split_panes_share_compact_geometry() {
    let (_dir, mut app, mut term) = setup();
    app.minimap_enabled = true;
    draw(&mut app, &mut term);
    let mini = app.minimap_rect().unwrap();
    assert_eq!(mini.y, 1);
    assert_eq!(mini.height, 28);
    assert_eq!(app.editor_inner_rect().height, mini.height);
    app.minimap_enabled = false;
    for direction in [SplitDirection::Vertical, SplitDirection::Horizontal] {
        app.split_pane(direction);
        draw(&mut app, &mut term);
        let own = app.editor_inner_rect();
        let own_tab = app.tab_bar_rect;
        assert_eq!(own.y, own_tab.bottom());
        app.swap_pane_state();
        let other = app.editor_inner_rect();
        assert_eq!(other.y, app.tab_bar_rect.bottom());
        app.swap_pane_state();
        if direction == SplitDirection::Vertical {
            assert_eq!(own.height, 28);
            assert_eq!(other.height, 28);
        } else {
            assert_eq!(own.height + other.height, 27); // Main region minus two tab rows.
            assert_eq!(own.bottom(), other.y - 1);
        }
        app.close_pane();
    }
}

#[test]
fn compact_layout_handles_resizing_and_tiny_terminals() {
    let (_dir, mut app, mut term) = setup();
    for tree in [true, false] {
        app.files_view_open = tree;
        for split in [
            None,
            Some(SplitDirection::Vertical),
            Some(SplitDirection::Horizontal),
        ] {
            if let Some(direction) = split {
                app.split_pane(direction);
            }
            for width in [0, 1, 2, 5, 20, 60, 140] {
                for height in [0, 1, 2, 3, 6, 30] {
                    term.resize(Rect::new(0, 0, width, height)).unwrap();
                    draw(&mut app, &mut term);
                }
            }
            if split.is_some() {
                app.close_pane();
            }
        }
    }
}

#[test]
fn project_path_action_is_global_remappable_and_in_palette() {
    let (_dir, mut app, _term) = setup();
    let mut keys = KeyBindings::defaults();
    let default = KeyEvent::new(KeyCode::Char('r'), KeyModifiers::ALT);
    assert_eq!(
        keys.lookup(&default, KeyScope::Global),
        Some(KeyAction::ToggleProjectPath)
    );
    keys.set(
        KeyAction::ToggleProjectPath,
        vec![crate::keybinds::KeyBind::parse("ctrl+alt+r").unwrap()],
    );
    let custom = KeyEvent::new(
        KeyCode::Char('r'),
        KeyModifiers::CONTROL | KeyModifiers::ALT,
    );
    assert_eq!(
        keys.lookup(&custom, KeyScope::Global),
        Some(KeyAction::ToggleProjectPath)
    );
    app.open_command_palette();
    app.menu_query = "project name".into();
    app.refresh_menu_results();
    assert_eq!(app.menu_results, [CommandAction::ToggleProjectPath]);
    assert_eq!(
        command_action_label(CommandAction::ToggleProjectPath),
        "Toggle Project Name"
    );
}

#[test]
fn project_path_toggle_persists_and_loads_in_isolated_process() {
    const CHILD: &str = "LAZYIDE_COMPACT_LAYOUT_TEST";
    if std::env::var_os(CHILD).is_none() {
        let config = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "ui::layout_tests::project_path_toggle_persists_and_loads_in_isolated_process",
            ])
            .env(CHILD, "1")
            .env("XDG_CONFIG_HOME", config.path())
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let (dir, mut app, _term) = setup();
    app.handle_key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::ALT))
        .unwrap();
    assert!(!app.project_path_visible);
    assert_eq!(
        crate::persistence::load_persisted_state()
            .unwrap()
            .project_path_visible,
        Some(false)
    );
    let mut reopened = App::new(dir.path().to_path_buf()).unwrap();
    assert!(!reopened.project_path_visible);
    reopened
        .run_command_action(CommandAction::ToggleProjectPath)
        .unwrap();
    assert!(reopened.project_path_visible);
    let restored = App::new(dir.path().to_path_buf()).unwrap();
    assert!(restored.project_path_visible);
}
