//! Workspace and agent fuzzy pickers — filter-as-you-type overlays launched
//! from keybindings (find_workspace / find_agent).

use ratatui::{
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Clear, Paragraph},
    Frame,
};

use super::{
    scrollbar::{render_scrollbar, should_show_scrollbar},
    status::state_icon,
    text::{display_width_u16, middle_elide, truncate_end},
    widgets::{panel_contrast_fg, render_panel_shell},
};
use crate::app::state::{AppState, PickerEntry, PickerState};
use crate::terminal::TerminalRuntimeRegistry;

pub(super) fn render_workspace_picker_overlay(
    app: &AppState,
    terminal_runtimes: &TerminalRuntimeRegistry,
    frame: &mut Frame,
) {
    let entries = app.workspace_picker_entries_from(terminal_runtimes);
    render_picker_overlay(
        app,
        &app.workspace_picker,
        &entries,
        "filter workspaces by name or directory",
        entries.len(),
        "workspaces",
        frame,
    );
}

pub(super) fn render_agent_picker_overlay(
    app: &AppState,
    terminal_runtimes: &TerminalRuntimeRegistry,
    frame: &mut Frame,
) {
    let entries = app.agent_picker_entries_from(terminal_runtimes);
    render_picker_overlay(
        app,
        &app.agent_picker,
        &entries,
        "filter agents by name",
        entries.len(),
        "agents",
        frame,
    );
}

fn render_picker_overlay(
    app: &AppState,
    picker: &PickerState,
    entries: &[PickerEntry],
    placeholder: &str,
    total: usize,
    noun: &str,
    frame: &mut Frame,
) {
    let popup = app.picker_popup_rect();
    let Some(inner) = render_panel_shell(frame, popup, app.palette.accent, app.palette.panel_bg)
    else {
        return;
    };

    let search = app.picker_search_rect();
    let body = app.picker_body_rect();
    let footer = app.picker_footer_rect();
    render_search(app, picker, search, placeholder, total, noun, frame);

    if body.height > 0 {
        render_separator(frame, Rect::new(inner.x, search.y + 1, inner.width, 1), app);
        render_rows(app, picker, entries, frame, body);
        render_picker_scrollbar(app, picker, entries, frame, body);
    }
    render_footer(app, picker, frame, footer);
}

