use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    List, ListItem, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState, Wrap,
};

use crate::app::App;
use crate::keybinds::KeyAction;
use crate::types::PendingAction;
use crate::util::{
    command_action_label, context_actions, context_label, editor_context_actions,
    editor_context_label, primary_mod_label, relative_path, to_u16_saturating,
};
use unicode_width::UnicodeWidthStr;

use super::helpers::{
    centered_rect, clear_with_shadow, fit_tail, help_keybind_line, list_item_style,
    render_scroll_list, themed_block,
};

pub(crate) fn render_menu(app: &mut App, frame: &mut Frame<'_>) {
    let theme = app.active_theme().clone();
    let area = centered_rect(62, 62, frame.area());
    app.menu_rect = area;
    clear_with_shadow(frame, area, &theme);
    let block = themed_block(&theme).title("Command Palette");
    let inner = block.inner(area);
    frame.render_widget(block, area);
    // The query stays on the first row; the commands scroll below it.
    let (query_area, list_area) = split_top_rows(inner, 1);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("Query: ", Style::default().fg(theme.fg_muted)),
            Span::styled(app.menu_query.clone(), Style::default().fg(theme.fg)),
        ])),
        query_area,
    );
    let (items, selected): (Vec<ListItem>, _) = if app.menu_results.is_empty() {
        let none = Span::styled("No commands", Style::default().fg(theme.fg_muted));
        (vec![ListItem::new(Line::from(none))], None)
    } else {
        let items = app
            .menu_results
            .iter()
            .enumerate()
            .map(|(idx, action)| {
                ListItem::new(Line::from(Span::styled(
                    command_action_label(*action),
                    list_item_style(idx == app.menu_index, &theme),
                )))
            })
            .collect();
        (items, Some(app.menu_index))
    };
    render_scroll_list(
        frame,
        items,
        list_area,
        &mut app.menu_list,
        selected,
        &theme,
    );
}

/// `area` split into its first `rows` rows and the rest.
fn split_top_rows(area: Rect, rows: u16) -> (Rect, Rect) {
    let top = rows.min(area.height);
    (
        Rect::new(area.x, area.y, area.width, top),
        Rect::new(area.x, area.y + top, area.width, area.height - top),
    )
}

pub(crate) fn render_theme_browser(app: &mut App, frame: &mut Frame<'_>) {
    let theme = app.active_theme().clone();
    let area = centered_rect(62, 70, frame.area());
    app.theme_browser_rect = area;
    clear_with_shadow(frame, area, &theme);
    let list_items: Vec<ListItem> = app
        .themes
        .iter()
        .enumerate()
        .map(|(idx, t)| {
            let label = format!("{} [{}]", t.name, t.theme_type);
            let style = if idx == app.theme_index {
                list_item_style(true, &theme)
            } else {
                list_item_style(false, &theme)
            };
            ListItem::new(Line::from(Span::styled(label, style)))
        })
        .collect();
    let block = themed_block(&theme).title("Theme Picker (Live Preview)");
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let selected = Some(app.theme_index);
    render_scroll_list(
        frame,
        list_items,
        inner,
        &mut app.theme_list,
        selected,
        &theme,
    );
}

pub(crate) fn render_file_picker(app: &mut App, frame: &mut Frame<'_>) {
    let theme = app.active_theme().clone();
    let area = centered_rect(72, 65, frame.area());
    app.file_picker_rect = area;
    clear_with_shadow(frame, area, &theme);
    let block = themed_block(&theme)
        .title(format!(
            "Quick Open ({})",
            app.keybinds.display_for(KeyAction::QuickOpen)
        ))
        .style(Style::default().fg(theme.fg).bg(theme.bg_alt));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    // Query row, one blank row, then the results.
    let (query_area, list_area) = split_top_rows(inner, 2);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("Query: ", Style::default().fg(theme.fg_muted)),
            Span::styled(app.file_picker_query.clone(), Style::default().fg(theme.fg)),
        ])),
        query_area,
    );
    let (items, selected): (Vec<ListItem>, _) = if app.file_picker_results.is_empty() {
        let none = Span::styled("No matching files", Style::default().fg(theme.fg_muted));
        (vec![ListItem::new(Line::from(none))], None)
    } else {
        let width = list_area.width as usize;
        let items = app
            .file_picker_results
            .iter()
            .enumerate()
            .map(|(idx, path)| {
                let rel = relative_path(&app.root, path).display().to_string();
                ListItem::new(Line::from(Span::styled(
                    // A long path keeps its end, so the file name stays visible.
                    fit_tail(&rel, width),
                    list_item_style(idx == app.file_picker_index, &theme),
                )))
            })
            .collect();
        (items, Some(app.file_picker_index))
    };
    render_scroll_list(
        frame,
        items,
        list_area,
        &mut app.file_picker_list,
        selected,
        &theme,
    );
}

pub(crate) fn render_search_results(app: &mut App, frame: &mut Frame<'_>) {
    let theme = app.active_theme().clone();
    let area = centered_rect(78, 72, frame.area());
    app.search_results_rect = area;
    clear_with_shadow(frame, area, &theme);
    let list_items: Vec<ListItem> = if app.search_results.results.is_empty() {
        vec![ListItem::new(Line::from("No results"))]
    } else {
        app.search_results
            .results
            .iter()
            .enumerate()
            .map(|(idx, hit)| {
                let rel = relative_path(&app.root, &hit.path);
                let label = format!("{}:{}  {}", rel.display(), hit.line, hit.preview);
                let style = if idx == app.search_results.index {
                    list_item_style(true, &theme)
                } else {
                    list_item_style(false, &theme)
                };
                ListItem::new(Line::from(Span::styled(label, style)))
            })
            .collect()
    };
    let title = format!("Search Results: {}", app.search_results.query);
    let block = themed_block(&theme).title(title);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let selected = (!app.search_results.results.is_empty()).then_some(app.search_results.index);
    render_scroll_list(
        frame,
        list_items,
        inner,
        &mut app.search_results_list,
        selected,
        &theme,
    );
}

