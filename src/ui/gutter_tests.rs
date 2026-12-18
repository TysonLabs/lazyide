//! Resizable line-number gutter (issue #82).
//!
//! Positions come from the drawn screen text. No test here sends the button
//! release of a gutter drag: that handler writes `state.json`. The release is
//! tested through `App::end_gutter_resize`, its pure part.

use std::fs;
use std::path::Path;

use ratatui::crossterm::event::{KeyEvent, MouseButton, MouseEventKind};

use super::layout_tests::{H, TREE_W, W, cells_at, click, col_of, cursor, mouse, project, screen};
use crate::app::{App, SplitDirection};
use crate::persistence::PersistedState;
use crate::types::Focus;

/// First screen column of the gutter when the tree is open.
const GUTTER_X: u16 = TREE_W + 1;
const DOWN: MouseEventKind = MouseEventKind::Down(MouseButton::Left);
const DRAG: MouseEventKind = MouseEventKind::Drag(MouseButton::Left);

/// The demo project with `a.rs` (201 buffer lines) open.
fn open_a(parent: &Path) -> App {
    let mut app = project(parent, "demo");
    app.open_file(app.root.join("a.rs")).expect("open");
    app
}

/// The text of `row` from the gutter's first column.
fn from_gutter(row: &str) -> String {
    row.chars().skip(GUTTER_X as usize).collect()
}

fn cell(rows: &[String], x: u16, y: u16) -> char {
    rows[y as usize].chars().nth(x as usize).expect("cell")
}

#[test]
fn dragging_the_gutter_line_resizes_between_the_limits() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = open_a(tmp.path());
    let rows = screen(&mut app);
    assert!(from_gutter(&rows[1]).starts_with("    1▾   │ fn main() {"));
    let line = col_of(&rows[1], "│ fn main", GUTTER_X);
    assert_eq!(line, GUTTER_X + 9);
    let selected = app.selected;

    mouse(&mut app, DOWN, line, 5);
    assert_eq!(app.gutter_resizing, Some(App::DEFAULT_GUTTER_WIDTH));
    assert_eq!(app.focus, Focus::Editor);

    // Wider: the line follows the pointer, the handle is on its row.
    mouse(&mut app, DRAG, line + 4, 5);
    let rows = screen(&mut app);
    assert_eq!(app.gutter_layout(), (15, 9, true));
    assert!(from_gutter(&rows[1]).starts_with("        1▾   │ fn main() {"));
    assert_eq!(cell(&rows, line + 4, 5), '↔');
    assert_eq!(cell(&rows, line + 4, 6), '│');

    // The drag stays captured over the tree and the tab row. The minimum
    // keeps all three digits of this file and one padding cell.
    mouse(&mut app, DRAG, 2, 0);
    assert_eq!(app.gutter_layout(), (6, 4, false));
    assert_eq!(app.selected, selected, "tree untouched");
    app.active_tab_mut().expect("tab").editor_scroll_row = 171;
    let rows = screen(&mut app);
    assert!(from_gutter(&rows[1]).starts_with(" 172│ "), "{}", rows[1]);
    assert!(
        from_gutter(&rows[29]).starts_with(" 200│ }"),
        "{}",
        rows[29]
    );
    assert!(!from_gutter(&rows.join("\n")).contains('▾'));

    // Far right: the maximum.
    mouse(&mut app, DRAG, W - 3, 20);
    assert_eq!(app.gutter_layout(), (App::MAX_GUTTER_WIDTH, 14, true));
    assert!(app.gutter_resizing.is_some(), "still dragging");

    // The release ends the drag and reports a width to save.
    assert!(app.end_gutter_resize());
    assert_eq!(app.gutter_resizing, None);
    assert_eq!(app.editor_gutter_width, App::MAX_GUTTER_WIDTH);
}

