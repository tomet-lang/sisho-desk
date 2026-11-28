//! Batch Meta tab rendering: `.tmt` file list with metadata field
//! counts + metadata detail/diff preview + inline key/value input bar.

use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{List, ListItem, Paragraph, Wrap},
};
use sisho_tui::{KeyHint, Theme};

use super::diff::generate_colored_diff;
use sisho_desk_core::app::{App, FocusedPane, MetaEditTarget};

pub(super) fn render_batch_meta_view(f: &mut Frame, app: &mut App, area: Rect, theme: &Theme) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(1)])
        .split(area);

    render_meta_input_bar(f, app, rows[0], theme);

    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(40), Constraint::Percentage(60)])
        .split(rows[1]);

    let list_height = chunks[0].height.saturating_sub(2) as usize;
    app.adjust_meta_scrolloff(list_height);

    let items: Vec<ListItem> = app
        .meta_entries
        .iter()
        .enumerate()
        .map(|(idx, entry)| {
            let checkbox = if entry.selected { "[x] " } else { "[ ] " };
            let filename = entry
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file");

            let meta_count = entry.metadata.len();
            let line = Line::from(vec![
                Span::styled(checkbox, Style::default().fg(theme.success)),
                Span::raw(filename),
                Span::styled(
                    format!(" ({meta_count} meta fields)"),
                    Style::default().fg(theme.muted),
                ),
            ]);

            let style = if idx == app.meta_index {
                Style::default()
                    .bg(Color::Blue)
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };

            ListItem::new(line).style(style)
        })
        .collect();

    let visible_height = chunks[0].height.saturating_sub(2) as usize;
    let visible_items: Vec<ListItem> = items
        .into_iter()
        .skip(app.meta_scroll_offset)
        .take(visible_height)
        .collect();

    let list = List::new(visible_items).block(theme.pane_block(
        " Tomet Files (.tmt) ",
        app.focused_pane == FocusedPane::List,
    ));
    f.render_widget(list, chunks[0]);

    // Metadata Detail & Diff Pane
    let mut lines = Vec::new();
    if let Some(entry) = app.meta_entries.get_mut(app.meta_index) {
        entry.ensure_loaded();
        lines.push(Line::from(Span::styled(
            format!("--- METADATA FIELDS ({}) ---", entry.path.display()),
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )));
        if entry.metadata.is_empty() {
            lines.push(Line::from(Span::styled(
                "(No ::meta / ::config fields found)",
                Style::default().fg(theme.muted),
            )));
        } else {
            for (k, v) in &entry.metadata {
                lines.push(Line::from(vec![
                    Span::styled(
                        format!("{k}: "),
                        Style::default()
                            .fg(theme.warning)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::raw(v.to_string()),
                ]));
            }
        }
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "--- MODIFIED DIFF PREVIEW ---",
            Style::default()
                .fg(theme.success)
                .add_modifier(Modifier::BOLD),
        )));
        lines.extend(generate_colored_diff(
            &entry.original_src,
            &entry.modified_src,
        ));
    } else {
        lines.push(Line::from("No .tmt files found in directory."));
    }

    let detail = Paragraph::new(lines)
        .block(theme.pane_block(
            " Metadata & Source Diff Preview (PageUp/Down to scroll) ",
            app.focused_pane == FocusedPane::Preview,
        ))
        .scroll((app.preview_scroll, 0))
        .wrap(Wrap { trim: false });
    f.render_widget(detail, chunks[1]);
}

fn render_meta_input_bar(f: &mut Frame, app: &App, area: Rect, theme: &Theme) {
    let input_focused = app.meta_edit_target.is_some() || app.focused_pane == FocusedPane::Controls;
    let mut spans = vec![Span::raw(" ")];
    spans.extend(super::input_field_spans(
        "k",
        "Key",
        &app.meta_key_input,
        app.meta_edit_target == Some(MetaEditTarget::Key),
        theme,
    ));
    spans.push(Span::styled("   │   ", Style::default().fg(theme.muted)));
    spans.extend(super::input_field_spans(
        "v",
        "Value",
        &app.meta_val_input,
        app.meta_edit_target == Some(MetaEditTarget::Value),
        theme,
    ));
    spans.push(Span::styled("   │   ", Style::default().fg(theme.muted)));
    spans.push(theme.key_span("[e]"));
    spans.push(Span::styled(
        " Apply ::meta update",
        Style::default().fg(theme.muted),
    ));

    let bar = Paragraph::new(Line::from(spans))
        .block(theme.pane_block(" Batch ::meta Input ", input_focused));
    f.render_widget(bar, area);
}

pub(super) fn batch_meta_hints(app: &App) -> &'static [KeyHint<'static>] {
    if app.meta_edit_target.is_some() {
        const HINTS: &[KeyHint<'static>] = &[
            KeyHint::new("Type", "Input"),
            KeyHint::new("Enter", "Done"),
            KeyHint::new("Esc", "Clear / cancel"),
        ];
        HINTS
    } else {
        const HINTS: &[KeyHint<'static>] = &[
            KeyHint::new("1-4/Tab", "Tabs"),
            KeyHint::new("k", "Edit key"),
            KeyHint::new("v", "Edit value"),
            KeyHint::new("Space", "Toggle"),
            KeyHint::new("a", "Toggle all"),
            KeyHint::new("e", "Apply"),
            KeyHint::new("?", "Help"),
            KeyHint::new("q", "Quit"),
        ];
        HINTS
    }
}
