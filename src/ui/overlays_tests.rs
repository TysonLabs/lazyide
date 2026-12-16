//! Regression tests for selection-following overlay viewports.
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::{Margin, Rect};
use tempfile::TempDir;

use super::overlays::{render_menu, render_theme_browser};
use crate::app::App;
use crate::types::CommandAction;
use crate::util::command_action_label;

type TestTerminal = Terminal<TestBackend>;

// Observe hardware-cursor visibility without depending on TestBackend internals.
struct CursorBackend {
    inner: TestBackend,
    visible: bool,
}
impl ratatui::backend::Backend for CursorBackend {
    type Error = std::convert::Infallible;
    fn draw<'a, I>(&mut self, content: I) -> Result<(), Self::Error>
    where
        I: Iterator<Item = (u16, u16, &'a ratatui::buffer::Cell)>,
    {
        self.inner.draw(content)
    }
    fn hide_cursor(&mut self) -> Result<(), Self::Error> {
        self.visible = false;
        Ok(())
    }
    fn show_cursor(&mut self) -> Result<(), Self::Error> {
        self.visible = true;
        Ok(())
    }
    fn get_cursor_position(&mut self) -> Result<ratatui::layout::Position, Self::Error> {
        self.inner.get_cursor_position()
    }
    fn set_cursor_position<P: Into<ratatui::layout::Position>>(
        &mut self,
        position: P,
    ) -> Result<(), Self::Error> {
        self.inner.set_cursor_position(position)
    }
    fn clear(&mut self) -> Result<(), Self::Error> {
        self.inner.clear()
    }
    fn clear_region(&mut self, region: ratatui::backend::ClearType) -> Result<(), Self::Error> {
        self.inner.clear_region(region)
    }
    fn size(&self) -> Result<ratatui::layout::Size, Self::Error> {
        self.inner.size()
    }
    fn window_size(&mut self) -> Result<ratatui::backend::WindowSize, Self::Error> {
        self.inner.window_size()
    }
    fn flush(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
}

#[test]
fn editor_hardware_cursor_is_hidden_by_modals_and_restored_after_close() {
    let (_dir, mut app, _term) = setup();
    let path = app.root.join("cursor.txt");
    std::fs::write(&path, "hello\n").unwrap();
    app.open_file(path).unwrap();
    app.focus = crate::types::Focus::Editor;
    app.menu_open = false;
    let mut term = Terminal::new(CursorBackend {
        inner: TestBackend::new(100, 30),
        visible: false,
    })
    .unwrap();
    term.draw(|f| super::draw(&mut app, f)).unwrap();
    assert!(term.backend().visible);
    app.open_command_palette();
    term.draw(|f| super::draw(&mut app, f)).unwrap();
    assert!(!term.backend().visible);
    app.run_command_action(CommandAction::Theme).unwrap();
    term.draw(|f| super::draw(&mut app, f)).unwrap();
    assert!(!term.backend().visible);
    app.handle_theme_browser_key(key(KeyCode::Esc)).unwrap();
    term.draw(|f| super::draw(&mut app, f)).unwrap();
    assert!(term.backend().visible);
    for action in [
        CommandAction::QuickOpen,
        CommandAction::Keybinds,
        CommandAction::Help,
    ] {
        app.run_command_action(action).unwrap();
        term.draw(|f| super::draw(&mut app, f)).unwrap();
        assert!(!term.backend().visible);
        app.file_picker_open = false;
        app.keybind_editor.open = false;
        app.help_open = false;
    }
}

pub(super) fn setup() -> (TempDir, App, TestTerminal) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().to_path_buf()).unwrap();
    let theme = app.themes[0].clone();
    app.themes = (0..50)
        .map(|i| {
            let mut t = theme.clone();
            t.name = format!("Test theme {i:02}");
            t
        })
        .collect();
    app.active_theme_index = 0;
    app.theme_index = 0;
    app.open_command_palette();
    let terminal = Terminal::new(TestBackend::new(100, 20)).unwrap();
    (dir, app, terminal)
}

pub(super) fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

pub(super) fn mouse(kind: MouseEventKind, x: u16, y: u16) -> MouseEvent {
    MouseEvent {
        kind,
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    }
}

fn draw(app: &mut App, terminal: &mut TestTerminal, theme: bool) {
    terminal
        .draw(|f| {
            if theme {
                render_theme_browser(app, f);
            } else {
                render_menu(app, f);
            }
        })
        .unwrap();
}