pub(crate) fn render_completion_popup(app: &mut App, frame: &mut Frame<'_>) {
    let theme = app.active_theme().clone();
    let width = 56;
    let visible = app.completion.items.len().min(10);
    let height = visible as u16 + 2;
    let max_x = frame.area().width.saturating_sub(width);
    let max_y = frame.area().height.saturating_sub(height);
    let x = app.editor_rect.x.saturating_add(3).min(max_x);
    let y = app.editor_rect.y.saturating_add(2).min(max_y);
    let area = Rect::new(x, y, width, height);
    app.completion.rect = area;
    clear_with_shadow(frame, area, &theme);
    let list_items: Vec<ListItem> = app
        .completion
        .items
        .iter()
        .take(10)
        .enumerate()
        .map(|(idx, item)| {
            let label = if let Some(detail) = &item.detail {
                format!("{}  {}", item.label, detail)
            } else {
                item.label.clone()
            };
            let style = if idx == app.completion.index {
                list_item_style(true, &theme)
            } else {
                list_item_style(false, &theme)
            };
            ListItem::new(Line::from(Span::styled(label, style)))
        })
        .collect();
    let list = List::new(list_items).block(themed_block(&theme).title("Completion"));
    frame.render_widget(list, area);
}

pub(crate) fn render_keybind_editor(app: &mut App, frame: &mut Frame<'_>) {
    let theme = app.active_theme().clone();
    let area = centered_rect(72, 78, frame.area());
    clear_with_shadow(frame, area, &theme);
    let heading = Style::default()
        .fg(theme.accent)
        .add_modifier(Modifier::BOLD);

    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::from(vec![
        Span::styled("Filter: ", Style::default().fg(theme.fg_muted)),
        Span::styled(
            app.keybind_editor.query.clone(),
            Style::default().fg(theme.fg),
        ),
    ]));
    lines.push(Line::from(""));
    if app.keybind_editor.actions.is_empty() {
        lines.push(Line::from(Span::styled(
            "No matching actions",
            Style::default().fg(theme.fg_muted),
        )));
    } else {
        // Build display rows: section headers (None) + action rows (Some(index))
        let mut display_rows: Vec<Option<usize>> = Vec::new();
        let has_global = app.keybind_editor.actions.iter().any(|a| a.is_global());
        let has_editor = app.keybind_editor.actions.iter().any(|a| a.is_editor());
        let mut entered_editor = false;
        if has_global {
            display_rows.push(None); // "Global" header
        }
        for (idx, action) in app.keybind_editor.actions.iter().enumerate() {
            if action.is_editor() && !entered_editor {
                entered_editor = true;
                if has_editor {
                    display_rows.push(None); // "Editor" header
                }
            }
            display_rows.push(Some(idx));
        }

        // Find which display row the selected action maps to, for scrolling
        let selected_display_row = display_rows
            .iter()
            .position(|r| *r == Some(app.keybind_editor.index))
            .unwrap_or(0);

        let max_visible = (area.height as usize).saturating_sub(7);
        let start = if selected_display_row >= max_visible {
            selected_display_row - max_visible + 1
        } else {
            0
        };

        // Track which headers we've passed to know what None means
        let mut header_labels: Vec<&str> = Vec::new();
        if has_global {
            header_labels.push("Global");
        }
        if has_editor {
            header_labels.push("Editor");
        }
        let mut header_count = 0;

        for display_row in display_rows.iter().skip(start).take(max_visible) {
            match display_row {
                None => {
                    if header_count > 0 {
                        lines.push(Line::from(""));
                    }
                    if let Some(label) = header_labels.get(header_count) {
                        lines.push(Line::from(Span::styled(*label, heading)));
                        lines.push(Line::from(""));
                    }
                    header_count += 1;
                }
                Some(action_idx) => {
                    let action = app.keybind_editor.actions[*action_idx];
                    let label = action.label();
                    let bind_str = app.keybinds.display_for(action);
                    let is_selected = *action_idx == app.keybind_editor.index;
                    let style = if is_selected {
                        list_item_style(true, &theme)
                    } else {
                        list_item_style(false, &theme)
                    };
                    let bind_style = if is_selected {
                        Style::default().fg(theme.bg).bg(theme.accent)
                    } else {
                        Style::default().fg(theme.accent_secondary)
                    };
                    lines.push(Line::from(vec![
                        Span::styled(format!("  {label:<30}"), style),
                        Span::styled(bind_str, bind_style),
                    ]));
                }
            }
        }
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Enter: rebind | Ctrl+Del: clear | Ctrl+R: reset | Esc: close",
        Style::default().fg(theme.fg_muted),
    )));
    if app.keybind_editor.recording {
        lines.push(Line::from(Span::styled(
            ">> Press a key to bind... (Esc to cancel)",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        )));
    }
    if let Some((bind, for_action)) = app.keybind_editor.conflict.as_ref() {
        let other = app
            .keybinds
            .find_conflict(bind, *for_action)
            .map(|a| a.label())
            .unwrap_or("another action");
        lines.push(Line::from(Span::styled(
            format!(
                "Conflict: {} is bound to {}. Enter overwrite | Esc cancel | any other key to retry",
                bind.display(),
                other
            ),
            Style::default().fg(theme.accent_secondary),
        )));
    }
    let paragraph = Paragraph::new(lines)
        .style(Style::default().fg(theme.fg).bg(theme.bg_alt))
        .block(
            themed_block(&theme)
                .title(" Keybind Editor ")
                .style(Style::default().bg(theme.bg_alt)),
        );
    frame.render_widget(paragraph, area);
}

