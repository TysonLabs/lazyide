#[cfg(test)]
mod folding_tests;
#[cfg(test)]
mod gutter_tests;
mod helpers;
#[cfg(test)]
mod layout_tests;
mod overlays;
mod status_bar;

pub(crate) use status_bar::status_bar_rows;

#[cfg(test)]
pub(crate) use helpers::centered_rect;

use std::collections::HashSet;

use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, List, ListItem, Paragraph};
use unicode_width::UnicodeWidthStr;

use crate::app::App;
use crate::lsp_client::LspDiagnostic;
use crate::notebook::is_marker_like;
use crate::syntax::{SyntaxLang, highlight_line};
use crate::tab::{FoldRange, GitLineStatus};
use crate::types::Focus;
use crate::types::PendingAction;
use crate::util::segment_has_selection;
use helpers::{apply_indent_guides, apply_selection_to_spans, clip_spans_by_columns};
use overlays::*;
use status_bar::fit_end;

/// Highlighted spans for one line segment. On a notebook tab a cell marker
/// line draws in the accent colour, bold, so cells stand out; every other
/// line (and every line of a raw tab) uses normal syntax highlighting.
fn line_content_spans(
    segment_text: &str,
    full_line: &str,
    is_notebook: bool,
    lang: SyntaxLang,
    theme: &crate::theme::Theme,
    bracket_depth: u16,
) -> Vec<Span<'static>> {
    if is_notebook && is_marker_like(full_line) {
        let style = Style::default()
            .fg(theme.accent)
            .add_modifier(Modifier::BOLD);
        return vec![Span::styled(segment_text.to_string(), style)];
    }
    let bracket_colors = [theme.bracket_1, theme.bracket_2, theme.bracket_3];
    highlight_line(segment_text, lang, theme, bracket_depth, &bracket_colors).spans
}

/// Style of the dots that mark a folded block, in the editor and the minimap.
fn fold_marker_style(theme: &crate::theme::Theme) -> Style {
    Style::default()
        .fg(theme.bg)
        .bg(theme.accent)
        .add_modifier(Modifier::BOLD)
}

/// Columns of the widest fold marker, `{ ... }`.
pub(crate) const FOLD_MARKER_WIDTH: usize = 7;

/// Marker drawn after a folded header: `{ ... }` for a brace block (it stands
/// in for the header's trailing `{`), ` ...` for any other fold.
fn fold_marker_spans(brace: bool, theme: &crate::theme::Theme) -> Vec<Span<'static>> {
    let mut spans = vec![Span::raw(if brace { "{ " } else { " " })];
    spans.push(Span::styled("...", fold_marker_style(theme)));
    if brace {
        spans.push(Span::raw(" }"));
    }
    spans
}

fn slice_chars(s: &str, start: usize, end: usize) -> String {
    let count = end.saturating_sub(start);
    s.chars().skip(start).take(count).collect()
}

