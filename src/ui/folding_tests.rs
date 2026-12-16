use ratatui::{
    Terminal,
    backend::TestBackend,
    layout::Rect,
    style::{Color, Modifier},
};
use ratatui_textarea::CursorMove;

use super::{
    fold_delimiters, fold_summary_spans,
    layout_tests::{draw, row, setup},
};
use crate::{app::App, minimap::lines_per_row};
use unicode_width::UnicodeWidthStr;

fn source(app: &mut App, extension: &str, lines: &[&str]) {
    app.active_tab_mut().unwrap().path = app.root.join(format!("fold.{extension}"));
    app.replace_editor_text(lines.iter().map(|s| s.to_string()).collect(), (0, 0));
    app.minimap_enabled = true;
    app.toggle_fold_at_row(0);
    assert!(app.active_tab().unwrap().folded_starts.contains(&0));
}

fn text_in(term: &Terminal<TestBackend>, area: Rect) -> String {
    let b = term.backend().buffer();
    let mut text = String::new();
    let mut skip = 0;
    for x in area.x..area.right() {
        if skip > 0 {
            skip -= 1;
            continue;
        }
        let symbol = b[(x, area.y)].symbol();
        text.push_str(symbol);
        skip = symbol.width().saturating_sub(1);
    }
    text
}

fn assert_yellow_dots(app: &App, term: &Terminal<TestBackend>, y: u16) {
    let area = app.editor_inner_rect();
    let b = term.backend().buffer();
    let dots: Vec<_> = (area.x..area.right())
        .filter(|&x| b[(x, y)].bg == Color::Yellow)
        .collect();
    assert_eq!(dots.len(), 3);
    for (i, &x) in dots.iter().enumerate() {
        assert_eq!(x, dots[0] + i as u16);
        assert_eq!(b[(x, y)].symbol(), ".");
        assert_eq!(b[(x, y)].fg, Color::Black);
        assert!(b[(x, y)].modifier.contains(Modifier::BOLD));
    }
}

#[test]
fn folded_brace_block_shows_inline_boxed_dots_and_matching_close() {
    let (_dir, mut app, mut term) = setup();
    source(
        &mut app,
        "rs",
        &["fn main() {", "    work();", "}", "after();"],
    );
    let buffer = app.active_tab().unwrap().editor.lines().to_vec();
    draw(&mut app, &mut term);
    let y = app.editor_inner_rect().y;
    assert!(row(&term, y).contains("fn main() { ... }"));
    assert!(!row(&term, y).contains("[2 lines]"));
    assert!(row(&term, y + 1).contains("after();"));
    assert_yellow_dots(&app, &term, y);
    assert_eq!(app.active_tab().unwrap().editor.lines(), buffer);
}

#[test]
fn yellow_cells_survive_cursor_and_selection_backgrounds() {
    let (_dir, mut app, mut term) = setup();
    source(&mut app, "rs", &["fn main() {", "    work();", "}"]);
    app.active_tab_mut()
        .unwrap()
        .editor
        .move_cursor(CursorMove::End);
    draw(&mut app, &mut term);
    assert_yellow_dots(&app, &term, app.editor_inner_rect().y);
    app.active_tab_mut()
        .unwrap()
        .editor
        .move_cursor(CursorMove::Head);
    app.active_tab_mut().unwrap().editor.start_selection();
    app.active_tab_mut()
        .unwrap()
        .editor
        .move_cursor(CursorMove::End);
    draw(&mut app, &mut term);
    assert_yellow_dots(&app, &term, app.editor_inner_rect().y);
}

#[test]
fn long_headers_and_horizontal_scroll_do_not_hide_fold_summary() {
    let (_dir, mut app, mut term) = setup();
    let header = format!("fn {}() {{", "long_name_".repeat(20));
    source(&mut app, "rs", &[&header, "    work();", "}"]);
    for scroll in [0, 5, 40, 200] {
        app.active_tab_mut().unwrap().editor_scroll_col = scroll;
        draw(&mut app, &mut term);
        let area = app.editor_inner_rect();
        let text = text_in(&term, Rect::new(area.x, area.y, area.width, 1));
        assert!(text.contains("{ ... }"), "{text}");
        assert_yellow_dots(&app, &term, area.y);
    }
}

#[test]
fn wrapped_header_gets_exactly_one_summary_on_its_last_segment() {
    let (_dir, mut app, mut term) = setup();
    app.word_wrap = true;
    let header = format!("fn {}() {{", "long_name_".repeat(20));
    source(&mut app, "rs", &[&header, "    work();", "}", "after();"]);
    draw(&mut app, &mut term);
    let segments = app
        .active_tab()
        .unwrap()
        .visible_rows_map
        .iter()
        .filter(|&&r| r == 0)
        .count();
    assert!(segments > 1);
    let area = app.editor_inner_rect();
    for segment in 0..segments - 1 {
        assert!(
            !text_in(
                &term,
                Rect::new(area.x, area.y + segment as u16, area.width, 1)
            )
            .contains("...")
        );
    }
    let last = area.y + segments as u16 - 1;
    assert!(row(&term, last).contains("{ ... }"));
    assert_yellow_dots(&app, &term, last);
}

