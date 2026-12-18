//! Folded blocks: the `{ ... }` marker in the editor and minimap, and Up/Down
//! skipping the lines a fold hides.

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui_textarea::CursorMove;

use crate::app::App;
use crate::app::SplitDirection;
use crate::keybinds::KeyAction;
use crate::minimap::lines_per_row;
use crate::tab::{GitLineStatus, ProjectSearchHit};
use crate::types::{Focus, PromptMode};

const BLOCK: [&str; 5] = [
    "fn main() {",
    "    first();",
    "    second();",
    "}",
    "after();",
];

/// An app with `lines` open as `fold.<ext>`, drawn once so the layout rects
/// are set. No file tree, so the editor spans the terminal.
fn setup(
    ext: &str,
    lines: &[&str],
    word_wrap: bool,
    width: u16,
) -> (tempfile::TempDir, App, Terminal<TestBackend>) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join(format!("fold.{ext}"));
    std::fs::write(&path, lines.join("\n")).expect("write");
    let mut app = App::new(dir.path().to_path_buf()).expect("app");
    app.open_file(path).expect("open");
    app.focus = Focus::Editor;
    app.word_wrap = word_wrap;
    app.slim_mode = false;
    app.minimap_enabled = false;
    app.files_view_open = false;
    app.editor_gutter_width = App::DEFAULT_GUTTER_WIDTH;
    let mut term = Terminal::new(TestBackend::new(width, 30)).expect("terminal");
    draw(&mut app, &mut term);
    app.rebuild_visible_rows();
    (dir, app, term)
}

fn draw(app: &mut App, term: &mut Terminal<TestBackend>) {
    term.draw(|f| crate::ui::draw(app, f)).expect("draw");
}

fn text_in(term: &Terminal<TestBackend>, area: Rect, y: u16) -> String {
    let buf = term.backend().buffer();
    (area.x..area.right())
        .map(|x| buf[(x, y)].symbol().to_string())
        .collect()
}

/// Code text of editor row `row` (0 = first row on screen), without the gutter.
fn code_row(app: &App, term: &Terminal<TestBackend>, row: u16) -> String {
    let inner = app.editor_inner_rect();
    let code = Rect::new(
        inner.x + app.gutter_width(),
        inner.y,
        inner.width - app.gutter_width(),
        inner.height,
    );
    text_in(term, code, inner.y + row)
}

/// The cells of editor row `row` drawn in the fold marker style.
fn marked_cells(app: &App, term: &Terminal<TestBackend>, area: Rect, row: u16) -> String {
    let theme = app.active_theme();
    let buf = term.backend().buffer();
    (area.x..area.right())
        .map(|x| &buf[(x, area.y + row)])
        .filter(|c| c.bg == theme.accent && c.fg == theme.bg && c.modifier.contains(Modifier::BOLD))
        .map(|c| c.symbol().to_string())
        .collect()
}

fn press(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    app.handle_editor_key(KeyEvent::new(code, modifiers))
        .expect("key");
}

fn down(app: &mut App) {
    press(app, KeyCode::Down, KeyModifiers::NONE);
}

fn up(app: &mut App) {
    press(app, KeyCode::Up, KeyModifiers::NONE);
}

fn cursor(app: &App) -> (usize, usize) {
    app.active_tab().expect("tab").editor.cursor()
}

fn jump(app: &mut App, row: u16, col: u16) {
    app.active_tab_mut()
        .expect("tab")
        .editor
        .move_cursor(CursorMove::Jump(row, col));
}

fn long_header() -> String {
    format!("fn long({}) {{", "argument: usize, ".repeat(12))
}

