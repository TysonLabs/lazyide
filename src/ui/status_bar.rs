//! Structured status bar: mode chip and git branch on the left, breadcrumbs
//! (or a transient status message) in the center, cursor position,
//! diagnostics, and encoding on the right.

use std::path::Path;
use std::time::{Duration, Instant};

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use super::helpers::clip_spans_by_columns;
use crate::app::App;
use crate::keybinds::{KeyAction, KeyBindings};
use crate::notebook::{CellKind, buffer_cell_text, cell_rows, parse_marker};
use crate::tab::Tab;
use crate::theme::Theme;
use crate::types::{Focus, PromptMode, SAVE_AS_PREFIX};
use crate::util::relative_path;

/// How long a status message stays in the bar before breadcrumbs return.
pub(crate) const STATUS_MESSAGE_TTL: Duration = Duration::from_secs(5);

/// How long a new status message shows the status bar row in slim mode.
pub(crate) const SLIM_MESSAGE_TTL: Duration = Duration::from_secs(3);

/// True while the status message is younger than `ttl` at `now`.
fn message_live(app: &App, now: Instant, ttl: Duration) -> bool {
    !app.status.is_empty()
        && app
            .status_set_at
            .is_some_and(|set_at| now.saturating_duration_since(set_at) < ttl)
}

/// Rows the status bar takes at `now`: 1 while entering a filename, otherwise
/// in slim mode 0 unless a message is younger than `SLIM_MESSAGE_TTL`.
/// The event loop redraws at
/// least every 100 ms, so the row goes back to the editor without a timer.
pub(crate) fn status_bar_rows(app: &App, now: Instant) -> u16 {
    let naming = app
        .prompt
        .as_ref()
        .is_some_and(|p| matches!(p.mode, PromptMode::SaveUntitled { .. }));
    u16::from(naming || !app.slim_mode || message_live(app, now, SLIM_MESSAGE_TTL))
}

pub(crate) fn render_status_bar(app: &mut App, frame: &mut Frame<'_>, area: Rect) {
    let naming = app
        .prompt
        .as_ref()
        .is_some_and(|p| matches!(p.mode, PromptMode::SaveUntitled { .. }));
    if !naming {
        render_status_contents(app, frame, area);
        return;
    }
    let width = area.width.min((area.width / 2).clamp(24, 48));
    let field = Rect::new(area.x, area.y, width, area.height);
    let remainder = Rect::new(
        field.right(),
        area.y,
        area.width.saturating_sub(width),
        area.height,
    );
    if message_live(app, Instant::now(), STATUS_MESSAGE_TTL) {
        // A save error or hint about the typed name must stay readable: give
        // it the whole row beside the field instead of the side segments.
        let theme = app.active_theme();
        let text = fit_center(&app.status, usize::from(remainder.width.saturating_sub(1)));
        frame.render_widget(
            Paragraph::new(format!(" {text}"))
                .style(Style::default().fg(theme.accent_secondary).bg(theme.bg_alt)),
            remainder,
        );
    } else if !app.slim_mode || message_live(app, Instant::now(), SLIM_MESSAGE_TTL) {
        render_status_contents(app, frame, remainder);
    } else {
        frame.render_widget(
            Paragraph::new("").style(Style::default().bg(app.active_theme().bg)),
            remainder,
        );
    }
    app.prompt_rect = field;
    let theme = app.active_theme();
    let prompt = app.prompt.as_ref().expect("filename prompt");
    let input_width = width.saturating_sub(SAVE_AS_PREFIX.len() as u16 + 1);
    let scroll = prompt.input_scroll(input_width);
    let cursor_col = prompt
        .value
        .get(..prompt.cursor)
        .unwrap_or(&prompt.value)
        .width();
    let mut spans = vec![Span::styled(
        SAVE_AS_PREFIX,
        Style::default().fg(theme.accent),
    )];
    let text = clip_spans_by_columns(
        vec![Span::raw(prompt.value.clone())],
        scroll,
        usize::from(input_width),
    );
    let used: usize = text.iter().map(|s| s.content.width()).sum();
    spans.extend(text);
    spans.push(Span::raw(
        " ".repeat(usize::from(input_width).saturating_sub(used)),
    ));
    spans.push(Span::styled("]", Style::default().fg(theme.accent)));
    frame.render_widget(
        Paragraph::new(Line::from(spans)).style(Style::default().fg(theme.fg).bg(theme.selection)),
        field,
    );
    if input_width > 0 && field.height > 0 {
        let x = field.x
            + SAVE_AS_PREFIX.len() as u16
            + (cursor_col.saturating_sub(scroll) as u16).min(input_width - 1);
        frame.set_cursor_position((x, field.y));
    }
}

