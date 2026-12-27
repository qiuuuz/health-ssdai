use ratatui::layout::{Alignment, Constraint, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::symbols;
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Cell, Clear, LineGauge, Padding, Paragraph, Row, Sparkline, Table,
    Wrap,
};
use ratatui::Frame;

use crate::model::{
    format_bytes, GuardMode, LogicalTree, ProcessTag, SmartHealth, SwapMetrics, SwapSeverity,
    TreeStatus,
};
use crate::tui::app::{redact_sensitive_command, ActiveModal, TuiApp};
use crate::tui::theme::ThemePalette;

pub fn render(frame: &mut Frame, app: &mut TuiApp) {
    let palette = app.theme.palette();
    let area = frame.area();

    // Paint a calm, uniform base canvas across the entire viewport.
    frame.render_widget(
        Block::default().style(Style::default().bg(palette.bg_base)),
        area,
    );

    // Subtle horizontal breathing room so content never crowds terminal edges.
    let canvas = if area.width >= 60 {
        area.inner(Margin::new(1, 0))
    } else {
        area
    };

    let zones = Layout::vertical([
        Constraint::Length(2), // 1. Minimalist hairline header
        Constraint::Length(1), //    Airy spacer
        Constraint::Length(6), // 2. Dual telemetry cards
        Constraint::Length(1), //    Airy spacer
        Constraint::Min(8),    // 3. Process-tree table
        Constraint::Length(3), // 4. Minimalist inspector & event strip (top hairline)
        Constraint::Length(2), // 5. Quiet footer (top hairline)
    ])
    .split(canvas);

    render_header(frame, app, &palette, zones[0]);
    render_telemetry_cards(frame, app, &palette, zones[2]);
    render_process_table(frame, app, &palette, zones[4]);
    render_inspector_strip(frame, app, &palette, zones[5]);
    render_footer(frame, &palette, zones[6]);

    if let Some(modal) = app.modal.clone() {
        render_modal(frame, &modal, &palette, area);
    }
}

fn card_block<'a>(palette: &ThemePalette, border_color: Color) -> Block<'a> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_color))
        .style(Style::default().bg(palette.bg_panel))
        .padding(Padding::horizontal(1))
}