fn assert_selected(app: &App, terminal: &TestTerminal, theme: bool) {
    let (area, offset, index, label) = if theme {
        (
            app.theme_browser_rect.inner(Margin::new(1, 1)),
            app.theme_list_state.offset(),
            app.theme_index,
            app.themes[app.theme_index].name.clone(),
        )
    } else {
        (
            app.menu_results_rect,
            app.menu_list_state.offset(),
            app.menu_index,
            command_action_label(app.menu_results[app.menu_index]).to_string(),
        )
    };
    assert!(index >= offset);
    assert!(index - offset < usize::from(area.height));
    let y = area.y + (index - offset) as u16;
    let buffer = terminal.backend().buffer();
    let text: String = (area.x..area.right())
        .map(|x| buffer[(x, y)].symbol())
        .collect();
    assert!(text.starts_with(&label), "expected {label:?}, got {text:?}");
    assert_eq!(buffer[(area.x, y)].bg, app.active_theme().accent);
}

#[test]
fn palette_scrolls_both_directions_and_keeps_query_fixed() {
    let (_dir, mut app, mut term) = setup();
    let count = app.menu_results.len();
    for _ in 0..count + 3 {
        app.handle_menu_key(key(KeyCode::Down)).unwrap();
        draw(&mut app, &mut term, false);
        assert_selected(&app, &term, false);
        let area = app.menu_results_rect;
        assert_eq!(term.backend().buffer()[(area.x, area.y - 1)].symbol(), "Q");
    }
    assert_eq!(app.menu_index, count - 1);
    assert!(app.menu_list_state.offset() > 0);
    for _ in 0..count + 3 {
        app.handle_menu_key(key(KeyCode::Up)).unwrap();
        draw(&mut app, &mut term, false);
        assert_selected(&app, &term, false);
    }
    assert_eq!(app.menu_index, 0);
    assert_eq!(app.menu_list_state.offset(), 0);
}

#[test]
fn palette_filter_empty_results_backspace_and_reopen_reset_scroll() {
    let (_dir, mut app, mut term) = setup();
    app.menu_index = app.menu_results.len() - 1;
    draw(&mut app, &mut term, false);
    assert!(app.menu_list_state.offset() > 0);
    for c in "split".chars() {
        app.handle_menu_key(key(KeyCode::Char(c))).unwrap();
    }
    draw(&mut app, &mut term, false);
    assert_eq!(app.menu_index, 0);
    assert_eq!(app.menu_list_state.offset(), 0);
    assert_selected(&app, &term, false);
    app.handle_menu_key(key(KeyCode::Char('~'))).unwrap();
    draw(&mut app, &mut term, false);
    assert!(app.menu_results.is_empty());
    assert_eq!(app.menu_list_state.selected(), None);
    app.handle_menu_key(key(KeyCode::Down)).unwrap();
    app.handle_menu_key(key(KeyCode::Enter)).unwrap();
    assert!(app.menu_open);
    app.handle_menu_key(key(KeyCode::Backspace)).unwrap();
    draw(&mut app, &mut term, false);
    assert_selected(&app, &term, false);
    app.handle_menu_key(key(KeyCode::Esc)).unwrap();
    app.open_command_palette();
    draw(&mut app, &mut term, false);
    assert_eq!(app.menu_index, 0);
    assert_eq!(app.menu_list_state.offset(), 0);
}

#[test]
fn palette_scrolled_mouse_click_runs_visible_command() {
    let (_dir, mut app, mut term) = setup();
    // Harmless distinct actions: a click at the old unscrolled index would open Help.
    app.menu_results = vec![CommandAction::Help; 30];
    app.menu_results[25] = CommandAction::Theme;
    app.menu_index = 25;
    draw(&mut app, &mut term, false);
    let area = app.menu_results_rect;
    let y = area.y + (25 - app.menu_list_state.offset()) as u16;
    app.handle_menu_mouse(mouse(MouseEventKind::Down(MouseButton::Left), area.x, y))
        .unwrap();
    assert_eq!(app.menu_index, 25);
    assert!(app.theme_browser_open);
    assert!(!app.help_open);
    assert!(!app.menu_open);
}

#[test]
fn palette_query_and_borders_are_not_clickable_results() {
    let (_dir, mut app, mut term) = setup();
    draw(&mut app, &mut term, false);
    let outer = app.menu_rect;
    let inner = app.menu_results_rect;
    for (x, y) in [
        (inner.x, inner.y - 1),
        (outer.x, inner.y),
        (inner.x, outer.y),
        (inner.x, outer.bottom() - 1),
        (outer.right() - 1, inner.y),
    ] {
        app.handle_menu_mouse(mouse(MouseEventKind::Down(MouseButton::Left), x, y))
            .unwrap();
        assert!(app.menu_open);
        assert!(!app.theme_browser_open);
    }
}