#[test]
fn gutter_minimum_shows_every_digit_of_the_largest_line_number() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = project(tmp.path(), "demo");
    for lines in [9usize, 10, 99, 100, 1000, 12_345, 100_000] {
        let file = app.root.join(format!("n{lines}.txt"));
        fs::write(&file, "x\n".repeat(lines - 1)).expect("write");
        app.open_file(file).expect("open");
        assert_eq!(app.active_tab().expect("tab").editor.lines().len(), lines);
        let digits = lines.to_string().len() as u16;

        app.editor_gutter_width = App::MIN_GUTTER_WIDTH;
        assert_eq!(app.gutter_layout(), (digits + 3, digits + 1, false));
        app.active_tab_mut().expect("tab").editor_scroll_row = lines.saturating_sub(30);
        let rows = screen(&mut app);
        let last = format!(" {lines}│ ");
        assert!(
            rows.iter().any(|r| from_gutter(r).starts_with(&last)),
            "{lines} lines"
        );

        // The default width shows the markers when they fit next to the digits.
        app.editor_gutter_width = App::DEFAULT_GUTTER_WIDTH;
        let (width, number, markers) = app.gutter_layout();
        assert_eq!(width, 11.max(digits + 3));
        assert_eq!(markers, digits <= 5);
        assert!(number >= digits);
    }

    // A file that grows from 99 to 100 lines at the minimum width.
    let file = app.root.join("n99.txt");
    app.open_file(file).expect("open");
    app.editor_gutter_width = App::MIN_GUTTER_WIDTH;
    app.focus = Focus::Editor;
    assert_eq!(app.gutter_width(), 5);
    let enter = KeyEvent::from(ratatui::crossterm::event::KeyCode::Enter);
    app.handle_key(enter).expect("key");
    assert_eq!(app.active_tab().expect("tab").editor.lines().len(), 100);
    assert_eq!(app.gutter_width(), 6);
    app.active_tab_mut().expect("tab").editor_scroll_row = 70;
    let rows = screen(&mut app);
    assert!(
        rows.iter().any(|r| from_gutter(r).starts_with(" 100│ ")),
        "{}",
        rows[30]
    );
}

#[test]
fn clicks_and_folds_work_at_every_gutter_width() {
    for slim in [false, true] {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut app = open_a(tmp.path());
        app.slim_mode = slim;
        for width in App::MIN_GUTTER_WIDTH..=App::MAX_GUTTER_WIDTH {
            app.editor_gutter_width = width;
            let rows = screen(&mut app);
            let (gutter, number, markers) = app.gutter_layout();
            assert_eq!(gutter, width.max(6), "three digits need 6 cells");
            let ctx = format!("width {width}, slim {slim}");

            // Code: the first cell right of the gutter is column 0.
            let x = col_of(&rows[7], "let x7", GUTTER_X);
            assert_eq!(x, GUTTER_X + gutter + 4, "{ctx}");
            click(&mut app, x, 7);
            assert_eq!(cursor(&app), (6, 4), "{ctx}");
            click(&mut app, GUTTER_X + gutter, 7);
            assert_eq!(cursor(&app), (6, 0), "{ctx}");
            // A drag in the code next to the gutter selects text.
            mouse(&mut app, DOWN, GUTTER_X + gutter, 7);
            mouse(&mut app, DRAG, GUTTER_X + gutter + 3, 7);
            mouse(&mut app, MouseEventKind::Up(MouseButton::Left), 0, 0);
            let sel = app.active_tab().expect("tab").editor.selection_range();
            assert_eq!(sel, Some(((6, 0), (6, 3))), "{ctx}");

            // A press on the gutter line without movement changes nothing.
            click(&mut app, x, 7);
            mouse(&mut app, DOWN, GUTTER_X + gutter - 2, 5);
            assert_eq!(app.gutter_resizing, Some(width), "{ctx}");
            assert!(!app.end_gutter_resize(), "nothing to save: {ctx}");
            assert_eq!(app.editor_gutter_width, width);
            assert_eq!(cursor(&app), (6, 4), "{ctx}");
            let tab = app.active_tab().expect("tab");
            assert_eq!(tab.editor.selection_range(), None, "{ctx}");
            assert!(tab.folded_starts.is_empty(), "{ctx}");

            // Line number: its last digit cell selects the line.
            click(&mut app, GUTTER_X + number - 1, 5);
            let sel = app.active_tab().expect("tab").editor.selection_range();
            assert_eq!(sel.map(|(a, b)| (a.0, b.0)), Some((4, 5)), "{ctx}");

            // Fold: by marker click where the marker is shown, by key always.
            if markers {
                let x = col_of(&rows[1], "▾", GUTTER_X);
                assert_eq!(x, GUTTER_X + number, "{ctx}");
                click(&mut app, x, 1);
                assert!(app.active_tab().expect("tab").folded_starts.contains(&0));
                click(&mut app, x, 1);
                assert!(app.active_tab().expect("tab").folded_starts.is_empty());
            } else {
                assert!(!from_gutter(&rows[1]).contains('▾'), "{ctx}");
            }
            click(&mut app, GUTTER_X + gutter, 1);
            let fold = KeyEvent::new(
                ratatui::crossterm::event::KeyCode::Char('j'),
                ratatui::crossterm::event::KeyModifiers::CONTROL,
            );
            app.handle_key(fold).expect("key");
            assert!(
                app.active_tab().expect("tab").folded_starts.contains(&0),
                "{ctx}"
            );
            let folded = screen(&mut app);
            assert!(!from_gutter(&folded[2]).contains("let x2"), "{ctx}");
            app.handle_key(fold).expect("key");
            assert!(app.active_tab().expect("tab").folded_starts.is_empty());
        }
    }
}