pub(crate) fn draw(app: &mut App, frame: &mut Frame<'_>) {
    // No jump or edit may leave the cursor on a line hidden inside a fold.
    app.reveal_cursor();
    let theme = app.active_theme().clone();
    let size = frame.area();
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        // Slim mode hides the status bar and gives its row to the editor,
        // except while a new status message is shown.
        .constraints([
            Constraint::Min(0),
            Constraint::Length(status_bar::status_bar_rows(app, std::time::Instant::now())),
        ])
        .split(size);
    let (main_area, status_area) = (vertical[0], vertical[1]);
    let (tree_area, editor_area) = if app.files_view_open {
        app.clamp_files_pane_width(main_area.width);
        let main = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Length(app.files_pane_width),
                Constraint::Min(App::MIN_EDITOR_PANE_WIDTH),
            ])
            .split(main_area);
        // The divider is the editor column's first cell, drawn as the tree's
        // right border.
        app.divider_rect = Rect::new(main[1].x, main[1].y, 1, main[1].height);
        (Some(main[0]), main[1])
    } else {
        app.divider_rect = Rect::default();
        (None, main_area)
    };
    app.tree_rect = tree_area.unwrap_or_default();

    // The tree's border shows focus; the editor has no border.
    let tree_border = if app.focus == Focus::Tree && app.files_view_open {
        theme.accent
    } else {
        theme.border
    };

    if let Some(tree_area) = tree_area {
        let tree_items: Vec<ListItem> = app
            .tree
            .iter()
            .map(|item| {
                let indent = "  ".repeat(item.depth);
                let icon = if item.is_dir {
                    if item.expanded { "▾ " } else { "▸ " }
                } else {
                    "· "
                };
                let style = if item.is_dir {
                    Style::default()
                        .fg(theme.accent)
                        .add_modifier(Modifier::BOLD)
                } else {
                    let fg = match app.git_file_statuses.get(&item.path) {
                        Some(crate::tab::GitFileStatus::Modified) => theme.git_modified,
                        Some(crate::tab::GitFileStatus::Added) => theme.git_added,
                        Some(crate::tab::GitFileStatus::Untracked) => theme.fg_muted,
                        None => theme.fg,
                    };
                    Style::default().fg(fg)
                };
                ListItem::new(Line::from(Span::styled(
                    format!("{indent}{icon}{}", item.name),
                    style,
                )))
            })
            .collect();
        app.tree_state.select(Some(app.selected));
        // Header: the project folder name, or "Files" in slim mode. The name
        // is cut to the cells between the left corner and the [+][-] buttons.
        const BTN_WIDTH: u16 = 6; // "[+][-]"
        let name = match app.root.file_name() {
            Some(name) if !app.slim_mode => name.to_string_lossy().into_owned(),
            _ => "Files".to_string(),
        };
        // 1 corner + 2 spaces around the name + buttons + 1 cell right of them.
        let name_width = usize::from(tree_area.width.saturating_sub(BTN_WIDTH + 4));
        let name = fit_end(&name, name_width);
        let title = if name.is_empty() {
            String::new()
        } else {
            format!(" {name} ")
        };
        let tree = List::new(tree_items)
            .highlight_style(
                Style::default()
                    .fg(theme.fg)
                    .bg(theme.selection)
                    .add_modifier(Modifier::BOLD),
            )
            .block(
                Block::default()
                    .title(title)
                    .borders(Borders::TOP | Borders::LEFT)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(tree_border))
                    .style(Style::default().bg(theme.bg_alt).fg(theme.fg)),
            );
        frame.render_stateful_widget(tree, tree_area, &mut app.tree_state);
        // Render [+][-] buttons right-aligned in the header row, one cell
        // from the right edge. Skipped when the pane cannot hold them.
        app.tree_expand_btn_rect = Rect::default();
        app.tree_collapse_btn_rect = Rect::default();
        if tree_area.width > BTN_WIDTH + 1 && tree_area.height > 0 {
            let btn_x = tree_area.right().saturating_sub(BTN_WIDTH + 1);
            let btn_y = tree_area.y;
            app.tree_expand_btn_rect = Rect::new(btn_x, btn_y, 3, 1);
            app.tree_collapse_btn_rect = Rect::new(btn_x + 3, btn_y, 3, 1);
            let btns = Paragraph::new(Line::from(vec![
                Span::styled("[+]", Style::default().fg(theme.accent)),
                Span::styled("[-]", Style::default().fg(theme.accent)),
            ]));
            frame.render_widget(btns, Rect::new(btn_x, btn_y, BTN_WIDTH, 1));
        }
    }

    // Each pane: a tab row, then the code. No border around the code.
    app.editor_column_rect = editor_area;
    match app.split {
        None => render_editor_pane(app, frame, editor_area, true, &theme),
        Some(_) => {
            let (first, second, divider) = app.pane_layout(editor_area);
            app.split_divider_rect = divider;
            let (focused_rect, other_rect) = if app.focused_pane_first {
                (first, second)
            } else {
                (second, first)
            };
            render_editor_pane(app, frame, focused_rect, true, &theme);
            // Draw the other pane through the same path by swapping its state in.
            app.swap_pane_state();
            render_editor_pane(app, frame, other_rect, false, &theme);
            app.swap_pane_state();
            // The panes have no borders, so draw the drag handle between them.
            let sym = match app.split {
                Some(crate::app::SplitDirection::Horizontal) => "─",
                _ => "│",
            };
            let style = Style::default().fg(theme.border).bg(theme.bg_alt);
            let buf = frame.buffer_mut();
            for pos in divider.positions() {
                buf[pos].set_symbol(sym).set_style(style);
            }
        }
    }
    if app.files_view_open && app.divider_rect.width > 0 {
        // Draw the divider column as the tree's right border, in the tree's
        // focus color.
        let d = app.divider_rect;
        let style = Style::default().fg(tree_border).bg(theme.bg_alt);
        let buf = frame.buffer_mut();
        for y in d.y..d.bottom() {
            let sym = if y == d.y { "╮" } else { "│" };
            buf[(d.x, y)].set_symbol(sym).set_style(style);
        }
    }

    // In slim mode with no new message `status_area` is empty and nothing is
    // drawn.
    status_bar::render_status_bar(app, frame, status_area);

    if app.menu_open {
        render_menu(app, frame);
    }
    if app.file_picker_open {
        render_file_picker(app, frame);
    }
    if app.theme_browser_open {
        render_theme_browser(app, frame);
    }
    if app.search_results.open {
        render_search_results(app, frame);
    }
    if app.diff_view.open {
        render_diff_view(app, frame);
    }
    if app.completion.open {
        render_completion_popup(app, frame);
    }
    if app.help_open {
        render_help(app, frame);
    }
    if app.keybind_editor.open {
        render_keybind_editor(app, frame);
    }
    if app.context_menu.open {
        render_context_menu(app, frame);
    }
    if app.editor_context_menu_open {
        render_editor_context_menu(app, frame);
    }
    if app
        .prompt
        .as_ref()
        .is_some_and(|p| !matches!(p.mode, crate::types::PromptMode::SaveUntitled { .. }))
    {
        render_prompt(app, frame);
    }
    if matches!(app.pending, PendingAction::ClosePrompt) {
        render_close_prompt(app, frame);
    }
    if matches!(app.pending, PendingAction::Delete(_)) {
        render_delete_prompt(app, frame);
    }
    if matches!(app.pending, PendingAction::NotebookReformat { .. }) {
        render_notebook_reformat_prompt(app, frame);
    }
    if app.active_tab().is_some_and(|t| t.conflict_prompt_open) {
        render_conflict_prompt(app, frame);
    }
    if app.active_tab().is_some_and(|t| t.recovery_prompt_open) {
        render_recovery_prompt(app, frame);
    }
}