#[test]
fn folded_brace_block_shows_marker_and_unfold_restores_the_line() {
    let (_dir, mut app, mut term) = setup("rs", &BLOCK, false, 80);
    let original = app.active_tab().unwrap().editor.lines().to_vec();
    app.toggle_fold_at_row(0);
    draw(&mut app, &mut term);
    assert_eq!(code_row(&app, &term, 0).trim_end(), "fn main() { ... }");
    assert_eq!(marked_cells(&app, &term, app.editor_inner_rect(), 0), "...");
    assert_eq!(code_row(&app, &term, 1).trim_end(), "after();");

    app.toggle_fold_at_row(0);
    draw(&mut app, &mut term);
    assert_eq!(code_row(&app, &term, 0).trim_end(), "fn main() {");
    assert_eq!(marked_cells(&app, &term, app.editor_inner_rect(), 0), "");
    let tab = app.active_tab().unwrap();
    assert_eq!(tab.editor.lines(), original);
    assert!(!tab.dirty);
}

#[test]
fn folded_indentation_block_shows_dots_without_braces() {
    let (_dir, mut app, mut term) = setup(
        "py",
        &["def f():", "    a = 1", "    b = 2", "x"],
        false,
        80,
    );
    app.toggle_fold_at_row(0);
    draw(&mut app, &mut term);
    assert_eq!(code_row(&app, &term, 0).trim_end(), "def f(): ...");
    assert_eq!(code_row(&app, &term, 1).trim_end(), "x");
}

#[test]
fn indentation_fold_ending_with_a_nested_brace_has_no_brace_marker() {
    let lines = [
        "let value =",
        "    Foo {",
        "        field: 1,",
        "    };",
        "after();",
    ];
    let (_dir, mut app, mut term) = setup("rs", &lines, false, 80);
    app.toggle_fold_at_row(0);
    draw(&mut app, &mut term);
    assert_eq!(code_row(&app, &term, 0).trim_end(), "let value = ...");
    assert_eq!(code_row(&app, &term, 1).trim_end(), "after();");
}

#[test]
fn marker_stays_visible_on_a_long_header_at_any_horizontal_scroll() {
    let header = long_header();
    let (_dir, mut app, mut term) =
        setup("rs", &[&header, "    body();", "}", "after();"], false, 60);
    app.toggle_fold_at_row(0);
    let len = header.chars().count();
    for scroll_col in [0, 1, 40, len - 20, len - 1, len, len + 50] {
        app.active_tab_mut().unwrap().editor_scroll_col = scroll_col;
        draw(&mut app, &mut term);
        let row = code_row(&app, &term, 0);
        assert!(row.contains("{ ... }"), "scroll {scroll_col}: {row:?}");
        assert_eq!(
            marked_cells(&app, &term, app.editor_inner_rect(), 0),
            "...",
            "scroll {scroll_col}"
        );
    }
    // Scrolled by the cursor: with the cursor after the `{`, the end of the
    // header is not covered by the marker and the cursor sits after the `{`.
    app.active_tab_mut().unwrap().editor_scroll_col = 0;
    jump(&mut app, 0, len as u16);
    app.sync_editor_scroll_guess();
    draw(&mut app, &mut term);
    let row = code_row(&app, &term, 0);
    assert!(row.contains("argument: usize, ) { ... }"), "{row:?}");
    let inner = app.editor_inner_rect();
    let brace_x = row.find("{ ... }").unwrap() as u16 + inner.x + app.gutter_width();
    term.backend_mut()
        .assert_cursor_position((brace_x + 1, inner.y));
    // The header text is cut, not the marker, when both do not fit.
    app.active_tab_mut().unwrap().editor_scroll_col = 0;
    draw(&mut app, &mut term);
    let row = code_row(&app, &term, 0);
    assert!(row.starts_with("fn long(argument"), "{row:?}");
    assert!(row.ends_with("{ ... }"), "{row:?}");
}

#[test]
fn marker_follows_the_last_wrapped_row_of_a_long_header() {
    let header = long_header();
    let (_dir, mut app, mut term) =
        setup("rs", &[&header, "    body();", "}", "after();"], true, 60);
    app.toggle_fold_at_row(0);
    draw(&mut app, &mut term);
    let header_rows = app
        .active_tab()
        .unwrap()
        .visible_rows_map
        .iter()
        .filter(|r| **r == 0)
        .count() as u16;
    assert!(header_rows > 1, "header must wrap");
    for row in 0..header_rows - 1 {
        assert!(!code_row(&app, &term, row).contains("..."), "row {row}");
    }
    let last = code_row(&app, &term, header_rows - 1);
    assert!(last.trim_end().ends_with("{ ... }"), "{last:?}");
    assert_eq!(code_row(&app, &term, header_rows).trim_end(), "after();");
}

