use crate::model::{format_bytes, SmartHealth, SwapMetrics, SwapSeverity, WearReceipt};

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";

// Apple macOS Dark Mode HIG palette (neutral graphite + restrained system accents).
const RULE: &str = "\x1b[38;2;56;56;58m"; // #38383a separator
const LABEL: &str = "\x1b[38;2;152;152;157m"; // #98989d secondaryLabel
const VALUE: &str = "\x1b[38;2;245;245;247m"; // #f5f5f7 off-white
const SUBTLE: &str = "\x1b[38;2;99;99;102m"; // #636366 tertiaryLabel
const BLUE: &str = "\x1b[38;2;10;132;255m"; // #0a84ff systemBlue
const GREEN: &str = "\x1b[38;2;48;209;88m"; // #30d158 systemGreen
const ORANGE: &str = "\x1b[38;2;255;159;10m"; // #ff9f0a systemOrange
const RED: &str = "\x1b[38;2;255;69;58m"; // #ff453a systemRed
const CYAN: &str = "\x1b[38;2;100;210;255m"; // #64d2ff systemCyan

fn inline_bar(ratio: f64, width: usize, fill_color: &str) -> String {
    let clamped = ratio.clamp(0.0, 1.0);
    let filled = ((clamped * width as f64).round() as usize).min(width);
    let empty = width.saturating_sub(filled);
    format!(
        "{fill_color}{fill}{RULE}{rest}{RESET}",
        fill = "━".repeat(filled),
        rest = "─".repeat(empty),
    )
}

/// Renders a clean, Apple-inspired zero-admin NVMe SSD Health Card (`ssdai check`).
pub fn render_check_card_ansi(smart: &SmartHealth, swap: &SwapMetrics) -> String {
    let (grade, verdict) = smart.endurance_grade(swap);
    let grade_color = match grade {
        "A+" | "A" => GREEN,
        "B" | "C" => ORANGE,
        _ => RED,
    };

    let model = smart.drive_model.as_deref().unwrap_or("Primary System SSD");

    let health_line = match smart.health_pct {
        Some(pct) => {
            let color = if pct >= 85 {
                GREEN
            } else if pct >= 60 {
                ORANGE
            } else {
                RED
            };
            let bar = inline_bar(pct as f64 / 100.0, 14, color);
            let spare = smart
                .available_spare_pct
                .map(|s| format!("  {SUBTLE}·{RESET}  {LABEL}Spare{RESET} {VALUE}{s}%{RESET}"))
                .unwrap_or_default();
            format!("{bar}  {color}{BOLD}{pct}%{RESET}{spare}")
        }
        None => format!("{SUBTLE}Unavailable (install smartctl or run elevated){RESET}"),
    };

    let tbw = smart
        .lifetime_tbw_bytes
        .map(|b| format!("{:.2} TB", (b as f64) / 1_000_000_000_000.0))
        .unwrap_or_else(|| "N/A".to_string());
    let temp = smart
        .temperature_c
        .map(|t| {
            let tc = if t >= 65 {
                RED
            } else if t >= 55 {
                ORANGE
            } else {
                VALUE
            };
            format!("{tc}{t}°C{RESET}")
        })
        .unwrap_or_else(|| format!("{SUBTLE}N/A{RESET}"));
    let boot_writes = smart
        .boot_written_bytes
        .map(format_bytes)
        .unwrap_or_else(|| "N/A".to_string());

    let ram_pct = swap.ram_pct();
    let ram_color = if ram_pct >= 90.0 {
        RED
    } else if ram_pct >= 75.0 {
        ORANGE
    } else {
        BLUE
    };
    let ram_bar = inline_bar(ram_pct / 100.0, 14, ram_color);

    let (swap_label, swap_color) = match swap.severity {
        SwapSeverity::Normal => ("Normal", GREEN),
        SwapSeverity::Elevated => ("Elevated", ORANGE),
        SwapSeverity::Thrashing => ("Thrashing", RED),
    };

    format!(
        "\n  {BLUE}{BOLD}ssdai{RESET}  {LABEL}SSD Health & AI Readiness{RESET}\n\
        {RULE}  ──────────────────────────────────────────────────────────────────{RESET}\n\
        \x20 {LABEL}Drive{RESET}           {VALUE}{BOLD}{model}{RESET}\n\
        \x20 {LABEL}NAND Health{RESET}     {health_line}\n\
        \x20 {LABEL}Lifetime TBW{RESET}    {VALUE}{tbw}{RESET}  {SUBTLE}·{RESET}  {LABEL}Temp{RESET} {temp}  {SUBTLE}·{RESET}  {LABEL}Boot{RESET} {VALUE}{boot_writes}{RESET}\n\
        \x20 {LABEL}Memory{RESET}          {ram_bar}  {VALUE}{ram_pct:.0}%{RESET}\n\
        \x20 {LABEL}Swap Activity{RESET}   {swap_color}● {swap_label}{RESET}  {LABEL}(+{swap_rate:.0} MB/min){RESET}\n\
        \x20 {LABEL}Source{RESET}          {SUBTLE}{source}{RESET}\n\
        {RULE}  ──────────────────────────────────────────────────────────────────{RESET}\n\
        \x20 {LABEL}Endurance{RESET}       {grade_color}{BOLD}[ {grade} ]{RESET}  {VALUE}{verdict}{RESET}\n\
        \n  {SUBTLE}Run `ssdai top` for live protection or `ssdai top --demo` for a safe preview.{RESET}",
        model = model,
        health_line = health_line,
        tbw = tbw,
        temp = temp,
        boot_writes = boot_writes,
        ram_bar = ram_bar,
        ram_pct = ram_pct,
        swap_label = swap_label,
        swap_color = swap_color,
        swap_rate = swap.swap_out_mb_per_min,
        source = smart.source.label(),
        grade = grade,
        grade_color = grade_color,
        verdict = verdict,
    )
}

