//! Compact layout, files header, status bar format and slim mode (issue #79).
//!
//! Click positions come from the drawn screen text, not from the rects the
//! draw code stored, so a rect that disagrees with the screen fails a test.
//! No test here calls a handler that writes `state.json`: slim mode is set on
//! the field, and the divider drag stops before the button release.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Rect;
use ratatui::{Terminal, backend::TestBackend};

use crate::app::{App, SplitDirection};
use crate::keybinds::{KeyAction, KeyBindings, KeyScope};
use crate::lsp_client::LspDiagnostic;
use crate::persistence::PersistedState;
use crate::types::Focus;
use crate::ui::status_bar::status_bar_rows;

pub(super) const W: u16 = 110;
pub(super) const H: u16 = 32;
pub(super) const TREE_W: u16 = 30;

/// 200 lines: `fn main() {`, 198 `let` lines, `}`.
fn long_rust() -> String {
    let mut s = String::from("fn main() {\n");
    for n in 2..200 {
        s.push_str(&format!("    let x{n} = {n};\n"));
    }
    s.push_str("}\n");
    s
}

/// A project folder `name` with `a.rs` (200 lines), `b.rs` and `sub/c.rs`.
/// Settings the developer's own `state.json` and `keybinds.json` may have
/// changed are reset.
pub(super) fn project(parent: &Path, name: &str) -> App {
    let root = parent.join(name);
    fs::create_dir_all(root.join("sub")).expect("mkdir");
    fs::write(root.join("a.rs"), long_rust()).expect("write");
    let mut b = String::from("fn b() {}\nfn b2() {}\nfn b3() {}\n");
    (4..=80).for_each(|n| b.push_str(&format!("// b{n}\n")));
    fs::write(root.join("b.rs"), b).expect("write");
    fs::write(root.join("sub/c.rs"), "fn c() {}\n").expect("write");
    let mut app = App::new(root).expect("app");
    app.keybinds = KeyBindings::defaults();
    app.slim_mode = false;
    app.minimap_enabled = true;
    app.word_wrap = false;
    app.files_view_open = true;
    app.files_pane_width = TREE_W;
    app.editor_gutter_width = App::DEFAULT_GUTTER_WIDTH;
    app
}

