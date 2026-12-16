use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::layout::Rect;

use super::{
    layout_tests::{draw, row, setup},
    overlays_tests::mouse,
};
use crate::{
    app::{App, SplitDirection},
    keybinds::{KeyAction, KeyBindings, KeyScope},
    types::{CommandAction, Focus},
};

#[test]
fn gutter_hover_reveals_handle_without_changing_editor_or_selection() {
    let (_dir, mut app, mut term) = setup();
    draw(&mut app, &mut term);
    let rect = app.gutter_resize_rect();
    let cursor = app.active_tab().unwrap().editor.cursor();
    app.handle_mouse(mouse(MouseEventKind::Moved, rect.x, rect.y))
        .unwrap();
    draw(&mut app, &mut term);
    assert_eq!(term.backend().buffer()[(rect.x, rect.y)].symbol(), "↔");
    assert_eq!(
        term.backend().buffer()[(rect.x, rect.y)].fg,
        app.active_theme().accent
    );
    assert_eq!(app.active_tab().unwrap().editor.cursor(), cursor);
    assert!(app.active_tab().unwrap().editor.selection_range().is_none());
    assert!(!app.gutter_resizing);
    app.handle_mouse(mouse(MouseEventKind::Moved, rect.x + 3, rect.y))
        .unwrap();
    draw(&mut app, &mut term);
    assert_eq!(term.backend().buffer()[(rect.x, rect.y)].symbol(), "│");
    assert_eq!(
        term.backend().buffer()[(rect.x, rect.y)].fg,
        app.active_theme().border
    );
}

#[test]
fn gutter_drag_is_captured_outside_editor_and_clamps_to_number_padding() {
    let (_dir, mut app, mut term) = setup();
    draw(&mut app, &mut term);
    let handle = app.gutter_resize_rect();
    let cursor = app.active_tab().unwrap().editor.cursor();
    app.handle_mouse(mouse(
        MouseEventKind::Down(MouseButton::Left),
        handle.x,
        handle.y,
    ))
    .unwrap();
    assert!(app.gutter_resizing);
    assert!(!app.editor_dragging);
    app.handle_mouse(mouse(MouseEventKind::Drag(MouseButton::Left), 0, 0))
        .unwrap();
    draw(&mut app, &mut term);
    assert_eq!(app.editor_gutter_width(), app.min_gutter_width());
    assert!(!app.gutter_has_markers());
    let min = app.editor_gutter_width();
    let inner = app.editor_inner_rect();
    assert_eq!(app.gutter_number_width(), min - 2);
    assert!(row(&term, inner.y).contains("   1│ code_row_000"));
    assert_eq!(app.active_tab().unwrap().editor.cursor(), cursor);
    app.handle_mouse(mouse(MouseEventKind::Drag(MouseButton::Left), 139, 29))
        .unwrap();
    draw(&mut app, &mut term);
    assert_eq!(app.editor_gutter_width(), App::MAX_EDITOR_GUTTER_WIDTH);
    assert!(app.gutter_has_markers());
    assert!(!app.active_tab().unwrap().dirty);
    // Actual release/persistence is tested in an isolated child below.
    app.gutter_resizing = false;
}

#[test]
fn gutter_mouse_mapping_and_code_alignment_follow_every_supported_width() {
    let (_dir, mut app, mut term) = setup();
    draw(&mut app, &mut term);
    for width in app.min_gutter_width()..=App::MAX_EDITOR_GUTTER_WIDTH {
        app.editor_gutter_width = width;
        draw(&mut app, &mut term);
        let inner = app.editor_inner_rect();
        let x = inner.x + app.editor_gutter_width();
        assert_eq!(app.editor_pos_from_mouse(x, inner.y), Some((0, 0)));
        assert_eq!(app.editor_pos_from_mouse(x + 5, inner.y), Some((0, 5)));
        assert_eq!(term.backend().buffer()[(x, inner.y)].symbol(), "c");
        assert_eq!(app.gutter_resize_rect().x, x - 2);
        assert_eq!(term.backend().buffer()[(x - 2, inner.y)].symbol(), "│");
        assert_eq!(term.backend().buffer()[(x - 1, inner.y)].symbol(), " ");
    }
}

