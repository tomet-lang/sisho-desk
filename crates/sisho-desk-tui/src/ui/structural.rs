//! Structural Grep tab rendering: match list + refactoring diff
//! preview + inline query/replace input bar.

use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{List, ListItem, Paragraph, Wrap},
};
use sisho_tui::{KeyHint, Theme};

use super::diff::generate_colored_diff;
use sisho_desk_core::app::{App, FocusedPane, StructuralInputTarget};

pub(super) fn render_structural_view(f: &mut Frame, app: &mut App, area: Rect, theme: &Theme) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(1)])
        .split(area);

    render_structural_input_bar(f, app, rows[0], theme);

    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(40), Constraint::Percentage(60)])
        .split(rows[1]);

    let list_height = chunks[0].height.saturating_sub(2) as usize;
    app.adjust_structural_scrolloff(list_height);

    let items: Vec<ListItem> = app
        .structural_matches
        .iter()
        .enumerate()
        .map(|(idx, m)| {
            let checkbox = if m.selected { "[x] " } else { "[ ] " };
            let filename = m
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file");

            let line = Line::from(vec![
                Span::styled(checkbox, Style::default().fg(theme.success)),
                Span::raw(filename),
                Span::styled(
                    format!(" ({} match)", m.match_count),
                    Style::default().fg(theme.warning),
                ),
            ]);

            let style = if idx == app.structural_index {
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
        .skip(app.structural_scroll_offset)
        .take(visible_height)
        .collect();

    let list = List::new(visible_items).block(theme.pane_block(
        " Structural Search Matches ",
        app.focused_pane == FocusedPane::List,
    ));
    f.render_widget(list, chunks[0]);

    // Diff Pane
    let mut diff_lines = Vec::new();
    if let Some(m) = app.structural_matches.get(app.structural_index) {
        diff_lines.push(Line::from(Span::styled(
            format!("--- REFACTORED DIFF PREVIEW ({}) ---", m.path.display()),
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )));
        diff_lines.extend(generate_colored_diff(&m.original_src, &m.modified_src));
    } else {
        diff_lines.push(Line::from("No matching elements found."));
    }

    let diff = Paragraph::new(diff_lines)
        .block(theme.pane_block(
            " Refactoring Diff Preview (PageUp/Down to scroll) ",
            app.focused_pane == FocusedPane::Preview,
        ))
        .scroll((app.preview_scroll, 0))
        .wrap(Wrap { trim: false });
    f.render_widget(diff, chunks[1]);
}

fn render_structural_input_bar(f: &mut Frame, app: &App, area: Rect, theme: &Theme) {
    let input_focused =
        app.structural_input_target.is_some() || app.focused_pane == FocusedPane::Controls;
    let mut spans = vec![Span::raw(" ")];
    let fields = [
        (
            "t",
            "Tag",
            app.query_tag_input.as_str(),
            StructuralInputTarget::QueryTag,
        ),
        (
            "k",
            "Key",
            app.query_key_input.as_str(),
            StructuralInputTarget::QueryKey,
        ),
        (
            "v",
            "Val",
            app.query_val_input.as_str(),
            StructuralInputTarget::QueryVal,
        ),
        (
            "r",
            "Replace",
            app.replace_to_input.as_str(),
            StructuralInputTarget::ReplaceTo,
        ),
    ];

    for (idx, (key, label, value, target)) in fields.into_iter().enumerate() {
        if idx > 0 {
            spans.push(Span::styled("  │  ", Style::default().fg(theme.muted)));
        }
        spans.extend(super::input_field_spans(
            key,
            label,
            value,
            app.structural_input_target == Some(target),
            theme,
        ));
    }

    let bar = Paragraph::new(Line::from(spans))
        .block(theme.pane_block(" Structural Query & Replace ", input_focused));
    f.render_widget(bar, area);
}

pub(super) fn structural_hints(app: &App) -> &'static [KeyHint<'static>] {
    if app.structural_input_target.is_some() {
        const HINTS: &[KeyHint<'static>] = &[
            KeyHint::new("Type", "Input"),
            KeyHint::new("Enter", "Done"),
            KeyHint::new("Esc", "Clear / cancel"),
        ];
        HINTS
    } else {
        const HINTS: &[KeyHint<'static>] = &[
            KeyHint::new("1-4/Tab", "Tabs"),
            KeyHint::new("t/k/v", "Query"),
            KeyHint::new("r", "Replace"),
            KeyHint::new("s", "Search"),
            KeyHint::new("c", "Clear"),
            KeyHint::new("e", "Apply"),
            KeyHint::new("?", "Help"),
            KeyHint::new("q", "Quit"),
        ];
        HINTS
    }
}