pub(super) fn cells_at(app: &mut App, w: u16, h: u16) -> Vec<Vec<String>> {
    let mut term = Terminal::new(TestBackend::new(w, h)).expect("terminal");
    term.draw(|f| crate::ui::draw(app, f)).expect("draw");
    let buf = term.backend().buffer();
    (0..h)
        .map(|y| (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect())
        .collect()
}

pub(super) fn screen(app: &mut App) -> Vec<String> {
    cells_at(app, W, H).iter().map(|r| r.concat()).collect()
}

/// Screen column of `needle` in `row`, searching from column `from`.
pub(super) fn col_of(row: &str, needle: &str, from: u16) -> u16 {
    let chars: Vec<char> = row.chars().collect();
    let tail: String = chars[from as usize..].iter().collect();
    let byte = tail
        .find(needle)
        .unwrap_or_else(|| panic!("{needle:?} not in {tail:?}"));
    from + tail[..byte].chars().count() as u16
}

/// Row index of the first row that contains `needle` at or after column `from`.
fn row_of(rows: &[String], needle: &str, from: u16) -> u16 {
    rows.iter()
        .position(|r| {
            r.chars()
                .skip(from as usize)
                .collect::<String>()
                .contains(needle)
        })
        .unwrap_or_else(|| panic!("{needle:?} not on screen")) as u16
}

pub(super) fn mouse(app: &mut App, kind: MouseEventKind, column: u16, row: u16) {
    app.handle_mouse(MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
    .expect("mouse");
}

pub(super) fn click(app: &mut App, column: u16, row: u16) {
    mouse(app, MouseEventKind::Down(MouseButton::Left), column, row);
    mouse(app, MouseEventKind::Up(MouseButton::Left), column, row);
}

pub(super) fn cursor(app: &App) -> (usize, usize) {
    app.active_tab().expect("tab").editor.cursor()
}

#[test]
fn default_layout_has_no_banner_no_outline_and_a_one_row_status_bar() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = project(tmp.path(), "demo");
    let file = app.root.join("a.rs");
    app.open_file(file).expect("open");
    let rows = screen(&mut app);

    // Row 0: files header and tab row. No banner.
    assert!(rows[0].contains(" demo "), "{}", rows[0]);
    assert!(rows[0].contains("[+][-]"), "{}", rows[0]);
    assert!(rows[0].contains(" a.rs "), "{}", rows[0]);
    assert!(!rows.iter().any(|r| r.contains("root:")), "banner is gone");
    // 30 lines of code on 32 rows: rows 1..=30.
    assert_eq!(app.editor_inner_rect(), Rect::new(TREE_W + 1, 1, 66, 30));
    assert!(rows[1].contains("    1▾   │ fn main() {"), "{}", rows[1]);
    assert!(
        rows[30].contains("   30    │ │   let x30 = 30;"),
        "{}",
        rows[30]
    );
    // The code starts right after the divider: no padding column.
    assert_eq!(col_of(&rows[1], "    1", TREE_W), TREE_W + 1);
    // Row 31: the status bar, one row, no border.
    assert!(rows[31].starts_with(" EDIT "), "{}", rows[31]);
    assert!(
        rows[31].contains("Ln 1, Col 1  Rust  UTF-8"),
        "{}",
        rows[31]
    );
    // No box around the code or the status bar: the only corners are the
    // tree's top two.
    let corners: String = rows
        .iter()
        .flat_map(|r| r.chars())
        .filter(|c| "╭╮╰╯".contains(*c))
        .collect();
    assert_eq!(corners, "╭╮");
    assert_eq!(col_of(&rows[0], "╮", 0), TREE_W);
    for (y, row) in rows.iter().enumerate().take(31).skip(1) {
        assert_eq!(row.chars().nth(TREE_W as usize), Some('│'), "row {y}");
    }
}

#[test]
fn default_layout_split_panes_use_every_row() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = project(tmp.path(), "demo");
    app.files_view_open = false;
    app.open_file(app.root.join("a.rs")).expect("open");
    app.split_pane(SplitDirection::Vertical);
    app.focus_other_pane();
    app.open_file(app.root.join("b.rs")).expect("open");
    let rows = screen(&mut app);
    let other = app.other_pane.as_ref().expect("other").editor_rect;
    assert_eq!((other.y, other.height), (1, 30));
    assert_eq!((app.editor_rect.y, app.editor_rect.height), (1, 30));
    assert!(
        rows[30].contains("   30    │ │   let x30 = 30;"),
        "{}",
        rows[30]
    );
    // The drag handle is a drawn column between the panes, on every row.
    let d = app.split_divider_rect;
    assert_eq!((d.y, d.width, d.height), (0, 1, 31));
    assert_eq!(d.x, app.editor_rect.x);
    for (y, row) in rows.iter().enumerate().take(31) {
        assert_eq!(row.chars().nth(d.x as usize), Some('│'), "row {y}");
    }
    assert!(rows[1].contains("│    1    │ fn b() {}"), "{}", rows[1]);
    assert!(rows[31].contains("Rust"), "{}", rows[31]);
    // With the tree closed nothing frames the code: the first pane's first
    // column is a blank margin and no box corner is drawn anywhere.
    for (y, row) in rows.iter().enumerate().take(31) {
        assert_eq!(row.chars().next(), Some(' '), "row {y}");
    }
    assert!(!rows.iter().any(|r| r.contains(['╭', '╮', '╰', '╯'])));

    // Horizontal: tab row + code per pane, one handle row between them.
    app.close_pane();
    app.split_pane(SplitDirection::Horizontal);
    let rows = screen(&mut app);
    let (upper, lower) = if app.focused_pane_first {
        (
            app.editor_rect,
            app.other_pane.as_ref().expect("other").editor_rect,
        )
    } else {
        (
            app.other_pane.as_ref().expect("other").editor_rect,
            app.editor_rect,
        )
    };
    let d = app.split_divider_rect;
    assert_eq!(upper.y, 1);
    assert_eq!(d, Rect::new(0, upper.bottom(), W, 1));
    assert_eq!(lower.y, d.y + 2, "handle row, then the lower tab row");
    assert_eq!(lower.bottom(), 31);
    assert_eq!(upper.height + lower.height, 31 - 3);
    assert!(
        rows[d.y as usize].chars().all(|c| c == '─'),
        "{}",
        rows[d.y as usize]
    );
    // The row above the handle is code, the row below is the tab row.
    assert!(
        rows[d.y as usize - 1].contains("│ "),
        "{}",
        rows[d.y as usize - 1]
    );
}

