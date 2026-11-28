//! Explorer tab rendering: workspace file tree + syntax-highlighted
//! file preview / inline editor pane.

use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{List, ListItem, Paragraph, Wrap},
};
use sisho_tui::{KeyHint, Theme};

use super::highlight::highlight_source_file;
use sisho_desk_core::app::{App, FocusedPane};

pub(super) fn render_explorer_view(f: &mut Frame, app: &mut App, area: Rect, theme: &Theme) {
    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(40), Constraint::Percentage(60)])
        .split(area);

    let show_filter_bar = app.is_filtering_tree || !app.tree_filter_input.is_empty();
    let list_height = chunks[0]
        .height
        .saturating_sub(2 + u16::from(show_filter_bar)) as usize;
    let preview_height = chunks[1].height.saturating_sub(2) as usize;

    app.adjust_tree_scrolloff(list_height);
    app.adjust_preview_scrolloff(preview_height);

    let vis_indices = app.visible_tree_indices();
    let visible_items: Vec<ListItem> = vis_indices
        .iter()
        .skip(app.tree_scroll_offset)
        .take(list_height)
        .enumerate()
        .map(|(i, &real_idx)| {
            let vis_idx = app.tree_scroll_offset + i;
            let node = &app.tree_nodes[real_idx];
            let indent = "  ".repeat(node.depth);

            let ext = node.path.extension().and_then(|e| e.to_str()).unwrap_or("");
            let line_spans = if node.is_dir {
                let icon = if node.expanded {
                    "[-] 📁 "
                } else {
                    "[+] 📁 "
                };
                vec![
                    Span::raw(indent),
                    Span::styled(icon, Style::default().fg(theme.warning)),
                    Span::styled(
                        format!("{}/", node.name),
                        Style::default()
                            .fg(Color::Cyan)
                            .add_modifier(Modifier::BOLD),
                    ),
                ]
            } else if ext.eq_ignore_ascii_case("ctmt") {
                vec![
                    Span::raw(indent),
                    Span::styled("📦 ", Style::default().fg(theme.warning)),
                    Span::styled(&node.name, Style::default().fg(theme.warning)),
                ]
            } else if ext.eq_ignore_ascii_case("tmt") || ext.eq_ignore_ascii_case("tm") {
                vec![
                    Span::raw(indent),
                    Span::styled("🔷 ", Style::default().fg(Color::Cyan)),
                    Span::styled(&node.name, Style::default().fg(Color::White)),
                ]
            } else if node.migration_item.is_some() || ext.eq_ignore_ascii_case("md") {
                let converted = app
                    .migration_items
                    .iter()
                    .find(|i| i.source_path == node.path)
                    .is_some_and(|i| i.converted);
                let status = if converted { " (DONE)" } else { "" };
                vec![
                    Span::raw(indent),
                    Span::styled("📝 ", Style::default().fg(theme.success)),
                    Span::styled(&node.name, Style::default().fg(Color::White)),
                    Span::styled(status, Style::default().fg(theme.muted)),
                ]
            } else {
                vec![
                    Span::raw(indent),
                    Span::styled("📄 ", Style::default().fg(theme.muted)),
                    Span::styled(&node.name, Style::default().fg(theme.muted)),
                ]
            };

            let style = if vis_idx == app.tree_index {
                Style::default()
                    .bg(Color::Blue)
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };

            ListItem::new(Line::from(line_spans)).style(style)
        })
        .collect();

    let tree_title = if !app.tree_filter_input.is_empty() {
        format!(
            " Workspace Explorer ({}/{} items) ",
            vis_indices.len(),
            app.tree_nodes.len()
        )
    } else {
        " Workspace File Explorer (Press [/] to Filter) ".to_string()
    };

    let tree_block = theme.pane_block(
        tree_title,
        app.focused_pane == FocusedPane::List || app.is_filtering_tree,
    );
    let tree_inner = tree_block.inner(chunks[0]);
    f.render_widget(tree_block, chunks[0]);

    let list_area = if show_filter_bar {
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(1), Constraint::Min(1)])
            .split(tree_inner);

        let filter_line = if app.is_filtering_tree {
            Line::from(vec![
                Span::styled(
                    "/ ",
                    Style::default()
                        .fg(theme.warning)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(&app.tree_filter_input, Style::default().fg(Color::White)),
                Span::styled("█", Style::default().fg(theme.primary)),
            ])
        } else {
            Line::from(vec![
                Span::styled("Filter: ", Style::default().fg(theme.muted)),
                Span::styled(&app.tree_filter_input, Style::default().fg(theme.warning)),
                Span::styled(" (Esc clear)", Style::default().fg(theme.muted)),
            ])
        };
        f.render_widget(Paragraph::new(filter_line), rows[0]);
        rows[1]
    } else {
        tree_inner
    };

    f.render_widget(List::new(visible_items), list_area);

    // Preview Pane
    let mut preview_lines = Vec::new();
    let mut title =
        " File Content Preview (Press [e] to Edit, [E] Open External $EDITOR) ".to_string();

    if let Some(editor) = &app.inline_editor {
        let dirty = if editor.is_dirty { " [*MODIFIED*]" } else { "" };
        let file_name = editor
            .file_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file");
        title = format!(
            " EDITING: {file_name} [Ln {}, Col {}]{dirty} (Ctrl+S: Save, Esc: Exit) ",
            editor.cursor_row + 1,
            editor.cursor_col + 1
        );

        let full_src = editor.lines.join("\n");
        let highlighted = highlight_source_file(&editor.file_path, &full_src);
        let total_lines = highlighted.len();
        let num_width = total_lines.to_string().len().max(2);

        for (row_idx, line) in highlighted.into_iter().enumerate() {
            let line_num_span = super::line_number_span(row_idx, num_width, theme);

            if row_idx == editor.cursor_row {
                let mut cursor_line_spans = vec![line_num_span];
                let mut char_count = 0;
                let mut cursor_rendered = false;

                for span in line.spans {
                    let text = span.content.to_string();
                    let span_len = text.chars().count();

                    if !cursor_rendered
                        && editor.cursor_col >= char_count
                        && editor.cursor_col < char_count + span_len
                    {
                        let offset = editor.cursor_col - char_count;
                        let byte_offset = text
                            .char_indices()
                            .nth(offset)
                            .map(|(i, _)| i)
                            .unwrap_or_else(|| text.len());
                        let (before, rest) = text.split_at(byte_offset);
                        if !before.is_empty() {
                            cursor_line_spans.push(Span::styled(before.to_string(), span.style));
                        }

                        let mut rest_chars = rest.chars();
                        if let Some(c_char) = rest_chars.next() {
                            cursor_line_spans.push(Span::styled(
                                c_char.to_string(),
                                Style::default()
                                    .bg(theme.warning)
                                    .fg(Color::Black)
                                    .add_modifier(Modifier::BOLD),
                            ));
                            let remaining: String = rest_chars.collect();
                            if !remaining.is_empty() {
                                cursor_line_spans.push(Span::styled(remaining, span.style));
                            }
                        } else {
                            cursor_line_spans.push(Span::styled(
                                " ",
                                Style::default()
                                    .bg(theme.warning)
                                    .fg(Color::Black)
                                    .add_modifier(Modifier::BOLD),
                            ));
                        }
                        cursor_rendered = true;
                    } else {
                        cursor_line_spans.push(span);
                    }
                    char_count += span_len;
                }

                if !cursor_rendered {
                    cursor_line_spans.push(Span::styled(
                        " ",
                        Style::default()
                            .bg(theme.warning)
                            .fg(Color::Black)
                            .add_modifier(Modifier::BOLD),
                    ));
                }
                preview_lines.push(Line::from(cursor_line_spans));
            } else {
                let mut spans = vec![line_num_span];
                spans.extend(line.spans);
                preview_lines.push(Line::from(spans));
            }
        }
    } else if let Some(&real_idx) = vis_indices.get(app.tree_index) {
        if let Some(node) = app.tree_nodes.get(real_idx) {
            if node.is_dir {
                title = format!(" Directory: {}/ ", node.name);
                preview_lines.push(Line::from(""));
                preview_lines.push(Line::from(Span::styled(
                    format!("  📁 Directory: {}", node.path.display()),
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                )));
                preview_lines.push(Line::from(""));
                preview_lines.push(Line::from(Span::styled(
                    "  Press [Enter] or [Space] to expand/collapse directory in the tree.",
                    Style::default().fg(theme.muted),
                )));
            } else {
                let file_size_str = std::fs::metadata(&node.path)
                    .map(|m| format_file_size(m.len()))
                    .unwrap_or_else(|_| "0 B".to_string());

                match std::fs::read_to_string(&node.path) {
                    Ok(src) => {
                        let highlighted = highlight_source_file(&node.path, &src);
                        let total_lines = highlighted.len();
                        let num_width = total_lines.to_string().len().max(2);

                        title = format!(
                            " Preview: {} ({total_lines} lines, {file_size_str}) ",
                            node.name
                        );

                        for (row_idx, line) in highlighted.into_iter().enumerate() {
                            let line_num_span = super::line_number_span(row_idx, num_width, theme);
                            let mut spans = vec![line_num_span];
                            spans.extend(line.spans);
                            preview_lines.push(Line::from(spans));
                        }
                    }
                    Err(_) => {
                        title = format!(" Preview: {} ({file_size_str}) ", node.name);
                        preview_lines.push(Line::from(""));
                        preview_lines.push(Line::from(Span::styled(
                            "  (Binary or unreadable file)",
                            Style::default().fg(theme.muted),
                        )));
                    }
                }
            }
        }
    } else {
        preview_lines.push(Line::from("No files found in workspace directory."));
    }

    let preview = Paragraph::new(preview_lines)
        .block(theme.pane_block(title, app.focused_pane == FocusedPane::Preview))
        .scroll((app.preview_scroll, 0))
        .wrap(Wrap { trim: false });
    f.render_widget(preview, chunks[1]);
}