fn render_header(frame: &mut Frame, app: &TuiApp, palette: &ThemePalette, area: Rect) {
    // Open hairline header (no heavy box enclosure).
    let header_rule = Block::default()
        .borders(Borders::BOTTOM)
        .border_style(Style::default().fg(palette.border))
        .style(Style::default().bg(palette.bg_base));
    let inner = header_rule.inner(area);
    frame.render_widget(header_rule, area);

    let cols =
        Layout::horizontal([Constraint::Percentage(46), Constraint::Percentage(54)]).split(inner);

    let (mode_dot_color, mode_label) = match app.guard_mode {
        GuardMode::ArmedAi => (palette.safe, "AI Guard"),
        GuardMode::ArmedAll => (palette.warn, "Full Guard"),
        GuardMode::MonitorOnly => (palette.subtext, "Monitor"),
    };

    let mut left_spans = vec![
        Span::styled("◆ ", Style::default().fg(palette.brand)),
        Span::styled(
            "ssdai",
            Style::default()
                .fg(palette.text)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("  ·  ", Style::default().fg(palette.muted)),
        Span::styled("● ", Style::default().fg(mode_dot_color)),
        Span::styled(mode_label, Style::default().fg(palette.text)),
    ];

    if app.demo_mode {
        left_spans.push(Span::raw("  "));
        left_spans.push(Span::styled(
            " DEMO ",
            Style::default()
                .fg(palette.ai)
                .bg(palette.bg_highlight)
                .add_modifier(Modifier::BOLD),
        ));
    }

    if app.privacy_mode {
        left_spans.push(Span::raw("  "));
        left_spans.push(Span::styled(
            " PRIVACY ",
            Style::default()
                .fg(palette.frozen)
                .bg(palette.bg_highlight)
                .add_modifier(Modifier::BOLD),
        ));
    }

    if app.ai_only_filter {
        left_spans.push(Span::raw("  "));
        left_spans.push(Span::styled(
            " AI ONLY ",
            Style::default().fg(palette.ai).bg(palette.bg_highlight),
        ));
    }

    frame.render_widget(Paragraph::new(Line::from(left_spans)), cols[0]);

    let (health_spans, session_written) = match &app.snapshot {
        Some(snap) => (
            format_smart_summary(&snap.smart, palette),
            format_bytes(snap.session_total_written_bytes),
        ),
        None => (
            vec![Span::styled(
                "● SMART --",
                Style::default().fg(palette.subtext),
            )],
            "0 B".to_string(),
        ),
    };

    let mut right_spans = health_spans;
    right_spans.push(Span::styled("  │  ", Style::default().fg(palette.border)));
    right_spans.push(Span::styled(
        "Session ",
        Style::default().fg(palette.subtext),
    ));
    right_spans.push(Span::styled(
        session_written,
        Style::default()
            .fg(palette.text)
            .add_modifier(Modifier::BOLD),
    ));
    right_spans.push(Span::styled("  │  ", Style::default().fg(palette.border)));
    right_spans.push(Span::styled(
        app.theme.label(),
        Style::default().fg(palette.subtext),
    ));

    frame.render_widget(
        Paragraph::new(Line::from(right_spans).right_aligned()),
        cols[1],
    );
}

fn format_smart_summary<'a>(smart: &SmartHealth, palette: &ThemePalette) -> Vec<Span<'a>> {
    let health_color = match smart.health_pct {
        Some(pct) if pct >= 80 => palette.safe,
        Some(pct) if pct >= 50 => palette.warn,
        Some(_) => palette.danger,
        None => palette.subtext,
    };

    let health_txt = smart
        .health_pct
        .map(|p| format!("{p}%"))
        .unwrap_or_else(|| "--".to_string());
    let temp_txt = smart
        .temperature_c
        .map(|t| format!("{t}°C"))
        .unwrap_or_else(|| "--°C".to_string());
    let tbw_txt = smart
        .lifetime_tbw_bytes
        .map(format_tbw)
        .unwrap_or_else(|| "-- TB".to_string());

    vec![
        Span::styled("● ", Style::default().fg(health_color)),
        Span::styled(
            health_txt,
            Style::default()
                .fg(palette.text)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(" · ", Style::default().fg(palette.muted)),
        Span::styled(temp_txt, Style::default().fg(palette.subtext)),
        Span::styled(" · ", Style::default().fg(palette.muted)),
        Span::styled(tbw_txt, Style::default().fg(palette.subtext)),
    ]
}

fn format_tbw(bytes: u128) -> String {
    const TB: f64 = 1_000_000_000_000.0;
    format!("{:.1} TB", (bytes as f64) / TB)
}

fn render_telemetry_cards(frame: &mut Frame, app: &TuiApp, palette: &ThemePalette, area: Rect) {
    let cards = Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
        .spacing(2)
        .split(area);

    render_memory_disk_card(frame, app, palette, cards[0]);
    render_swap_shield_card(frame, app, palette, cards[1]);
}

fn render_memory_disk_card(frame: &mut Frame, app: &TuiApp, palette: &ThemePalette, area: Rect) {
    let current_bps = app
        .snapshot
        .as_ref()
        .map(|s| {
            s.physical_disk_write_bps
                .unwrap_or_else(|| s.trees.iter().map(|t| t.write_bps).sum())
        })
        .unwrap_or(0);

    let title_left = Line::from(Span::styled(
        " Memory & Disk Write ",
        Style::default()
            .fg(palette.subtext)
            .add_modifier(Modifier::BOLD),
    ));
    let title_right = Line::from(vec![
        Span::styled(
            format!(" {}/s ", format_bytes(current_bps)),
            Style::default()
                .fg(palette.text)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("· peak {}/s ", format_bytes(app.peak_disk_write_bps)),
            Style::default().fg(palette.subtext),
        ),
    ])
    .right_aligned();

    let block = card_block(palette, palette.border)
        .title_top(title_left)
        .title_top(title_right);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
    ])
    .split(inner);

    let (ram_ratio, ram_label, ram_color) = match &app.snapshot {
        Some(snap) => {
            let pct = snap.swap.ram_pct();
            let ratio = (pct / 100.0).clamp(0.0, 1.0);
            let color = if pct >= 90.0 {
                palette.danger
            } else if pct >= 75.0 {
                palette.warn
            } else {
                palette.brand
            };
            let label = format!(
                "RAM  {} / {} ({:.0}%)",
                format_bytes(snap.swap.ram_used_bytes),
                format_bytes(snap.swap.ram_total_bytes),
                pct
            );
            (ratio, label, color)
        }
        None => (0.0, "RAM  -- / --".to_string(), palette.subtext),
    };

    let ram_gauge = LineGauge::default()
        .filled_style(Style::default().fg(ram_color))
        .unfilled_style(Style::default().fg(palette.border))
        .line_set(symbols::line::THICK)
        .label(Line::from(Span::styled(
            ram_label,
            Style::default().fg(palette.text),
        )))
        .ratio(ram_ratio);
    frame.render_widget(ram_gauge, rows[0]);

    let flow_caption = Line::from(Span::styled(
        "Disk Write Flow",
        Style::default().fg(palette.subtext),
    ));
    frame.render_widget(Paragraph::new(flow_caption), rows[1]);

    let sparkline = Sparkline::default()
        .data(&app.disk_history)
        .style(Style::default().fg(palette.brand).bg(palette.bg_panel));
    frame.render_widget(sparkline, rows[2]);
}