#[test]
fn files_header_shows_project_name_and_never_covers_the_buttons() {
    let tmp = tempfile::tempdir().expect("tempdir");
    for name in [
        "a-very-long-project-folder-name-that-does-not-fit",
        "日本語のとても長いプロジェクトフォルダ名前",
        "demo",
    ] {
        let mut app = project(tmp.path(), name);
        for tree_w in App::MIN_FILES_PANE_WIDTH..=60 {
            app.files_pane_width = tree_w;
            let cells = cells_at(&mut app, W, H);
            assert_eq!(app.files_pane_width, tree_w);
            let header: String = cells[0][..tree_w as usize].concat();
            // Buttons: six cells, one cell from the pane's right edge.
            let btn_x = (tree_w - 7) as usize;
            assert_eq!(cells[0][btn_x..btn_x + 6].concat(), "[+][-]", "{header}");
            assert_eq!(app.tree_expand_btn_rect, Rect::new(tree_w - 7, 0, 3, 1));
            assert_eq!(app.tree_collapse_btn_rect, Rect::new(tree_w - 4, 0, 3, 1));
            // Name: between the left corner and the buttons.
            // (A wide character's second cell reads as a space: drop spaces.)
            let before = cells[0][1..btn_x].concat().replace([' ', '─'], "");
            let budget = (tree_w - 10) as usize;
            if unicode_width::UnicodeWidthStr::width(name) <= budget {
                assert_eq!(before, name, "{header}");
            } else {
                let kept = before.strip_suffix('…').expect("cut name ends with …");
                assert!(!kept.is_empty() && name.starts_with(kept), "{header}");
                // Cut no shorter than needed: one more character does not fit.
                let next = name[kept.len()..].chars().next().expect("char");
                let w = unicode_width::UnicodeWidthStr::width(kept)
                    + unicode_width::UnicodeWidthChar::width(next).unwrap_or(0);
                assert!(w + 1 > budget, "{header}");
            }
            assert_eq!(cells[0][0], "╭");
        }
    }
}

#[test]
fn files_header_survives_a_tiny_terminal() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = project(tmp.path(), "a-very-long-project-folder-name");
    for (w, h) in [(1, 1), (5, 2), (8, 1), (9, 3), (12, 4), (30, 1), (40, 2)] {
        let cells = cells_at(&mut app, w, h);
        // Buttons are drawn whole or not at all, and their rects match.
        let row0 = cells[0].concat();
        if app.tree_expand_btn_rect.width > 0 {
            let x = app.tree_expand_btn_rect.x as usize;
            assert_eq!(cells[0][x..x + 6].concat(), "[+][-]", "{w}x{h}: {row0}");
        } else {
            assert!(!row0.contains("[+]"), "{w}x{h}: {row0}");
        }
    }
}

#[test]
fn status_bar_names_the_file_format() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = project(tmp.path(), "demo");
    for (file, format) in [
        ("x.rs", "Rust"),
        ("x.md", "Markdown"),
        ("x.json", "JSON"),
        ("x.toml", "TOML"),
        ("x.yaml", "YAML"),
        ("x.yml", "YAML"),
        ("x.js", "JavaScript"),
        ("x.ts", "TypeScript"),
        ("x.TSX", "TypeScript"),
        ("x.py", "Python"),
        ("x.html", "HTML"),
        ("x.xml", "XML"),
        ("x.css", "CSS"),
        ("x.sh", "Shell"),
        ("x.go", "Go"),
        ("x.c", "C"),
        ("x.h", "C"),
        ("x.cpp", "C++"),
        ("x.hpp", "C++"),
        ("x.java", "Java"),
        ("x.cs", "C#"),
        ("x.kt", "Kotlin"),
        ("x.swift", "Swift"),
        ("x.scala", "Scala"),
        ("x.zig", "Zig"),
        ("x.dart", "Dart"),
        ("x.rb", "Ruby"),
        ("x.lua", "Lua"),
        ("x.sql", "SQL"),
        ("x.txt", "Plain Text"),
        ("Makefile", "Plain Text"),
    ] {
        let path = app.root.join(file);
        fs::write(&path, "x\n").expect("write");
        app.open_file(path).expect("open");
        assert_eq!(app.active_tab().expect("tab").file_format(), format);
        let rows = screen(&mut app);
        assert!(
            rows[31].contains(&format!("Ln 1, Col 1  {format}  UTF-8")),
            "{file}: {}",
            rows[31]
        );
    }
}

#[test]
fn slim_mode_hides_status_bar_and_project_name_and_frees_a_row() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = project(tmp.path(), "demo");
    app.open_file(app.root.join("a.rs")).expect("open");
    let rows = screen(&mut app);
    assert!(rows[31].contains("Ln 1, Col 1"));
    assert_eq!(app.editor_inner_rect().height, 30);

    // No new message ("Opened a.rs" would show the status bar for 3 s).
    app.status.clear();
    app.slim_mode = true;
    let rows = screen(&mut app);
    assert_eq!(app.editor_inner_rect().height, 31);
    assert!(
        rows[31].contains("   31    │ │   let x31 = 31;"),
        "{}",
        rows[31]
    );
    assert!(!rows.iter().any(|r| r.contains("Ln 1, Col 1")));
    assert!(!rows[0].contains("demo"), "{}", rows[0]);
    assert!(rows[0].starts_with("╭ Files "), "{}", rows[0]);
    assert!(rows[0].contains("[+][-]"), "{}", rows[0]);
    // The tree and the divider use the freed row too.
    assert_eq!(app.tree_rect.height, 32);
    assert_eq!(rows[31].chars().nth(TREE_W as usize), Some('│'));
    // A click on the freed row lands on the line drawn there.
    let x = col_of(&rows[31], "x31", TREE_W);
    click(&mut app, x, 31);
    assert_eq!(cursor(&app), (30, 8));

    app.slim_mode = false;
    let rows = screen(&mut app);
    assert!(rows[0].contains(" demo "), "{}", rows[0]);
    assert!(rows[31].contains("Ln 31, Col 9"), "{}", rows[31]);
}