fn format_file_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

pub(super) fn explorer_hints(app: &App) -> &'static [KeyHint<'static>] {
    if app.is_filtering_tree {
        const HINTS: &[KeyHint<'static>] = &[
            KeyHint::new("Type", "Filter"),
            KeyHint::new("Enter", "Apply"),
            KeyHint::new("Esc", "Clear & exit"),
        ];
        HINTS
    } else if app.inline_editor.is_some() {
        const HINTS: &[KeyHint<'static>] = &[
            KeyHint::new("Ctrl+S", "Save"),
            KeyHint::new("Esc", "Exit edit"),
            KeyHint::new("Arrows", "Navigate"),
            KeyHint::new("Enter", "Newline"),
        ];
        HINTS
    } else if app.focused_pane == FocusedPane::Preview {
        const HINTS: &[KeyHint<'static>] = &[
            KeyHint::new("j/k", "Scroll"),
            KeyHint::new("e", "Edit"),
            KeyHint::new("E", "$EDITOR"),
            KeyHint::new("Esc", "Back to tree"),
            KeyHint::new("?", "Help"),
            KeyHint::new("q", "Quit"),
        ];
        HINTS
    } else if !app.tree_filter_input.is_empty() {
        const HINTS: &[KeyHint<'static>] = &[
            KeyHint::new("/", "Edit filter"),
            KeyHint::new("Esc", "Clear filter"),
            KeyHint::new("e", "Edit"),
            KeyHint::new("?", "Help"),
            KeyHint::new("q", "Quit"),
        ];
        HINTS
    } else {
        const HINTS: &[KeyHint<'static>] = &[
            KeyHint::new("1-4/Tab", "Tabs"),
            KeyHint::new("j/k", "Move"),
            KeyHint::new("Enter/Space", "Toggle"),
            KeyHint::new("e", "Edit"),
            KeyHint::new("E", "$EDITOR"),
            KeyHint::new("/", "Filter"),
            KeyHint::new("?", "Help"),
            KeyHint::new("q", "Quit"),
        ];
        HINTS
    }
}
