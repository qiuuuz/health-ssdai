use std::collections::{HashMap, HashSet};

use crate::config::{is_boundary_shell, AppConfig};
use crate::model::{LogicalTree, ProcessTag, TreeStatus};

/// Raw per-process telemetry sample collected from the OS or synthetic tests.
#[derive(Debug, Clone)]
pub struct RawProcSample {
    pub pid: u32,
    pub parent_pid: Option<u32>,
    pub start_time: u64,
    pub name: String,
    pub cmd: String,
    pub total_written_bytes: u64,
    pub rss_bytes: u64,
    pub unreadable_io: bool,
}

type ProcKey = (u32, u64);

#[derive(Debug, Clone)]
struct SeenProcState {
    root_key: ProcKey,
    baseline_bytes: u64,
    last_session_bytes: u64,
}

/// Groups raw OS processes into logical application/AI trees, subtracts startup baselines,
/// and latches bytes written by short-lived child processes that exit between polls.
#[derive(Debug, Default)]
pub struct TreeTracker {
    is_initial_tick: bool,
    seen_procs: HashMap<ProcKey, SeenProcState>,
    exited_children_bytes: HashMap<ProcKey, u64>,
    last_root_session_bytes: HashMap<ProcKey, u64>,
    custom_budgets: HashMap<u32, u64>,
}

impl TreeTracker {
    pub fn new() -> Self {
        Self {
            is_initial_tick: true,
            ..Self::default()
        }
    }

    pub fn set_custom_budget(&mut self, root_pid: u32, new_budget_bytes: u64) {
        self.custom_budgets.insert(root_pid, new_budget_bytes);
    }

    pub fn bump_budget(&mut self, root_pid: u32, add_bytes: u64, default_budget: u64) {
        let entry = self
            .custom_budgets
            .entry(root_pid)
            .or_insert(default_budget);
        *entry = entry.saturating_add(add_bytes);
    }