fn render_swap_shield_card(frame: &mut Frame, app: &TuiApp, palette: &ThemePalette, area: Rect) {
    let swap = app.snapshot.as_ref().map(|s| &s.swap);
    let severity = swap.map(|s| s.severity).unwrap_or(SwapSeverity::Normal);

    let (border_color, badge_text, badge_color) = match severity {
        SwapSeverity::Normal => (palette.border, " ● Calm ", palette.safe),
        SwapSeverity::Elevated => (palette.warn, " ▲ Elevated ", palette.warn),
        SwapSeverity::Thrashing => (palette.danger, " ✕ Thrashing ", palette.danger),
    };

    let title_left = Line::from(Span::styled(
        " Swap & Thrash Shield ",
        Style::default()
            .fg(palette.subtext)
            .add_modifier(Modifier::BOLD),
    ));
    let title_right = Line::from(Span::styled(
        badge_text,
        Style::default()
            .fg(badge_color)
            .add_modifier(Modifier::BOLD),
    ))
    .right_aligned();

    let block = card_block(palette, border_color)
        .title_top(title_left)
        .title_top(title_right);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
    ])
    .split(inner);

    let (swap_ratio, swap_label, swap_bar_color) = match swap {
        Some(s) => {
            let ratio = if s.swap_total_bytes == 0 {
                0.0
            } else {
                ((s.swap_used_bytes as f64) / (s.swap_total_bytes as f64)).clamp(0.0, 1.0)
            };
            let color = match s.severity {
                SwapSeverity::Normal => palette.safe,
                SwapSeverity::Elevated => palette.warn,
                SwapSeverity::Thrashing => palette.danger,
            };
            let label = format!(
                "SWAP {} / {} · {:.1} MB/m",
                format_bytes(s.swap_used_bytes),
                format_bytes(s.swap_total_bytes),
                s.swap_out_mb_per_min
            );
            (ratio, label, color)
        }
        None => (0.0, "SWAP -- / --".to_string(), palette.subtext),
    };

    let swap_gauge = LineGauge::default()
        .filled_style(Style::default().fg(swap_bar_color))
        .unfilled_style(Style::default().fg(palette.border))
        .line_set(symbols::line::THICK)
        .label(Line::from(Span::styled(
            swap_label,
            Style::default().fg(palette.text),
        )))
        .ratio(swap_ratio);
    frame.render_widget(swap_gauge, rows[0]);

    let culprit_line = build_culprit_line(swap, palette);
    frame.render_widget(Paragraph::new(culprit_line), rows[1]);

    let sparkline = Sparkline::default()
        .data(&app.swap_history)
        .style(Style::default().fg(swap_bar_color).bg(palette.bg_panel));
    frame.render_widget(sparkline, rows[2]);
}

fn build_culprit_line<'a>(swap: Option<&SwapMetrics>, palette: &ThemePalette) -> Line<'a> {
    let Some(swap) = swap else {
        return Line::from(Span::styled(
            "Waiting for telemetry...",
            Style::default().fg(palette.subtext),
        ));
    };

    if let Some((pid, name, rss)) = &swap.top_ai_culprit {
        let mut spans = vec![
            Span::styled("Top AI culprit ", Style::default().fg(palette.subtext)),
            Span::styled(
                name.clone(),
                Style::default().fg(palette.ai).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(" ({pid}) · {}", format_bytes(*rss)),
                Style::default().fg(palette.subtext),
            ),
        ];
        if swap.sustained_thrash_secs > 0 {
            spans.push(Span::styled(
                format!(" · thrash {}s", swap.sustained_thrash_secs),
                Style::default()
                    .fg(palette.danger)
                    .add_modifier(Modifier::BOLD),
            ));
        }
        Line::from(spans)
    } else {
        Line::from(Span::styled(
            "No active swap pressure",
            Style::default().fg(palette.subtext),
        ))
    }
}