/// Renders a clean, restrained "SSD Wear Receipt" (`ssdai run`).
pub fn render_wear_receipt_ansi(r: &WearReceipt) -> String {
    let total = r.total_attributed_bytes();
    let annual_tbw = r.annualized_tbw();
    let warranty_ratio = annual_tbw / 600.0;
    let budget_ratio = if r.budget_bytes == 0 {
        0.0
    } else {
        (total as f64) / (r.budget_bytes as f64)
    };

    let bar_color = if r.was_frozen_or_stopped || budget_ratio >= 1.0 {
        RED
    } else if budget_ratio >= 0.75 {
        ORANGE
    } else {
        GREEN
    };
    let budget_bar = inline_bar(budget_ratio, 14, bar_color);

    let burn_color = if annual_tbw >= 300.0 {
        RED
    } else if annual_tbw >= 80.0 {
        ORANGE
    } else {
        GREEN
    };

    let mut out = format!(
        "\n  {BLUE}{BOLD}ssdai{RESET}  {LABEL}SSD WEAR RECEIPT{RESET}\n\
        {RULE}  ──────────────────────────────────────────────────────────────────{RESET}\n\
        \x20 {LABEL}Command{RESET}         {VALUE}{cmd}{RESET}\n\
        \x20 {LABEL}Duration{RESET}        {VALUE}{dur:.1}s{RESET}  {SUBTLE}·{RESET}  {LABEL}Budget{RESET} {VALUE}{budget}{RESET}\n\
        \x20 {LABEL}Direct Writes{RESET}   {VALUE}{direct}{RESET}\n",
        cmd = r.command_label,
        dur = r.duration_secs,
        budget = format_bytes(r.budget_bytes),
        direct = format_bytes(r.child_written_bytes),
    );

    if let Some(daemon) = &r.companion_daemon_name {
        out.push_str(&format!(
            "  {LABEL}Companion{RESET}       {VALUE}{daemon}{RESET}  {LABEL}(+{bytes}){RESET}\n",
            daemon = daemon,
            bytes = format_bytes(r.companion_written_bytes),
        ));
    }

    out.push_str(&format!(
        "  {LABEL}Total Impact{RESET}    {budget_bar}  {VALUE}{BOLD}{total}{RESET}  {LABEL}(Peak {peak}/s · Thrash {thrash}){RESET}\n\
        \x20 {LABEL}Annualized{RESET}      {burn_color}{BOLD}{annual:.1} TBW/yr{RESET}  {SUBTLE}({ratio:.2}x a 600 TBW 1TB NVMe){RESET}\n",
        budget_bar = budget_bar,
        total = format_bytes(total),
        peak = format_bytes(r.peak_write_bps),
        thrash = r.thrash_events,
        burn_color = burn_color,
        annual = annual_tbw,
        ratio = warranty_ratio,
    ));

    if r.was_frozen_or_stopped {
        out.push_str(&format!(
            "  {LABEL}Breaker{RESET}         {CYAN}{BOLD}❄ Paused{RESET}  {LABEL}Est. {GREEN}{saved}{RESET}{LABEL} SSD wear prevented{RESET}\n",
            saved = format_bytes(r.prevented_bytes_est),
        ));
    }

    out.push_str(&format!(
        "{RULE}  ──────────────────────────────────────────────────────────────────{RESET}"
    ));
    out
}
