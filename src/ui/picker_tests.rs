use super::{
    overlays::*,
    overlays_tests::{key, mouse, setup},
    scroll_list::ScrollList,
};
use crate::{app::App, tab::ProjectSearchHit, types::CommandAction};
use ratatui::crossterm::event::{KeyCode, MouseButton, MouseEventKind};
use ratatui::{Terminal, backend::TestBackend, layout::Rect, widgets::List};

fn populate(app: &mut App) {
    app.menu_open = false;
    app.file_picker_results = (0..60)
        .map(|i| {
            let p = app.root.join(format!("file-{i:02}.txt"));
            std::fs::write(&p, "first\nsecond\nthird\n").unwrap();
            p
        })
        .collect();
    app.search_results.results = app
        .file_picker_results
        .iter()
        .map(|p| ProjectSearchHit {
            path: p.clone(),
            line: 2,
            preview: "second".into(),
        })
        .collect();
}

fn open(app: &mut App, kind: usize) {
    match kind {
        0 => app.file_picker_open = true,
        1 => app.search_results.open = true,
        2 => app.run_command_action(CommandAction::Keybinds).unwrap(),
        3 => app.open_help(),
        _ => unreachable!(),
    }
}

fn render(app: &mut App, term: &mut Terminal<TestBackend>, kind: usize) {
    term.draw(|f| match kind {
        0 => render_file_picker(app, f),
        1 => render_search_results(app, f),
        2 => render_keybind_editor(app, f),
        3 => render_help(app, f),
        _ => unreachable!(),
    })
    .unwrap();
}

fn state(app: &App, kind: usize) -> (&ScrollList, usize, usize) {
    match kind {
        0 => (
            &app.file_picker_list,
            app.file_picker_index,
            app.file_picker_results.len(),
        ),
        1 => (
            &app.search_results_list,
            app.search_results.index,
            app.search_results.results.len(),
        ),
        2 => (
            &app.keybind_list,
            app.keybind_editor.index,
            app.keybind_editor.actions.len(),
        ),
        3 => (
            &app.help_list,
            usize::from(app.help_scroll),
            app.help_line_count,
        ),
        _ => unreachable!(),
    }
}

fn assert_visible(app: &App, term: &Terminal<TestBackend>, kind: usize) {
    let (list, index, count) = state(app, kind);
    assert!(index < count);
    assert!(index >= list.offset());
    assert!(index - list.offset() < usize::from(list.area.height));
    if kind == 3 {
        return;
    } // Help is scrollable text, not a highlighted selection.
    let y = list.area.y + (index - list.offset()) as u16;
    let text: String = (list.area.x..list.area.right())
        .map(|x| term.backend().buffer()[(x, y)].symbol())
        .collect();
    let expected = match kind {
        0 => app.file_picker_results[index]
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned(),
        1 => app.search_results.results[index]
            .path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned(),
        2 => app.keybind_editor.actions[index].label().into(),
        _ => unreachable!(),
    };
    assert!(
        text.contains(&expected),
        "expected {expected:?}, got {text:?}"
    );
    assert_eq!(
        term.backend().buffer()[(list.area.x, y)].bg,
        app.active_theme().accent
    );
}

#[test]
fn nested_lists_keyboard_navigation_always_displays_selection() {
    for kind in 0..4 {
        let (_dir, mut app, mut term) = setup();
        populate(&mut app);
        open(&mut app, kind);
        render(&mut app, &mut term, kind);
        let count = state(&app, kind).2;
        for _ in 0..count + 3 {
            app.handle_key(key(KeyCode::Down)).unwrap();
            render(&mut app, &mut term, kind);
            assert_visible(&app, &term, kind);
        }
        let expected = if kind == 3 {
            count.saturating_sub(usize::from(app.help_list.area.height))
        } else {
            count - 1
        };
        assert_eq!(state(&app, kind).1, expected);
        assert!(state(&app, kind).0.offset() > 0);
        for _ in 0..count + 3 {
            app.handle_key(key(KeyCode::Up)).unwrap();
            render(&mut app, &mut term, kind);
            assert_visible(&app, &term, kind);
        }
        assert_eq!(state(&app, kind).1, 0);
        assert_eq!(state(&app, kind).0.offset(), 0);
    }
}