#[test]
fn slim_mode_is_one_action_one_key_one_setting() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = project(tmp.path(), "demo");
    // One key: F8, global, and listed in the help overlay.
    let f8 = KeyEvent::new(KeyCode::F(8), KeyModifiers::NONE);
    assert_eq!(
        app.keybinds.lookup(&f8, KeyScope::Global),
        Some(KeyAction::ToggleSlimMode)
    );
    assert_eq!(app.keybinds.display_for(KeyAction::ToggleSlimMode), "F8");
    app.help_open = true;
    let help = screen(&mut app).join("\n");
    assert!(help.contains("F8 slim mode"), "{help}");
    app.help_open = false;
    // One palette entry.
    app.open_command_palette();
    let entries = app
        .menu_results
        .iter()
        .filter(|a| crate::util::command_action_label(**a).contains("Slim"))
        .count();
    assert_eq!(entries, 1);
    app.menu_open = false;

    // One saved setting, kept between sessions.
    app.slim_mode = true;
    let json = serde_json::to_string(&app.persisted_state()).expect("json");
    assert!(json.contains("\"slim_mode\":true"), "{json}");
    let mut next = project(tmp.path(), "demo2");
    next.apply_persisted_state(serde_json::from_str(&json).expect("state"));
    assert!(next.slim_mode);
    // A state file from before this setting leaves slim mode off.
    let old: PersistedState = serde_json::from_str(r#"{"theme_name":"x"}"#).expect("state");
    assert_eq!(old.slim_mode, None);
    let mut next = project(tmp.path(), "demo3");
    next.apply_persisted_state(old);
    assert!(!next.slim_mode);
}

#[test]
fn alt_b_moves_back_one_word_and_is_not_a_layout_key() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = project(tmp.path(), "demo");
    let file = app.root.join("words.txt");
    fs::write(&file, "hello brave world\n").expect("write");
    app.open_file(file).expect("open");
    app.focus = Focus::Editor;
    let end = KeyEvent::new(KeyCode::End, KeyModifiers::NONE);
    app.handle_key(end).expect("key");
    assert_eq!(cursor(&app), (0, 17));

    let alt_b = KeyEvent::new(KeyCode::Char('b'), KeyModifiers::ALT);
    assert_eq!(app.keybinds.lookup(&alt_b, KeyScope::Global), None);
    assert_eq!(app.keybinds.lookup(&alt_b, KeyScope::Editor), None);
    app.handle_key(alt_b).expect("key");
    assert_eq!(cursor(&app), (0, 12));
    app.handle_key(alt_b).expect("key");
    assert_eq!(cursor(&app), (0, 6));
    assert!(!app.slim_mode);
    let rows = screen(&mut app);
    assert!(
        rows[31].contains("Ln 1, Col 7"),
        "status bar stays: {}",
        rows[31]
    );
}