/// One-row tab strip. Column 0 is left blank so labels line up with the
/// editor's left border (or the shared divider) below it.
fn render_tab_bar(app: &mut App, frame: &mut Frame<'_>, area: Rect, theme: &crate::theme::Theme) {
    app.tab_rects.clear();
    let base = Style::default().bg(theme.bg_alt);
    let mut spans: Vec<Span> = vec![Span::styled(" ", base)];
    let mut x = area.x.saturating_add(1);
    if app.tabs.is_empty() {
        spans.push(Span::styled(" Working View", base.fg(theme.fg_muted)));
    }
    for (i, tab) in app.tabs.iter().enumerate() {
        let fname = if tab.untitled {
            "Untitled".to_string()
        } else {
            tab.path
                .file_name()
                .map(|f| f.to_string_lossy().to_string())
                .unwrap_or_else(|| "untitled".to_string())
        };
        let marker = if tab.dirty { "● " } else { "" };
        let name_text = format!(" {marker}{fname} ");
        let close_text = "× ";
        let active = i == app.active_tab;
        let mut name_style = if active {
            base.fg(theme.accent)
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
        } else {
            base.fg(theme.fg_muted)
        };
        if tab.is_preview {
            name_style = name_style.add_modifier(Modifier::ITALIC);
        }
        let close_style = if active {
            base.fg(theme.accent)
        } else {
            base.fg(theme.fg_muted)
        };
        let name_w = name_text.width() as u16;
        let close_w = close_text.width() as u16;
        app.tab_rects.push((
            Rect::new(x, area.y, name_w, 1),
            Rect::new(x.saturating_add(name_w), area.y, close_w, 1),
        ));
        spans.push(Span::styled(name_text, name_style));
        spans.push(Span::styled(close_text, close_style));
        spans.push(Span::styled(" ", base));
        x = x.saturating_add(name_w + close_w + 1);
    }
    frame.render_widget(Paragraph::new(Line::from(spans)).style(base), area);
}

