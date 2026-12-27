use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::PathBuf;

use crate::config::AppConfig;
use crate::model::FrozenEntry;

/// Write-ahead JSON persistence ledger (`frozen_ledger.json`) so frozen process trees
/// can always be discovered and thawed safely even if `ssdai` crashes or is closed.
#[derive(Debug, Clone)]
pub struct FreezeLedger {
    path: PathBuf,
    entries: Vec<FrozenEntry>,
}

impl FreezeLedger {
    pub fn default_path() -> PathBuf {
        AppConfig::data_dir().join("frozen_ledger.json")
    }

    pub fn load_default() -> Self {
        Self::load_from(Self::default_path())
    }

    pub fn load_from(path: PathBuf) -> Self {
        let entries = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Vec<FrozenEntry>>(&raw).ok())
            .unwrap_or_default();
        Self { path, entries }
    }

    pub fn entries(&self) -> &[FrozenEntry] {
        &self.entries
    }

    pub fn frozen_root_pids(&self) -> HashSet<u32> {
        self.entries.iter().map(|e| e.root_pid).collect()
    }

    pub fn record_freeze(&mut self, entry: FrozenEntry) -> io::Result<()> {
        if let Some(existing) = self
            .entries
            .iter_mut()
            .find(|e| e.root_pid == entry.root_pid)
        {
            *existing = entry;
        } else {
            self.entries.push(entry);
        }
        self.persist()
    }

    pub fn remove_root(&mut self, root_pid: u32) -> Option<FrozenEntry> {
        let idx = self.entries.iter().position(|e| e.root_pid == root_pid)?;
        let removed = self.entries.remove(idx);
        let _ = self.persist();
        Some(removed)
    }

    pub fn retain<F>(&mut self, mut predicate: F)
    where
        F: FnMut(&FrozenEntry) -> bool,
    {
        let before = self.entries.len();
        self.entries.retain(|e| predicate(e));
        if self.entries.len() != before {
            let _ = self.persist();
        }
    }

    fn persist(&self) -> io::Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(&self.entries)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, &json)?;
        if fs::rename(&tmp, &self.path).is_err() {
            fs::write(&self.path, &json)?;
            let _ = fs::remove_file(&tmp);
        }
        Ok(())
    }
}