fn render_status_contents(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let theme = app.active_theme();
    let inner_w = area.width as usize;

    // Left: mode chip + git branch + change summary
    let mut left: Vec<Span> = Vec::new();
    let (mode, mode_color) = match app.focus {
        Focus::Tree => (" FILES ", theme.accent_secondary),
        Focus::Editor => (" EDIT ", theme.accent),
    };
    left.push(Span::styled(
        mode,
        Style::default()
            .fg(theme.bg)
            .bg(mode_color)
            .add_modifier(Modifier::BOLD),
    ));
    if let Some(branch) = app.git_branch.as_deref().filter(|b| !b.is_empty()) {
        left.push(Span::styled(
            format!("  {branch}"),
            Style::default().fg(theme.fg),
        ));
        let s = &app.git_change_summary;
        if !s.is_clean() {
            left.push(Span::styled(
                format!(" +{}", s.insertions),
                Style::default().fg(theme.git_added),
            ));
            left.push(Span::styled(
                format!(" -{}", s.deletions),
                Style::default().fg(theme.git_deleted),
            ));
        }
    }

    // Right: cursor, diagnostics, encoding, wrap
    let mut right: Vec<Span> = Vec::new();
    if let Some(tab) = app.active_tab() {
        let (row, col) = tab.editor.cursor();
        right.push(Span::styled(
            format!("Ln {}, Col {}", row + 1, col + 1),
            Style::default().fg(theme.fg),
        ));
        let errors = tab
            .diagnostics
            .iter()
            .filter(|d| d.severity == "error")
            .count();
        let warnings = tab
            .diagnostics
            .iter()
            .filter(|d| d.severity == "warning")
            .count();
        if errors > 0 {
            right.push(Span::styled(
                format!("  ● {errors}"),
                Style::default().fg(theme.git_deleted),
            ));
        }
        if warnings > 0 {
            right.push(Span::styled(
                format!("  ▲ {warnings}"),
                Style::default().fg(theme.git_modified),
            ));
        }
        right.push(Span::styled(
            format!("  {}", tab.file_format()),
            Style::default().fg(theme.fg_muted),
        ));
        right.push(Span::styled("  UTF-8", Style::default().fg(theme.fg_muted)));
        if app.word_wrap {
            right.push(Span::styled("  Wrap", Style::default().fg(theme.fg_muted)));
        }
    }
    right.push(Span::raw(" "));

    // Center: whatever fits between the two sides
    let left_w: usize = left.iter().map(|s| s.content.as_ref().width()).sum();
    let right_w: usize = right.iter().map(|s| s.content.as_ref().width()).sum();
    // Shrink the gaps before clipping the right segment on narrow terminals.
    let fixed_w = left_w + right_w;
    let gap = if inner_w >= fixed_w + 4 {
        2usize
    } else if inner_w >= fixed_w + 2 {
        1
    } else {
        0
    };
    let center_w = inner_w.saturating_sub(fixed_w + 2 * gap);
    let (center_text, center_style) = center_content(app, theme);
    let center_text = fit_center(&center_text, center_w);
    let pad_total = center_w.saturating_sub(center_text.width());
    let pad_left = pad_total / 2;
    let pad_right = pad_total - pad_left;

    let mut spans = left;
    spans.push(Span::raw(" ".repeat(gap + pad_left)));
    spans.push(Span::styled(center_text, center_style));
    spans.push(Span::raw(" ".repeat(pad_right + gap)));
    spans.extend(right);

    let bar =
        Paragraph::new(Line::from(spans)).style(Style::default().fg(theme.fg).bg(theme.bg_alt));
    frame.render_widget(bar, area);
}

