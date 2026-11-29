//! Ratatui UI Layout and widget rendering for Sisho Desk TUI.
//!
//! `draw` lays out the shared chrome (header/tabs, footer, modals --
//! this file) using `sisho-tui` primitives (`Theme`, `ShellLayout`,
//! `HeaderBar`, `FooterBar`, `ModalFrame`, `draw_help_modal`) and
//! delegates the main content area to a per-tab `render_*_view`
//! function in this module's submodules
//! (`explorer`/`migration`/`batch_meta`/`structural`). `diff`/`highlight`
//! hold tab-independent utilities (before/after diffing, `.tmt` syntax
//! highlighting) shared across the tab-specific view functions.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Clear, Paragraph, Wrap},
};
use sisho_tui::{
    FooterBar, HeaderBar, HelpRow, HelpSection, KeyHint, ModalFrame, ShellLayout, StatusLine,
    TabItem, Theme, draw_help_modal, draw_switcher_modal,
};

use crate::ToolSwitcher;
use sisho_desk_core::app::{ActiveTab, App, PendingConfirm};

mod batch_meta;
mod diff;
mod explorer;
mod highlight;
mod migration;
mod structural;

pub fn draw(f: &mut Frame, app: &mut App) {
    draw_with_switcher(f, app, &ToolSwitcher::default());
}

pub fn draw_with_switcher(f: &mut Frame, app: &mut App, switcher: &ToolSwitcher) {
    let theme = Theme::sisho();
    let shell = ShellLayout::split(f.area());

    let config_label = if let Some(path) = &app.printer_config_path {
        let short = path
            .strip_prefix(&app.dir_path)
            .ok()
            .and_then(|p| p.to_str())
            .filter(|s| s.len() <= 24)
            .map(str::to_string)
            .or_else(|| {
                path.file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| path.display().to_string());
        format!("config: {short}")
    } else {
        "config: default".to_string()
    };

    HeaderBar::new("sisho-desk")
        .context(config_label)
        .tabs([
            TabItem::new("1", "Explorer", app.active_tab == ActiveTab::Explorer),
            TabItem::new("2", "Migration", app.active_tab == ActiveTab::Migration),
            TabItem::new("3", "Batch Meta", app.active_tab == ActiveTab::BatchMeta),
            TabItem::new(
                "4",
                "Structural Grep",
                app.active_tab == ActiveTab::StructuralGrep,
            ),
        ])
        .render(f, shell.header, &theme);

    match app.active_tab {
        ActiveTab::Explorer => explorer::render_explorer_view(f, app, shell.body, &theme),
        ActiveTab::Migration => migration::render_migration_view(f, app, shell.body, &theme),
        ActiveTab::BatchMeta => batch_meta::render_batch_meta_view(f, app, shell.body, &theme),
        ActiveTab::StructuralGrep => structural::render_structural_view(f, app, shell.body, &theme),
    }

    render_footer(f, app, shell.footer, &theme, switcher.is_available());

    if let Some(confirm) = &app.pending_confirm {
        render_confirm_modal(f, confirm, f.area(), &theme);
    } else if switcher.is_open() {
        let items = switcher.items();
        draw_switcher_modal(f, f.area(), &items, &switcher.state, &theme);
    } else if app.show_help {
        render_help_modal(f, f.area(), &theme);
    }
}

/// Animated placeholder screen shown while the workspace scan (`App::new`)
/// runs on a background thread. `tick` is a monotonically increasing frame
/// counter driven by the caller's poll loop -- there's no real progress
/// percentage to report (the scan doesn't know the file count up front),
/// so this renders a spinner plus a sweeping indeterminate bar instead.
pub fn draw_loading(f: &mut Frame, tick: usize, message: &str) {
    let theme = Theme::sisho();
    let area = f.area();

    let width = 54.min(area.width.saturating_sub(4)).max(20);
    let height = 5.min(area.height.saturating_sub(2)).max(4);
    let popup_area = Rect {
        x: area.x + (area.width.saturating_sub(width)) / 2,
        y: area.y + (area.height.saturating_sub(height)) / 2,
        width,
        height,
    };

    f.render_widget(Clear, popup_area);

    let block = theme.pane_block(" sisho-desk ", true);

    const SPINNER: [char; 10] = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
    let spinner = SPINNER[tick % SPINNER.len()];

    let bar_width = (width as usize).saturating_sub(4).max(6);
    let segment_len = (bar_width / 4).max(1);
    let period = bar_width + segment_len;
    let pos = tick % period;

    let bar: String = (0..bar_width)
        .map(|i| {
            if i >= pos.saturating_sub(segment_len) && i < pos {
                '█'
            } else {
                '░'
            }
        })
        .collect();

    let text = vec![
        Line::from(Span::styled(
            format!("  {spinner} {message}"),
            Style::default()
                .fg(theme.warning)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            format!("  {bar}"),
            Style::default().fg(theme.primary),
        )),
    ];

    let p = Paragraph::new(text).block(block);
    f.render_widget(p, popup_area);
}

/// Renders an inline labeled text field with an active cursor when `active` is true.
pub(super) fn input_field_spans<'a>(
    key: &'static str,
    label: &'static str,
    value: &'a str,
    active: bool,
    theme: &Theme,
) -> Vec<Span<'a>> {
    let label_style = if active {
        Style::default()
            .fg(theme.primary)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme.muted)
    };
    let value_style = if active {
        Style::default().fg(Color::White)
    } else {
        Style::default().fg(theme.inactive_tab_fg)
    };

    let mut spans = vec![
        theme.key_span(format!("[{key}]")),
        Span::styled(format!(" {label}: "), label_style),
        Span::styled(value, value_style),
    ];
    if active {
        spans.push(Span::styled("█", Style::default().fg(theme.primary)));
    }
    spans
}