fn render_search(
    app: &AppState,
    picker: &PickerState,
    area: Rect,
    placeholder: &str,
    total: usize,
    noun: &str,
    frame: &mut Frame,
) {
    let p = &app.palette;
    let focus_style = if picker.search_focused {
        Style::default().fg(p.accent).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(p.overlay0)
    };
    let query = picker.query.trim();
    let mut spans = vec![Span::styled(" / ", focus_style)];
    if query.is_empty() {
        spans.push(Span::styled(
            placeholder.to_string(),
            Style::default().fg(p.overlay0),
        ));
    } else {
        spans.push(Span::styled(query.to_string(), Style::default().fg(p.text)));
    }
    spans.push(Span::styled(
        format!(
            "{total:>width$} {noun}",
            width = area.width.saturating_sub(16) as usize
        ),
        Style::default().fg(p.overlay0),
    ));
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn render_separator(frame: &mut Frame, area: Rect, app: &AppState) {
    if area.height == 0 || area.width == 0 {
        return;
    }
    let line = "─".repeat(area.width as usize);
    frame.render_widget(
        Paragraph::new(line).style(Style::default().fg(app.palette.surface1)),
        area,
    );
}

fn render_rows(
    app: &AppState,
    picker: &PickerState,
    entries: &[PickerEntry],
    frame: &mut Frame,
    body: Rect,
) {
    let filtered = picker.filtered_indices(entries);
    if filtered.is_empty() {
        frame.render_widget(
            Paragraph::new(" no matches").style(Style::default().fg(app.palette.overlay0)),
            Rect::new(body.x, body.y, body.width, 1),
        );
        return;
    }
    let selected_idx = picker.selected_entry_index(entries);
    let viewport = body.height as usize;
    let start = picker.scroll.min(filtered.len());
    let end = filtered.len().min(start.saturating_add(viewport));
    for (visible_idx, entry_idx) in filtered[start..end].iter().enumerate() {
        let y = body.y + visible_idx as u16;
        let rect = Rect::new(body.x, y, body.width, 1);
        let selected = Some(*entry_idx) == selected_idx;
        render_row(app, frame, rect, &entries[*entry_idx], selected);
    }
}

fn render_row(app: &AppState, frame: &mut Frame, rect: Rect, entry: &PickerEntry, selected: bool) {
    let p = &app.palette;
    frame.render_widget(Clear, rect);
    let base_style = if selected {
        Style::default().bg(p.accent).fg(panel_contrast_fg(p))
    } else {
        Style::default().bg(p.panel_bg).fg(p.text)
    };
    let dim_style = if selected {
        base_style
    } else {
        Style::default().fg(p.overlay0).bg(p.panel_bg)
    };
    let text_style = if selected {
        base_style.add_modifier(Modifier::BOLD)
    } else if entry.is_current {
        Style::default()
            .fg(p.text)
            .bg(p.panel_bg)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(p.subtext0).bg(p.panel_bg)
    };
    let (status_icon, status_style) =
        state_icon(entry.status, entry.seen, app.status_indicators, p);
    let status_style = if selected {
        base_style.add_modifier(Modifier::BOLD)
    } else {
        status_style.bg(p.panel_bg)
    };

    let current = if entry.is_current { "◆" } else { " " };
    let gutter = format!(" {current} ");
    let gutter_style = if selected {
        base_style
    } else if entry.is_current {
        Style::default().fg(p.accent).bg(p.panel_bg)
    } else {
        dim_style
    };

    let detail_width = if rect.width >= 60 {
        (rect.width / 2).min(48)
    } else {
        0
    };
    let left_budget = rect
        .width
        .saturating_sub(detail_width)
        .saturating_sub(display_width_u16(&format!("{gutter} ")))
        .saturating_sub(3) as usize;
    let title = truncate_end(&entry.label, left_budget);

    let spans = vec![
        Span::styled(gutter, gutter_style),
        Span::styled(" ", base_style),
        Span::styled(status_icon, status_style),
        Span::raw(" "),
        Span::styled(title, text_style),
    ];
    frame.render_widget(Paragraph::new(Line::from(spans)).style(base_style), rect);

    if detail_width > 0 {
        let detail_rect = Rect::new(
            rect.x + rect.width.saturating_sub(detail_width),
            rect.y,
            detail_width,
            1,
        );
        let detail = middle_elide(&entry.detail, detail_width.saturating_sub(2) as usize);
        let detail_style = if selected {
            base_style
        } else {
            Style::default().fg(p.overlay0).bg(p.panel_bg)
        };
        frame.render_widget(
            Paragraph::new(format!(" {detail}")).style(detail_style),
            detail_rect,
        );
    }
}

fn render_picker_scrollbar(
    app: &AppState,
    picker: &PickerState,
    entries: &[PickerEntry],
    frame: &mut Frame,
    body: Rect,
) {
    if body.width <= 1 || body.height == 0 {
        return;
    }
    let viewport = body.height as usize;
    let line_count = picker.filtered_indices(entries).len();
    if line_count <= viewport {
        return;
    }
    let metrics = crate::pane::ScrollMetrics {
        viewport_rows: viewport,
        offset_from_bottom: line_count
            .saturating_sub(viewport)
            .saturating_sub(picker.scroll),
        max_offset_from_bottom: line_count.saturating_sub(viewport),
    };
    if !should_show_scrollbar(metrics) {
        return;
    }
    let track = Rect::new(body.x + body.width - 1, body.y, 1, body.height);
    render_scrollbar(
        frame,
        metrics,
        track,
        app.palette.surface_dim,
        app.palette.overlay0,
        "▕",
    );
}

fn render_footer(app: &AppState, picker: &PickerState, frame: &mut Frame, area: Rect) {
    if area.height == 0 {
        return;
    }
    let p = &app.palette;
    let key = Style::default().fg(p.accent).add_modifier(Modifier::BOLD);
    let dim = Style::default().fg(p.overlay0);
    let line = if picker.search_focused {
        // Esc closes an untouched picker and only steps back to the list once
        // a query exists; keep the hint honest about which one it will do.
        let esc_hint = if picker.query.trim().is_empty() {
            " close"
        } else {
            " back"
        };
        Line::from(vec![
            Span::styled(" enter", key),
            Span::styled(" jump  ", dim),
            Span::styled("↑↓", key),
            Span::styled(" move  ", dim),
            Span::styled("ctrl+u", key),
            Span::styled(" clear  ", dim),
            Span::styled("esc", key),
            Span::styled(esc_hint, dim),
        ])
    } else {
        Line::from(vec![
            Span::styled(" enter", key),
            Span::styled(" jump  ", dim),
            Span::styled("/", key),
            Span::styled(" search  ", dim),
            Span::styled("j/k/↑↓", key),
            Span::styled(" move  ", dim),
            Span::styled("esc", key),
            Span::styled(" close", dim),
        ])
    };
    frame.render_widget(Paragraph::new(line), area);
}