#[test]
fn line_number_minimum_grows_with_document_and_never_consumes_all_code_columns() {
    let (_dir, mut app, mut term) = setup();
    app.editor_gutter_width = 1;
    for count in [1, 9, 10, 99, 100, 999, 1000, 10000] {
        app.replace_editor_text(
            (0..count).map(|_| "line".to_string()).collect(),
            (count - 1, 0),
        );
        draw(&mut app, &mut term);
        assert_eq!(app.min_gutter_width(), count.to_string().len() as u16 + 3);
        assert_eq!(app.editor_gutter_width(), app.min_gutter_width());
        assert!(!app.gutter_has_markers());
    }
    for width in 0..15 {
        term.resize(Rect::new(0, 0, width, 10)).unwrap();
        draw(&mut app, &mut term);
        assert!(
            app.editor_gutter_width() < app.editor_inner_rect().width
                || app.editor_inner_rect().width == 0
        );
    }
}

#[test]
fn gutter_resize_rebuilds_wrapping_and_preserves_horizontal_mouse_mapping() {
    let (_dir, mut app, mut term) = setup();
    app.replace_editor_text(
        vec!["abcdefghijklmnopqrstuvwxyz0123456789".repeat(5)],
        (0, 0),
    );
    app.word_wrap = true;
    draw(&mut app, &mut term);
    let before = app.active_tab().unwrap().visible_rows_map.len();
    let x = app.editor_inner_rect().x + App::MAX_EDITOR_GUTTER_WIDTH - 2;
    app.resize_editor_gutter(x);
    draw(&mut app, &mut term);
    assert!(app.active_tab().unwrap().visible_rows_map.len() > before);
    let inner = app.editor_inner_rect();
    let second_segment = app.active_tab().unwrap().visible_row_starts[1];
    assert_eq!(
        app.editor_pos_from_mouse(inner.x + app.editor_gutter_width(), inner.y + 1),
        Some((0, second_segment))
    );
    app.word_wrap = false;
    app.active_tab_mut().unwrap().editor_scroll_col = 7;
    assert_eq!(
        app.editor_pos_from_mouse(inner.x + app.editor_gutter_width(), inner.y),
        Some((0, 7))
    );
}

#[test]
fn gutter_drag_from_other_pane_focuses_that_pane() {
    let (_dir, mut app, mut term) = setup();
    app.split_pane(SplitDirection::Vertical);
    draw(&mut app, &mut term);
    app.swap_pane_state();
    let other_handle = app.gutter_resize_rect();
    app.swap_pane_state();
    assert!(app.focused_pane_first);
    app.handle_mouse(mouse(
        MouseEventKind::Down(MouseButton::Left),
        other_handle.x,
        other_handle.y,
    ))
    .unwrap();
    assert!(!app.focused_pane_first);
    assert!(app.gutter_resizing);
    app.handle_mouse(mouse(
        MouseEventKind::Drag(MouseButton::Left),
        other_handle.x + 5,
        other_handle.y,
    ))
    .unwrap();
    assert!(app.editor_gutter_width > App::DEFAULT_EDITOR_GUTTER_WIDTH);
    draw(&mut app, &mut term);
    app.gutter_resizing = false;
}

#[test]
fn modal_mouse_does_not_start_gutter_drag() {
    let (_dir, mut app, mut term) = setup();
    draw(&mut app, &mut term);
    let handle = app.gutter_resize_rect();
    app.open_command_palette();
    app.handle_mouse(mouse(
        MouseEventKind::Down(MouseButton::Left),
        handle.x,
        handle.y,
    ))
    .unwrap();
    assert!(!app.gutter_resizing);
}

#[test]
fn code_area_has_no_colored_outline_and_uses_rightmost_column() {
    let (_dir, mut app, mut term) = setup();
    app.files_view_open = false;
    app.replace_editor_text(vec!["x".repeat(200)], (0, 0));
    draw(&mut app, &mut term);
    let inner = app.editor_inner_rect();
    assert_eq!(inner.right(), 140);
    assert_eq!(term.backend().buffer()[(139, inner.y)].symbol(), "x");
    assert_ne!(
        term.backend().buffer()[(app.editor_rect.x, inner.y)].symbol(),
        "│"
    );
    assert_eq!(
        term.backend().buffer()[(app.editor_rect.x, inner.y)].bg,
        app.active_theme().bg
    );
}