fn render_process_table(frame: &mut Frame, app: &mut TuiApp, palette: &ThemePalette, area: Rect) {
    let visible = app.visible_trees();
    let count = visible.len();

    let title_left = Line::from(vec![
        Span::styled(
            " Process Trees ",
            Style::default()
                .fg(palette.subtext)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            if app.ai_only_filter {
                format!("{count} AI ")
            } else {
                format!("{count} ")
            },
            Style::default().fg(palette.muted),
        ),
    ]);

    let title_right = Line::from(Span::styled(
        " [A] AI filter ",
        Style::default().fg(palette.muted),
    ))
    .right_aligned();

    let block = card_block(palette, palette.border)
        .title_top(title_left)
        .title_top(title_right);

    let header = Row::new(vec![
        Cell::from("TAG"),
        Cell::from("PROCESS"),
        Cell::from(Line::from("PID").right_aligned()),
        Cell::from(Line::from("WRITE/S").right_aligned()),
        Cell::from("SESSION BUDGET"),
        Cell::from(Line::from("RAM").right_aligned()),
        Cell::from("STATUS"),
    ])
    .style(Style::default().fg(palette.subtext))
    .bottom_margin(1);

    let rows: Vec<Row> = visible
        .iter()
        .map(|tree| build_tree_row(tree, palette))
        .collect();

    let widths = [
        Constraint::Length(6),
        Constraint::Min(20),
        Constraint::Length(7),
        Constraint::Length(11),
        Constraint::Length(26),
        Constraint::Length(9),
        Constraint::Length(12),
    ];

    let table = Table::new(rows, widths)
        .header(header)
        .block(block)
        .column_spacing(2)
        .row_highlight_style(
            Style::default()
                .bg(palette.bg_highlight)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▸ ");

    frame.render_stateful_widget(table, area, &mut app.table_state);
}

fn build_tree_row<'a>(tree: &LogicalTree, palette: &ThemePalette) -> Row<'a> {
    let tag_cell = match tree.tag {
        ProcessTag::Ai => Cell::from(Span::styled(
            " AI ",
            Style::default()
                .fg(palette.pill_fg)
                .bg(palette.ai)
                .add_modifier(Modifier::BOLD),
        )),
        ProcessTag::Dev => Cell::from(Span::styled(
            " DEV ",
            Style::default().fg(palette.dev).bg(palette.bg_highlight),
        )),
        ProcessTag::System => Cell::from(Span::styled(" SYS ", Style::default().fg(palette.muted))),
        ProcessTag::Other => Cell::from(Span::styled(" APP ", Style::default().fg(palette.muted))),
    };

    let mut name_spans = vec![Span::styled(
        tree.name.clone(),
        Style::default().fg(palette.text),
    )];
    if tree.child_count > 0 {
        name_spans.push(Span::styled(
            format!(" (+{})", tree.child_count),
            Style::default().fg(palette.subtext),
        ));
    }
    let name_cell = Cell::from(Line::from(name_spans));

    let pid_cell = Cell::from(
        Line::from(Span::styled(
            tree.root_pid.to_string(),
            Style::default().fg(palette.subtext),
        ))
        .right_aligned(),
    );

    let write_cell = if tree.unreadable_io {
        Cell::from(
            Line::from(Span::styled("--", Style::default().fg(palette.muted))).right_aligned(),
        )
    } else {
        let write_color = if tree.write_bps >= 50 * 1024 * 1024 {
            palette.danger
        } else if tree.write_bps >= 10 * 1024 * 1024 {
            palette.warn
        } else if tree.write_bps > 0 {
            palette.text
        } else {
            palette.muted
        };
        Cell::from(
            Line::from(Span::styled(
                format!("{}/s", format_bytes(tree.write_bps)),
                Style::default().fg(write_color),
            ))
            .right_aligned(),
        )
    };

    let budget_cell = Cell::from(render_budget_bar(
        tree.budget_ratio(),
        tree.session_written_bytes,
        tree.budget_bytes,
        palette,
    ));

    let ram_cell = Cell::from(
        Line::from(Span::styled(
            format_bytes(tree.rss_bytes),
            Style::default().fg(palette.subtext),
        ))
        .right_aligned(),
    );

    let (status_label, status_color, bold) = match tree.status {
        TreeStatus::Safe => ("● SAFE", palette.safe, false),
        TreeStatus::HighIo => ("▲ HIGH I/O", palette.warn, true),
        TreeStatus::ExceededWarn => ("✕ EXCEEDED", palette.danger, true),
        TreeStatus::Frozen => ("❄ FROZEN", palette.frozen, true),
        TreeStatus::Killed => ("✕ KILLED", palette.muted, false),
    };
    let mut status_style = Style::default().fg(status_color);
    if bold {
        status_style = status_style.add_modifier(Modifier::BOLD);
    }
    let status_cell = Cell::from(Span::styled(status_label, status_style));

    Row::new(vec![
        tag_cell,
        name_cell,
        pid_cell,
        write_cell,
        budget_cell,
        ram_cell,
        status_cell,
    ])
}

fn render_budget_bar<'a>(
    ratio: f64,
    written_bytes: u64,
    budget_bytes: u64,
    palette: &ThemePalette,
) -> Line<'a> {
    const BAR_WIDTH: usize = 8;
    let clamped = ratio.clamp(0.0, 1.0);
    let filled = ((clamped * BAR_WIDTH as f64).round() as usize).min(BAR_WIDTH);
    let empty = BAR_WIDTH - filled;

    let bar_color = if ratio >= 1.0 {
        palette.danger
    } else if ratio >= 0.75 {
        palette.warn
    } else if filled > 0 {
        palette.safe
    } else {
        palette.muted
    };

    let pct = (ratio * 100.0).min(999.0);
    let summary = format!(
        " {:>3.0}% · {}/{}",
        pct,
        format_compact_bytes(written_bytes),
        format_compact_bytes(budget_bytes)
    );

    Line::from(vec![
        Span::styled("━".repeat(filled), Style::default().fg(bar_color)),
        Span::styled("─".repeat(empty), Style::default().fg(palette.border)),
        Span::styled(summary, Style::default().fg(palette.subtext)),
    ])
}