#[test]
fn nested_lists_scrollbar_routes_drag_and_wheel_without_editor_changes() {
    for kind in 0..4 {
        let (_dir, mut app, mut term) = setup();
        populate(&mut app);
        app.open_file(app.file_picker_results[0].clone()).unwrap();
        open(&mut app, kind);
        render(&mut app, &mut term, kind);
        let bar = state(&app, kind).0.bar;
        assert!(bar.height > 1);
        app.handle_mouse(mouse(
            MouseEventKind::Down(MouseButton::Left),
            bar.x,
            bar.bottom() - 1,
        ))
        .unwrap();
        render(&mut app, &mut term, kind);
        assert_visible(&app, &term, kind);
        assert!(state(&app, kind).0.offset() > 0);
        assert!(!app.active_tab().unwrap().dirty);
        app.handle_mouse(mouse(MouseEventKind::Drag(MouseButton::Left), 0, 0))
            .unwrap();
        render(&mut app, &mut term, kind);
        assert_eq!(state(&app, kind).1, 0);
        app.handle_mouse(mouse(MouseEventKind::Up(MouseButton::Left), 0, 0))
            .unwrap();
        app.handle_mouse(mouse(
            MouseEventKind::Drag(MouseButton::Left),
            bar.x,
            bar.bottom() - 1,
        ))
        .unwrap();
        assert_eq!(state(&app, kind).1, 0);
        app.handle_mouse(mouse(MouseEventKind::ScrollDown, bar.x, bar.y))
            .unwrap();
        assert_eq!(state(&app, kind).1, 1);
        assert!(!app.active_tab().unwrap().dirty);
    }
}

#[test]
fn nested_lists_clicks_use_visible_offset_not_absolute_row() {
    for kind in 0..3 {
        let (_dir, mut app, mut term) = setup();
        populate(&mut app);
        open(&mut app, kind);
        match kind {
            0 => app.file_picker_index = 40,
            1 => app.search_results.index = 40,
            2 => app.keybind_editor.index = 40,
            _ => unreachable!(),
        }
        render(&mut app, &mut term, kind);
        let (list, _, _) = state(&app, kind);
        let area = list.area;
        let expected = list.offset();
        assert!(expected > 0);
        app.handle_mouse(mouse(
            MouseEventKind::Down(MouseButton::Left),
            area.x,
            area.y,
        ))
        .unwrap();
        assert_eq!(state(&app, kind).1, expected);
        if kind == 2 {
            assert!(app.keybind_editor.open);
            assert!(!app.keybind_editor.recording);
            app.handle_key(key(KeyCode::Enter)).unwrap();
            assert!(app.keybind_editor.recording);
        } else {
            assert_eq!(app.open_path(), Some(&app.file_picker_results[expected]));
            if kind == 1 {
                assert_eq!(app.active_tab().unwrap().editor.cursor().0, 1);
            }
        }
    }
}

#[test]
fn nested_lists_resize_and_tiny_terminals_do_not_panic() {
    for kind in 0..4 {
        let (_dir, mut app, mut term) = setup();
        populate(&mut app);
        open(&mut app, kind);
        for (w, h) in [(100, 40), (90, 10), (100, 30), (100, 8)] {
            term.resize(Rect::new(0, 0, w, h)).unwrap();
            render(&mut app, &mut term, kind);
            for _ in 0..65 {
                app.handle_key(key(KeyCode::Down)).unwrap();
            }
            render(&mut app, &mut term, kind);
            assert_visible(&app, &term, kind);
        }
        for w in 0..7 {
            for h in 0..7 {
                term.resize(Rect::new(0, 0, w, h)).unwrap();
                render(&mut app, &mut term, kind);
            }
        }
    }
}