#[test]
fn hidden_status_bar_returns_last_row_to_editor_including_split_and_tree() {
    for split in [
        None,
        Some(SplitDirection::Vertical),
        Some(SplitDirection::Horizontal),
    ] {
        let (_dir, mut app, mut term) = setup();
        if let Some(direction) = split {
            app.split_pane(direction);
        }
        draw(&mut app, &mut term);
        let old_tree_height = app.tree_rect.height;
        app.status_bar_visible = false;
        draw(&mut app, &mut term);
        assert_eq!(app.tree_rect.height, old_tree_height + 1);
        assert!(!row(&term, 29).contains("Ln 1, Col 1"));
        if split == Some(SplitDirection::Horizontal) {
            app.swap_pane_state();
            assert_eq!(app.editor_inner_rect().bottom(), 30);
            app.swap_pane_state();
        } else {
            assert_eq!(app.editor_inner_rect().bottom(), 30);
            assert!(row(&term, 29).contains("code_row_028"));
        }
        app.status_bar_visible = true;
        draw(&mut app, &mut term);
        assert!(row(&term, 29).contains("Ln 1, Col 1"));
    }
}

#[test]
fn status_bar_toggle_has_global_customizable_binding_and_palette_entry() {
    let (_dir, mut app, _term) = setup();
    let mut bindings = KeyBindings::defaults();
    let key = KeyEvent::new(KeyCode::Char('b'), KeyModifiers::ALT);
    assert_eq!(
        bindings.lookup(&key, KeyScope::Global),
        Some(KeyAction::ToggleStatusBar)
    );
    bindings.set(
        KeyAction::ToggleStatusBar,
        vec![crate::keybinds::KeyBind::parse("ctrl+alt+b").unwrap()],
    );
    assert_eq!(
        bindings.lookup(
            &KeyEvent::new(
                KeyCode::Char('b'),
                KeyModifiers::CONTROL | KeyModifiers::ALT
            ),
            KeyScope::Global
        ),
        Some(KeyAction::ToggleStatusBar)
    );
    app.open_command_palette();
    app.menu_query = "status bar".into();
    app.refresh_menu_results();
    assert_eq!(app.menu_results, [CommandAction::ToggleStatusBar]);
}

#[test]
fn expanded_gutter_preserves_markers_and_compact_gutter_line_selection() {
    let (_dir, mut app, mut term) = setup();
    app.active_tab_mut().unwrap().path = app.root.join("main.rs");
    app.replace_editor_text(
        vec!["fn main() {".into(), "    let x = 1;".into(), "}".into()],
        (0, 0),
    );
    app.active_tab_mut()
        .unwrap()
        .diagnostics
        .push(crate::lsp_client::LspDiagnostic {
            line: 1,
            severity: "error".into(),
            message: "test".into(),
        });
    app.active_tab_mut().unwrap().git_line_status = vec![crate::tab::GitLineStatus::Modified];
    draw(&mut app, &mut term);
    let inner = app.editor_inner_rect();
    assert!(row(&term, inner.y).contains("▾ ●~│"));
    let fold_x = inner.x + app.gutter_number_width();
    app.handle_mouse(mouse(
        MouseEventKind::Down(MouseButton::Left),
        fold_x,
        inner.y,
    ))
    .unwrap();
    assert!(app.active_tab().unwrap().folded_starts.contains(&0));
    app.editor_gutter_width = app.min_gutter_width();
    draw(&mut app, &mut term);
    assert!(!app.gutter_has_markers());
    assert!(row(&term, inner.y).contains(" 1│ "));
    let number_x = inner.x + app.gutter_number_width() - 1;
    app.handle_mouse(mouse(
        MouseEventKind::Down(MouseButton::Left),
        number_x,
        inner.y,
    ))
    .unwrap();
    assert!(app.active_tab().unwrap().editor.selection_range().is_some());
    assert!(app.active_tab().unwrap().folded_starts.contains(&0));
}

#[test]
fn project_header_clips_long_unicode_name_before_expand_buttons() {
    let (_dir, mut app, mut term) = setup();
    app.root = std::path::PathBuf::from("/work/这是一个很长的项目名称-very-long-project");
    draw(&mut app, &mut term);
    let b = term.backend().buffer();
    let expand = app.tree_expand_btn_rect;
    let collapse = app.tree_collapse_btn_rect;
    let text = |rect: Rect| -> String {
        (rect.x..rect.right())
            .map(|x| b[(x, rect.y)].symbol())
            .collect()
    };
    assert_eq!(text(expand), "[+]");
    assert_eq!(text(collapse), "[-]");
    assert!(expand.x > app.tree_rect.x);
    assert!(!row(&term, 29).contains("very-long-project"));
}

