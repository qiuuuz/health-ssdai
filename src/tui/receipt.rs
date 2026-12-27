use crate::model::{format_bytes, SmartHealth, SwapMetrics, SwapSeverity, WearReceipt};

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const CYAN: &str = "\x1b[38;2;0;229;255m";
const EMERALD: &str = "\x1b[38;2;52;211;153m";
const AMBER: &str = "\x1b[38;2;251;191;36m";
const ROSE: &str = "\x1b[38;2;251;113;133m";
const FUCHSIA: &str = "\x1b[38;2;232;121;249m";
const ICE: &str = "\x1b[38;2;56;189;248m";
const MUTED: &str = "\x1b[38;2;148;163;184m";

/// Renders a neofetch/fastfetch-style 24-bit TrueColor NVMe AI Health & Endurance Card (`ssdai check`).
pub fn render_check_card_ansi(smart: &SmartHealth, swap: &SwapMetrics) -> String {
    let (grade, verdict) = smart.endurance_grade(swap);
    let grade_color = match grade {
        "A+" | "A" => EMERALD,
        "B" | "C" => AMBER,
        _ => ROSE,
    };

    let model = smart
        .drive_model
        .as_deref()
        .unwrap_or("Primary System SSD (Model Hidden)");
    let health = smart
        .health_pct
        .map(|h| format!("{}% remaining", h))
        .unwrap_or_else(|| "N/A (install smartctl or run elevated)".to_string());
    let spare = smart
        .available_spare_pct
        .map(|s| format!("{}%", s))
        .unwrap_or_else(|| "N/A".to_string());
    let temp = smart
        .temperature_c
        .map(|t| format!("{}°C", t))
        .unwrap_or_else(|| "N/A".to_string());
    let tbw = smart
        .lifetime_tbw_bytes
        .map(|b| format!("{:.2} TB written", (b as f64) / 1_000_000_000_000.0))
        .unwrap_or_else(|| "N/A".to_string());
    let boot_writes = smart
        .boot_written_bytes
        .map(format_bytes)
        .unwrap_or_else(|| "N/A".to_string());

    let (swap_label, swap_color) = match swap.severity {
        SwapSeverity::Normal => ("NORMAL", EMERALD),
        SwapSeverity::Elevated => ("ELEVATED", AMBER),
        SwapSeverity::Thrashing => ("⚠ THRASHING", ROSE),
    };

    format!(
        "{CYAN}{BOLD}┌────────────────────── HEALTH-SSDAI · SSD AI READINESS CARD ──────────────────────┐{RESET}\n\
         {CYAN}│{RESET}   {FUCHSIA}{BOLD}╔═══════╗{RESET}   {BOLD}Drive Model   :{RESET} {model}\n\
         {CYAN}│{RESET}   {FUCHSIA}{BOLD}║ 🛡 AI ║{RESET}   {BOLD}NAND Health   :{RESET} {EMERALD}{BOLD}{health}{RESET} (Spare: {spare})\n\
         {CYAN}│{RESET}   {FUCHSIA}{BOLD}║  SSD  ║{RESET}   {BOLD}Lifetime TBW  :{RESET} {AMBER}{BOLD}{tbw}{RESET}   Temp: {ICE}{temp}{RESET}\n\
         {CYAN}│{RESET}   {FUCHSIA}{BOLD}╚═╦═╦═╦═╝{RESET}   {BOLD}Boot Writes   :{RESET} {boot_writes}\n\
         {CYAN}│{RESET}     {MUTED}║ ║ ║{RESET}     {BOLD}RAM / Swap    :{RESET} {ram_pct:.0}% RAM · Swap {swap_color}{BOLD}{swap_label}{RESET} (+{swap_rate:.0} MB/m)\n\
         {CYAN}│{RESET}               {BOLD}SMART Source  :{RESET} {MUTED}{source}{RESET}\n\
         {CYAN}├──────────────────────────────────────────────────────────────────────────────────┤{RESET}\n\
         {CYAN}│{RESET}   {BOLD}AI ENDURANCE GRADE:{RESET} {grade_color}{BOLD}[ {grade} ]{RESET}  {verdict}\n\
         {CYAN}└──────────────────────────────────────────────────────────────────────────────────┘{RESET}\n\
         {MUTED}Tip: Run `ssdai top` for live TrueColor protection or `ssdai top --demo` for a safe simulator.{RESET}",
        model = model,
        health = health,
        spare = spare,
        tbw = tbw,
        temp = temp,
        boot_writes = boot_writes,
        ram_pct = swap.ram_pct(),
        swap_label = swap_label,
        swap_color = swap_color,
        swap_rate = swap.swap_out_mb_per_min,
        source = smart.source.label(),
        grade = grade,
        grade_color = grade_color,
        verdict = verdict,
    )
}

