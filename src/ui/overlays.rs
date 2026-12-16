use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, Paragraph, Wrap};

use crate::app::App;
use crate::keybinds::KeyAction;
use crate::types::PendingAction;
use crate::util::{
    command_action_label, context_actions, context_label, editor_context_actions,
    editor_context_label, primary_mod_label, relative_path,
};
use unicode_width::UnicodeWidthStr;

use super::helpers::{
    centered_rect, clear_with_shadow, clip_spans_by_columns, help_keybind_line, list_item_style,
    themed_block,
};

pub(crate) fn render_menu(app: &mut App, frame: &mut Frame<'_>) {
    let theme = app.active_theme().clone();
    let area = centered_rect(62, 62, frame.area());
    app.menu_rect = area;
    clear_with_shadow(frame, area, &theme);
    let block = themed_block(&theme).title("Command Palette");
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let query_height = inner.height.min(1);
    let query_area = Rect::new(inner.x, inner.y, inner.width, query_height);
    app.menu_results_rect = Rect::new(
        inner.x,
        inner.y.saturating_add(query_height),
        inner.width,
        inner.height.saturating_sub(query_height),
    );
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("Query: ", Style::default().fg(theme.fg_muted)),
            Span::styled(app.menu_query.clone(), Style::default().fg(theme.fg)),
        ])),
        query_area,
    );
    app.menu_index = app.menu_index.min(app.menu_results.len().saturating_sub(1));
    if app.menu_results.is_empty() {
        app.menu_list_state.render(
            frame,
            List::new(["No commands"]),
            app.menu_results_rect,
            0,
            0,
            &theme,
        );
        app.menu_results_rect = app.menu_list_state.area;
        return;
    }
    let list_items: Vec<ListItem> = app
        .menu_results
        .iter()
        .enumerate()
        .map(|(idx, action)| {
            let style = if idx == app.menu_index {
                list_item_style(true, &theme)
            } else {
                list_item_style(false, &theme)
            };
            ListItem::new(Line::from(Span::styled(
                command_action_label(*action),
                style,
            )))
        })
        .collect();
    app.menu_list_state.render(
        frame,
        List::new(list_items),
        app.menu_results_rect,
        app.menu_results.len(),
        app.menu_index,
        &theme,
    );
    app.menu_results_rect = app.menu_list_state.area;
}

pub(crate) fn render_theme_browser(app: &mut App, frame: &mut Frame<'_>) {
    let theme = app.active_theme().clone();
    let area = centered_rect(62, 70, frame.area());
    app.theme_browser_rect = area;
    clear_with_shadow(frame, area, &theme);
    app.theme_index = app.theme_index.min(app.themes.len().saturating_sub(1));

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
    app.theme_list_state.render(
        frame,
        List::new(list_items),
        inner,
        app.themes.len(),
        app.theme_index,
        &theme,
    );
}

pub(crate) fn render_file_picker(app: &mut App, frame: &mut Frame<'_>) {
    let theme = app.active_theme().clone();
    let area = centered_rect(72, 65, frame.area());
    app.file_picker_rect = area;
    clear_with_shadow(frame, area, &theme);
    let block = themed_block(&theme).title(format!("Quick Open ({}+P)", primary_mod_label()));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let query_height = inner.height.min(1);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("Query: ", Style::default().fg(theme.fg_muted)),
            Span::styled(app.file_picker_query.clone(), Style::default().fg(theme.fg)),
        ])),
        Rect::new(inner.x, inner.y, inner.width, query_height),
    );
    let results = Rect::new(
        inner.x,
        inner.y.saturating_add(query_height),
        inner.width,
        inner.height.saturating_sub(query_height),
    );
    app.file_picker_index = app
        .file_picker_index
        .min(app.file_picker_results.len().saturating_sub(1));
    let items: Vec<ListItem> = if app.file_picker_results.is_empty() {
        vec![ListItem::new("No matching files")]
    } else {
        app.file_picker_results
            .iter()
            .enumerate()
            .map(|(idx, path)| {
                ListItem::new(Line::from(Span::styled(
                    relative_path(&app.root, path).display().to_string(),
                    list_item_style(idx == app.file_picker_index, &theme),
                )))
            })
            .collect()
    };
    app.file_picker_list.render(
        frame,
        List::new(items),
        results,
        app.file_picker_results.len(),
        app.file_picker_index,
        &theme,
    );
}