pub(crate) fn render_help(app: &mut App, frame: &mut Frame<'_>) {
    let theme = app.active_theme();
    let area = centered_rect(78, 80, frame.area());
    clear_with_shadow(frame, area, theme);

    let kb = &app.keybinds;
    let heading = Style::default()
        .fg(theme.accent)
        .add_modifier(Modifier::BOLD);
    let key_s = Style::default().fg(theme.accent_secondary);
    let desc_s = Style::default().fg(theme.fg);
    let sep_s = Style::default().fg(theme.fg_muted);
    let muted = Style::default().fg(theme.fg_muted);

    let lines: Vec<Line> = vec![
        Line::from(Span::styled("Keyboard", heading)),
        Line::from(""),
        help_keybind_line(
            &[
                (&kb.display_for(KeyAction::Save), "save"),
                (&kb.display_for(KeyAction::CloseTab), "close tab"),
                (
                    &kb.display_for(KeyAction::ReopenClosedFile),
                    "reopen closed file",
                ),
                (&kb.display_for(KeyAction::NewFile), "new file"),
                (&kb.display_for(KeyAction::Quit), "quit"),
            ],
            key_s,
            desc_s,
            sep_s,
        ),
        help_keybind_line(
            &[
                (
                    &kb.display_for(KeyAction::CommandPalette),
                    "command palette",
                ),
                (&kb.display_for(KeyAction::QuickOpen), "quick open"),
                (&kb.display_for(KeyAction::GoToLine), "go to line"),
            ],
            key_s,
            desc_s,
            sep_s,
        ),
        help_keybind_line(
            &[
                (&kb.display_for(KeyAction::ToggleFiles), "toggle files"),
                (&kb.display_for(KeyAction::RefreshTree), "refresh tree"),
                (&kb.display_for(KeyAction::ToggleWordWrap), "toggle wrap"),
                (&kb.display_for(KeyAction::ToggleSlimMode), "slim mode"),
            ],
            key_s,
            desc_s,
            sep_s,
        ),
        help_keybind_line(
            &[
                (&kb.display_for(KeyAction::Find), "find"),
                (&kb.display_for(KeyAction::FindReplace), "find & replace"),
                (&kb.display_for(KeyAction::SearchFiles), "search files"),
            ],
            key_s,
            desc_s,
            sep_s,
        ),
        help_keybind_line(
            &[
                (&kb.display_for(KeyAction::GitDiff), "git diff"),
                (&kb.display_for(KeyAction::GitNextChange), "next change"),
                (&kb.display_for(KeyAction::GitPrevChange), "prev change"),
            ],
            key_s,
            desc_s,
            sep_s,
        ),
        help_keybind_line(
            &[
                (
                    &kb.display_for(KeyAction::GitMarkBaseline),
                    "mark diff baseline",
                ),
                (
                    &kb.display_for(KeyAction::GitClearBaseline),
                    "clear baseline",
                ),
            ],
            key_s,
            desc_s,
            sep_s,
        ),
        help_keybind_line(
            &[
                (&kb.display_for(KeyAction::NextCell), "next cell"),
                (&kb.display_for(KeyAction::PrevCell), "prev cell"),
                (
                    &kb.display_for(KeyAction::InsertCellBelow),
                    "insert cell (notebooks)",
                ),
            ],
            key_s,
            desc_s,
            sep_s,
        ),
        help_keybind_line(
            &[(
                &kb.display_for(KeyAction::GoToDefinition),
                "go to definition",
            )],
            key_s,
            desc_s,
            sep_s,
        ),
        help_keybind_line(
            &[
                (&kb.display_for(KeyAction::FoldToggle), "toggle fold"),
                (&kb.display_for(KeyAction::FoldAllToggle), "toggle fold all"),
            ],
            key_s,
            desc_s,
            sep_s,
        ),
        help_keybind_line(
            &[
                (&kb.display_for(KeyAction::Fold), "fold"),
                (&kb.display_for(KeyAction::Unfold), "unfold"),
                (&kb.display_for(KeyAction::FoldAll), "fold all"),
                (&kb.display_for(KeyAction::UnfoldAll), "unfold all"),
            ],
            key_s,
            desc_s,
            sep_s,
        ),
        help_keybind_line(
            &[
                (&kb.display_for(KeyAction::DupLineDown), "dup line down"),
                (&kb.display_for(KeyAction::DupLineUp), "dup line up"),
            ],
            key_s,
            desc_s,
            sep_s,
        ),
        help_keybind_line(
            &[
                (&kb.display_for(KeyAction::FindNext), "find next"),
                (&kb.display_for(KeyAction::FindPrev), "find prev"),
                (&kb.display_for(KeyAction::Dedent), "dedent"),
            ],
            key_s,
            desc_s,
            sep_s,
        ),
        help_keybind_line(
            &[
                (&kb.display_for(KeyAction::PageUp), "page up"),
                (&kb.display_for(KeyAction::PageDown), "page down"),
                (&kb.display_for(KeyAction::GoToStart), "start of file"),
                (&kb.display_for(KeyAction::GoToEnd), "end of file"),
            ],
            key_s,
            desc_s,
            sep_s,
        ),
        help_keybind_line(
            &[
                ("Tab", "completion"),
                (&kb.display_for(KeyAction::Completion), "completion"),
            ],
            key_s,
            desc_s,
            sep_s,
        ),
        help_keybind_line(
            &[
                (&kb.display_for(KeyAction::Undo), "undo"),
                (&kb.display_for(KeyAction::Redo), "redo"),
            ],
            key_s,
            desc_s,
            sep_s,
        ),
        help_keybind_line(
            &[
                (&kb.display_for(KeyAction::SelectAll), "select all"),
                (&kb.display_for(KeyAction::Copy), "copy"),
                (&kb.display_for(KeyAction::Cut), "cut"),
                (&kb.display_for(KeyAction::CutLine), "cut line"),
                (&kb.display_for(KeyAction::Paste), "paste"),
                (&kb.display_for(KeyAction::ToggleComment), "toggle comment"),
            ],
            key_s,
            desc_s,
            sep_s,
        ),
        help_keybind_line(
            &[
                (&kb.display_for(KeyAction::PrevTab), "prev tab"),
                (&kb.display_for(KeyAction::NextTab), "next tab"),
                (&kb.display_for(KeyAction::Help), "help"),
            ],
            key_s,
            desc_s,
            sep_s,
        ),
        Line::from(""),
        Line::from(Span::styled("Tree", heading)),
        Line::from(""),
        help_keybind_line(
            &[
                ("Up/Down/K/J", "move"),
                ("Left/H", "collapse"),
                ("Right/L/Enter", "open"),
            ],
            key_s,
            desc_s,
            sep_s,
        ),
        help_keybind_line(
            &[
                (
                    &kb.display_for(KeyAction::TreeExpandRecursive),
                    "expand recursive",
                ),
                (
                    &kb.display_for(KeyAction::TreeCollapseRecursive),
                    "collapse recursive",
                ),
            ],
            key_s,
            desc_s,
            sep_s,
        ),
        help_keybind_line(
            &[
                (&kb.display_for(KeyAction::TreeExpandAll), "expand all"),
                (&kb.display_for(KeyAction::TreeCollapseAll), "collapse all"),
            ],
            key_s,
            desc_s,
            sep_s,
        ),
        help_keybind_line(&[("Delete", "delete selected item")], key_s, desc_s, sep_s),
        Line::from(""),
        Line::from(Span::styled("Mouse", heading)),
        Line::from(""),
        Line::from(vec![
            Span::styled("Click", key_s),
            Span::styled(" file: preview tab", desc_s),
            Span::styled("  |  ", sep_s),
            Span::styled("Double-click", key_s),
            Span::styled(" sticky tab", desc_s),
        ]),
        Line::from(vec![
            Span::styled("Click", key_s),
            Span::styled(" tab to switch", desc_s),
            Span::styled("  |  ", sep_s),
            Span::styled("Click [x]", key_s),
            Span::styled(" to close", desc_s),
        ]),
        Line::from(Span::styled(
            "Drag divider to resize  |  Right-click: context menus  |  Gutter click: fold",
            muted,
        )),
        Line::from(Span::styled(
            "Folded block shows { ... }  |  Arrow keys skip its hidden lines",
            muted,
        )),
        Line::from(Span::styled(
            "[+]/[-] buttons in tree header: expand/collapse all folders",
            muted,
        )),
        Line::from(Span::styled(
            "Drag the gutter line to resize the line-number gutter",
            muted,
        )),
        Line::from(""),
    ];

    let block = themed_block(theme)
        .title(" Help (↑/↓ scroll, Esc close) ")
        .style(Style::default().bg(theme.bg_alt));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let paragraph = Paragraph::new(lines)
        .wrap(Wrap { trim: true })
        .style(Style::default().fg(theme.fg).bg(theme.bg_alt));
    // Scroll by wrapped lines, and never past the point where the last line
    // sits on the bottom row.
    let total = paragraph.line_count(inner.width);
    let max_scroll = to_u16_saturating(total.saturating_sub(usize::from(inner.height)));
    let scroll = app.help_scroll.min(max_scroll);
    frame.render_widget(paragraph.scroll((scroll, 0)), inner);
    if max_scroll > 0 {
        let mut bar = ScrollbarState::new(usize::from(max_scroll) + 1).position(scroll.into());
        frame.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(None)
                .end_symbol(None)
                .track_style(Style::default().fg(theme.border))
                .thumb_style(Style::default().fg(theme.accent)),
            Rect::new(inner.x, inner.y, inner.width + 1, inner.height),
            &mut bar,
        );
    }
    app.help_scroll = scroll;
}