/// The dimmed gutter for a zero-based line index, padded to `width` digits.
pub(super) fn line_number_span(row_idx: usize, width: usize, theme: &Theme) -> Span<'static> {
    Span::styled(
        format!("{:>width$} │ ", row_idx + 1),
        Style::default().fg(theme.muted),
    )
}

fn render_footer(f: &mut Frame, app: &App, area: Rect, theme: &Theme, has_switcher: bool) {
    let base_hints: &[KeyHint<'static>] = match app.active_tab {
        ActiveTab::Explorer => explorer::explorer_hints(app),
        ActiveTab::Migration => migration::migration_hints(),
        ActiveTab::BatchMeta => batch_meta::batch_meta_hints(app),
        ActiveTab::StructuralGrep => structural::structural_hints(app),
    };
    let extended_hints: Vec<KeyHint<'static>>;
    let hints: &[KeyHint<'static>] = if has_switcher {
        let mut combined = base_hints.to_vec();
        combined.push(KeyHint::new("x", "Switch"));
        extended_hints = combined;
        &extended_hints
    } else {
        base_hints
    };

    let summary = app.workspace_summary();
    let status_text = format!("{summary} · {}", app.status_message);

    FooterBar::new()
        .hints(hints)
        .status(Some(StatusLine::info(status_text)))
        .render(f, area, theme);
}

fn render_help_modal(f: &mut Frame, area: Rect, theme: &Theme) {
    let sections = [
        HelpSection::new(
            "Navigation",
            [
                HelpRow::new(
                    "1-4",
                    "Switch tabs (1: Explorer, 2: Migration, 3: Batch Meta, 4: Structural Grep)",
                ),
                HelpRow::new("Tab / S-Tab", "Next / previous tab"),
                HelpRow::new("q / Ctrl+C", "Quit sisho-desk"),
                HelpRow::new("?", "Toggle this help popup"),
            ],
        ),
        HelpSection::new(
            "Explorer",
            [
                HelpRow::new("j / k (↑/↓)", "Navigate tree / scroll preview"),
                HelpRow::new("Enter / Space", "Expand or collapse directory"),
                HelpRow::new("e / E", "In-place edit (TUI) / Open in $EDITOR"),
                HelpRow::new("/", "Filter file tree by name or path (Esc clears)"),
            ],
        ),
        HelpSection::new(
            "Editing & Modal",
            [
                HelpRow::new("Ctrl+S", "Save changes in in-place editor"),
                HelpRow::new("Esc", "Exit editor / clear filter / cancel action"),
            ],
        ),
    ];

    draw_help_modal(
        f,
        area,
        " Help — sisho-desk ",
        &sections,
        Some("Press [?], [Esc], [Enter], or [q] to return."),
        theme,
    );
}

fn render_confirm_modal(f: &mut Frame, confirm: &PendingConfirm, area: Rect, theme: &Theme) {
    let inner = ModalFrame::new(" Action Confirmation ", 64, 30)
        .border_color(theme.warning)
        .render(f, area, theme);

    let text = vec![
        Line::from(""),
        Line::from(Span::styled(
            format!("  {}", confirm.message),
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(vec![
            Span::raw("  "),
            Span::styled(
                "[y / Enter] ",
                Style::default()
                    .fg(theme.success)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("Confirm & Execute    "),
            Span::styled(
                "[n / Esc] ",
                Style::default()
                    .fg(theme.error)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("Cancel"),
        ]),
    ];

    let p = Paragraph::new(text).wrap(Wrap { trim: false });
    f.render_widget(p, inner);
}
