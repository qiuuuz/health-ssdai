use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Cell, Clear, Gauge, Paragraph, Row, Sparkline, Table, Wrap,
};
use ratatui::Frame;

use crate::model::{format_bytes, GuardMode, ProcessTag, SwapSeverity, TreeStatus};
use crate::tui::app::{redact_sensitive_command, ActiveModal, TuiApp};

pub fn draw(f: &mut Frame, app: &mut TuiApp) {
    let p = app.theme.palette();
    let area = f.area();

    // Fill background with theme color.
    f.render_widget(Block::default().style(Style::default().bg(p.bg)), area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Top header bar
            Constraint::Length(5), // RAM + Swap sparklines
            Constraint::Min(8),    // Process-Tree table
            Constraint::Length(2), // Event banner
            Constraint::Length(2), // Keybind footer
        ])
        .split(area);

    draw_header(f, app, chunks[0]);
    draw_gauges(f, app, chunks[1]);
    draw_table(f, app, chunks[2]);
    draw_banner(f, app, chunks[3]);
    draw_footer(f, app, chunks[4]);

    if let Some(modal) = app.modal.clone() {
        draw_modal(f, app, &modal, area);
    }
}

fn draw_header(f: &mut Frame, app: &TuiApp, area: Rect) {
    let p = app.theme.palette();
    let smart = &app.snapshot.smart;

    let health_span = match smart.health_pct {
        Some(pct) => {
            let color = if pct >= 85 {
                p.safe
            } else if pct >= 60 {
                p.warn
            } else {
                p.danger
            };
            Span::styled(
                format!("{}% ●", pct),
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            )
        }
        None => Span::styled("N/A", Style::default().fg(p.muted)),
    };

    let tbw_str = smart
        .lifetime_tbw_bytes
        .map(|b| format!("{:.1} TB", (b as f64) / 1_000_000_000_000.0))
        .unwrap_or_else(|| "N/A".to_string());

    let temp_str = smart
        .temperature_c
        .map(|t| format!("{}°C", t))
        .unwrap_or_else(|| "--°C".to_string());

    let mode_color = match app.mode {
        GuardMode::ArmedAi => p.ai_badge,
        GuardMode::ArmedAll => p.danger,
        GuardMode::MonitorOnly => p.muted,
    };

    let mut spans = vec![
        Span::styled(
            " 🛡 ssdai v0.1.0 ",
            Style::default().fg(p.brand).add_modifier(Modifier::BOLD),
        ),
        Span::styled("│ ", Style::default().fg(p.border_muted)),
        Span::styled(
            format!("[{}] ", app.mode.label()),
            Style::default().fg(mode_color).add_modifier(Modifier::BOLD),
        ),
    ];

    if app.is_demo {
        spans.push(Span::styled(
            "[DEMO] ",
            Style::default().fg(p.warn).add_modifier(Modifier::BOLD),
        ));
    }
    if app.privacy_mode {
        spans.push(Span::styled(
            "[PRIVACY] ",
            Style::default().fg(p.frozen).add_modifier(Modifier::BOLD),
        ));
    }

    spans.extend([
        Span::styled("│ SSD: ", Style::default().fg(p.muted)),
        health_span,
        Span::styled(
            format!(" ({}, {}) ", tbw_str, temp_str),
            Style::default().fg(p.text),
        ),
        Span::styled("│ Session: ", Style::default().fg(p.muted)),
        Span::styled(
            format_bytes(app.snapshot.session_total_written_bytes),
            Style::default().fg(p.warn).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(" │ Theme: {}", app.theme.label()),
            Style::default().fg(p.muted),
        ),
    ]);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(p.border))
        .style(Style::default().bg(p.surface));

    let para = Paragraph::new(Line::from(spans)).block(block);
    f.render_widget(para, area);
}