pub(crate) fn render_context_menu(app: &mut App, frame: &mut Frame<'_>) {
    let theme = app.active_theme().clone();
    let width = 24;
    let height = context_actions().len() as u16 + 2;
    let max_x = frame.area().width.saturating_sub(width);
    let max_y = frame.area().height.saturating_sub(height);
    let x = app.context_menu.pos.0.min(max_x);
    let y = app.context_menu.pos.1.min(max_y);
    let area = Rect::new(x, y, width, height);
    app.context_menu.rect = area;
    clear_with_shadow(frame, area, &theme);
    let list_items: Vec<ListItem> = context_actions()
        .iter()
        .enumerate()
        .map(|(idx, action)| {
            let style = if idx == app.context_menu.index {
                list_item_style(true, &theme)
            } else {
                list_item_style(false, &theme)
            };
            ListItem::new(Line::from(Span::styled(context_label(*action), style)))
        })
        .collect();
    let title = app
        .context_menu
        .target
        .as_ref()
        .and_then(|p| p.file_name().map(|s| s.to_string_lossy().to_string()))
        .unwrap_or_else(|| "Actions".to_string());
    let list = List::new(list_items).block(themed_block(&theme).title(title));
    frame.render_widget(list, area);
}

pub(crate) fn render_editor_context_menu(app: &mut App, frame: &mut Frame<'_>) {
    let theme = app.active_theme().clone();
    let width = 20;
    let height = editor_context_actions().len() as u16 + 2;
    let max_x = frame.area().width.saturating_sub(width);
    let max_y = frame.area().height.saturating_sub(height);
    let x = app.editor_context_menu_pos.0.min(max_x);
    let y = app.editor_context_menu_pos.1.min(max_y);
    let area = Rect::new(x, y, width, height);
    app.editor_context_menu_rect = area;
    clear_with_shadow(frame, area, &theme);
    let list_items: Vec<ListItem> = editor_context_actions()
        .iter()
        .enumerate()
        .map(|(idx, action)| {
            let style = if idx == app.editor_context_menu_index {
                list_item_style(true, &theme)
            } else {
                list_item_style(false, &theme)
            };
            ListItem::new(Line::from(Span::styled(
                editor_context_label(*action),
                style,
            )))
        })
        .collect();
    let list = List::new(list_items).block(themed_block(&theme).title("Edit"));
    frame.render_widget(list, area);
}