fn format_compact_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;

    let b = bytes as f64;
    if b >= GB {
        format!("{:.1}G", b / GB)
    } else if b >= MB {
        format!("{:.0}M", b / MB)
    } else if b >= KB {
        format!("{:.0}K", b / KB)
    } else {
        format!("{bytes}B")
    }
}

fn render_inspector_strip(frame: &mut Frame, app: &TuiApp, palette: &ThemePalette, area: Rect) {
    // Open hairline strip (no enclosing side borders) for airy visual rhythm.
    let strip = Block::default()
        .borders(Borders::TOP)
        .border_style(Style::default().fg(palette.border))
        .style(Style::default().bg(palette.bg_base))
        .padding(Padding::horizontal(1));
    let inner = strip.inner(area);
    frame.render_widget(strip, area);

    let rows = Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).split(inner);

    let line1 = match app.selected_tree() {
        Some(tree) => {
            let cmd = if app.privacy_mode {
                redact_sensitive_command(&tree.display_command)
            } else {
                tree.display_command.clone()
            };
            let remaining = tree.budget_bytes.saturating_sub(tree.session_written_bytes);
            let members = tree.member_pids.len().max(1);

            Line::from(vec![
                Span::styled(
                    format!("{} ", tree.name),
                    Style::default()
                        .fg(palette.text)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!(
                        "· {members} proc{} · {} left   ",
                        if members == 1 { "" } else { "s" },
                        format_bytes(remaining)
                    ),
                    Style::default().fg(palette.subtext),
                ),
                Span::styled(cmd, Style::default().fg(palette.subtext)),
            ])
        }
        None => Line::from(Span::styled(
            "No process tree selected",
            Style::default().fg(palette.subtext),
        )),
    };
    frame.render_widget(Paragraph::new(line1), rows[0]);

    let line2 = Line::from(vec![
        Span::styled("▸ ", Style::default().fg(palette.muted)),
        Span::styled(&app.status_message, Style::default().fg(palette.subtext)),
    ]);
    frame.render_widget(Paragraph::new(line2), rows[1]);
}