#[test]
fn marker_is_cut_to_a_very_narrow_editor() {
    let (_dir, mut app, mut term) = setup("rs", &BLOCK, false, 12);
    app.toggle_fold_at_row(0);
    draw(&mut app, &mut term);
    let text_cols = (app.editor_inner_rect().width - app.gutter_width()) as usize;
    assert!((1..7).contains(&text_cols), "{text_cols}");
    assert_eq!(code_row(&app, &term, 0), "{ ... }"[..text_cols]);
}

#[test]
fn minimap_marks_rows_with_a_visible_folded_header() {
    let lines = [
        "fn a() {",
        "    if x {",
        "        y();",
        "    }",
        "}",
        "fn b() {",
        "    z();",
        "}",
    ];
    let (_dir, mut app, mut term) = setup("rs", &lines, false, 100);
    app.minimap_enabled = true;
    draw(&mut app, &mut term);
    let mm = app.minimap_rect().expect("minimap");
    assert_eq!(lines_per_row(lines.len(), mm.height as usize), 1);
    let marks = |app: &App, term: &Terminal<TestBackend>| -> Vec<String> {
        (0..8).map(|r| marked_cells(app, term, mm, r)).collect()
    };
    assert!(marks(&app, &term).iter().all(|m| m.is_empty()));

    // Fold the inner block, then the outer one: the inner header is hidden.
    app.toggle_fold_at_row(1);
    draw(&mut app, &mut term);
    assert_eq!(marks(&app, &term)[1], "...");
    app.toggle_fold_at_row(0);
    draw(&mut app, &mut term);
    let got = marks(&app, &term);
    assert_eq!(got[0], "...");
    assert!(got[1..].iter().all(|m| m.is_empty()), "{got:?}");

    app.toggle_fold_at_row(0);
    app.toggle_fold_at_row(1);
    draw(&mut app, &mut term);
    assert!(marks(&app, &term).iter().all(|m| m.is_empty()));
}

#[test]
fn down_and_up_skip_a_folded_block_with_and_without_wrap() {
    for word_wrap in [false, true] {
        let (_dir, mut app, _term) = setup("rs", &BLOCK, word_wrap, 80);
        app.toggle_fold_at_row(0);
        jump(&mut app, 0, 4);
        down(&mut app);
        assert_eq!(cursor(&app), (4, 4), "wrap {word_wrap}");
        up(&mut app);
        assert_eq!(cursor(&app), (0, 4), "wrap {word_wrap}");
        up(&mut app);
        assert_eq!(cursor(&app), (0, 4), "wrap {word_wrap}");
        // Unfolded, Down walks into the block again.
        app.toggle_fold_at_row(0);
        down(&mut app);
        assert_eq!(cursor(&app).0, 1, "wrap {word_wrap}");
    }
}

#[test]
fn down_and_up_skip_nested_and_adjacent_folds() {
    let lines = [
        "fn first() {",
        "    if true {",
        "        work();",
        "    }",
        "}",
        "fn second() {",
        "    work();",
        "}",
        "after();",
    ];
    for word_wrap in [false, true] {
        let (_dir, mut app, _term) = setup("rs", &lines, word_wrap, 80);
        for row in [1, 0, 5] {
            app.toggle_fold_at_row(row);
        }
        for want in [5, 8, 8] {
            down(&mut app);
            assert_eq!(cursor(&app).0, want, "wrap {word_wrap}");
        }
        for want in [5, 0, 0] {
            up(&mut app);
            assert_eq!(cursor(&app).0, want, "wrap {word_wrap}");
        }
        // Only the inner block folded: Down enters the outer block and skips it.
        app.toggle_fold_at_row(0);
        for want in [1, 4, 5] {
            down(&mut app);
            assert_eq!(cursor(&app).0, want, "wrap {word_wrap}");
        }
        for want in [4, 1, 0] {
            up(&mut app);
            assert_eq!(cursor(&app).0, want, "wrap {word_wrap}");
        }
    }
}