pub(crate) fn render_prompt(app: &mut App, frame: &mut Frame<'_>) {
    let Some(prompt) = app.prompt.as_ref() else {
        return;
    };
    let title = prompt.title.clone();
    let value = prompt.value.clone();
    let cursor_pos = prompt.cursor;
    let theme = app.active_theme().clone();
    let area = centered_rect(60, 20, frame.area());
    app.prompt_rect = area;
    clear_with_shadow(frame, area, &theme);
    let input = Paragraph::new(value.as_str()).block(
        themed_block(&theme)
            .title(title.as_str())
            .border_style(Style::default().fg(theme.accent))
            .style(Style::default().bg(theme.bg_alt).fg(theme.fg)),
    );
    frame.render_widget(input, area);
    // Show a visible cursor at the current position in the input text
    let cursor_col = value.get(..cursor_pos).unwrap_or(&value).width();
    let cursor_x = area
        .x
        .saturating_add(1)
        .saturating_add(to_u16_saturating(cursor_col));
    let cursor_y = area.y + 1;
    if cursor_x < area.right() {
        frame.set_cursor_position((cursor_x, cursor_y));
    }
}

fn render_dialog(
    area: Rect,
    title: &str,
    text: String,
    theme: &crate::theme::Theme,
    frame: &mut Frame<'_>,
) {
    clear_with_shadow(frame, area, theme);
    let body = Paragraph::new(text)
        .wrap(Wrap { trim: true })
        .style(Style::default().fg(theme.fg).bg(theme.bg_alt))
        .block(themed_block(theme).title(title));
    frame.render_widget(body, area);
}

pub(crate) fn render_close_prompt(app: &mut App, frame: &mut Frame<'_>) {
    let theme = app.active_theme();
    let area = centered_rect(60, 26, frame.area());
    let text = [
        "Unsaved changes".to_string(),
        "".to_string(),
        format!("Enter or {}+S: Save and close", primary_mod_label()),
        "Esc: Discard and close".to_string(),
        "C: Cancel".to_string(),
    ]
    .join("\n");
    render_dialog(area, "Close File", text, theme, frame);
}

pub(crate) fn render_delete_prompt(app: &mut App, frame: &mut Frame<'_>) {
    let PendingAction::Delete(path) = &app.pending else {
        return;
    };
    let theme = app.active_theme();
    let area = centered_rect(64, 28, frame.area());
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string());
    let text = [
        format!("Delete '{}' ?", name),
        "".to_string(),
        "Enter or Y: Confirm delete".to_string(),
        "Esc or N: Cancel".to_string(),
    ]
    .join("\n");
    render_dialog(area, "Confirm Delete", text, theme, frame);
}

pub(crate) fn render_notebook_reformat_prompt(app: &mut App, frame: &mut Frame<'_>) {
    let theme = app.active_theme();
    let area = centered_rect(64, 28, frame.area());
    let text = [
        NOTEBOOK_REFORMAT_PROMPT,
        "",
        "Y: Save",
        "N or Esc: Cancel (keep editing)",
    ]
    .join("\n");
    render_dialog(area, "Reformat Notebook", text, theme, frame);
}

pub(crate) const NOTEBOOK_REFORMAT_PROMPT: &str = "Saving will change this notebook's JSON whitespace. Cell contents and outputs are kept. Save? (y/n)";

pub(crate) fn render_conflict_prompt(app: &mut App, frame: &mut Frame<'_>) {
    let theme = app.active_theme();
    let area = centered_rect(68, 30, frame.area());
    let text = [
        "File changed on disk while you have unsaved edits.",
        "",
        "R: Reload disk version (discard current edits)",
        "K: Keep local edits",
        "D or Esc: Decide later",
    ]
    .join("\n");
    render_dialog(area, "External Change Conflict", text, theme, frame);
}

pub(crate) fn render_recovery_prompt(app: &mut App, frame: &mut Frame<'_>) {
    let theme = app.active_theme();
    let area = centered_rect(62, 28, frame.area());
    let stale = app.active_tab().is_some_and(|t| t.recovery_tokens_stale);
    let mut text = vec!["Autosave content found for this file."];
    if stale {
        text.push("The notebook changed since then: outputs will not be re-attached.");
    }
    text.extend([
        "",
        "Enter or R: Recover autosave",
        "D: Discard autosave",
        "Esc or C: Cancel",
    ]);
    let text = text.join("\n");
    render_dialog(area, "Recover Autosave", text, theme, frame);
}