fn center_content(app: &App, theme: &Theme) -> (String, Style) {
    if message_live(app, Instant::now(), STATUS_MESSAGE_TTL) {
        return (
            app.status.clone(),
            Style::default().fg(theme.accent_secondary),
        );
    }
    if app.active_tab().is_some_and(|tab| tab.untitled) {
        return (
            (if app.is_dirty() {
                "Untitled ●"
            } else {
                "Untitled"
            })
            .to_string(),
            Style::default().fg(theme.fg),
        );
    }
    if let Some(path) = app.open_path() {
        let mut crumbs = breadcrumbs(&app.root, path);
        if let Some(cell) = app.active_tab().and_then(notebook_cell_status) {
            crumbs.push_str(" › ");
            crumbs.push_str(&cell);
        }
        if app.is_dirty() {
            crumbs.push_str(" ●");
        }
        return (crumbs, Style::default().fg(theme.fg));
    }
    (
        keybind_hints(&app.keybinds),
        Style::default().fg(theme.fg_muted),
    )
}

/// The cursor's cell on a notebook tab: `cell 4/12 · [7] · text, image/png`,
/// `cell 5/12 · [8] · error: KeyError`, `cell 6/12 · edited, outputs stale`
/// or `new cell`. Numbers are disk cell positions. Scans only the cursor's
/// cell, so the per-frame cost is bounded by the cell's length.
pub(crate) fn notebook_cell_status(tab: &Tab) -> Option<String> {
    let doc = tab.notebook.as_ref()?;
    let lines = tab.editor.lines();
    let (marker_row, end) = cell_rows(lines, tab.editor.cursor().0);
    let marker_row = marker_row?;
    let marker = parse_marker(&lines[marker_row])?;
    // No token, a foreign token, or a changed type: saved as a new cell.
    let known = marker
        .token
        .as_deref()
        .and_then(|t| Some((t, doc.cell_summary(t)?)))
        .filter(|(_, s)| s.kind == marker.kind);
    let Some((token, summary)) = known else {
        return Some("new cell".to_string());
    };
    let mut out = format!("cell {}/{}", summary.index + 1, summary.cell_count);
    let edited =
        doc.cell_visible_text(token) != Some(buffer_cell_text(lines, marker_row, end).as_str());
    let has_outputs = summary.execution_count.is_some() || !summary.output_kinds.is_empty();
    match summary.kind {
        CellKind::Code if edited && has_outputs => out.push_str(" · edited, outputs stale"),
        CellKind::Code if edited => out.push_str(" · edited"),
        CellKind::Code => {
            match summary.execution_count {
                Some(n) => out.push_str(&format!(" · [{n}]")),
                None => out.push_str(" · [ ]"),
            }
            if let Some(ename) = &summary.error {
                out.push_str(&format!(" · error: {ename}"));
            } else if summary.output_kinds.is_empty() {
                out.push_str(" · no output");
            } else {
                out.push_str(" · ");
                out.push_str(&summary.output_kinds.join(", "));
            }
        }
        CellKind::Markdown => out.push_str(" · markdown"),
        CellKind::Raw => out.push_str(" · raw"),
    }
    if edited && summary.kind != CellKind::Code {
        out.push_str(" · edited");
    }
    Some(out)
}