/// Render one editor pane (tab row + borderless editor) into `editor_area`,
/// reading the focused pane's state from `app`. When `focused` is false the
/// cursor and inline completion are suppressed.
fn render_editor_pane(
    app: &mut App,
    frame: &mut Frame<'_>,
    editor_area: Rect,
    focused: bool,
    theme: &crate::theme::Theme,
) {
    let editor_column = editor_area;
    let tab_height = editor_column.height.min(1);
    let tab_row = Rect::new(
        editor_column.x,
        editor_column.y,
        editor_column.width,
        tab_height,
    );
    let editor_area = Rect::new(
        editor_column.x,
        editor_column.y.saturating_add(tab_height),
        editor_column.width,
        editor_column.height.saturating_sub(tab_height),
    );
    app.tab_bar_rect = tab_row;
    // In slim mode a new status message takes the editor's last row. If the
    // cursor was on that row, scroll one row so it stays on screen.
    let lost_last_row =
        focused && app.slim_mode && app.editor_rect.height == editor_area.height + 1;
    app.editor_rect = editor_area;
    if lost_last_row && let Some(cursor) = app.active_tab().map(|t| t.editor.cursor()) {
        let cursor_vis = app.visible_index_of_source_position(cursor.0, cursor.1);
        if let Some(tab) = app.active_tab_mut()
            && cursor_vis == tab.editor_scroll_row + editor_area.height as usize
        {
            tab.editor_scroll_row += 1;
        }
    }
    render_tab_bar(app, frame, tab_row, theme);

    // Fill the whole pane: its first column (divider or margin) and the gap
    // before the minimap are not part of `inner`.
    let editor_block = Block::default().style(Style::default().bg(theme.bg).fg(theme.fg));
    frame.render_widget(Clear, editor_area);
    frame.render_widget(editor_block, editor_area);
    let inner = app.editor_inner_rect();

    let (gutter_width, number_width, gutter_markers) = app.gutter_layout();
    let wrap_width = inner.width.saturating_sub(gutter_width) as usize;
    if app.wrap_width_cache != wrap_width {
        app.wrap_width_cache = wrap_width;
        if app.word_wrap {
            // Debounce: schedule a rebuild for all tabs after resizing settles.
            // Rebuild the active tab immediately so the current view stays correct.
            app.wrap_rebuild_deadline =
                Some(std::time::Instant::now() + std::time::Duration::from_millis(80));
            app.rebuild_visible_rows();
        }
    }
    let lang = app.active_syntax_lang();
    let is_notebook = app.active_tab().is_some_and(|t| t.is_notebook());
    let visible_rows = inner.height as usize;
    if app
        .active_tab()
        .is_some_and(|t| t.visible_rows_map.is_empty())
    {
        app.rebuild_visible_rows();
    }
    // Extract scalar values; all tab data is referenced directly via the tab index
    // to avoid expensive per-frame clones.
    let tab_idx = app.active_tab;
    let has_tab = tab_idx < app.tabs.len();
    let (start_row, selection, cursor_row, cursor_col, scroll_col) = if has_tab {
        let tab = &app.tabs[tab_idx];
        let sr = tab
            .editor_scroll_row
            .min(tab.visible_rows_map.len().saturating_sub(1));
        (
            sr,
            tab.editor.selection_range(),
            tab.editor.cursor().0,
            tab.editor.cursor().1,
            tab.editor_scroll_col,
        )
    } else {
        (0, None, 0, 0, 0)
    };
    // Provide empty fallbacks for the no-tab case
    let empty_lines: Vec<String> = vec![String::new()];
    let empty_diagnostics: Vec<LspDiagnostic> = Vec::new();
    let empty_fold_ranges: Vec<FoldRange> = Vec::new();
    let empty_folded_starts: HashSet<usize> = HashSet::new();
    let empty_visible_rows: Vec<usize> = vec![0usize];
    let empty_visible_row_starts: Vec<usize> = vec![0usize];
    let empty_visible_row_ends: Vec<usize> = vec![0usize];
    let empty_bracket_depths: Vec<u16> = Vec::new();
    let empty_git_line_status: Vec<GitLineStatus> = Vec::new();
    let lines_ref: &[String] = if has_tab {
        app.tabs[tab_idx].editor.lines()
    } else {
        &empty_lines
    };
    let diagnostics_ref: &[LspDiagnostic] = if has_tab {
        &app.tabs[tab_idx].diagnostics
    } else {
        &empty_diagnostics
    };
    let fold_ranges_ref: &[FoldRange] = if has_tab {
        &app.tabs[tab_idx].fold_ranges
    } else {
        &empty_fold_ranges
    };
    let folded_starts_ref: &HashSet<usize> = if has_tab {
        &app.tabs[tab_idx].folded_starts
    } else {
        &empty_folded_starts
    };
    let visible_rows_map_ref: &[usize] = if has_tab {
        &app.tabs[tab_idx].visible_rows_map
    } else {
        &empty_visible_rows
    };
    let visible_row_starts_ref: &[usize] = if has_tab {
        &app.tabs[tab_idx].visible_row_starts
    } else {
        &empty_visible_row_starts
    };
    let visible_row_ends_ref: &[usize] = if has_tab {
        &app.tabs[tab_idx].visible_row_ends
    } else {
        &empty_visible_row_ends
    };
    let bracket_depths_ref: &[u16] = if has_tab {
        &app.tabs[tab_idx].bracket_depths
    } else {
        &empty_bracket_depths
    };
    let git_line_status_ref: &[GitLineStatus] = if has_tab {
        &app.tabs[tab_idx].git_line_status
    } else {
        &empty_git_line_status
    };
    let inner_w = inner.width as usize;
    let blank_line = Line::from(Span::styled(
        " ".repeat(inner_w),
        Style::default().bg(theme.bg),
    ));
    // Precompute indent depths for visible rows (for indent guides)
    let indent_depths: Vec<usize> = {
        let total = lines_ref.len();
        let mut depths = vec![0usize; total];
        let mut is_blank = vec![false; total];
        // First pass: compute depth for non-blank lines, mark blanks
        for i in 0..total {
            let line = &lines_ref[i];
            let expanded = line.replace('\t', "    ");
            let leading = expanded.len() - expanded.trim_start_matches(' ').len();
            if expanded.trim().is_empty() {
                is_blank[i] = true;
                depths[i] = 0;
            } else {
                depths[i] = leading / 4;
            }
        }
        // O(n) two-pass for blank lines: propagate nearest non-blank above/below
        let mut above_depth = vec![0usize; total];
        let mut last = 0usize;
        for i in 0..total {
            if !is_blank[i] {
                last = depths[i];
            }
            above_depth[i] = last;
        }
        let mut below_depth = vec![0usize; total];
        last = 0;
        for i in (0..total).rev() {
            if !is_blank[i] {
                last = depths[i];
            }
            below_depth[i] = last;
        }
        for i in 0..total {
            if is_blank[i] {
                depths[i] = above_depth[i].min(below_depth[i]);
            }
        }
        depths
    };
    let guide_style = Style::default().fg(theme.fg_muted);

    let mut lines_out: Vec<Line> = Vec::with_capacity(visible_rows);
    for visual_row in 0..visible_rows {
        let visible_idx = start_row + visual_row;
        let Some(&row) = visible_rows_map_ref.get(visible_idx) else {
            lines_out.push(blank_line.clone());
            continue;
        };
        let seg_start = visible_row_starts_ref
            .get(visible_idx)
            .copied()
            .unwrap_or(0);
        let seg_end = visible_row_ends_ref
            .get(visible_idx)
            .copied()
            .unwrap_or(seg_start);
        let is_first_segment = seg_start == 0;
        if row >= lines_ref.len() {
            lines_out.push(blank_line.clone());
            continue;
        }
        let mut spans = Vec::new();
        let line_num = if is_first_segment {
            format!("{:>1$}", row + 1, number_width as usize)
        } else {
            " ".repeat(number_width as usize)
        };
        let line_num_style = if row == cursor_row {
            Style::default().fg(theme.accent)
        } else {
            Style::default().fg(theme.fg_muted)
        };
        spans.push(Span::styled(line_num, line_num_style));

        let fold_indicator = if is_first_segment {
            if let Some(fr) = fold_ranges_ref.iter().find(|fr| fr.start_line == row) {
                if folded_starts_ref.contains(&fr.start_line) {
                    "▸ "
                } else {
                    "▾ "
                }
            } else {
                "  "
            }
        } else {
            "↪ "
        };
        spans.push(Span::styled(
            fold_indicator,
            Style::default()
                .fg(theme.fg_muted)
                .add_modifier(Modifier::BOLD),
        ));

        let diag_for_row = diagnostics_ref.iter().find(|d| d.line == row + 1);
        if is_first_segment {
            if let Some(diag) = diag_for_row {
                let color = match diag.severity.as_str() {
                    "error" => Color::Red,
                    "warning" => Color::Yellow,
                    "info" => Color::Cyan,
                    _ => Color::Blue,
                };
                spans.push(Span::styled("●", Style::default().fg(color)));
            } else {
                spans.push(Span::raw(" "));
            }
        } else {
            spans.push(Span::raw(" "));
        }
        let git_status = if is_first_segment {
            git_line_status_ref
                .get(row)
                .copied()
                .unwrap_or(GitLineStatus::None)
        } else {
            GitLineStatus::None
        };
        match git_status {
            GitLineStatus::Added => {
                spans.push(Span::styled("+", Style::default().fg(theme.git_added)));
            }
            GitLineStatus::Modified => {
                spans.push(Span::styled("~", Style::default().fg(theme.git_modified)));
            }
            GitLineStatus::Deleted => {
                spans.push(Span::styled("-", Style::default().fg(theme.git_deleted)));
            }
            GitLineStatus::None => {
                spans.push(Span::raw(" "));
            }
        }
        if !gutter_markers {
            // Narrow gutter: line number only.
            spans.truncate(1);
        }
        // Gutter separator, then one space before the code.
        spans.push(Span::styled("│", Style::default().fg(theme.border)));
        spans.push(Span::raw(" "));
        let mut segment_text =
            slice_chars(&lines_ref[row], seg_start, seg_end).replace('\t', "    ");
        // A folded header shows a marker after its last segment. The marker
        // takes the place of a trailing `{`, so a brace block reads `{ ... }`.
        let fold_marker = if seg_end == lines_ref[row].chars().count()
            && folded_starts_ref.contains(&row)
            && let Some(end_line) = fold_ranges_ref
                .iter()
                .filter(|fr| fr.start_line == row)
                .map(|fr| fr.end_line)
                .max()
        {
            // A brace block: the header ends with `{` and the last hidden
            // line starts with `}`. An indentation fold whose body merely ends
            // with a nested `}` keeps the plain marker.
            let text_len = segment_text.trim_end().len();
            let brace = segment_text[..text_len].ends_with('{')
                && lines_ref
                    .get(end_line)
                    .is_some_and(|l| l.trim_start().starts_with('}'));
            if brace {
                segment_text.truncate(text_len - 1);
            }
            fold_marker_spans(brace, theme)
        } else {
            Vec::new()
        };
        let bd = bracket_depths_ref.get(row).copied().unwrap_or(0);
        let hl_spans =
            line_content_spans(&segment_text, &lines_ref[row], is_notebook, lang, theme, bd);
        let guide_depth = indent_depths.get(row).copied().unwrap_or(0);
        let content_spans = if is_first_segment {
            apply_indent_guides(hl_spans, guide_depth, guide_style)
        } else {
            hl_spans
        };
        let content_width = inner_w.saturating_sub(gutter_width as usize);
        // Keep room for the fold marker: the text is cut short so the marker
        // stays on screen with a long header and at any horizontal scroll.
        let fold_marker = clip_spans_by_columns(fold_marker, 0, content_width);
        let marker_width: usize = fold_marker.iter().map(|s| s.content.chars().count()).sum();
        let text_width = content_width - marker_width;
        let content_spans = if !app.word_wrap {
            clip_spans_by_columns(content_spans, scroll_col, text_width)
        } else if marker_width > 0 {
            clip_spans_by_columns(content_spans, 0, text_width)
        } else {
            content_spans
        };
        // Apply character-level selection highlighting to content spans
        let (content_spans, sel_extends_to_eol) =
            if segment_has_selection(row, seg_start, seg_end, selection) {
                let Some(((mut sr, mut sc), (mut er, mut ec))) = selection else {
                    unreachable!()
                };
                if (sr, sc) > (er, ec) {
                    std::mem::swap(&mut sr, &mut er);
                    std::mem::swap(&mut sc, &mut ec);
                }
                let sel_start_col = if row == sr { sc } else { 0 };
                let sel_end_col = if row == er { ec } else { usize::MAX };
                // Clamp to segment boundaries
                let clamped_start = sel_start_col.max(seg_start).min(seg_end);
                let clamped_end = sel_end_col.min(seg_end).max(seg_start);
                // Convert original char positions to display columns (tab=4 cols)
                let orig_chars: Vec<char> = lines_ref[row]
                    .chars()
                    .skip(seg_start)
                    .take(seg_end - seg_start)
                    .collect();
                let char_to_display = |n: usize| -> usize {
                    orig_chars.iter().take(n).fold(0, |acc, ch| {
                        acc + if *ch == '\t' {
                            4
                        } else {
                            unicode_width::UnicodeWidthChar::width(*ch).unwrap_or(0)
                        }
                    })
                };
                let display_start = char_to_display(clamped_start - seg_start);
                let display_end = if sel_end_col >= seg_end {
                    char_to_display(orig_chars.len())
                } else {
                    char_to_display(clamped_end - seg_start)
                };
                let effective_scroll = if !app.word_wrap { scroll_col } else { 0 };
                let clipped_start = display_start.saturating_sub(effective_scroll);
                let clipped_end = display_end.saturating_sub(effective_scroll);
                let sel_style = Style::default().bg(theme.selection);
                (
                    apply_selection_to_spans(content_spans, clipped_start, clipped_end, sel_style),
                    sel_end_col >= seg_end,
                )
            } else {
                (content_spans, false)
            };
        spans.extend(content_spans);
        spans.extend(fold_marker.into_iter().map(|s| {
            if sel_extends_to_eol && s.style.bg.is_none() {
                s.patch_style(Style::default().bg(theme.selection))
            } else {
                s
            }
        }));
        // Pad line to full width so stale characters from previous frame are overwritten
        let used: usize = spans.iter().map(|s| s.content.chars().count()).sum();
        if used < inner_w {
            let pad_bg = if sel_extends_to_eol {
                theme.selection
            } else {
                theme.bg
            };
            spans.push(Span::styled(
                " ".repeat(inner_w - used),
                Style::default().bg(pad_bg),
            ));
        }
        let hl = Line::from(spans);
        let hl = if diagnostics_ref
            .iter()
            .any(|d| d.line == row + 1 && d.severity == "error")
        {
            hl.patch_style(Style::default().add_modifier(Modifier::UNDERLINED))
        } else {
            hl
        };
        let line_len_chars = lines_ref[row].chars().count();
        let cursor_on_segment = row == cursor_row
            && cursor_col >= seg_start
            && (cursor_col < seg_end || (cursor_col == seg_end && seg_end == line_len_chars));
        let has_selection = segment_has_selection(row, seg_start, seg_end, selection);
        let hl = if cursor_on_segment && !has_selection {
            hl.patch_style(Style::default().bg(theme.bg_alt))
        } else {
            hl
        };
        lines_out.push(hl);
    }
    let editor_text = Paragraph::new(lines_out).style(Style::default().bg(theme.bg).fg(theme.fg));
    frame.render_widget(editor_text, inner);
    // Resize handle on the gutter line: under the pointer, or on the
    // pointer's row while the line is dragged.
    let handle_x = inner.x + gutter_width - 2;
    if let Some((x, y)) = app.mouse_pos
        && (inner.y..inner.bottom()).contains(&y)
        && handle_x < inner.right()
        && if app.gutter_resizing.is_some() {
            focused
        } else {
            x == handle_x
        }
    {
        frame.buffer_mut()[(handle_x, y)]
            .set_symbol("↔")
            .set_fg(theme.accent);
    }
    if let Some(mm) = app.minimap_rect() {
        render_minimap(
            frame,
            mm,
            theme,
            lines_ref,
            visible_rows_map_ref,
            folded_starts_ref,
            start_row,
            visible_rows,
            cursor_row,
            has_tab,
        );
    }
    if focused && app.focus == Focus::Editor && has_tab {
        let cursor_visible = app.visible_index_of_source_position(cursor_row, cursor_col);
        let cursor_y = cursor_visible.saturating_sub(start_row);
        if cursor_y < visible_rows {
            let seg_start = visible_row_starts_ref
                .get(cursor_visible)
                .copied()
                .unwrap_or(0);
            let seg_end = visible_row_ends_ref
                .get(cursor_visible)
                .copied()
                .unwrap_or(seg_start);
            let max_x = inner.width.saturating_sub(1).saturating_sub(gutter_width) as usize;
            let logical_x = cursor_col
                .clamp(seg_start, seg_end)
                .saturating_sub(seg_start);
            // When not wrapping, compute display-width offset for cursor and
            // subtract the horizontal scroll so it renders at the right screen column.
            let logical_x = if !app.word_wrap {
                // Compute display-width of chars before cursor on this line
                let line_chars: Vec<char> = lines_ref
                    .get(cursor_row)
                    .map(|l| l.replace('\t', "    ").chars().collect())
                    .unwrap_or_default();
                let mut dw = 0usize;
                for &ch in &line_chars[..cursor_col.min(line_chars.len())] {
                    dw += unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
                }
                dw.saturating_sub(scroll_col)
            } else {
                logical_x
            };
            let cursor_x = logical_x.min(max_x);
            // If cursor would be off-screen horizontally (scrolled past), skip rendering
            if !app.word_wrap && cursor_x > max_x {
                // cursor off-screen — don't render
            } else if let Some(ghost) = app.completion.ghost.as_ref()
                && !ghost.is_empty()
                && (cursor_x as u16 + gutter_width) < inner.width.saturating_sub(1)
            {
                let ghost_area = Rect::new(
                    inner
                        .x
                        .saturating_add(gutter_width)
                        .saturating_add(cursor_x as u16),
                    inner.y.saturating_add(cursor_y as u16),
                    inner
                        .width
                        .saturating_sub(gutter_width)
                        .saturating_sub(cursor_x as u16),
                    1,
                );
                let ghost_span = Span::styled(ghost.clone(), Style::default().fg(theme.fg_muted));
                frame.render_widget(Paragraph::new(Line::from(vec![ghost_span])), ghost_area);
            }
            frame.set_cursor_position((
                inner
                    .x
                    .saturating_add(gutter_width)
                    .saturating_add(cursor_x as u16),
                inner.y.saturating_add(cursor_y as u16),
            ));
        }
    }
}