#[test]
fn clicking_the_gutter_padding_does_not_toggle_a_fold() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = open_a(tmp.path());
    let rows = screen(&mut app);
    let (gutter, _, markers) = app.gutter_layout();
    assert!(markers);
    assert_eq!(cell(&rows, GUTTER_X + gutter - 2, 1), '│');
    assert_eq!(cell(&rows, GUTTER_X + gutter - 1, 1), ' ');

    click(&mut app, GUTTER_X + gutter - 1, 1);

    assert!(app.active_tab().expect("tab").folded_starts.is_empty());
}

#[test]
fn both_panes_of_a_split_use_the_same_gutter_width() {
    for dir in [SplitDirection::Vertical, SplitDirection::Horizontal] {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut app = open_a(tmp.path());
        app.split_pane(dir);
        app.focus_other_pane();
        app.open_file(app.root.join("b.rs")).expect("open");
        app.editor_gutter_width = 15;
        let rows = screen(&mut app).join("\n");
        assert!(rows.contains("        4    │ │   let x4 = 4;"), "{dir:?}");
        assert!(rows.contains("        1    │ fn b() {}"), "{dir:?}");

        // Drag the line of the pane that is not focused: focus moves there
        // and both panes follow.
        let rows = screen(&mut app);
        let y = rows
            .iter()
            .position(|r| r.contains("let x4 = 4;"))
            .expect("row") as u16;
        let line = col_of(&rows[y as usize], "│ │   let x4", GUTTER_X);
        mouse(&mut app, DOWN, line, y);
        assert!(app.active_tab().expect("tab").path.ends_with("a.rs"));
        assert_eq!(app.gutter_resizing, Some(15), "{dir:?}");
        mouse(&mut app, DRAG, line - 8, y);
        assert_eq!(app.editor_gutter_width, 7);
        let rows = screen(&mut app);
        assert_eq!(cell(&rows, line - 8, y), '↔', "{dir:?}");
        let rows = rows.join("\n");
        assert!(rows.contains("    5│ │   let x5 = 5;"), "{dir:?}");
        assert!(rows.contains("    1│ fn b() {}"), "{dir:?}");
        assert_eq!(rows.matches('↔').count(), 1, "one handle: {dir:?}");
        assert!(app.end_gutter_resize());
    }
}

#[test]
fn gutter_leaves_room_for_code_in_a_narrow_pane() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = open_a(tmp.path());
    app.files_view_open = false;
    app.editor_gutter_width = App::MAX_GUTTER_WIDTH;
    // 40 columns: 39 for gutter and code, the gutter gets at most half.
    cells_at(&mut app, 40, H);
    assert_eq!(app.gutter_width(), 19);
    // Too narrow for half: the digits still win.
    cells_at(&mut app, 9, H);
    assert_eq!(app.gutter_layout(), (6, 4, false));
    // Every size draws, with and without word wrap.
    for wrap in [false, true] {
        app.word_wrap = wrap;
        for width in [
            0,
            App::MIN_GUTTER_WIDTH,
            11,
            App::MAX_GUTTER_WIDTH,
            u16::MAX,
        ] {
            app.editor_gutter_width = width;
            for w in 1..=45 {
                cells_at(&mut app, w, 6);
            }
        }
    }
}