#[test]
fn up_passes_a_wrapped_folded_header() {
    let header = long_header();
    let (_dir, mut app, _term) = setup(
        "rs",
        &["above();", &header, "    body();", "}", "after();"],
        true,
        60,
    );
    app.toggle_fold_at_row(1);
    jump(&mut app, 4, 0);
    let header_rows = app
        .active_tab()
        .unwrap()
        .visible_rows_map
        .iter()
        .filter(|r| **r == 1)
        .count();
    assert!(header_rows > 2, "header must wrap");
    up(&mut app);
    assert_eq!(cursor(&app).0, 1);
    for _ in 0..header_rows {
        up(&mut app);
    }
    assert_eq!(cursor(&app).0, 0);
    for _ in 0..header_rows {
        down(&mut app);
    }
    assert_eq!(cursor(&app).0, 1);
    down(&mut app);
    assert_eq!(cursor(&app).0, 4);
}

#[test]
fn shift_up_and_down_preserve_the_column_within_a_wrapped_line() {
    let line = "abcdefghijklmnopqrstuvwxyz".repeat(6);
    let (_dir, mut app, _term) = setup("txt", &[&line, "after"], true, 60);
    let second_start = app.active_tab().unwrap().visible_row_starts[1];
    assert!(second_start > 3, "line must wrap");

    jump(&mut app, 0, 3);
    press(&mut app, KeyCode::Down, KeyModifiers::SHIFT);
    assert_eq!(cursor(&app), (0, second_start + 3));
    assert_eq!(
        app.active_tab().unwrap().editor.selection_range(),
        Some(((0, 3), (0, second_start + 3)))
    );
    press(&mut app, KeyCode::Up, KeyModifiers::SHIFT);
    assert_eq!(cursor(&app), (0, 3));
}

#[test]
fn down_stays_on_the_header_of_a_fold_at_end_of_file() {
    let (_dir, mut app, _term) = setup("rs", &["x", "fn main() {", "    work();", "}"], false, 80);
    app.toggle_fold_at_row(1);
    for want in [1, 1] {
        down(&mut app);
        assert_eq!(cursor(&app).0, want);
    }
    up(&mut app);
    assert_eq!(cursor(&app).0, 0);
}

#[test]
fn a_cursor_left_inside_a_fold_moves_to_a_visible_line() {
    let (_dir, mut app, _term) = setup("rs", &BLOCK, false, 80);
    jump(&mut app, 2, 0);
    app.toggle_fold_at_row(0);
    up(&mut app);
    assert_eq!(cursor(&app).0, 0);
    jump(&mut app, 2, 0);
    down(&mut app);
    let row = cursor(&app).0;
    assert!(app.active_tab().unwrap().visible_rows_map.contains(&row));
}

#[test]
fn shift_down_and_up_select_across_a_fold_without_stopping_inside() {
    for word_wrap in [false, true] {
        let (_dir, mut app, mut term) = setup("rs", &BLOCK, word_wrap, 80);
        app.toggle_fold_at_row(0);
        jump(&mut app, 0, 3);
        press(&mut app, KeyCode::Down, KeyModifiers::SHIFT);
        assert_eq!(cursor(&app), (4, 3), "wrap {word_wrap}");
        let tab = app.active_tab().unwrap();
        assert_eq!(tab.editor.selection_range(), Some(((0, 3), (4, 3))));
        // The marker stays readable on the selected header row.
        draw(&mut app, &mut term);
        assert_eq!(code_row(&app, &term, 0).trim_end(), "fn main() { ... }");

        press(&mut app, KeyCode::Up, KeyModifiers::SHIFT);
        assert_eq!(cursor(&app), (0, 3), "wrap {word_wrap}");
        press(&mut app, KeyCode::Down, KeyModifiers::SHIFT);
        // A plain arrow drops the selection.
        up(&mut app);
        assert_eq!(cursor(&app), (0, 3), "wrap {word_wrap}");
        assert_eq!(app.active_tab().unwrap().editor.selection_range(), None);
    }
}