#[test]
fn theme_keyboard_scrolls_both_directions_and_escape_reverts_preview() {
    let (_dir, mut app, mut term) = setup();
    app.run_command_action(CommandAction::Theme).unwrap();
    for i in 1..55 {
        app.handle_theme_browser_key(key(KeyCode::Down)).unwrap();
        draw(&mut app, &mut term, true);
        assert_eq!(app.theme_index, i.min(49));
        assert_eq!(app.active_theme_index, app.theme_index);
        assert_selected(&app, &term, true);
    }
    for _ in 0..55 {
        app.handle_theme_browser_key(key(KeyCode::Up)).unwrap();
        draw(&mut app, &mut term, true);
        assert_selected(&app, &term, true);
    }
    assert_eq!(app.theme_list_state.offset(), 0);
    app.handle_theme_browser_key(key(KeyCode::Char('j')))
        .unwrap();
    assert_eq!(app.active_theme_index, 1);
    app.handle_theme_browser_key(key(KeyCode::Esc)).unwrap();
    assert_eq!(app.active_theme_index, 0);
    assert!(!app.theme_browser_open);
}

#[test]
fn theme_wheel_scrolls_and_reopen_reveals_current_theme() {
    let (_dir, mut app, mut term) = setup();
    app.active_theme_index = 40;
    app.run_command_action(CommandAction::Theme).unwrap();
    draw(&mut app, &mut term, true);
    assert_selected(&app, &term, true);
    let area = app.theme_browser_rect;
    for _ in 0..15 {
        app.handle_theme_browser_mouse(mouse(MouseEventKind::ScrollDown, area.x + 1, area.y + 1))
            .unwrap();
        draw(&mut app, &mut term, true);
        assert_selected(&app, &term, true);
    }
    for _ in 0..30 {
        app.handle_theme_browser_mouse(mouse(MouseEventKind::ScrollUp, area.x + 1, area.y + 1))
            .unwrap();
        draw(&mut app, &mut term, true);
        assert_selected(&app, &term, true);
    }
    app.handle_theme_browser_key(key(KeyCode::Esc)).unwrap();
    assert_eq!(app.active_theme_index, 40);
    app.run_command_action(CommandAction::Theme).unwrap();
    draw(&mut app, &mut term, true);
    assert_selected(&app, &term, true);
}

#[test]
fn theme_borders_do_not_confirm_and_outside_click_reverts() {
    let (_dir, mut app, mut term) = setup();
    app.run_command_action(CommandAction::Theme).unwrap();
    app.handle_theme_browser_key(key(KeyCode::Down)).unwrap();
    draw(&mut app, &mut term, true);
    let r = app.theme_browser_rect;
    for (x, y) in [
        (r.x, r.y + 1),
        (r.x + 1, r.y),
        (r.right() - 1, r.y + 1),
        (r.x + 1, r.bottom() - 1),
    ] {
        app.handle_theme_browser_mouse(mouse(MouseEventKind::Down(MouseButton::Left), x, y))
            .unwrap();
        assert!(app.theme_browser_open);
        assert_eq!(app.active_theme_index, 1);
    }
    app.handle_theme_browser_mouse(mouse(MouseEventKind::Down(MouseButton::Left), 0, 0))
        .unwrap();
    assert!(!app.theme_browser_open);
    assert_eq!(app.active_theme_index, 0);
}

#[test]
fn overlays_keep_selection_visible_across_resize() {
    let (_dir, mut app, mut term) = setup();
    app.menu_index = app.menu_results.len() - 1;
    app.theme_index = 49;
    for (w, h) in [(100, 40), (60, 10), (80, 30), (40, 8), (120, 60)] {
        term.resize(Rect::new(0, 0, w, h)).unwrap();
        draw(&mut app, &mut term, false);
        assert_selected(&app, &term, false);
        draw(&mut app, &mut term, true);
        assert_selected(&app, &term, true);
    }
}

#[test]
fn overlays_handle_tiny_viewports_without_panicking() {
    let (_dir, mut app, mut term) = setup();
    app.menu_index = app.menu_results.len() - 1;
    app.theme_index = 49;
    for w in 0..8 {
        for h in 0..8 {
            term.resize(Rect::new(0, 0, w, h)).unwrap();
            draw(&mut app, &mut term, false);
            draw(&mut app, &mut term, true);
        }
    }
}

