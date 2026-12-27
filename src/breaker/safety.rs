use std::collections::HashSet;

use crate::config::{normalize_exe_stem, SYSTEM_PROCESS_NAMES};

/// Hard safety allowlist ensuring `ssdai` can never freeze or kill critical OS services,
/// itself, or the user's ancestor terminal/shell.
#[derive(Debug, Clone)]
pub struct SafetyGuard {
    self_pid: u32,
    protected_ancestor_pids: HashSet<u32>,
}

impl SafetyGuard {
    pub fn new(self_pid: u32, protected_ancestor_pids: HashSet<u32>) -> Self {
        Self {
            self_pid,
            protected_ancestor_pids,
        }
    }

    pub fn for_current_process(protected_ancestor_pids: HashSet<u32>) -> Self {
        Self::new(std::process::id(), protected_ancestor_pids)
    }

    pub fn can_control(&self, pid: u32, exe_name: &str) -> Result<(), String> {
        if pid <= 4 {
            return Err(format!("refusing to control protected kernel PID {}", pid));
        }
        if pid == self.self_pid {
            return Err("refusing to control ssdai's own process".to_string());
        }
        if self.protected_ancestor_pids.contains(&pid) {
            return Err(format!(
                "refusing to control ancestor shell/terminal PID {}",
                pid
            ));
        }

        let stem = normalize_exe_stem(exe_name);
        if stem == "ssdai" {
            return Err("refusing to control ssdai executable".to_string());
        }
        if SYSTEM_PROCESS_NAMES.iter().any(|s| stem == *s) {
            return Err(format!(
                "refusing to control critical system process '{}'",
                exe_name
            ));
        }

        Ok(())
    }
}