pub(crate) fn render_diff_view(app: &mut App, frame: &mut Frame<'_>) {
    use crate::diff::{DiffLine, DiffLineKind, DiffRow, fit_width};

    let theme = app.active_theme().clone();
    let area = centered_rect(92, 86, frame.area());
    app.diff_view.rect = area;
    clear_with_shadow(frame, area, &theme);

    let rel = app
        .diff_view
        .path
        .as_ref()
        .map(|p| relative_path(&app.root, p).display().to_string())
        .unwrap_or_default();
    let d = &app.diff_view.diff;
    let base = app.diff_view.base;
    // Offer the base toggle only when there is a baseline to switch to.
    let toggle = if app.diff_view.has_baseline {
        format!(
            "{} vs {} · ",
            app.keybinds.display_for(KeyAction::GitDiff),
            base.other().label()
        )
    } else {
        String::new()
    };
    let title = format!(
        " Diff vs {}: {rel}   +{} -{}   hunk {}/{}   n/p hunks · Enter jump · {toggle}Esc close ",
        base.label(),
        d.added,
        d.removed,
        (app.diff_view.hunk_index + 1).min(d.hunks.len()),
        d.hunks.len()
    );

    let inner_w = area.width.saturating_sub(2) as usize;
    let inner_h = area.height.saturating_sub(2) as usize;
    // [left half] │ [right half]
    let half = inner_w.saturating_sub(1) / 2;
    let right_w = inner_w.saturating_sub(1).saturating_sub(half);
    // Line-number column sized to the largest number present (min 4 digits).
    let max_no = d
        .rows
        .iter()
        .filter_map(|r| match r {
            DiffRow::Pair { left, right } => Some(
                left.as_ref()
                    .and_then(|l| l.old_no)
                    .max(right.as_ref().and_then(|l| l.new_no))
                    .unwrap_or(0),
            ),
            DiffRow::Header(_) => None,
        })
        .max()
        .unwrap_or(0);
    let digits = max_no.to_string().len().max(4);
    let num_w = digits + 1;
    // Clamp a stale scroll (e.g. after a resize) without mutating state here.
    let scroll = app
        .diff_view
        .scroll
        .min(d.rows.len().saturating_sub(inner_h.max(1)));

    let ctx_style = Style::default().fg(theme.fg);
    let num_style = Style::default().fg(theme.fg_muted);
    let removed_style = Style::default().fg(theme.git_deleted);
    let added_style = Style::default().fg(theme.git_added);
    let header_style = Style::default()
        .fg(theme.accent)
        .bg(theme.selection)
        .add_modifier(Modifier::BOLD);
    let sep_style = Style::default().fg(theme.border);

    let side = |line: Option<&DiffLine>, width: usize, new_side: bool| -> Vec<Span<'static>> {
        let Some(l) = line else {
            return vec![Span::raw(" ".repeat(width))];
        };
        let (marker, style) = match l.kind {
            DiffLineKind::Added => ("+", added_style),
            DiffLineKind::Removed => ("-", removed_style),
            DiffLineKind::Context => (" ", ctx_style),
        };
        let body = l.text.replace('\t', "    ");
        // Too narrow for numbers: show what fits of the text alone.
        if width < num_w + 2 {
            let text = fit_width(&body, width);
            let pad = width.saturating_sub(text.width());
            return vec![Span::styled(text, style), Span::raw(" ".repeat(pad))];
        }
        let no = if new_side { l.new_no } else { l.old_no };
        let num = no
            .map(|n| format!("{n:>w$} ", w = digits))
            .unwrap_or_else(|| " ".repeat(num_w));
        let text_w = width - num_w - 1;
        let text = fit_width(&body, text_w);
        let pad = text_w.saturating_sub(text.width());
        vec![
            Span::styled(num, num_style),
            Span::styled(marker.to_string(), style),
            Span::styled(text, style),
            Span::raw(" ".repeat(pad)),
        ]
    };

    let current_hunk_row = d.hunks.get(app.diff_view.hunk_index).map(|h| h.start_row);
    let mut lines: Vec<Line> = Vec::with_capacity(inner_h);
    if d.rows.is_empty() {
        let notice = app.diff_view.notice.as_deref().unwrap_or("No changes");
        lines.push(Line::from(Span::styled(notice.to_string(), num_style)));
    }
    for (idx, row) in d.rows.iter().enumerate().skip(scroll).take(inner_h) {
        match row {
            DiffRow::Header(h) => {
                let mut st = header_style;
                if Some(idx) != current_hunk_row {
                    st = st.remove_modifier(Modifier::BOLD);
                }
                let text = fit_width(h, inner_w);
                let pad = inner_w.saturating_sub(text.width());
                lines.push(Line::from(vec![
                    Span::styled(text, st),
                    Span::styled(" ".repeat(pad), st),
                ]));
            }
            DiffRow::Pair { left, right } => {
                let mut spans = side(left.as_ref(), half, false);
                spans.push(Span::styled("│", sep_style));
                spans.extend(side(right.as_ref(), right_w, true));
                lines.push(Line::from(spans));
            }
        }
    }
    let body = Paragraph::new(lines)
        .style(Style::default().fg(theme.fg).bg(theme.bg_alt))
        .block(themed_block(&theme).title(title));
    frame.render_widget(body, area);
}

#[cfg(test)]
mod tests {
    use crate::app::App;
    use crate::tab::ProjectSearchHit;
    use ratatui::crossterm::event::{
        KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    };
    use ratatui::{Terminal, backend::TestBackend};

    const W: u16 = 100;

    fn screen(app: &mut App, height: u16) -> Vec<String> {
        let mut term = Terminal::new(TestBackend::new(W, height)).expect("terminal");
        term.draw(|f| crate::ui::draw(app, f)).expect("draw");
        let buf = term.backend().buffer();
        (0..height)
            .map(|y| (0..W).map(|x| buf[(x, y)].symbol()).collect())
            .collect()
    }