    pub fn ingest_samples(
        &mut self,
        samples: &[RawProcSample],
        dt_secs: f64,
        cfg: &AppConfig,
        frozen_roots: &HashSet<u32>,
    ) -> Vec<LogicalTree> {
        let by_pid: HashMap<u32, &RawProcSample> = samples.iter().map(|s| (s.pid, s)).collect();
        let mut active_keys: HashSet<ProcKey> = HashSet::with_capacity(samples.len());
        let mut proc_to_root: HashMap<ProcKey, ProcKey> = HashMap::with_capacity(samples.len());

        // 1. Resolve logical root for every live process.
        for sample in samples {
            let key = (sample.pid, sample.start_time);
            active_keys.insert(key);
            let root_sample = resolve_logical_root(sample, &by_pid);
            let root_key = (root_sample.pid, root_sample.start_time);
            proc_to_root.insert(key, root_key);
        }

        // 2. Latch exited child writes into their logical root before pruning dead processes.
        let disappeared: Vec<ProcKey> = self
            .seen_procs
            .keys()
            .copied()
            .filter(|k| !active_keys.contains(k))
            .collect();

        for dead_key in disappeared {
            if let Some(state) = self.seen_procs.remove(&dead_key) {
                if dead_key != state.root_key && state.last_session_bytes > 0 {
                    let entry = self
                        .exited_children_bytes
                        .entry(state.root_key)
                        .or_insert(0);
                    *entry = entry.saturating_add(state.last_session_bytes);
                }
            }
        }

        // 3. Update baselines & per-process session deltas.
        let mut grouped: HashMap<ProcKey, Vec<&RawProcSample>> = HashMap::new();
        for sample in samples {
            let key = (sample.pid, sample.start_time);
            let root_key = proc_to_root[&key];
            grouped.entry(root_key).or_default().push(sample);

            let state = self.seen_procs.entry(key).or_insert_with(|| SeenProcState {
                root_key,
                baseline_bytes: if self.is_initial_tick {
                    sample.total_written_bytes
                } else {
                    0
                },
                last_session_bytes: 0,
            });
            state.root_key = root_key;
            state.last_session_bytes = sample
                .total_written_bytes
                .saturating_sub(state.baseline_bytes);
        }

        self.is_initial_tick = false;

        // 4. Aggregate logical trees.
        let effective_dt = dt_secs.max(0.05);
        let mut trees = Vec::with_capacity(grouped.len());

        for (root_key, members) in grouped {
            let root_sample = members
                .iter()
                .copied()
                .find(|s| (s.pid, s.start_time) == root_key)
                .unwrap_or(members[0]);

            let (mut tag, is_ide_or_shell) =
                cfg.classify_process(&root_sample.name, &root_sample.cmd);

            let mut alive_written: u64 = 0;
            let mut rss_bytes: u64 = 0;
            let mut all_unreadable = true;
            let mut member_pids: Vec<(u32, u64)> = Vec::with_capacity(members.len());

            for m in &members {
                let mkey = (m.pid, m.start_time);
                member_pids.push(mkey);
                rss_bytes = rss_bytes.saturating_add(m.rss_bytes);
                if !m.unreadable_io {
                    all_unreadable = false;
                }
                if let Some(st) = self.seen_procs.get(&mkey) {
                    alive_written = alive_written.saturating_add(st.last_session_bytes);
                }
                if tag != ProcessTag::System {
                    let (m_tag, _) = cfg.classify_process(&m.name, &m.cmd);
                    if m_tag == ProcessTag::Ai {
                        tag = ProcessTag::Ai;
                    }
                }
            }

            let exited_written = self
                .exited_children_bytes
                .get(&root_key)
                .copied()
                .unwrap_or(0);
            let session_written_bytes = alive_written.saturating_add(exited_written);

            let prev_session = self
                .last_root_session_bytes
                .insert(root_key, session_written_bytes)
                .unwrap_or(session_written_bytes);
            let delta = session_written_bytes.saturating_sub(prev_session);
            let write_bps = ((delta as f64) / effective_dt).round() as u64;

            let budget_bytes = self
                .custom_budgets
                .get(&root_sample.pid)
                .copied()
                .unwrap_or(cfg.default_budget_bytes);

            let status = if frozen_roots.contains(&root_sample.pid) {
                TreeStatus::Frozen
            } else if budget_bytes > 0 && session_written_bytes >= budget_bytes {
                TreeStatus::ExceededWarn
            } else if write_bps >= cfg.high_io_bps
                || (budget_bytes > 0
                    && (session_written_bytes as f64) >= (budget_bytes as f64 * cfg.warn_ratio))
            {
                TreeStatus::HighIo
            } else {
                TreeStatus::Safe
            };

            let display_command = if root_sample.cmd.trim().is_empty() {
                root_sample.name.clone()
            } else {
                root_sample.cmd.clone()
            };

            trees.push(LogicalTree {
                root_pid: root_sample.pid,
                root_start_time: root_sample.start_time,
                name: root_sample.name.clone(),
                display_command,
                member_pids,
                child_count: members.len().saturating_sub(1),
                tag,
                is_ide_or_shell,
                write_bps,
                session_written_bytes,
                budget_bytes,
                rss_bytes,
                status,
                unreadable_io: all_unreadable,
            });
        }

        // Sort: Frozen first, then AI priority, then highest write_bps, then session bytes, then RSS.
        trees.sort_by(|a, b| {
            let a_frozen = matches!(a.status, TreeStatus::Frozen);
            let b_frozen = matches!(b.status, TreeStatus::Frozen);
            b_frozen
                .cmp(&a_frozen)
                .then_with(|| (b.tag == ProcessTag::Ai).cmp(&(a.tag == ProcessTag::Ai)))
                .then_with(|| b.write_bps.cmp(&a.write_bps))
                .then_with(|| b.session_written_bytes.cmp(&a.session_written_bytes))
                .then_with(|| b.rss_bytes.cmp(&a.rss_bytes))
                .then_with(|| a.root_pid.cmp(&b.root_pid))
        });

        trees
    }
}

fn resolve_logical_root<'a>(
    start: &'a RawProcSample,
    by_pid: &HashMap<u32, &'a RawProcSample>,
) -> &'a RawProcSample {
    let mut curr = start;
    let mut visited = HashSet::new();
    visited.insert(curr.pid);

    for _ in 0..32 {
        let Some(ppid) = curr.parent_pid else {
            break;
        };
        if ppid <= 4 || visited.contains(&ppid) {
            break;
        }
        let Some(&parent) = by_pid.get(&ppid) else {
            break;
        };
        if is_boundary_shell(&parent.name) {
            break;
        }
        visited.insert(parent.pid);
        curr = parent;
    }

    curr
}