/// Renders a colorful terminal "SSD Wear Receipt" (`ssdai run`).
pub fn render_wear_receipt_ansi(r: &WearReceipt) -> String {
    let total = r.total_attributed_bytes();
    let annual_tbw = r.annualized_tbw();
    let warranty_ratio = annual_tbw / 600.0; // standard 600 TBW 1TB consumer NVMe rating

    let burn_color = if annual_tbw >= 300.0 {
        ROSE
    } else if annual_tbw >= 80.0 {
        AMBER
    } else {
        EMERALD
    };

    let mut out = format!(
        "{CYAN}{BOLD}┌──────────────────────── 🧾 HEALTH-SSDAI · SSD WEAR RECEIPT ──────────────────────┐{RESET}\n\
         {CYAN}│{RESET}  {BOLD}Command          :{RESET} {cmd}\n\
         {CYAN}│{RESET}  {BOLD}Duration         :{RESET} {dur:.1}s   {BOLD}Budget:{RESET} {budget}\n\
         {CYAN}│{RESET}  {BOLD}Direct Writes    :{RESET} {direct}\n",
        cmd = r.command_label,
        dur = r.duration_secs,
        budget = format_bytes(r.budget_bytes),
        direct = format_bytes(r.child_written_bytes),
    );

    if let Some(daemon) = &r.companion_daemon_name {
        out.push_str(&format!(
            "{CYAN}│{RESET}  {BOLD}Companion Daemon :{RESET} {FUCHSIA}{daemon}{RESET} (+{bytes})\n",
            daemon = daemon,
            bytes = format_bytes(r.companion_written_bytes),
        ));
    }

    out.push_str(&format!(
        "{CYAN}│{RESET}  {BOLD}Total SSD Impact :{RESET} {AMBER}{BOLD}{total}{RESET}  (Peak: {peak}/s · Thrash Events: {thrash})\n\
         {CYAN}│{RESET}  {BOLD}Annualized Burn  :{RESET} {burn_color}{BOLD}{annual:.1} TBW/yr{RESET} {MUTED}(~{ratio:.2}x a typical 600 TBW 1TB NVMe warranty){RESET}\n",
        total = format_bytes(total),
        peak = format_bytes(r.peak_write_bps),
        thrash = r.thrash_events,
        burn_color = burn_color,
        annual = annual_tbw,
        ratio = warranty_ratio,
    ));

    if r.was_frozen_or_stopped {
        out.push_str(&format!(
            "{CYAN}│{RESET}  {ICE}{BOLD}❄ CIRCUIT BREAKER:{RESET} Workload paused — Est. {EMERALD}{BOLD}{saved}{RESET} SSD wear prevented!\n",
            saved = format_bytes(r.prevented_bytes_est),
        ));
    }

    out.push_str(&format!(
        "{CYAN}{BOLD}└──────────────────────────────────────────────────────────────────────────────────┘{RESET}"
    ));
    out
}

/// Renders a compact, copy-pasteable GitHub / Reddit Markdown SSD Wear Receipt (`--share` or TUI `[S]`).
pub fn render_wear_receipt_markdown(r: &WearReceipt) -> String {
    let total = r.total_attributed_bytes();
    let annual_tbw = r.annualized_tbw();
    let status = if r.was_frozen_or_stopped {
        format!(
            "❄ Circuit Breaker Triggered (~{} est. wear prevented)",
            format_bytes(r.prevented_bytes_est)
        )
    } else {
        "● Completed Within SSD Budget".to_string()
    };

    let mut md = format!(
        "### 🛡 SSD Wear Receipt (`ssdai`)\n\
         | Metric | Value |\n\
         | --- | --- |\n\
         | **Workload** | `{cmd}` |\n\
         | **Duration** | {dur:.1}s |\n\
         | **Total Disk Writes** | **{total}** (Peak: {peak}/s) |\n\
         | **Annualized Burn Rate** | **{annual:.1} TBW/year** (~{ratio:.2}x 600 TBW 1TB NVMe) |\n\
         | **Swap Thrashing Events** | {thrash} (Peak: {swap:.0} MB/min) |\n\
         | **Breaker Status** | {status} |\n",
        cmd = r.command_label.replace('`', "'"),
        dur = r.duration_secs,
        total = format_bytes(total),
        peak = format_bytes(r.peak_write_bps),
        annual = annual_tbw,
        ratio = annual_tbw / 600.0,
        thrash = r.thrash_events,
        swap = r.peak_swap_out_mb_per_min,
        status = status,
    );

    if let Some(daemon) = &r.companion_daemon_name {
        md.push_str(&format!(
            "| **Companion AI Daemon** | `{}` (+{}) |\n",
            daemon,
            format_bytes(r.companion_written_bytes)
        ));
    }

    md.push_str(
        "\n*Generated by [HEALTH-SSDAI (`ssdai`)](https://github.com/qiuuuz/HEALTH-SSDAI)*",
    );
    md
}