#[test]
fn word_wrap_and_horizontal_scroll_use_the_gutter_width() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = project(tmp.path(), "demo");
    let file = app.root.join("long.txt");
    fs::write(&file, format!("{}\nend\n", "a".repeat(300))).expect("write");
    app.open_file(file).expect("open");
    let inner_w = {
        screen(&mut app);
        app.editor_inner_rect().width
    };
    for width in [App::MIN_GUTTER_WIDTH, 11, App::MAX_GUTTER_WIDTH] {
        app.editor_gutter_width = width;
        let code_w = (inner_w - app.gutter_width()) as usize;

        // Wrapped rows are as wide as the code area.
        app.word_wrap = true;
        screen(&mut app);
        let rows = screen(&mut app);
        assert_eq!(app.wrap_width_cache, code_w, "width {width}");
        assert_eq!(
            from_gutter(&rows[1]).matches('a').count(),
            code_w,
            "width {width}"
        );
        assert_eq!(
            from_gutter(&rows[2]).matches('a').count(),
            code_w,
            "width {width}"
        );
        // A click on the second wrapped row lands in the second segment.
        let x = GUTTER_X + app.gutter_width() + 2;
        click(&mut app, x, 2);
        assert_eq!(cursor(&app), (0, code_w + 2), "width {width}");

        // No wrap: the cursor at the line end stays inside the code area.
        app.word_wrap = false;
        app.rebuild_visible_rows();
        let end = KeyEvent::from(ratatui::crossterm::event::KeyCode::End);
        app.focus = Focus::Editor;
        app.handle_key(end).expect("key");
        screen(&mut app);
        let scroll = app.active_tab().expect("tab").editor_scroll_col;
        assert!(
            scroll > 0 && 300 - scroll < code_w,
            "width {width}: {scroll}"
        );
        let home = KeyEvent::from(ratatui::crossterm::event::KeyCode::Home);
        app.handle_key(home).expect("key");
    }
}

#[test]
fn resize_handle_shows_under_the_pointer_only() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = open_a(tmp.path());
    let rows = screen(&mut app);
    assert!(!rows.join("\n").contains('↔'));
    let line = col_of(&rows[1], "│ fn main", GUTTER_X);
    click(&mut app, line + 6, 3);
    let at = cursor(&app);

    mouse(&mut app, MouseEventKind::Moved, line, 5);
    let rows = screen(&mut app);
    assert_eq!(cell(&rows, line, 5), '↔');
    assert_eq!(cell(&rows, line, 4), '│');
    assert_eq!(rows.join("\n").matches('↔').count(), 1);
    assert_eq!(app.gutter_resizing, None);
    assert_eq!(app.editor_gutter_width, App::DEFAULT_GUTTER_WIDTH);
    assert_eq!(cursor(&app), at);

    for (x, y) in [(line + 1, 5), (line - 1, 5), (line, 0), (3, 5)] {
        mouse(&mut app, MouseEventKind::Moved, x, y);
        let rows = screen(&mut app);
        assert!(!rows.join("\n").contains('↔'), "pointer at {x},{y}");
    }
}

#[test]
fn gutter_width_is_one_saved_setting() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = open_a(tmp.path());
    app.editor_gutter_width = 7;
    let json = serde_json::to_string(&app.persisted_state()).expect("json");
    assert!(json.contains("\"editor_gutter_width\":7"), "{json}");
    let mut next = project(tmp.path(), "demo2");
    next.apply_persisted_state(serde_json::from_str(&json).expect("state"));
    assert_eq!(next.editor_gutter_width, 7);

    // A state file from before this setting keeps the default width.
    let old: PersistedState = serde_json::from_str(r#"{"theme_name":"x"}"#).expect("state");
    assert_eq!(old.editor_gutter_width, None);
    let mut next = project(tmp.path(), "demo3");
    next.apply_persisted_state(old);
    assert_eq!(next.editor_gutter_width, App::DEFAULT_GUTTER_WIDTH);

    // A saved width outside the limits is clamped when the gutter is laid out.
    for (saved, shown) in [(0, 6), (999, App::MAX_GUTTER_WIDTH)] {
        let state = format!(r#"{{"theme_name":"x","editor_gutter_width":{saved}}}"#);
        app.apply_persisted_state(serde_json::from_str(&state).expect("state"));
        screen(&mut app);
        assert_eq!(app.gutter_width(), shown);
    }
    assert_eq!(W, 110);
}