/// `src › app › input.rs` for a path under `root`.
pub(crate) fn breadcrumbs(root: &Path, path: &Path) -> String {
    relative_path(root, path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(" › ")
}

/// Truncate from the left so the tail (usually the file name) survives.
pub(crate) fn fit_center(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_string();
    }
    if width <= 1 {
        return String::new();
    }
    let budget = width - 1; // room for the ellipsis
    let mut kept: Vec<char> = Vec::new();
    let mut used = 0usize;
    for ch in text.chars().rev() {
        let cw = ch.width().unwrap_or(0);
        if used + cw > budget {
            break;
        }
        kept.push(ch);
        used += cw;
    }
    kept.reverse();
    let mut out = String::from("…");
    out.extend(kept);
    out
}

/// Cut `text` to `width` columns, keeping the start and ending with `…`.
pub(crate) fn fit_end(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_string();
    }
    if width <= 1 {
        return String::new();
    }
    let mut out = String::new();
    let mut used = 0usize;
    for ch in text.chars() {
        let cw = ch.width().unwrap_or(0);
        if used + cw > width - 1 {
            break;
        }
        out.push(ch);
        used += cw;
    }
    out.push('…');
    out
}

fn keybind_hints(kb: &KeyBindings) -> String {
    format!(
        "{} Cmd   {} Open   {} Help   {} Files   {} Save   {} Quit",
        kb.display_for(KeyAction::CommandPalette),
        kb.display_for(KeyAction::QuickOpen),
        kb.display_for(KeyAction::Help),
        kb.display_for(KeyAction::ToggleFiles),
        kb.display_for(KeyAction::Save),
        kb.display_for(KeyAction::Quit),
    )
}

#[cfg(test)]
mod tests {
    use super::{breadcrumbs, center_content, fit_center, fit_end, notebook_cell_status};
    use crate::app::App;
    use std::fs;
    use std::path::Path;
    use std::time::Instant;
    use tempfile::tempdir;

    /// Open the executed fixture as `analysis.ipynb` (a notebook tab).
    fn open_executed_notebook(root: &Path) -> App {
        let path = root.join("analysis.ipynb");
        fs::write(
            &path,
            include_str!("../notebook/testdata/lab45_executed.ipynb"),
        )
        .expect("write");
        let mut app = App::new(root.to_path_buf()).expect("app");
        app.open_file(path).expect("open");
        assert!(app.active_tab().expect("tab").is_notebook());
        app
    }

    fn status_at(app: &mut App, row: usize) -> Option<String> {
        let tab = app.active_tab_mut().expect("tab");
        tab.editor
            .move_cursor(ratatui_textarea::CursorMove::Jump(row as u16, 0));
        notebook_cell_status(app.active_tab().expect("tab"))
    }

    fn marker_rows(app: &App) -> Vec<usize> {
        let tab = app.active_tab().expect("tab");
        (0..tab.editor.lines().len())
            .filter(|&r| tab.editor.lines()[r].starts_with("# %%"))
            .collect()
    }

    #[test]
    fn notebook_cell_status_summarizes_the_cursor_cell() {
        let tmp = tempdir().expect("tempdir");
        let mut app = open_executed_notebook(tmp.path());
        let m = marker_rows(&app);
        let at = |app: &mut App, row| status_at(app, row).expect("summary");
        assert_eq!(at(&mut app, m[0] + 1), "cell 1/7 · markdown");
        assert_eq!(at(&mut app, m[1]), "cell 2/7 · [1] · stream");
        assert_eq!(at(&mut app, m[2] + 3), "cell 3/7 · [2] · image/png");
        assert_eq!(at(&mut app, m[3] + 1), "cell 4/7 · [3] · text");
        assert_eq!(at(&mut app, m[4] + 2), "cell 5/7 · [4] · error: KeyError");
        assert_eq!(at(&mut app, m[5] + 3), "cell 6/7 · raw");
        assert_eq!(at(&mut app, m[6] + 1), "cell 7/7 · [ ] · no output");

        // Edited cells: a code cell's outputs are stale.
        for row in [m[1] + 1, m[0] + 1] {
            status_at(&mut app, row);
            let tab = app.active_tab_mut().expect("tab");
            tab.editor.insert_str("# y\n");
        }
        let m = marker_rows(&app);
        assert_eq!(at(&mut app, m[0] + 1), "cell 1/7 · markdown · edited");
        assert_eq!(at(&mut app, m[1] + 1), "cell 2/7 · edited, outputs stale");
        assert_eq!(at(&mut app, m[2] + 1), "cell 3/7 · [2] · image/png");

        // New cell (no token).
        app.notebook_insert_cell_below();
        let row = app.active_tab().expect("tab").editor.cursor().0;
        assert_eq!(at(&mut app, row), "new cell");
    }