/// Condensed overview of the whole file: one bar per row, its length
/// proportional to the longest line it summarizes. Rows covering the visible
/// viewport get a lighter background; the cursor's row is accented.
#[allow(clippy::too_many_arguments)]
fn render_minimap(
    frame: &mut Frame<'_>,
    area: Rect,
    theme: &crate::theme::Theme,
    lines: &[String],
    visible_rows_map: &[usize],
    folded_starts: &HashSet<usize>,
    start_row: usize,
    viewport_rows: usize,
    cursor_row: usize,
    has_tab: bool,
) {
    use crate::minimap::{bar_width, lines_per_row, max_len_in};

    let height = area.height as usize;
    let width = area.width as usize;
    if height == 0 || width == 0 {
        return;
    }
    // editor_inner_rect already leaves a one-column gap before this rect.
    let bar_cols = width;
    let total = if has_tab { lines.len() } else { 0 };
    let lpr = lines_per_row(total, height);
    // Viewport in source lines → minimap rows.
    let first_line = visible_rows_map.get(start_row).copied().unwrap_or(0);
    let last_idx = (start_row + viewport_rows)
        .saturating_sub(1)
        .min(visible_rows_map.len().saturating_sub(1));
    let last_line = visible_rows_map
        .get(last_idx)
        .copied()
        .unwrap_or(first_line);
    let (vp_start, vp_end) = (first_line / lpr, last_line / lpr);
    let cursor_mm_row = cursor_row / lpr;

    let mut out: Vec<Line> = Vec::with_capacity(height);
    for r in 0..height {
        let (from, to) = (r * lpr, (r + 1) * lpr);
        let in_view = has_tab && r >= vp_start && r <= vp_end;
        let row_bg = if in_view { theme.bg_alt } else { theme.bg };
        let len = if from < total {
            max_len_in(lines, from, to)
        } else {
            0
        };
        let w = bar_width(len, bar_cols);
        let bar_fg = if has_tab && r == cursor_mm_row {
            theme.accent
        } else if in_view {
            theme.fg_muted
        } else {
            theme.border
        };
        let base = Style::default().bg(row_bg);
        // A row that holds a folded header shows the fold dots, not a bar.
        let folded_here = folded_starts
            .iter()
            .any(|s| (from..to).contains(s) && visible_rows_map.binary_search(s).is_ok());
        if folded_here {
            let dots = bar_cols.min(3);
            out.push(Line::from(vec![
                Span::styled(".".repeat(dots), fold_marker_style(theme)),
                Span::styled(" ".repeat(bar_cols - dots), base),
            ]));
            continue;
        }
        out.push(Line::from(vec![
            Span::styled("━".repeat(w), base.fg(bar_fg)),
            Span::styled(" ".repeat(bar_cols - w), base),
        ]));
    }
    frame.render_widget(Paragraph::new(out), area);
}