fn draw_gauges(f: &mut Frame, app: &TuiApp, area: Rect) {
    let p = app.theme.palette();
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(area);

    // Left: RAM Gauge + Disk Write Sparkline
    let left_rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(2), Constraint::Min(3)])
        .split(cols[0]);

    let ram_pct = app.snapshot.swap.ram_pct();
    let ram_color = if ram_pct >= 90.0 {
        p.danger
    } else if ram_pct >= 75.0 {
        p.warn
    } else {
        p.safe
    };
    let ram_label = format!(
        "RAM {:.0}% ({} / {})",
        ram_pct,
        format_bytes(app.snapshot.swap.ram_used_bytes),
        format_bytes(app.snapshot.swap.ram_total_bytes)
    );
    let ram_gauge = Gauge::default()
        .block(
            Block::default()
                .borders(Borders::LEFT | Borders::RIGHT | Borders::TOP)
                .border_style(Style::default().fg(p.border_muted))
                .style(Style::default().bg(p.surface)),
        )
        .gauge_style(Style::default().fg(ram_color).bg(p.bg))
        .percent(ram_pct.round().clamp(0.0, 100.0) as u16)
        .label(Span::styled(
            ram_label,
            Style::default().fg(p.text).add_modifier(Modifier::BOLD),
        ));
    f.render_widget(ram_gauge, left_rows[0]);

    let curr_mb_s = app.write_history_mb_s.last().copied().unwrap_or(0);
    let write_spark = Sparkline::default()
        .block(
            Block::default()
                .title(Span::styled(
                    format!(" Disk Write Flow ({} MB/s) ", curr_mb_s),
                    Style::default().fg(p.brand),
                ))
                .borders(Borders::LEFT | Borders::RIGHT | Borders::BOTTOM)
                .border_style(Style::default().fg(p.border_muted))
                .style(Style::default().bg(p.surface)),
        )
        .data(&app.write_history_mb_s)
        .style(Style::default().fg(if curr_mb_s >= 100 { p.warn } else { p.brand }));
    f.render_widget(write_spark, left_rows[1]);

    // Right: Swap Thrashing Status + Swap-Out Sparkline
    let swap = &app.snapshot.swap;
    let (swap_badge, swap_color) = match swap.severity {
        SwapSeverity::Thrashing => ("⚠ THRASHING", p.danger),
        SwapSeverity::Elevated => ("▲ ELEVATED", p.warn),
        SwapSeverity::Normal => ("● NORMAL", p.safe),
    };

    let culprit_str = swap
        .top_ai_culprit
        .as_ref()
        .map(|(_, name, rss)| format!(" · Top AI: {} ({})", name, format_bytes(*rss)))
        .unwrap_or_default();

    let swap_title = format!(
        " SWAP {} (+{:.0} MB/m){} ",
        swap_badge, swap.swap_out_mb_per_min, culprit_str
    );

    let swap_spark = Sparkline::default()
        .block(
            Block::default()
                .title(Span::styled(
                    swap_title,
                    Style::default()
                        .fg(swap_color)
                        .add_modifier(Modifier::BOLD),
                ))
                .borders(Borders::ALL)
                .border_style(Style::default().fg(if swap.severity == SwapSeverity::Thrashing {
                    p.danger
                } else {
                    p.border_muted
                }))
                .style(Style::default().bg(p.surface)),
        )
        .data(&app.swap_history_mb_m)
        .style(Style::default().fg(swap_color));
    f.render_widget(swap_spark, cols[1]);
}