#[test]
fn left_and_right_step_over_a_fold() {
    let (_dir, mut app, _term) = setup("rs", &BLOCK, false, 80);
    app.toggle_fold_at_row(0);
    jump(&mut app, 0, BLOCK[0].len() as u16);
    press(&mut app, KeyCode::Right, KeyModifiers::NONE);
    assert_eq!(cursor(&app), (4, 0));
    press(&mut app, KeyCode::Left, KeyModifiers::NONE);
    assert_eq!(cursor(&app), (0, BLOCK[0].len()));

    // A fold at the end of the file has no line after it: Right stays put.
    let (_dir, mut app, _term) = setup("rs", &BLOCK[..4], false, 80);
    app.toggle_fold_at_row(0);
    jump(&mut app, 0, BLOCK[0].len() as u16);
    press(&mut app, KeyCode::Right, KeyModifiers::NONE);
    assert_eq!(cursor(&app), (0, BLOCK[0].len()));
}

#[test]
fn typing_after_moving_over_a_fold_edits_the_visible_line() {
    let (_dir, mut app, _term) = setup("rs", &BLOCK, false, 80);
    app.toggle_fold_at_row(0);
    down(&mut app);
    press(&mut app, KeyCode::Char('x'), KeyModifiers::NONE);
    let tab = app.active_tab().unwrap();
    assert_eq!(tab.editor.lines()[4], "xafter();");
    assert_eq!(&tab.editor.lines()[..4], &BLOCK[..4]);
    assert!(tab.folded_starts.contains(&0));
}

#[test]
fn both_panes_of_a_split_skip_their_own_folds() {
    let (dir, mut app, mut term) = setup("rs", &BLOCK, false, 120);
    app.toggle_fold_at_row(0);
    let other = dir.path().join("other.rs");
    std::fs::write(
        &other,
        ["x();", "fn b() {", "    y();", "}", "z();"].join("\n"),
    )
    .unwrap();
    app.split_pane(SplitDirection::Vertical);
    app.focus_other_pane();
    app.open_file(other).expect("open");
    draw(&mut app, &mut term);
    app.toggle_fold_at_row(1);
    for want in [1, 4] {
        down(&mut app);
        assert_eq!(cursor(&app).0, want);
    }
    up(&mut app);
    assert_eq!(cursor(&app).0, 1);

    app.focus_other_pane();
    down(&mut app);
    assert_eq!(cursor(&app).0, 4);
    up(&mut app);
    assert_eq!(cursor(&app).0, 0);
    draw(&mut app, &mut term);
    assert_eq!(code_row(&app, &term, 0).trim_end(), "fn main() { ... }");
}

/// Lines 0-7 are `fn outer` with the nested `if` block on lines 2-4; lines
/// 9-11 are `fn helper`. The file ends on helper's `}` (no final newline).
const NESTED: [&str; 12] = [
    "fn outer() {",
    "    first();",
    "    if ready {",
    "        helper();",
    "    }",
    "    second();",
    "    third();",
    "}",
    "",
    "fn helper() {",
    "    needle();",
    "}",
];

fn folded(app: &App) -> Vec<usize> {
    let mut starts: Vec<usize> = app
        .active_tab()
        .expect("tab")
        .folded_starts
        .iter()
        .copied()
        .collect();
    starts.sort_unstable();
    starts
}

/// Fold the blocks that start on `starts`, with the cursor on line 0.
fn nested_with_folds(starts: &[usize]) -> (tempfile::TempDir, App, Terminal<TestBackend>) {
    let (dir, mut app, mut term) = setup("rs", &NESTED, false, 80);
    for start in starts {
        app.toggle_fold_at_row(*start);
    }
    draw(&mut app, &mut term);
    assert_eq!(folded(&app), starts);
    assert_eq!(cursor(&app), (0, 0));
    (dir, app, term)
}