    fn key(app: &mut App, kind: usize, code: KeyCode) {
        let key = KeyEvent::new(code, KeyModifiers::NONE);
        match kind {
            0 => app.handle_menu_key(key),
            1 => app.handle_theme_browser_key(key),
            2 => app.handle_file_picker_key(key),
            _ => app.handle_search_results_key(key),
        }
        .expect("key");
    }

    /// Open picker `kind` with more rows than fit on a 24-row terminal.
    /// Returns the label of every row, in order.
    fn open(app: &mut App, kind: usize) -> Vec<String> {
        let files: Vec<_> = (0..60)
            .map(|i| app.root.join(format!("dir/file-{i:02}.txt")))
            .collect();
        match kind {
            0 => {
                app.open_command_palette();
                app.menu_results
                    .iter()
                    .map(|a| crate::util::command_action_label(*a).to_string())
                    .collect()
            }
            1 => {
                app.theme_browser_open = true;
                app.theme_index = 0;
                app.themes
                    .iter()
                    .map(|t| format!("{} [{}]", t.name, t.theme_type))
                    .collect()
            }
            2 => {
                app.file_picker_open = true;
                app.file_picker_results = files;
                (0..60).map(|i| format!("dir/file-{i:02}.txt")).collect()
            }
            _ => {
                app.search_results.open = true;
                app.search_results.results = files
                    .into_iter()
                    .map(|path| ProjectSearchHit {
                        path,
                        line: 7,
                        preview: "hit".into(),
                    })
                    .collect();
                (0..60).map(|i| format!("dir/file-{i:02}.txt:7")).collect()
            }
        }
    }

    fn new_app(root: &std::path::Path) -> App {
        App::new(root.to_path_buf()).expect("app")
    }

    /// The selected row is on screen at every step, down the whole list and
    /// back up, in all four pickers (issue #74).
    #[test]
    fn selection_stays_visible_in_every_picker() {
        for kind in 0..4 {
            let tmp = tempfile::tempdir().expect("tempdir");
            let mut app = new_app(tmp.path());
            let labels = open(&mut app, kind);
            assert!(labels.len() > 20, "kind {kind}: list must not fit 24 rows");
            let steps = (0..labels.len()).chain((0..labels.len() - 1).rev());
            let mut previous = 0;
            for i in steps {
                if i > previous {
                    key(&mut app, kind, KeyCode::Down);
                } else if i < previous {
                    key(&mut app, kind, KeyCode::Up);
                }
                previous = i;
                let rows = screen(&mut app, 24);
                assert!(
                    rows.iter().any(|r| r.contains(&labels[i])),
                    "kind {kind}: row {i} '{}' is selected but not on screen",
                    labels[i]
                );
            }
        }
    }