fn draw_table(f: &mut Frame, app: &mut TuiApp, area: Rect) {
    let p = app.theme.palette();

    let header = Row::new([
        Cell::from("PID"),
        Cell::from("PROCESS TREE"),
        Cell::from("TAG"),
        Cell::from("RAM"),
        Cell::from("WRITE/s"),
        Cell::from("SESSION / BUDGET"),
        Cell::from("STATUS"),
    ])
    .style(
        Style::default()
            .fg(p.brand)
            .bg(p.surface)
            .add_modifier(Modifier::BOLD),
    );

    let privacy = app.privacy_mode;
    let rows: Vec<Row> = app
        .visible_trees()
        .into_iter()
        .map(|t| {
            let mut label = if privacy {
                redact_sensitive_command(&t.display_command)
            } else {
                t.name.clone()
            };
            if label.len() > 30 {
                label.truncate(27);
                label.push_str("...");
            }
            if t.child_count > 0 {
                label = format!("{} (+{})", label, t.child_count);
            }

            let tag_color = match t.tag {
                ProcessTag::Ai => p.ai_badge,
                ProcessTag::Dev => p.dev_badge,
                ProcessTag::System => p.muted,
                ProcessTag::Other => p.text,
            };

            let status_color = match t.status {
                TreeStatus::Frozen => p.frozen,
                TreeStatus::ExceededWarn | TreeStatus::Killed => p.danger,
                TreeStatus::HighIo => p.warn,
                TreeStatus::Safe => p.safe,
            };

            let bar = render_mini_bar(t.budget_ratio(), 8);
            let budget_cell = format!(
                "{} {} / {}",
                bar,
                format_bytes(t.session_written_bytes),
                format_bytes(t.budget_bytes)
            );

            let speed_str = if t.unreadable_io {
                "N/A (sys)".to_string()
            } else {
                format!("{}/s", format_bytes(t.write_bps))
            };

            let row_style = if t.status == TreeStatus::Frozen {
                Style::default().fg(p.frozen)
            } else {
                Style::default().fg(p.text)
            };

            Row::new([
                Cell::from(format!("{}", t.root_pid)),
                Cell::from(label),
                Cell::from(Span::styled(
                    format!(" {} ", t.tag.label()),
                    Style::default()
                        .fg(tag_color)
                        .add_modifier(Modifier::BOLD),
                )),
                Cell::from(format_bytes(t.rss_bytes)),
                Cell::from(Span::styled(
                    speed_str,
                    Style::default().fg(if t.write_bps >= 50 * 1024 * 1024 {
                        p.warn
                    } else {
                        p.text
                    }),
                )),
                Cell::from(Span::styled(budget_cell, Style::default().fg(status_color))),
                Cell::from(Span::styled(
                    t.status.label(),
                    Style::default()
                        .fg(status_color)
                        .add_modifier(Modifier::BOLD),
                )),
            ])
            .style(row_style)
        })
        .collect();

    let filter_title = if app.ai_only_filter {
        " Process Trees [AI Filter: ON] "
    } else {
        " Process Trees [All Active] "
    };

    let widths = [
        Constraint::Length(7),
        Constraint::Min(24),
        Constraint::Length(6),
        Constraint::Length(10),
        Constraint::Length(12),
        Constraint::Length(27),
        Constraint::Length(14),
    ];

    let table = Table::new(rows, widths)
        .header(header)
        .block(
            Block::default()
                .title(Span::styled(filter_title, Style::default().fg(p.border)))
                .borders(Borders::ALL)
                .border_style(Style::default().fg(p.border_muted))
                .style(Style::default().bg(p.bg)),
        )
        .row_highlight_style(
            Style::default()
                .bg(p.row_highlight)
                .add_modifier(Modifier::BOLD),
        );

    f.render_stateful_widget(table, area, &mut app.table_state);
}

fn draw_banner(f: &mut Frame, app: &TuiApp, area: Rect) {
    let p = app.theme.palette();
    let color = if app.status_banner.contains("FROZEN") || app.status_banner.contains("CIRCUIT") {
        p.frozen
    } else if app.status_banner.contains("WARNING") || app.status_banner.contains("ERROR") {
        p.warn
    } else {
        p.muted
    };

    let para = Paragraph::new(Line::from(vec![
        Span::styled(" ▶ ", Style::default().fg(p.brand)),
        Span::styled(&app.status_banner, Style::default().fg(color)),
    ]))
    .style(Style::default().bg(p.surface));
    f.render_widget(para, area);
}