fn render_footer(frame: &mut Frame, palette: &ThemePalette, area: Rect) {
    let footer_rule = Block::default()
        .borders(Borders::TOP)
        .border_style(Style::default().fg(palette.border))
        .style(Style::default().bg(palette.bg_base));
    let inner = footer_rule.inner(area);
    frame.render_widget(footer_rule, area);

    let hints = [
        ("↑/↓", "Nav"),
        ("F", "Freeze"),
        ("R", "Resume"),
        ("B", "+10GB"),
        ("G", "Mode"),
        ("T", "Theme"),
        ("?", "Help"),
        ("Q", "Quit"),
    ];

    let mut spans = vec![Span::raw(" ")];
    for (idx, (key, label)) in hints.iter().enumerate() {
        if idx > 0 {
            spans.push(Span::styled("   ", Style::default().fg(palette.muted)));
        }
        spans.push(Span::styled(
            *key,
            Style::default()
                .fg(palette.text)
                .add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(
            format!(" {label}"),
            Style::default().fg(palette.subtext),
        ));
    }

    frame.render_widget(Paragraph::new(Line::from(spans)), inner);
}

fn render_modal(frame: &mut Frame, modal: &ActiveModal, palette: &ThemePalette, area: Rect) {
    match modal {
        ActiveModal::ConfirmKill { root_pid, name } => {
            let popup = centered_rect(56, 9, area);
            frame.render_widget(Clear, popup);

            let block = card_block(palette, palette.danger).title_top(Line::from(Span::styled(
                " Confirm Termination ",
                Style::default()
                    .fg(palette.danger)
                    .add_modifier(Modifier::BOLD),
            )));
            let inner = block.inner(popup);
            frame.render_widget(block, popup);

            let text = vec![
                Line::raw(""),
                Line::from(vec![
                    Span::styled("Terminate tree ", Style::default().fg(palette.text)),
                    Span::styled(
                        name.as_str(),
                        Style::default()
                            .fg(palette.danger)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        format!(" (PID {root_pid})?"),
                        Style::default().fg(palette.subtext),
                    ),
                ]),
                Line::from(Span::styled(
                    "All child processes in this logical tree will be stopped.",
                    Style::default().fg(palette.subtext),
                )),
                Line::raw(""),
                Line::from(vec![
                    Span::styled(
                        " Y ",
                        Style::default()
                            .fg(palette.pill_fg)
                            .bg(palette.danger)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(" Confirm    ", Style::default().fg(palette.text)),
                    Span::styled(
                        " Esc ",
                        Style::default()
                            .fg(palette.text)
                            .bg(palette.bg_highlight)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(" Cancel", Style::default().fg(palette.subtext)),
                ]),
            ];

            frame.render_widget(
                Paragraph::new(text)
                    .alignment(Alignment::Center)
                    .wrap(Wrap { trim: true }),
                inner,
            );
        }
        ActiveModal::Help => {
            let popup = centered_rect(64, 16, area);
            frame.render_widget(Clear, popup);

            let block = card_block(palette, palette.border_focus)
                .title_top(Line::from(Span::styled(
                    " Keyboard Shortcuts ",
                    Style::default()
                        .fg(palette.text)
                        .add_modifier(Modifier::BOLD),
                )))
                .title_bottom(
                    Line::from(Span::styled(
                        " Esc / ? close ",
                        Style::default().fg(palette.subtext),
                    ))
                    .right_aligned(),
                );
            let inner = block.inner(popup);
            frame.render_widget(block, popup);

            let shortcuts = [
                ("↑ / ↓", "Move selection across process trees"),
                ("F", "Freeze selected process tree"),
                ("R", "Resume a frozen process tree"),
                ("K", "Kill selected process tree (with confirmation)"),
                ("B", "Grant +10 GB extra session write budget"),
                ("G", "Cycle Guard Mode (AI Guard / Full Guard / Monitor)"),
                ("T", "Cycle theme (Apple Dark / Graphite / Mocha / Nord)"),
                ("X", "Toggle Privacy Mode (redact paths & API keys)"),
                ("A", "Toggle AI-only process filter"),
                ("?", "Show or hide this help dialog"),
                ("Q", "Quit ssdai"),
            ];

            let lines: Vec<Line> = shortcuts
                .iter()
                .map(|(key, desc)| {
                    Line::from(vec![
                        Span::styled(
                            format!(" {key:<5} "),
                            Style::default()
                                .fg(palette.text)
                                .bg(palette.bg_highlight)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::raw("  "),
                        Span::styled(*desc, Style::default().fg(palette.subtext)),
                    ])
                })
                .collect();

            frame.render_widget(Paragraph::new(lines), inner);
        }
    }
}

fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    let w = width
        .min(area.width.saturating_sub(4))
        .max(20.min(area.width));
    let h = height
        .min(area.height.saturating_sub(2))
        .max(6.min(area.height));
    let x = area.x + (area.width.saturating_sub(w)) / 2;
    let y = area.y + (area.height.saturating_sub(h)) / 2;
    Rect::new(x, y, w, h)
}