#[test]
fn clicks_hit_tabs_tree_rows_and_header_buttons() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = project(tmp.path(), "demo");
    app.open_file(app.root.join("a.rs")).expect("open");
    app.open_file(app.root.join("b.rs")).expect("open");
    let rows = screen(&mut app);
    assert_eq!(app.active_tab, 1);

    // Tab name, then its close button.
    let x = col_of(&rows[0], "a.rs", TREE_W);
    click(&mut app, x, 0);
    assert_eq!(app.active_tab, 0);
    let rows = screen(&mut app);
    let b = col_of(&rows[0], "b.rs", TREE_W);
    let close = col_of(&rows[0], "×", b);
    click(&mut app, close, 0);
    assert_eq!(app.tabs.len(), 1);
    assert!(app.tabs[0].path.ends_with("a.rs"));

    // [+] expands `sub`, [-] collapses it.
    let rows = screen(&mut app);
    assert!(!rows.iter().any(|r| r.contains("c.rs")));
    let plus = col_of(&rows[0], "[+]", 0);
    for dx in 0..3 {
        app.tree_collapse_all().expect("collapse");
        click(&mut app, plus + dx, 0);
        assert!(app.tree.iter().any(|i| i.name == "c.rs"), "[+] cell {dx}");
    }
    let rows = screen(&mut app);
    let minus = col_of(&rows[0], "[-]", 0);
    assert_eq!(minus, plus + 3);
    for dx in 0..3 {
        app.tree_expand_all().expect("expand");
        click(&mut app, minus + dx, 0);
        assert!(!app.tree.iter().any(|i| i.name == "c.rs"), "[-] cell {dx}");
    }
    // The header name is not a tree row.
    let before = (app.selected, app.tabs.len());
    click(&mut app, 3, 0);
    assert_eq!((app.selected, app.tabs.len()), before);

    // Every tree row: the first sits right under the header, the last on the
    // row above the status bar.
    app.tree_expand_all().expect("expand");
    let rows = screen(&mut app);
    let tree_rows: Vec<String> = rows
        .iter()
        .map(|r| r.chars().take(TREE_W as usize).collect())
        .collect();
    assert_eq!(row_of(&tree_rows, "▾ sub", 0), 1, "first tree row is row 1");
    for (name, shown) in [
        ("sub", "▾ sub "),
        ("c.rs", "  · c.rs "),
        ("b.rs", "· b.rs "),
    ] {
        let y = row_of(&tree_rows, shown, 0);
        click(&mut app, 5, y);
        assert_eq!(app.tree[app.selected].name, name, "row {y}");
        if name != "sub" {
            assert!(app.active_tab().expect("tab").path.ends_with(name));
        }
        app.tree_expand_all().expect("expand");
    }
}

#[test]
fn last_tree_row_above_the_status_bar_is_clickable() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = project(tmp.path(), "demo");
    for n in 0..40 {
        fs::write(app.root.join(format!("f{n:02}.txt")), "x\n").expect("write");
    }
    app.rebuild_tree().expect("tree");
    let rows = screen(&mut app);
    // Row 30 is the last tree row (row 31 is the status bar).
    let shown = rows[30].chars().take(TREE_W as usize).collect::<String>();
    let idx = app
        .tree
        .iter()
        .position(|i| shown.contains(&format!("· {} ", i.name)))
        .unwrap_or_else(|| panic!("no tree item on row 30: {shown}"));
    assert_eq!(idx, 29);
    click(&mut app, 4, 30);
    assert_eq!(app.selected, idx);
    // The status bar row is not a tree row.
    app.selected = 0;
    click(&mut app, 4, 31);
    assert_eq!(app.selected, 0);
}

#[test]
fn clicks_hit_divider_gutter_code_and_minimap() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = project(tmp.path(), "demo");
    app.open_file(app.root.join("a.rs")).expect("open");
    let rows = screen(&mut app);

    // Code: the click lands on the character under the pointer.
    let x = col_of(&rows[7], "x7", TREE_W);
    click(&mut app, x, 7);
    assert_eq!(cursor(&app), (6, 8));
    // First and last code rows.
    click(&mut app, col_of(&rows[1], "main", TREE_W), 1);
    assert_eq!(cursor(&app), (0, 3));
    click(&mut app, col_of(&rows[30], "x30", TREE_W), 30);
    assert_eq!(cursor(&app), (29, 8));

    // Gutter line number: selects that line.
    let x = col_of(&rows[5], "    5", TREE_W) + 4;
    click(&mut app, x, 5);
    let sel = app.active_tab().expect("tab").editor.selection_range();
    assert_eq!(
        sel.map(|(a, b)| (a.0, b.0)),
        Some((4, 5)),
        "line 5 selected"
    );
    // Gutter fold marker: folds the function.
    let x = col_of(&rows[1], "▾", TREE_W);
    click(&mut app, x, 1);
    assert!(app.active_tab().expect("tab").folded_starts.contains(&0));
    click(&mut app, x, 1);
    assert!(app.active_tab().expect("tab").folded_starts.is_empty());

    // Minimap: the strip of bars at the right edge. Its last row scrolls to
    // the end of the file, its first row back to the top.
    let rows = screen(&mut app);
    let mm_x = col_of(&rows[2], "━", TREE_W);
    assert_eq!(mm_x, W - 12, "minimap is flush with the right edge");
    click(&mut app, mm_x + 2, 30);
    let scroll = app.active_tab().expect("tab").editor_scroll_row;
    assert_eq!(scroll, 171, "201 buffer lines, 30 rows");
    let rows = screen(&mut app);
    assert!(
        rows[29].contains("  200") && rows[29].contains("│ }"),
        "{}",
        rows[29]
    );
    click(&mut app, mm_x + 2, 1);
    assert_eq!(app.active_tab().expect("tab").editor_scroll_row, 0);

    // Divider: the column right of the tree, on any row. Drag resizes.
    // (No button release here: that handler writes state.json.)
    for y in [0, 15, 30] {
        app.divider_dragging = false;
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), TREE_W, y);
        assert!(app.divider_dragging, "row {y}");
    }
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), 40, 15);
    assert_eq!(app.files_pane_width, 40);
    app.divider_dragging = false;
    let rows = screen(&mut app);
    assert_eq!(col_of(&rows[0], "╮", 0), 40);
    assert_eq!(col_of(&rows[1], "    1", 40), 41);
}