fn draw_footer(f: &mut Frame, app: &TuiApp, area: Rect) {
    let p = app.theme.palette();
    let line = Line::from(vec![
        key_span("↑/↓", p.brand),
        Span::styled(" Select  ", Style::default().fg(p.muted)),
        key_span("F", p.frozen),
        Span::styled(" Freeze  ", Style::default().fg(p.muted)),
        key_span("R", p.safe),
        Span::styled(" Resume  ", Style::default().fg(p.muted)),
        key_span("K", p.danger),
        Span::styled(" Kill  ", Style::default().fg(p.muted)),
        key_span("B", p.warn),
        Span::styled(" +10GB  ", Style::default().fg(p.muted)),
        key_span("G", p.ai_badge),
        Span::styled(" Mode  ", Style::default().fg(p.muted)),
        key_span("T", p.brand),
        Span::styled(" Theme  ", Style::default().fg(p.muted)),
        key_span("X", p.frozen),
        Span::styled(" Privacy  ", Style::default().fg(p.muted)),
        key_span("A", p.ai_badge),
        Span::styled(" AI-Only  ", Style::default().fg(p.muted)),
        key_span("S", p.safe),
        Span::styled(" Share  ", Style::default().fg(p.muted)),
        key_span("Q", p.text),
        Span::styled(" Quit", Style::default().fg(p.muted)),
    ]);

    let footer = Paragraph::new(line).style(Style::default().bg(p.bg));
    f.render_widget(footer, area);
}

fn draw_modal(f: &mut Frame, app: &TuiApp, modal: &ActiveModal, area: Rect) {
    let p = app.theme.palette();
    let popup = centered_rect(72, 55, area);
    f.render_widget(Clear, popup);

    match modal {
        ActiveModal::ConfirmKill { root_pid, name } => {
            let block = Block::default()
                .title(Span::styled(
                    " ⚠ Confirm Process Tree Termination ",
                    Style::default().fg(p.danger).add_modifier(Modifier::BOLD),
                ))
                .borders(Borders::ALL)
                .border_style(Style::default().fg(p.danger))
                .style(Style::default().bg(p.surface));
            let text = vec![
                Line::from(""),
                Line::from(Span::styled(
                    format!("Terminate {} (PID {}) and its children?", name, root_pid),
                    Style::default().fg(p.text).add_modifier(Modifier::BOLD),
                )),
                Line::from(""),
                Line::from(Span::styled(
                    "Tip: Use [F] Freeze instead if you want to keep unsaved state in RAM.",
                    Style::default().fg(p.muted),
                )),
                Line::from(""),
                Line::from(vec![
                    Span::styled(
                        "  [Y] Confirm Kill   ",
                        Style::default().fg(p.danger).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        "  [N / Esc] Cancel",
                        Style::default().fg(p.safe).add_modifier(Modifier::BOLD),
                    ),
                ]),
            ];
            f.render_widget(
                Paragraph::new(text).block(block).wrap(Wrap { trim: true }),
                popup,
            );
        }
        ActiveModal::ShareReceipt { markdown } => {
            let block = Block::default()
                .title(Span::styled(
                    " 📋 Shareable Markdown SSD Wear Receipt ([Esc] to Close) ",
                    Style::default().fg(p.safe).add_modifier(Modifier::BOLD),
                ))
                .borders(Borders::ALL)
                .border_style(Style::default().fg(p.safe))
                .style(Style::default().bg(p.surface));
            f.render_widget(
                Paragraph::new(markdown.as_str())
                    .style(Style::default().fg(p.text))
                    .block(block)
                    .wrap(Wrap { trim: false }),
                popup,
            );
        }
    }
}

fn key_span(key: &'static str, color: ratatui::style::Color) -> Span<'static> {
    Span::styled(
        format!("[{}]", key),
        Style::default().fg(color).add_modifier(Modifier::BOLD),
    )
}

fn render_mini_bar(ratio: f64, width: usize) -> String {
    let clamped = ratio.clamp(0.0, 1.0);
    let filled = ((clamped * width as f64).round() as usize).min(width);
    format!("{}{}", "█".repeat(filled), "░".repeat(width - filled))
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let vert = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vert[1])[1]
}