    /// A list longer than its window shows a scrollbar thumb on the right
    /// border; a list that fits shows the plain border.
    #[test]
    fn scrollbar_only_when_the_list_does_not_fit() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut app = new_app(tmp.path());
        open(&mut app, 0);
        let border_has_thumb = |app: &mut App, height: u16| {
            let rows = screen(app, height);
            let x = usize::from(app.menu_rect.right() - 1);
            rows.iter().any(|r| r.chars().nth(x) == Some('█'))
        };
        assert!(border_has_thumb(&mut app, 24));
        assert!(!border_has_thumb(&mut app, 80));
    }

    /// Even one row of overflow has two scrollbar positions: top and bottom.
    #[test]
    fn scrollbar_tracks_single_row_of_overflow() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut app = new_app(tmp.path());
        open(&mut app, 0);
        screen(&mut app, 24);
        let viewport = usize::from(app.menu_rect.height.saturating_sub(3));
        app.menu_results.truncate(viewport + 1);

        app.menu_index = 0;
        let top = screen(&mut app, 24);
        let rect = app.menu_rect;
        let x = usize::from(rect.right() - 1);
        let scrollbar = |rows: &[String]| {
            (rect.y + 2..rect.bottom() - 1)
                .map(|y| rows[usize::from(y)].chars().nth(x).expect("border cell"))
                .collect::<Vec<_>>()
        };
        let top_bar = scrollbar(&top);

        app.menu_index = app.menu_results.len() - 1;
        let bottom = screen(&mut app, 24);
        let bottom_bar = scrollbar(&bottom);
        assert_ne!(top_bar, bottom_bar);
        assert_eq!(top_bar.first(), Some(&'█'));
        assert_eq!(bottom_bar.last(), Some(&'█'));
    }

    /// A click selects the row under the pointer after the list scrolled,
    /// and the border rows and columns (the scrollbar) select nothing.
    /// Uses the search results: its click opens a file and saves no
    /// settings, so the test cannot touch the user's state file.
    #[test]
    fn click_after_scrolling_picks_the_row_under_the_pointer() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut app = new_app(tmp.path());
        let labels = open(&mut app, 3);
        std::fs::create_dir(tmp.path().join("dir")).expect("dir");
        for hit in &app.search_results.results {
            std::fs::write(&hit.path, "one\n").expect("file");
        }
        for _ in 0..labels.len() - 1 {
            key(&mut app, 3, KeyCode::Down);
        }
        let rows = screen(&mut app, 24);
        let offset = app.search_results_list.offset();
        assert!(offset > 0, "the list scrolled");
        let rect = app.search_results_rect;
        let click = |column: u16, row: u16| MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        };
        let selected = app.search_results.index;
        // Third visible row.
        let y = rect.y + 1 + 2;
        assert!(rows[usize::from(y)].contains(&labels[offset + 2]));
        // The bottom border and the scrollbar column are not rows.
        for (column, row) in [(rect.x + 3, rect.bottom() - 1), (rect.right() - 1, y)] {
            app.handle_search_results_mouse(click(column, row))
                .expect("mouse");
            assert!(app.search_results.open);
            assert_eq!(app.search_results.index, selected);
        }
        app.handle_search_results_mouse(click(rect.x + 3, y))
            .expect("mouse");
        assert_eq!(app.search_results.index, offset + 2);
        assert!(!app.search_results.open, "the hit was opened");
    }

    /// Typing a query while scrolled to the end must not leave the view
    /// scrolled past the shorter result list.
    #[test]
    fn shrinking_results_resets_the_view() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut app = new_app(tmp.path());
        let labels = open(&mut app, 0);
        for _ in 0..labels.len() - 1 {
            key(&mut app, 0, KeyCode::Down);
        }
        screen(&mut app, 24);
        assert!(app.menu_list.offset() > 0);
        for c in "split".chars() {
            key(&mut app, 0, KeyCode::Char(c));
        }
        let rows = screen(&mut app, 24);
        assert_eq!(app.menu_list.offset(), 0);
        assert!(app.menu_results.len() >= 2);
        for action in app.menu_results.clone() {
            let label = crate::util::command_action_label(action);
            assert!(rows.iter().any(|r| r.contains(label)), "{label}");
        }
        // The first result sits directly under the query row.
        let first = crate::util::command_action_label(app.menu_results[0]);
        let y = usize::from(app.menu_rect.y + 2);
        assert!(rows[y].contains(first), "{}", rows[y]);
    }

    /// On a short terminal the help text scrolls: the first Down moves the
    /// view, End shows the last line, and scrolling stops there.
    #[test]
    fn help_scrolls_on_a_short_terminal() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut app = new_app(tmp.path());
        let press = |app: &mut App, code| {
            app.handle_help_key(KeyEvent::new(code, KeyModifiers::NONE))
                .expect("key");
        };
        let last = "expand/collapse all folders";
        let has = |rows: &[String], text: &str| rows.iter().any(|r| r.contains(text));
        app.open_help();
        let top = screen(&mut app, 24);
        assert!(has(&top, "Keyboard") && !has(&top, last));

        press(&mut app, KeyCode::Down);
        let one_down = screen(&mut app, 24);
        assert_ne!(top, one_down, "the first Down moves the view");
        assert!(!has(&one_down, "Keyboard"));

        press(&mut app, KeyCode::End);
        let end = screen(&mut app, 24);
        assert!(has(&end, last));
        for _ in 0..50 {
            press(&mut app, KeyCode::PageDown);
        }
        assert_eq!(end, screen(&mut app, 24), "no scrolling past the end");

        press(&mut app, KeyCode::Home);
        assert_eq!(top, screen(&mut app, 24));

        // A taller terminal after scrolling: the text fits, so it shows
        // from the top with no blank window.
        press(&mut app, KeyCode::End);
        let tall = screen(&mut app, 90);
        assert_eq!(app.help_scroll, 0);
        assert!(has(&tall, "Keyboard") && has(&tall, last));

        // Reopening starts at the top again.
        press(&mut app, KeyCode::End);
        press(&mut app, KeyCode::Esc);
        assert!(!app.help_open);
        app.open_help();
        assert_eq!(top, screen(&mut app, 24));
    }

    /// Input queued behind the key that opens help is handled before the next
    /// draw, so it must not be clamped by the initial, unmeasured range.
    #[test]
    fn help_accepts_scroll_before_its_first_draw() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut app = new_app(tmp.path());
        app.open_help();
        app.handle_help_key(KeyEvent::new(KeyCode::End, KeyModifiers::NONE))
            .expect("key");

        let end = screen(&mut app, 24);
        assert!(
            end.iter()
                .any(|row| row.contains("expand/collapse all folders"))
        );
        assert!(app.help_scroll > 0 && app.help_scroll < u16::MAX);
    }

    /// When the help text fits, nothing scrolls.
    #[test]
    fn help_that_fits_does_not_scroll() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut app = new_app(tmp.path());
        app.open_help();
        let before = screen(&mut app, 90);
        assert!(
            before
                .iter()
                .any(|r| r.contains("expand/collapse all folders"))
        );
        app.handle_help_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE))
            .expect("key");
        assert_eq!(before, screen(&mut app, 90));
        assert_eq!(app.help_scroll, 0);
    }

    /// The Quick Open title names the key that opens it.
    #[test]
    fn quick_open_title_shows_its_key() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut app = new_app(tmp.path());
        app.file_picker_open = true;
        let key = app
            .keybinds
            .display_for(crate::keybinds::KeyAction::QuickOpen);
        assert!(!key.is_empty());
        let rows = screen(&mut app, 24);
        let title = format!("Quick Open ({key})");
        assert!(rows.iter().any(|r| r.contains(&title)), "{title}");
    }

    /// Quick Open keeps the file name of a path that is wider than the list.
    #[test]
    fn quick_open_keeps_the_file_name_of_a_long_path() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut app = new_app(tmp.path());
        let deep = "very-long-directory-name/".repeat(8);
        app.file_picker_open = true;
        app.file_picker_results = vec![
            app.root.join(format!("{deep}alpha.rs")),
            app.root.join(format!("{deep}beta.rs")),
        ];
        let rows = screen(&mut app, 24);
        assert!(rows.iter().any(|r| r.contains("/alpha.rs")));
        assert!(rows.iter().any(|r| r.contains("/beta.rs")));
        assert!(rows.iter().any(|r| r.contains('…')));
    }
}