#[test]
fn status_bar_file_format_follows_extension_not_highlighting_family() {
    let (_dir, mut app, mut term) = setup();
    for (file, format) in [
        ("note.md", "Markdown"),
        ("note.MARKDOWN", "Markdown"),
        ("code.rs", "Rust"),
        ("a.ts", "TypeScript"),
        ("a.js", "JavaScript"),
        ("a.toml", "TOML"),
        ("a.yaml", "YAML"),
        ("a.json", "JSON"),
        ("a.xml", "XML"),
        ("a.html", "HTML"),
        ("a.unknown", "Plain Text"),
    ] {
        app.active_tab_mut().unwrap().path = app.root.join(file);
        draw(&mut app, &mut term);
        assert!(row(&term, 29).contains(&format!("Ln 1, Col 1  {format}")));
    }
    let nb = app.root.join("notebook.ipynb");
    std::fs::write(
        &nb,
        "{\"nbformat\":4,\"nbformat_minor\":4,\"metadata\":{},\"cells\":[]}",
    )
    .unwrap();
    app.open_file(nb).unwrap();
    assert!(app.active_tab().unwrap().is_notebook());
    assert_eq!(app.active_tab().unwrap().file_format(), "Jupyter Notebook");
    app.active_tab_mut().unwrap().notebook = None;
    assert_eq!(app.active_tab().unwrap().file_format(), "JSON");
}

#[test]
fn gutter_and_status_bar_preferences_persist_with_release_outside_editor() {
    const CHILD: &str = "LAZYIDE_GUTTER_LAYOUT_TEST";
    if std::env::var_os(CHILD).is_none() {
        let config = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "ui::editor_layout_tests::gutter_and_status_bar_preferences_persist_with_release_outside_editor"])
            .env(CHILD, "1").env("XDG_CONFIG_HOME", config.path()).status().unwrap();
        assert!(status.success());
        return;
    }
    let (dir, mut app, mut term) = setup();
    draw(&mut app, &mut term);
    let rect = app.gutter_resize_rect();
    app.handle_mouse(mouse(
        MouseEventKind::Down(MouseButton::Left),
        rect.x,
        rect.y,
    ))
    .unwrap();
    app.handle_mouse(mouse(
        MouseEventKind::Drag(MouseButton::Left),
        rect.x + 6,
        rect.y,
    ))
    .unwrap();
    let resized = app.editor_gutter_width;
    app.handle_mouse(mouse(MouseEventKind::Up(MouseButton::Left), 0, 0))
        .unwrap();
    assert!(!app.gutter_resizing);
    app.focus = Focus::Tree;
    app.handle_key(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::ALT))
        .unwrap();
    assert!(!app.status_bar_visible);
    let mut reopened = App::new(dir.path().to_path_buf()).unwrap();
    assert!(!reopened.status_bar_visible);
    assert_eq!(reopened.editor_gutter_width, resized);
    reopened
        .handle_key(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::ALT))
        .unwrap();
    assert!(reopened.status_bar_visible);
    let mut old: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(crate::persistence::state_file_path().unwrap()).unwrap(),
    )
    .unwrap();
    old.as_object_mut().unwrap().remove("status_bar_visible");
    old.as_object_mut().unwrap().remove("editor_gutter_width");
    std::fs::write(
        crate::persistence::state_file_path().unwrap(),
        old.to_string(),
    )
    .unwrap();
    let legacy = App::new(dir.path().to_path_buf()).unwrap();
    assert!(legacy.status_bar_visible);
    assert_eq!(legacy.editor_gutter_width, App::DEFAULT_EDITOR_GUTTER_WIDTH);
}

#[test]
fn hidden_status_bar_and_variable_gutter_handle_tiny_terminals() {
    let (_dir, mut app, mut term) = setup();
    app.status_bar_visible = false;
    for tree in [true, false] {
        app.files_view_open = tree;
        for gutter in [4, 6, 11, 40] {
            app.editor_gutter_width = gutter;
            for width in [0, 1, 2, 4, 10, 30, 140] {
                for height in [0, 1, 2, 4, 30] {
                    term.resize(Rect::new(0, 0, width, height)).unwrap();
                    draw(&mut app, &mut term);
                }
            }
        }
    }
}