pub(crate) fn render_search_results(app: &mut App, frame: &mut Frame<'_>) {
    let theme = app.active_theme().clone();
    let area = centered_rect(78, 72, frame.area());
    app.search_results_rect = area;
    clear_with_shadow(frame, area, &theme);
    app.search_results.index = app
        .search_results
        .index
        .min(app.search_results.results.len().saturating_sub(1));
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
    app.search_results_list.render(
        frame,
        List::new(list_items),
        inner,
        app.search_results.results.len(),
        app.search_results.index,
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
    app.keybind_rect = area;
    let block = themed_block(&theme).title(" Keybind Editor ");
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let query_height = inner.height.min(1);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("Filter: ", Style::default().fg(theme.fg_muted)),
            Span::styled(
                app.keybind_editor.query.clone(),
                Style::default().fg(theme.fg),
            ),
        ])),
        Rect::new(inner.x, inner.y, inner.width, query_height),
    );
    app.keybind_editor.index = app
        .keybind_editor
        .index
        .min(app.keybind_editor.actions.len().saturating_sub(1));
    // Scope stays on each row, so it remains visible even after scrolling.
    let items: Vec<ListItem> = if app.keybind_editor.actions.is_empty() {
        vec![ListItem::new("No matching actions")]
    } else {
        app.keybind_editor
            .actions
            .iter()
            .enumerate()
            .map(|(idx, action)| {
                let scope = if action.is_global() {
                    "Global"
                } else {
                    "Editor"
                };
                let selected = idx == app.keybind_editor.index;
                let bind_style = if selected {
                    list_item_style(true, &theme)
                } else {
                    Style::default().fg(theme.accent_secondary)
                };
                ListItem::new(Line::from(vec![
                    Span::styled(
                        format!("{scope:<7} {:<30}", action.label()),
                        list_item_style(selected, &theme),
                    ),
                    Span::styled(app.keybinds.display_for(*action), bind_style),
                ]))
            })
            .collect()
    };
    let mut lines: Vec<Line> = Vec::new();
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
    let remaining = inner.height.saturating_sub(query_height);
    // Leave a results row on short terminals whenever possible.
    let footer_height = (lines.len() as u16).min(remaining.saturating_sub(1));
    let results = Rect::new(
        inner.x,
        inner.y.saturating_add(query_height),
        inner.width,
        remaining.saturating_sub(footer_height),
    );
    app.keybind_list.render(
        frame,
        List::new(items),
        results,
        app.keybind_editor.actions.len(),
        app.keybind_editor.index,
        &theme,
    );
    frame.render_widget(
        Paragraph::new(lines),
        Rect::new(inner.x, results.bottom(), inner.width, footer_height),
    );
}

pub(crate) fn render_help(app: &mut App, frame: &mut Frame<'_>) {
    let theme = app.active_theme().clone();
    let area = centered_rect(78, 80, frame.area());
    clear_with_shadow(frame, area, &theme);
    app.help_rect = area;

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
                (&kb.display_for(KeyAction::ToggleStatusBar), "status bar"),
                (
                    &kb.display_for(KeyAction::ToggleProjectPath),
                    "project name",
                ),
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
            "[+]/[-] buttons in tree header: expand/collapse all folders",
            muted,
        )),
        Line::from(""),
    ];

    let block = themed_block(&theme).title(" Help (↑/↓, PgUp/PgDn, Esc close) ");
    let inner = block.inner(area);
    frame.render_widget(block, area);
    // Wrap styled help lines into physical rows before scrolling. Reserve the
    // scrollbar column up front so wrapping doesn't change when it appears.
    let width = usize::from(inner.width.saturating_sub(1)).max(1);
    let mut rows = Vec::new();
    for line in lines {
        for start in (0..line.width().max(1)).step_by(width) {
            rows.push(ListItem::new(Line::from(clip_spans_by_columns(
                line.spans.clone(),
                start,
                width,
            ))));
        }
    }
    app.help_line_count = rows.len();
    app.help_index = app.help_index.min(rows.len().saturating_sub(1));
    app.help_list.render(
        frame,
        List::new(rows),
        inner,
        app.help_line_count,
        app.help_index,
        &theme,
    );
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
    let input = Paragraph::new(value).block(
        themed_block(&theme)
            .title(title.as_str())
            .border_style(Style::default().fg(theme.accent))
            .style(Style::default().bg(theme.bg_alt).fg(theme.fg)),
    );
    frame.render_widget(input, area);
    // Show a visible cursor at the current position in the input text
    let cursor_x = area.x + 1 + cursor_pos as u16;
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
