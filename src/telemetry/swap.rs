use crate::config::AppConfig;
use crate::model::{LogicalTree, ProcessTag, SwapMetrics, SwapSeverity};

/// Tracks monotonic kernel swap-out / page-out churn so steady-state thrashing
/// is caught even after swap occupancy plateaus.
#[derive(Debug, Default)]
pub struct SwapDetector {
    prev_page_out_bytes: Option<u64>,
    prev_swap_used: Option<u64>,
    sustained_thrash_secs: f64,
}

impl SwapDetector {
    pub fn new() -> Self {
        Self::default()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        ram_used: u64,
        ram_total: u64,
        swap_used: u64,
        swap_total: u64,
        monotonic_page_out_bytes: Option<u64>,
        physical_disk_bps: Option<u64>,
        total_proc_write_bps: u64,
        dt_secs: f64,
        trees: &[LogicalTree],
        cfg: &AppConfig,
    ) -> SwapMetrics {
        let effective_dt = dt_secs.max(0.05);
        let ram_pct = if ram_total == 0 {
            0.0
        } else {
            ((ram_used as f64 / ram_total as f64) * 100.0).clamp(0.0, 100.0)
        };

        let swap_out_bps = if let Some(curr_pages) = monotonic_page_out_bytes {
            let prev = self.prev_page_out_bytes.replace(curr_pages);
            match prev {
                Some(p) => {
                    let delta = curr_pages.saturating_sub(p);
                    ((delta as f64) / effective_dt).round() as u64
                }
                None => 0,
            }
        } else {
            let swap_growth_bps = match self.prev_swap_used.replace(swap_used) {
                Some(prev) => {
                    let delta = swap_used.saturating_sub(prev);
                    ((delta as f64) / effective_dt).round() as u64
                }
                None => 0,
            };

            // On OSes without direct page-out counters, correlate unexplained physical SSD writes
            // when RAM is saturated (>= 88%) to detect steady-state pagefile thrashing.
            let unexplained_phys_bps = if ram_pct >= 88.0 {
                physical_disk_bps
                    .map(|p| p.saturating_sub(total_proc_write_bps))
                    .unwrap_or(0)
            } else {
                0
            };

            swap_growth_bps.max(unexplained_phys_bps)
        };

        let swap_out_mb_per_min = (swap_out_bps as f64 * 60.0) / (1024.0 * 1024.0);

        let severity = if swap_out_mb_per_min >= cfg.swap_thrash_mb_per_min && ram_pct >= 80.0 {
            self.sustained_thrash_secs += effective_dt;
            SwapSeverity::Thrashing
        } else if swap_out_mb_per_min >= cfg.swap_thrash_mb_per_min * 0.35 || ram_pct >= 90.0 {
            self.sustained_thrash_secs = 0.0;
            SwapSeverity::Elevated
        } else {
            self.sustained_thrash_secs = 0.0;
            SwapSeverity::Normal
        };

        let top_ai_culprit = trees
            .iter()
            .filter(|t| t.tag == ProcessTag::Ai && !t.is_ide_or_shell)
            .max_by_key(|t| t.rss_bytes)
            .map(|t| (t.root_pid, t.name.clone(), t.rss_bytes));

        SwapMetrics {
            ram_used_bytes: ram_used,
            ram_total_bytes: ram_total.max(1),
            swap_used_bytes: swap_used,
            swap_total_bytes: swap_total,
            swap_out_bps,
            swap_out_mb_per_min,
            sustained_thrash_secs: self.sustained_thrash_secs.round() as u64,
            severity,
            top_ai_culprit,
        }
    }
}

/// Reads monotonic OS swap-out / page-out byte counters without requiring root/admin.
pub fn probe_os_page_out_bytes() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let vmstat = std::fs::read_to_string("/proc/vmstat").ok()?;
        for line in vmstat.lines() {
            if let Some(rest) = line.strip_prefix("pswpout ") {
                let pages: u64 = rest.trim().parse().ok()?;
                return Some(pages.saturating_mul(4096));
            }
        }
        None
    }

    #[cfg(target_os = "macos")]
    {
        let output = std::process::Command::new("/usr/bin/vm_stat")
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let mut page_size: u64 = 4096;
        let mut pageouts: u64 = 0;
        let mut swapouts: u64 = 0;
        for line in text.lines() {
            if line.contains("page size of") {
                if let Some(bytes_str) = line
                    .split("page size of")
                    .nth(1)
                    .and_then(|s| s.split_whitespace().next())
                {
                    if let Ok(sz) = bytes_str.parse::<u64>() {
                        page_size = sz;
                    }
                }
            } else if let Some(val) = line.strip_prefix("Pageouts:") {
                pageouts = val.trim().trim_end_matches('.').parse().unwrap_or(0);
            } else if let Some(val) = line.strip_prefix("Swapouts:") {
                swapouts = val.trim().trim_end_matches('.').parse().unwrap_or(0);
            }
        }
        Some(pageouts.saturating_add(swapouts).saturating_mul(page_size))
    }

    #[cfg(windows)]
    {
        None
    }
}