#[test]
fn bracket_and_indentation_folds_use_appropriate_summary_delimiters() {
    let (_dir, mut app, mut term) = setup();
    for (ext, lines, expected) in [
        (
            "json",
            vec!["{", "  \"one\": 1,", "  \"two\": 2", "}"],
            "{ ... }",
        ),
        (
            "py",
            vec!["def run():", "    work()", "    again()", "after()"],
            "def run(): ...",
        ),
    ] {
        app.active_tab_mut().unwrap().folded_starts.clear();
        source(&mut app, ext, &lines);
        draw(&mut app, &mut term);
        assert!(row(&term, app.editor_inner_rect().y).contains(expected));
        assert_yellow_dots(&app, &term, app.editor_inner_rect().y);
    }
    assert_eq!(fold_delimiters("call(", ");"), Some(('(', ')')));
    assert_eq!(fold_delimiters("[", "]"), Some(('[', ']')));
    assert_eq!(fold_delimiters("else {  ", "    };"), Some(('{', '}')));
    assert_eq!(fold_delimiters("# %% cell", "value = 1"), None);
}

#[test]
fn minimap_uses_yellow_ellipsis_instead_of_bar_for_folded_header() {
    let (_dir, mut app, mut term) = setup();
    source(
        &mut app,
        "rs",
        &["fn main() {", "    work();", "}", "after();"],
    );
    draw(&mut app, &mut term);
    let area = app.minimap_rect().unwrap();
    assert!(text_in(&term, Rect::new(area.x, area.y, area.width, 1)).starts_with("..."));
    for x in area.x..area.x + 3 {
        assert_eq!(term.backend().buffer()[(x, area.y)].fg, Color::Yellow);
    }
    app.toggle_fold_at_row(0);
    draw(&mut app, &mut term);
    assert!(!row(&term, app.editor_inner_rect().y).contains("..."));
    assert!(text_in(&term, Rect::new(area.x, area.y, area.width, 1)).starts_with('━'));
    assert!(row(&term, app.editor_inner_rect().y + 1).contains("work();"));
}

#[test]
fn minimap_marks_folded_headers_outside_viewport_and_ignores_hidden_nested_headers() {
    let (_dir, mut app, mut term) = setup();
    let mut lines: Vec<String> = (0..200).map(|_| "// line".into()).collect();
    lines[100] = "fn outer() {".into();
    lines[101] = "    if true {".into();
    lines[102] = "        work();".into();
    lines[103] = "    }".into();
    lines[104] = "}".into();
    app.active_tab_mut().unwrap().path = app.root.join("nested.rs");
    app.replace_editor_text(lines, (0, 0));
    app.minimap_enabled = true;
    app.toggle_fold_at_row(101);
    app.toggle_fold_at_row(100);
    draw(&mut app, &mut term);
    let area = app.minimap_rect().unwrap();
    let lpr = lines_per_row(200, usize::from(area.height));
    let marker_y = area.y + (100 / lpr) as u16;
    assert!(text_in(&term, Rect::new(area.x, marker_y, area.width, 1)).starts_with("..."));
    // Spread nested start into a separate minimap row, still hidden by outer.
    term.backend_mut().resize(140, 220);
    term.resize(Rect::new(0, 0, 140, 220)).unwrap();
    draw(&mut app, &mut term);
    let area = app.minimap_rect().unwrap();
    assert!(text_in(&term, Rect::new(area.x, area.y + 100, area.width, 1)).starts_with("..."));
    assert!(!text_in(&term, Rect::new(area.x, area.y + 101, area.width, 1)).starts_with("..."));
}

#[test]
fn fold_summary_fits_tiny_widths_and_preserves_three_yellow_cells_when_possible() {
    for delimiters in [None, Some(('{', '}')), Some(('[', ']'))] {
        for width in 0..12 {
            let spans = fold_summary_spans(delimiters, width);
            let text: String = spans.iter().map(|s| s.content.as_ref()).collect();
            assert!(text.width() <= width);
            let dots = spans
                .iter()
                .find(|s| s.style.bg == Some(Color::Yellow))
                .unwrap();
            assert_eq!(dots.content, ".".repeat(width.min(3)));
        }
    }
}

#[test]
fn folded_rendering_handles_unicode_and_small_terminals_without_overflow() {
    let (_dir, mut app, mut term) = setup();
    source(&mut app, "rs", &["fn 项目🚀() {", "    work();", "}"]);
    for width in [0, 1, 2, 8, 15, 25, 60, 140] {
        for height in [0, 1, 2, 8, 30] {
            term.backend_mut().resize(width, height);
            term.resize(Rect::new(0, 0, width, height)).unwrap();
            draw(&mut app, &mut term);
        }
    }
    term.backend_mut().resize(140, 30);
    term.resize(Rect::new(0, 0, 140, 30)).unwrap();
    draw(&mut app, &mut term);
    let area = app.editor_inner_rect();
    assert!(text_in(&term, Rect::new(area.x, area.y, area.width, 1)).contains("项目🚀() { ... }"));
    assert_yellow_dots(&app, &term, app.editor_inner_rect().y);
}