#[test]
fn clicks_hit_both_panes_of_a_split() {
    for dir in [SplitDirection::Vertical, SplitDirection::Horizontal] {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut app = project(tmp.path(), "demo");
        app.open_file(app.root.join("a.rs")).expect("open");
        app.split_pane(dir);
        app.focus_other_pane();
        app.open_file(app.root.join("b.rs")).expect("open");
        let rows = screen(&mut app);
        assert!(app.active_tab().expect("tab").path.ends_with("b.rs"));

        // Click the first pane's code: focus moves there, cursor follows.
        let y = row_of(&rows, "let x4 = 4;", TREE_W);
        let x = col_of(&rows[y as usize], "x4", TREE_W);
        click(&mut app, x, y);
        assert!(app.active_tab().expect("tab").path.ends_with("a.rs"));
        assert_eq!(cursor(&app), (3, 8), "{dir:?}");

        // Click the second pane's code.
        let rows = screen(&mut app);
        let y = row_of(&rows, "fn b2() {}", TREE_W);
        let x = col_of(&rows[y as usize], "b2", TREE_W);
        click(&mut app, x, y);
        assert!(app.active_tab().expect("tab").path.ends_with("b.rs"));
        assert_eq!(cursor(&app), (1, 3), "{dir:?}");

        // Click the first pane's tab from the second pane.
        let rows = screen(&mut app);
        let x = col_of(&rows[0], "a.rs", TREE_W);
        click(&mut app, x, 0);
        assert!(app.active_tab().expect("tab").path.ends_with("a.rs"));

        // The second pane's last row, right above the status bar.
        let rows = screen(&mut app);
        let d = app.split_divider_rect;
        let pane_x = match dir {
            SplitDirection::Vertical => d.x,
            SplitDirection::Horizontal => TREE_W,
        };
        let x = col_of(&rows[30], "// b", pane_x);
        let digits: String = rows[30]
            .chars()
            .skip(x as usize + 4)
            .take_while(char::is_ascii_digit)
            .collect();
        let line: usize = digits.parse().expect("line");
        click(&mut app, x + 2, 30);
        assert!(app.active_tab().expect("tab").path.ends_with("b.rs"));
        assert_eq!(cursor(&app), (line - 1, 2), "{dir:?}");

        // The handle between the panes starts a resize, on its drawn cells.
        let (hx, hy, sym) = match dir {
            SplitDirection::Vertical => (d.x, 15, '│'),
            SplitDirection::Horizontal => (TREE_W + 20, d.y, '─'),
        };
        assert_eq!(rows[hy as usize].chars().nth(hx as usize), Some(sym));
        let ratio = app.split_ratio;
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), hx, hy);
        assert!(app.split_dragging, "{dir:?}");
        mouse(
            &mut app,
            MouseEventKind::Drag(MouseButton::Left),
            hx + 10,
            hy + 5,
        );
        mouse(
            &mut app,
            MouseEventKind::Up(MouseButton::Left),
            hx + 10,
            hy + 5,
        );
        assert!(app.split_ratio > ratio, "{dir:?}");
        assert!(!app.split_dragging);
    }
}

/// A status message set `secs` seconds ago.
fn set_status_aged(app: &mut App, message: &str, secs: u64) {
    app.set_status(message);
    app.status_set_at = Some(
        Instant::now()
            .checked_sub(Duration::from_secs(secs))
            .expect("clock"),
    );
}

#[test]
fn status_bar_rows_depend_on_slim_mode_and_the_message_age() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = project(tmp.path(), "demo");
    app.set_status("Saved a.rs");
    let set_at = app.status_set_at.expect("set");
    let after = |ms: u64| set_at + Duration::from_millis(ms);

    // Outside slim mode the bar is always there.
    assert_eq!(status_bar_rows(&app, after(0)), 1);
    assert_eq!(status_bar_rows(&app, after(60_000)), 1);

    app.slim_mode = true;
    assert_eq!(status_bar_rows(&app, after(0)), 1);
    assert_eq!(status_bar_rows(&app, after(2_999)), 1);
    assert_eq!(status_bar_rows(&app, after(3_000)), 0);
    assert_eq!(status_bar_rows(&app, after(60_000)), 0);
    // A time before the message was set counts as age 0.
    assert_eq!(
        status_bar_rows(&app, set_at.checked_sub(Duration::from_secs(1)).expect("t")),
        1
    );
    // No message: no row.
    app.status.clear();
    assert_eq!(status_bar_rows(&app, after(0)), 0);
    app.status = "old".to_string();
    app.status_set_at = None;
    assert_eq!(status_bar_rows(&app, after(0)), 0);
}