#[cfg(test)]
mod tests {
    use super::line_content_spans;
    use crate::syntax::{SyntaxLang, highlight_line};
    use ratatui::style::Modifier;

    fn theme() -> crate::theme::Theme {
        let tmp = tempfile::tempdir().expect("tempdir");
        let app = crate::app::App::new(tmp.path().to_path_buf()).expect("app");
        app.active_theme().clone()
    }

    #[test]
    fn notebook_marker_line_renders_accent_bold() {
        let theme = theme();
        let line = "# %% [markdown] #abc123";
        let spans = line_content_spans(line, line, true, SyntaxLang::Python, &theme, 0);
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].content, line);
        assert_eq!(spans[0].style.fg, Some(theme.accent));
        assert!(spans[0].style.add_modifier.contains(Modifier::BOLD));
    }

    #[test]
    fn raw_tab_marker_line_and_notebook_code_line_use_syntax_highlight() {
        let theme = theme();
        let bc = [theme.bracket_1, theme.bracket_2, theme.bracket_3];
        for (line, is_notebook) in [("# %%", false), ("x = f(1)  # %%", true)] {
            let got = line_content_spans(line, line, is_notebook, SyntaxLang::Python, &theme, 0);
            let want = highlight_line(line, SyntaxLang::Python, &theme, 0, &bc).spans;
            assert_eq!(got, want, "{line}");
        }
    }
}