    #[test]
    fn notebook_cell_status_is_none_on_a_raw_tab() {
        let tmp = tempdir().expect("tempdir");
        let path = tmp.path().join("a.py");
        fs::write(&path, "# %% #abcdef\nx = 1\n").expect("write");
        let mut app = App::new(tmp.path().to_path_buf()).expect("app");
        app.open_file(path).expect("open");
        assert_eq!(status_at(&mut app, 1), None);
    }

    #[test]
    fn notebook_cell_status_marks_an_added_blank_line_as_edited() {
        let tmp = tempdir().expect("tempdir");
        let mut app = open_executed_notebook(tmp.path());
        let last_marker = *marker_rows(&app).last().expect("marker");
        status_at(&mut app, last_marker + 1);

        // The final cell starts with no body lines. Enter adds one empty body
        // line before the buffer's trailing line, which rebuild saves as a
        // source newline and must therefore count as an edit.
        app.active_tab_mut().expect("tab").editor.insert_newline();

        assert_eq!(
            notebook_cell_status(app.active_tab().expect("tab")),
            Some("cell 7/7 · edited".to_string())
        );
    }

    #[test]
    fn center_content_appends_the_cell_and_keeps_status_priority() {
        let tmp = tempdir().expect("tempdir");
        let mut app = open_executed_notebook(tmp.path());
        let m = marker_rows(&app);
        status_at(&mut app, m[4] + 1);
        app.status.clear();
        let theme = app.active_theme().clone();
        let (text, _) = center_content(&app, &theme);
        assert_eq!(text, "analysis.ipynb › cell 5/7 · [4] · error: KeyError");

        app.status = "Saved".to_string();
        app.status_set_at = Some(Instant::now());
        assert_eq!(center_content(&app, &theme).0, "Saved");
    }

    #[test]
    fn breadcrumbs_join_components_relative_to_root() {
        let root = Path::new("/proj");
        assert_eq!(
            breadcrumbs(root, Path::new("/proj/src/app/input.rs")),
            "src › app › input.rs"
        );
        assert_eq!(breadcrumbs(root, Path::new("/proj/README.md")), "README.md");
        // Outside the root: fall back to the full path components
        assert_eq!(
            breadcrumbs(root, Path::new("/etc/hosts")),
            format!("{} › etc › hosts", std::path::MAIN_SEPARATOR)
        );
    }

    #[test]
    fn fit_center_keeps_tail_and_prefixes_ellipsis() {
        assert_eq!(fit_center("abc", 5), "abc");
        assert_eq!(fit_center("src › app › input.rs", 10), "… input.rs");
        assert_eq!(fit_center("abcdef", 1), "");
        assert_eq!(fit_center("abcdef", 0), "");
        // wide chars count double
        assert_eq!(fit_center("ab日本", 5), "…日本");
        assert_eq!(fit_center("ab日本", 4), "…本");
    }

    #[test]
    fn fit_end_keeps_head_and_appends_ellipsis() {
        assert_eq!(fit_end("abc", 3), "abc");
        assert_eq!(fit_end("lazyide-project", 8), "lazyide…");
        assert_eq!(fit_end("abcdef", 1), "");
        assert_eq!(fit_end("abcdef", 0), "");
        // wide chars count double
        assert_eq!(fit_end("日本ab", 5), "日本…");
        assert_eq!(fit_end("日本ab", 4), "日…");
    }
}
