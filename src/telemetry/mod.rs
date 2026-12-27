pub mod process_tree;
pub mod smart;
pub mod swap;

use std::collections::HashSet;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::config::AppConfig;
use crate::model::{SmartHealth, SystemSnapshot};
use crate::telemetry::process_tree::{RawProcSample, TreeTracker};
use crate::telemetry::smart::{probe_physical_disk_written_bytes, probe_smart_health};
use crate::telemetry::swap::{probe_os_page_out_bytes, SwapDetector};

/// Live cross-platform system telemetry collector (`< 1%` CPU at 1s polling).
pub struct LiveTelemetryCollector {
    cfg: AppConfig,
    sys: System,
    tracker: TreeTracker,
    swap_detector: SwapDetector,
    started_at: Instant,
    last_poll_at: Option<Instant>,
    last_phys_written: Option<u64>,
    cached_smart: SmartHealth,
    last_smart_refresh: Instant,
}

impl LiveTelemetryCollector {
    pub fn new(cfg: AppConfig) -> Self {
        let mut sys = System::new();
        sys.refresh_memory();
        let cached_smart = probe_smart_health();
        let now = Instant::now();
        Self {
            cfg,
            sys,
            tracker: TreeTracker::new(),
            swap_detector: SwapDetector::new(),
            started_at: now,
            last_poll_at: None,
            last_phys_written: probe_physical_disk_written_bytes(),
            cached_smart,
            last_smart_refresh: now,
        }
    }

    pub fn bump_budget(&mut self, root_pid: u32, add_bytes: u64) {
        self.tracker
            .bump_budget(root_pid, add_bytes, self.cfg.default_budget_bytes);
    }

    pub fn set_custom_budget(&mut self, root_pid: u32, bytes: u64) {
        self.tracker.set_custom_budget(root_pid, bytes);
    }

    /// Walks up `std::process::id()` parent chain so the circuit breaker can never freeze
    /// `ssdai` itself or the user's terminal/shell hosting it.
    pub fn ancestor_pids_of_self(&mut self) -> HashSet<u32> {
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing(),
        );

        let mut ancestors = HashSet::new();
        let mut curr = Pid::from_u32(std::process::id());
        for _ in 0..32 {
            let Some(proc_) = self.sys.process(curr) else {
                break;
            };
            let Some(parent) = proc_.parent() else {
                break;
            };
            let ppid = parent.as_u32();
            if ppid <= 4 || !ancestors.insert(ppid) {
                break;
            }
            curr = parent;
        }
        ancestors
    }

    pub fn poll(&mut self, frozen_roots: &HashSet<u32>) -> SystemSnapshot {
        let now = Instant::now();
        let dt_secs = self
            .last_poll_at
            .map(|prev| now.duration_since(prev).as_secs_f64())
            .unwrap_or(1.0)
            .max(0.05);
        self.last_poll_at = Some(now);

        self.sys.refresh_memory();
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_disk_usage()
                .with_memory()
                .with_cmd(UpdateKind::OnlyIfNotSet)
                .with_exe(UpdateKind::OnlyIfNotSet),
        );

        if now.duration_since(self.last_smart_refresh) >= Duration::from_secs(30) {
            self.cached_smart = probe_smart_health();
            self.last_smart_refresh = now;
        }

        let curr_phys = probe_physical_disk_written_bytes();
        let physical_disk_write_bps = match (curr_phys, self.last_phys_written) {
            (Some(c), Some(prev)) => {
                self.last_phys_written = Some(c);
                Some(((c.saturating_sub(prev) as f64) / dt_secs).round() as u64)
            }
            (Some(c), None) => {
                self.last_phys_written = Some(c);
                Some(0)
            }
            _ => None,
        };

        let samples: Vec<RawProcSample> = self
            .sys
            .processes()
            .iter()
            .map(|(pid, p)| {
                let name = p.name().to_string_lossy().into_owned();
                let cmd = p
                    .cmd()
                    .iter()
                    .map(|s| s.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join(" ");
                let disk = p.disk_usage();
                RawProcSample {
                    pid: pid.as_u32(),
                    parent_pid: p.parent().map(|pp| pp.as_u32()),
                    start_time: p.start_time(),
                    name,
                    cmd,
                    total_written_bytes: disk.total_written_bytes,
                    rss_bytes: p.memory(),
                    unreadable_io: false,
                }
            })
            .collect();

        let trees = self
            .tracker
            .ingest_samples(&samples, dt_secs, &self.cfg, frozen_roots);

        let session_total_written_bytes = trees
            .iter()
            .fold(0u64, |acc, t| acc.saturating_add(t.session_written_bytes));
        let total_proc_write_bps = trees
            .iter()
            .fold(0u64, |acc, t| acc.saturating_add(t.write_bps));

        let page_out_bytes = probe_os_page_out_bytes();
        let swap = self.swap_detector.update(
            self.sys.used_memory(),
            self.sys.total_memory(),
            self.sys.used_swap(),
            self.sys.total_swap(),
            page_out_bytes,
            physical_disk_write_bps,
            total_proc_write_bps,
            dt_secs,
            &trees,
            &self.cfg,
        );

        let timestamp_epoch_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        SystemSnapshot {
            timestamp_epoch_ms,
            elapsed_secs: self.started_at.elapsed().as_secs_f64(),
            physical_disk_write_bps,
            session_total_written_bytes,
            trees,
            swap,
            smart: self.cached_smart.clone(),
        }
    }
}