#[test]
fn nested_lists_filters_and_empty_results_clear_scroll_state() {
    for kind in [0, 2] {
        let (_dir, mut app, mut term) = setup();
        populate(&mut app);
        open(&mut app, kind);
        for _ in 0..40 {
            app.handle_key(key(KeyCode::Down)).unwrap();
        }
        render(&mut app, &mut term, kind);
        assert!(state(&app, kind).0.offset() > 0);
        for c in "~nomatch".chars() {
            app.handle_key(key(KeyCode::Char(c))).unwrap();
        }
        render(&mut app, &mut term, kind);
        assert_eq!(state(&app, kind).2, 0);
        assert_eq!(state(&app, kind).0.selected(), None);
        assert_eq!(state(&app, kind).0.bar.height, 0);
        for _ in 0..8 {
            app.handle_key(key(KeyCode::Backspace)).unwrap();
        }
        render(&mut app, &mut term, kind);
        assert_eq!(state(&app, kind).1, 0);
        assert_eq!(state(&app, kind).0.offset(), 0);
        assert_visible(&app, &term, kind);
    }
    let (_dir, mut app, mut term) = setup();
    app.search_results.results.clear();
    render(&mut app, &mut term, 1);
    assert_eq!(app.search_results_list.selected(), None);
}

#[test]
fn keybind_recording_ignores_mouse_and_keeps_status_visible() {
    let (_dir, mut app, mut term) = setup();
    app.menu_open = false;
    open(&mut app, 2);
    render(&mut app, &mut term, 2);
    app.handle_key(key(KeyCode::Enter)).unwrap();
    render(&mut app, &mut term, 2);
    let before = app.keybind_editor.index;
    let bar = app.keybind_list.bar;
    app.handle_mouse(mouse(
        MouseEventKind::Down(MouseButton::Left),
        bar.x,
        bar.bottom() - 1,
    ))
    .unwrap();
    assert_eq!(app.keybind_editor.index, before);
    assert!(app.keybind_editor.recording);
    let buf = term.backend().buffer();
    let text: String = buf.content.iter().map(|c| c.symbol()).collect();
    assert!(text.contains(">> Press a key to bind"));
    app.handle_key(key(KeyCode::Esc)).unwrap();
    assert!(!app.keybind_editor.recording);
    assert!(app.keybind_editor.open);
}

#[test]
fn help_home_end_and_page_navigation_reaches_last_content() {
    let (_dir, mut app, mut term) = setup();
    app.menu_open = false;
    app.open_help();
    render(&mut app, &mut term, 3);
    app.handle_key(key(KeyCode::End)).unwrap();
    render(&mut app, &mut term, 3);
    let max_scroll = app
        .help_line_count
        .saturating_sub(usize::from(app.help_list.area.height));
    assert_eq!(usize::from(app.help_scroll), max_scroll);
    assert_visible(&app, &term, 3);
    app.handle_key(key(KeyCode::PageUp)).unwrap();
    assert!(usize::from(app.help_scroll) < max_scroll);
    app.handle_key(key(KeyCode::Home)).unwrap();
    render(&mut app, &mut term, 3);
    assert_eq!(app.help_list.offset(), 0);
    app.handle_key(key(KeyCode::PageDown)).unwrap();
    assert!(app.help_scroll > 0);
    app.handle_key(key(KeyCode::Esc)).unwrap();
    assert!(!app.help_open);
}

#[test]
fn scrollbar_geometry_and_drag_endpoints_for_varied_list_sizes() {
    let (_dir, app, _term) = setup();
    for count in [0, 1, 2, 5, 10, 50, 1000] {
        for height in 0..15 {
            let mut list = ScrollList::default();
            let mut term = Terminal::new(TestBackend::new(30, 20)).unwrap();
            let area = Rect::new(2, 2, 20, height);
            let items = || List::new((0..count).map(|i| format!("row {i}")));
            term.draw(|f| list.render(f, items(), area, count, 0, app.active_theme()))
                .unwrap();
            assert_eq!(
                list.bar.height > 0,
                count > usize::from(height) && height > 0
            );
            if list.bar.height < 2 {
                continue;
            }
            let bar = list.bar;
            list.mouse(
                mouse(MouseEventKind::Down(MouseButton::Left), bar.x, bar.y),
                count,
                0,
            );
            let event = list.mouse(
                mouse(MouseEventKind::Drag(MouseButton::Left), bar.x, 19),
                count,
                0,
            );
            let Some(super::scroll_list::ListMouse::Select(index)) = event else {
                panic!("drag not handled")
            };
            assert_eq!(index, count - usize::from(height));
            term.draw(|f| list.render(f, items(), area, count, index, app.active_theme()))
                .unwrap();
            assert_eq!(list.offset(), index);
            assert_eq!(
                term.backend().buffer()[(bar.x, bar.bottom() - 1)].symbol(),
                "┃"
            );
        }
    }
}