#[test]
fn slim_mode_shows_a_new_message_then_gives_the_row_back() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = project(tmp.path(), "demo");
    app.open_file(app.root.join("a.rs")).expect("open");
    app.slim_mode = true;
    app.status.clear();
    let rows = screen(&mut app);
    assert!(rows[31].contains("let x31 = 31;"), "{}", rows[31]);

    // A new message: the status bar is back on the last row, and the editor
    // is one row shorter.
    app.set_status("Action failed: Permission denied");
    let rows = screen(&mut app);
    assert!(
        rows[31].contains("Action failed: Permission denied"),
        "{}",
        rows[31]
    );
    assert!(rows[31].contains("Ln 1, Col 1"), "{}", rows[31]);
    assert_eq!(app.editor_inner_rect().height, 30);
    assert!(rows[30].contains("let x30 = 30;"), "{}", rows[30]);
    // Slim mode still hides the project name.
    assert!(rows[0].starts_with("╭ Files "), "{}", rows[0]);
    // The last code row takes a click; the status bar row does not.
    let x = col_of(&rows[30], "x30", TREE_W);
    click(&mut app, x, 30);
    assert_eq!(cursor(&app), (29, 8));
    click(&mut app, x, 31);
    assert_eq!(cursor(&app), (29, 8));

    // The message is 4 seconds old: the row is code again.
    set_status_aged(&mut app, "Action failed: Permission denied", 4);
    let rows = screen(&mut app);
    assert_eq!(app.editor_inner_rect().height, 31);
    assert!(rows[31].contains("let x31 = 31;"), "{}", rows[31]);
    assert!(!rows.iter().any(|r| r.contains("Action failed")));
    let x = col_of(&rows[31], "x31", TREE_W);
    click(&mut app, x, 31);
    assert_eq!(cursor(&app), (30, 8));
}

#[test]
fn outside_slim_mode_an_old_message_leaves_the_status_bar() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = project(tmp.path(), "demo");
    app.open_file(app.root.join("a.rs")).expect("open");
    set_status_aged(&mut app, "Saved a.rs", 4);
    let rows = screen(&mut app);
    // 4 s: past the slim limit, inside the status bar's own 5 s.
    assert!(rows[31].contains("Saved a.rs"), "{}", rows[31]);
    assert_eq!(app.editor_inner_rect().height, 30);
    set_status_aged(&mut app, "Saved a.rs", 6);
    let rows = screen(&mut app);
    assert!(rows[31].contains("a.rs"), "{}", rows[31]);
    assert!(!rows[31].contains("Saved"), "{}", rows[31]);
    assert!(rows[31].contains("Ln 1, Col 1"), "{}", rows[31]);
    assert_eq!(app.editor_inner_rect().height, 30);
}

#[test]
fn slim_mode_message_row_does_not_cover_the_cursor_line() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = project(tmp.path(), "demo");
    app.open_file(app.root.join("a.rs")).expect("open");
    app.slim_mode = true;
    app.status.clear();
    let rows = screen(&mut app);
    let x = col_of(&rows[31], "x31", TREE_W);
    click(&mut app, x, 31);
    assert_eq!(cursor(&app), (30, 8));

    app.set_status("Saved a.rs");
    let rows = screen(&mut app);
    assert!(rows[31].contains("Saved a.rs"), "{}", rows[31]);
    assert!(rows[30].contains("let x31 = 31;"), "{}", rows[30]);
    assert_eq!(cursor(&app), (30, 8));
    // A cursor that was not on the last row does not scroll the code.
    set_status_aged(&mut app, "Saved a.rs", 4);
    let rows = screen(&mut app);
    let x = col_of(&rows[10], "let", TREE_W);
    click(&mut app, x, 10);
    let before = app.active_tab().expect("tab").editor_scroll_row;
    app.set_status("Saved a.rs");
    screen(&mut app);
    assert_eq!(app.active_tab().expect("tab").editor_scroll_row, before);
}