/// Draw, then check that the cursor is on `row`, that `row` is displayed with
/// `text`, and that exactly the blocks on `still_folded` stay folded.
fn assert_cursor_shown(
    app: &mut App,
    term: &mut Terminal<TestBackend>,
    row: usize,
    text: &str,
    still_folded: &[usize],
) {
    draw(app, term);
    assert_eq!(cursor(app).0, row);
    assert_eq!(folded(app), still_folded);
    let tab = app.active_tab().expect("tab");
    let shown = tab
        .visible_rows_map
        .iter()
        .position(|r| *r == row)
        .expect("the cursor's line is displayed");
    let screen_row = (shown - tab.editor_scroll_row) as u16;
    let drawn = code_row(app, term, screen_row);
    assert!(drawn.contains(text), "{drawn:?} has no {text:?}");
}

#[test]
fn go_to_line_into_a_fold_unfolds_what_hides_the_line() {
    // The inner fold alone, the outer fold alone, and both.
    for starts in [&[2][..], &[0], &[0, 2]] {
        let (_dir, mut app, mut term) = nested_with_folds(&[9]);
        for start in starts {
            app.toggle_fold_at_row(*start);
        }
        app.apply_prompt(PromptMode::GoToLine, "4".to_string())
            .expect("go to line");
        // The fold of `fn helper` does not hide line 4 and stays folded.
        assert_cursor_shown(&mut app, &mut term, 3, "helper();", &[9]);
    }
}

#[test]
fn a_jump_to_a_folded_header_or_past_a_fold_keeps_the_fold() {
    let (_dir, mut app, mut term) = nested_with_folds(&[0, 9]);
    app.apply_prompt(PromptMode::GoToLine, "10".to_string())
        .expect("go to line");
    assert_cursor_shown(&mut app, &mut term, 9, "fn helper() { ... }", &[0, 9]);
    app.apply_prompt(PromptMode::GoToLine, "9".to_string())
        .expect("go to line");
    assert_cursor_shown(&mut app, &mut term, 8, "", &[0, 9]);
    // Line 6 is inside the outer block but not inside the folded inner one.
    let (_dir, mut app, mut term) = nested_with_folds(&[2]);
    app.apply_prompt(PromptMode::GoToLine, "6".to_string())
        .expect("go to line");
    assert_cursor_shown(&mut app, &mut term, 5, "second();", &[2]);
}

#[test]
fn find_in_file_into_a_fold_unfolds_it() {
    let (_dir, mut app, mut term) = nested_with_folds(&[0, 9]);
    app.search_in_open_file("needle");
    assert_cursor_shown(&mut app, &mut term, 10, "needle();", &[0]);
    // Find next wraps to the same match after the block is folded again.
    jump(&mut app, 0, 0);
    app.toggle_fold_at_row(9);
    app.run_key_action(KeyAction::FindNext).expect("find next");
    assert_cursor_shown(&mut app, &mut term, 10, "needle();", &[0]);
}

#[test]
fn project_search_result_into_a_fold_unfolds_it() {
    let (_dir, mut app, mut term) = nested_with_folds(&[0, 2, 9]);
    let path = app.open_path().expect("path").clone();
    app.search_results.results = vec![ProjectSearchHit {
        path,
        line: 4,
        preview: String::new(),
    }];
    app.search_results.index = 0;
    app.open_selected_search_result().expect("open hit");
    assert_cursor_shown(&mut app, &mut term, 3, "helper();", &[9]);
}

#[test]
fn go_to_definition_into_a_fold_unfolds_it() {
    let (_dir, mut app, mut term) = nested_with_folds(&[9]);
    // On `helper` in line 3; its definition is the folded header on line 9.
    jump(&mut app, 3, 10);
    assert!(app.try_local_definition_jump());
    assert_cursor_shown(&mut app, &mut term, 9, "fn helper() { ... }", &[9]);
    // From inside `fn helper` to a definition inside the folded outer block.
    let (_dir, mut app, mut term) = setup(
        "rs",
        &[
            "mod m {",
            "    fn inner() {}",
            "}",
            "fn call() {",
            "    inner();",
            "}",
        ],
        false,
        80,
    );
    app.toggle_fold_at_row(0);
    jump(&mut app, 4, 5);
    assert!(app.try_local_definition_jump());
    assert_cursor_shown(&mut app, &mut term, 1, "fn inner() {}", &[]);
}