#[test]
fn palette_and_theme_scrollbar_click_drag_release_and_wheel() {
    for theme in [false, true] {
        let (_dir, mut app, mut term) = setup();
        if theme {
            app.run_command_action(CommandAction::Theme).unwrap();
        }
        draw(&mut app, &mut term, theme);
        let bar = if theme {
            app.theme_list_state.bar
        } else {
            app.menu_list_state.bar
        };
        assert!(bar.height > 1);
        let send = |app: &mut App, event| {
            if theme {
                app.handle_theme_browser_mouse(event).unwrap();
            } else {
                app.handle_menu_mouse(event).unwrap();
            }
        };
        send(
            &mut app,
            mouse(
                MouseEventKind::Down(MouseButton::Left),
                bar.x,
                bar.bottom() - 1,
            ),
        );
        draw(&mut app, &mut term, theme);
        assert_selected(&app, &term, theme);
        assert!(
            if theme {
                app.theme_list_state.offset()
            } else {
                app.menu_list_state.offset()
            } > 0
        );
        assert!(if theme {
            app.theme_browser_open
        } else {
            app.menu_open
        });
        // Drag outside the popup: clamp, don't activate or dismiss.
        send(
            &mut app,
            mouse(MouseEventKind::Drag(MouseButton::Left), 0, 0),
        );
        draw(&mut app, &mut term, theme);
        assert_eq!(
            if theme {
                app.theme_index
            } else {
                app.menu_index
            },
            0
        );
        assert_selected(&app, &term, theme);
        send(&mut app, mouse(MouseEventKind::Up(MouseButton::Left), 0, 0));
        send(
            &mut app,
            mouse(
                MouseEventKind::Drag(MouseButton::Left),
                bar.x,
                bar.bottom() - 1,
            ),
        );
        assert_eq!(
            if theme {
                app.theme_index
            } else {
                app.menu_index
            },
            0
        );
        send(&mut app, mouse(MouseEventKind::ScrollDown, bar.x, bar.y));
        assert_eq!(
            if theme {
                app.theme_index
            } else {
                app.menu_index
            },
            1
        );
        send(&mut app, mouse(MouseEventKind::ScrollUp, bar.x, bar.y));
        assert_eq!(
            if theme {
                app.theme_index
            } else {
                app.menu_index
            },
            0
        );
        if theme {
            assert_eq!(app.active_theme_index, 0);
        }
    }
}

#[test]
fn palette_scrollbar_hides_when_results_fit() {
    let (_dir, mut app, mut term) = setup();
    draw(&mut app, &mut term, false);
    assert!(app.menu_list_state.bar.height > 0);
    app.menu_query = "theme".into();
    app.refresh_menu_results();
    draw(&mut app, &mut term, false);
    assert_eq!(app.menu_list_state.bar.height, 0);
    assert_selected(&app, &term, false);
}

#[test]
fn theme_scrolled_click_and_enter_persist_in_isolated_process() {
    const CHILD: &str = "LAZYIDE_OVERLAY_TEST_CHILD";
    if std::env::var_os(CHILD).is_none() {
        // Avoid writing the developer's actual theme preferences.
        let config = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "ui::overlays_tests::theme_scrolled_click_and_enter_persist_in_isolated_process",
            ])
            .env(CHILD, "1")
            .env("XDG_CONFIG_HOME", config.path())
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let (_dir, mut app, mut term) = setup();
    app.run_command_action(CommandAction::Theme).unwrap();
    app.theme_index = 40;
    app.active_theme_index = 40;
    draw(&mut app, &mut term, true);
    let inner = app.theme_browser_rect.inner(Margin::new(1, 1));
    let expected = app.theme_list_state.offset();
    assert!(expected > 0);
    app.handle_theme_browser_mouse(mouse(
        MouseEventKind::Down(MouseButton::Left),
        inner.x,
        inner.y,
    ))
    .unwrap();
    assert_eq!(app.theme_index, expected);
    assert_eq!(app.active_theme_index, expected);
    assert!(!app.theme_browser_open);
    assert_eq!(
        crate::persistence::load_persisted_state()
            .unwrap()
            .theme_name,
        app.themes[expected].name
    );
    app.run_command_action(CommandAction::Theme).unwrap();
    app.handle_theme_browser_key(key(KeyCode::Down)).unwrap();
    app.handle_theme_browser_key(key(KeyCode::Enter)).unwrap();
    assert_eq!(
        crate::persistence::load_persisted_state()
            .unwrap()
            .theme_name,
        app.active_theme().name
    );
}