#[test]
fn slim_mode_message_row_keeps_horizontal_split_cursor_visible() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = project(tmp.path(), "demo");
    app.files_view_open = false;
    app.open_file(app.root.join("a.rs")).expect("open");
    app.split_pane(SplitDirection::Horizontal);
    app.focus_other_pane();
    app.open_file(app.root.join("b.rs")).expect("open");
    app.slim_mode = true;
    app.status.clear();

    let rows = screen(&mut app);
    let before_height = app.editor_rect.height;
    let last_code_row = app.editor_rect.bottom() - 1;
    let line_text = rows[last_code_row as usize].clone();
    let x = col_of(&line_text, "// b", app.editor_rect.x);
    click(&mut app, x, last_code_row);
    let cursor_row = cursor(&app).0;

    app.set_status("Saved a.rs");
    let rows = screen(&mut app);
    assert_eq!(before_height, app.editor_rect.height + 1);
    assert!(
        (app.editor_rect.y..app.editor_rect.bottom())
            .any(|y| rows[y as usize].contains(&format!("// b{}", cursor_row + 1))),
        "cursor line {} is not visible in {:?}",
        cursor_row + 1,
        app.editor_rect
    );
}

#[test]
fn turning_slim_mode_on_shows_no_message_and_off_shows_one() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = project(tmp.path(), "demo");
    app.open_file(app.root.join("a.rs")).expect("open");
    app.set_status("Opened a.rs");
    // `set_slim_mode` is `toggle_slim_mode` without the state.json write.
    app.set_slim_mode(true);
    let rows = screen(&mut app);
    assert!(rows[31].contains("let x31 = 31;"), "{}", rows[31]);
    app.set_slim_mode(false);
    let rows = screen(&mut app);
    assert!(rows[31].contains("Slim mode off"), "{}", rows[31]);
}

#[test]
fn slim_mode_shows_a_diagnostic_under_the_cursor_once() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = project(tmp.path(), "demo");
    app.open_file(app.root.join("a.rs")).expect("open");
    app.focus = Focus::Editor;
    app.active_tab_mut().expect("tab").diagnostics = vec![LspDiagnostic {
        line: 1,
        severity: "error".to_string(),
        message: "broken".to_string(),
    }];
    let old = Instant::now()
        .checked_sub(Duration::from_secs(10))
        .expect("clock");

    // Outside slim mode the event loop sets the message again on every pass.
    app.update_status_for_cursor();
    assert_eq!(app.status, "[error] broken");
    app.status_set_at = Some(old);
    app.update_status_for_cursor();
    assert_ne!(app.status_set_at, Some(old));

    // In slim mode that would keep the row for good: the same message is not
    // set again, so the row goes back to the code.
    app.slim_mode = true;
    app.status_set_at = Some(old);
    app.update_status_for_cursor();
    assert_eq!(app.status_set_at, Some(old));
    let rows = screen(&mut app);
    assert!(rows[31].contains("let x31 = 31;"), "{}", rows[31]);
    // Another message gets its own three seconds before the diagnostic shows
    // again; otherwise the event loop would replace it before drawing it.
    app.set_status("Saved a.rs");
    app.update_status_for_cursor();
    assert_eq!(app.status, "Saved a.rs");
    app.status_set_at = Some(old);
    app.update_status_for_cursor();
    assert_eq!(app.status, "[error] broken");
    let rows = screen(&mut app);
    assert!(rows[31].contains("[error] broken"), "{}", rows[31]);
}

#[test]
fn slim_mode_diagnostic_does_not_hide_a_new_action_error_before_draw() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = project(tmp.path(), "demo");
    app.open_file(app.root.join("a.rs")).expect("open");
    app.focus = Focus::Editor;
    app.slim_mode = true;
    app.active_tab_mut().expect("tab").diagnostics = vec![LspDiagnostic {
        line: 1,
        severity: "error".to_string(),
        message: "broken".to_string(),
    }];

    // `run_app` sets an action error after a draw, then calls the diagnostic
    // updater before the next draw. The action error must survive that pass.
    app.set_status("Action failed: Permission denied");
    let set_at = app.status_set_at;
    app.update_status_for_cursor();
    assert_eq!(app.status, "Action failed: Permission denied");
    assert_eq!(app.status_set_at, set_at);
    let rows = screen(&mut app);
    assert!(
        rows[31].contains("Action failed: Permission denied"),
        "{}",
        rows[31]
    );
}

#[test]
fn slim_mode_without_a_new_message_does_not_scroll_to_the_cursor() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = project(tmp.path(), "demo");
    app.open_file(app.root.join("a.rs")).expect("open");
    app.slim_mode = true;
    app.status.clear();
    screen(&mut app);
    // The cursor is one row below the screen (as after a wheel scroll). The
    // editor did not lose a row, so the view must stay.
    let height = app.editor_inner_rect().height;
    app.active_tab_mut()
        .expect("tab")
        .editor
        .move_cursor(ratatui_textarea::CursorMove::Jump(height, 0));
    screen(&mut app);
    assert_eq!(app.active_tab().expect("tab").editor_scroll_row, 0);
}