#[test]
fn diff_change_jump_into_a_fold_unfolds_it() {
    let (_dir, mut app, mut term) = nested_with_folds(&[0, 2, 9]);
    let tab = app.active_tab_mut().expect("tab");
    tab.git_line_status = vec![GitLineStatus::None; NESTED.len()];
    tab.git_line_status[3] = GitLineStatus::Modified;
    tab.git_line_status[10] = GitLineStatus::Added;
    app.jump_to_change(true);
    assert_cursor_shown(&mut app, &mut term, 3, "helper();", &[9]);
    app.jump_to_change(true);
    assert_cursor_shown(&mut app, &mut term, 10, "needle();", &[]);
    app.toggle_fold_at_row(2);
    jump(&mut app, 11, 0);
    app.jump_to_change(false);
    app.jump_to_change(false);
    assert_cursor_shown(&mut app, &mut term, 3, "helper();", &[]);
}

#[test]
fn go_to_end_unfolds_a_fold_that_reaches_the_last_line() {
    let (_dir, mut app, mut term) = nested_with_folds(&[0, 9]);
    app.run_key_action(KeyAction::GoToEnd).expect("end");
    assert_cursor_shown(&mut app, &mut term, 11, "}", &[0]);
}

#[test]
fn folding_a_block_around_the_cursor_moves_the_cursor_to_its_header() {
    // Fold at the cursor (Ctrl+J): the innermost block around line 3.
    let (_dir, mut app, mut term) = nested_with_folds(&[]);
    jump(&mut app, 3, 8);
    app.toggle_fold_at_cursor();
    assert_eq!(cursor(&app), (2, 8));
    assert_cursor_shown(&mut app, &mut term, 2, "if ready { ... }", &[2]);
    // The same key again unfolds it: the cursor is on the header.
    app.toggle_fold_at_cursor();
    assert_cursor_shown(&mut app, &mut term, 2, "if ready {", &[]);

    // Fold all: the cursor goes to the outermost header, which is displayed.
    jump(&mut app, 3, 8);
    app.fold_all();
    let mut all: Vec<usize> = app
        .active_tab()
        .expect("tab")
        .fold_ranges
        .iter()
        .map(|fr| fr.start_line)
        .collect();
    all.sort_unstable();
    all.dedup();
    assert!(all.contains(&0) && all.contains(&2), "{all:?}");
    assert_cursor_shown(&mut app, &mut term, 0, "fn outer() { ... }", &all);

    // Gutter click on the outer block's marker with the cursor inside it.
    let (_dir, mut app, mut term) = nested_with_folds(&[]);
    jump(&mut app, 6, 4);
    app.toggle_fold_at_row(0);
    assert_cursor_shown(&mut app, &mut term, 0, "fn outer() { ... }", &[0]);
}

#[test]
fn folding_a_block_away_from_the_cursor_leaves_the_cursor() {
    let (_dir, mut app, mut term) = nested_with_folds(&[]);
    jump(&mut app, 10, 4);
    app.toggle_fold_at_row(0);
    assert_eq!(cursor(&app), (10, 4));
    assert_cursor_shown(&mut app, &mut term, 10, "needle();", &[0]);
    // On the block's last line the cursor is hidden too.
    jump(&mut app, 11, 1);
    app.toggle_fold_at_row(9);
    assert_cursor_shown(&mut app, &mut term, 9, "fn helper() { ... }", &[0, 9]);
}

#[test]
fn enter_at_the_end_of_a_folded_header_unfolds_the_block() {
    let (_dir, mut app, mut term) = nested_with_folds(&[0, 9]);
    jump(&mut app, 9, NESTED[9].len() as u16);
    press(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(cursor(&app).0, 10);
    assert_cursor_shown(&mut app, &mut term, 10, "", &[0]);
    let tab = app.active_tab().expect("tab");
    assert_eq!(tab.editor.lines()[11], "    needle();");
    assert!(tab.visible_rows_map.contains(&11));
}
