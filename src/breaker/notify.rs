use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

use crate::config::AppConfig;
use crate::model::{format_bytes, BreakerAction};

pub trait AlertSink: Send {
    fn emit(&mut self, action: &BreakerAction);
}

/// No-op alert sink for unit tests and silent runs.
#[derive(Debug, Default)]
pub struct SilentNotifier;

impl AlertSink for SilentNotifier {
    fn emit(&mut self, _action: &BreakerAction) {}
}

/// Zero-`cc` cross-platform OS desktop notifier + JSONL audit trail.
pub struct OsNotifier {
    log_path: PathBuf,
}

impl OsNotifier {
    pub fn new_default() -> Self {
        Self {
            log_path: AppConfig::data_dir().join("events.jsonl"),
        }
    }

    fn append_audit_log(&self, action: &BreakerAction) {
        if let Some(parent) = self.log_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(line) = serde_json::to_string(action) {
            if let Ok(mut file) = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.log_path)
            {
                let _ = writeln!(file, "{}", line);
            }
        }
    }

    fn send_desktop_toast(&self, title: &str, body: &str) {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let clean_title = title.replace(['\'', '"', '<', '>'], " ");
            let clean_body = body.replace(['\'', '"', '<', '>'], " ");
            let ps_script = format!(
                "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null; \
                 $xml = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent([Windows.UI.Notifications.ToastTemplateType]::ToastText02); \
                 $nodes = $xml.GetElementsByTagName('text'); \
                 $nodes.Item(0).AppendChild($xml.CreateTextNode('{clean_title}')) | Out-Null; \
                 $nodes.Item(1).AppendChild($xml.CreateTextNode('{clean_body}')) | Out-Null; \
                 $toast = [Windows.UI.Notifications.ToastNotification]::new($xml); \
                 [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}}\\WindowsPowerShell\\v1.0\\powershell.exe').Show($toast)"
            );
            let _ = std::process::Command::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-WindowStyle",
                    "Hidden",
                    "-Command",
                    &ps_script,
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }

        #[cfg(target_os = "macos")]
        {
            let clean_title = title.replace('"', "'");
            let clean_body = body.replace('"', "'");
            let script = format!(
                "display notification \"{}\" with title \"{}\"",
                clean_body, clean_title
            );
            let _ = std::process::Command::new("/usr/bin/osascript")
                .args(["-e", &script])
                .spawn();
        }

        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let _ = std::process::Command::new("notify-send")
                .args([title, body])
                .spawn();
        }
    }
}

impl AlertSink for OsNotifier {
    fn emit(&mut self, action: &BreakerAction) {
        self.append_audit_log(action);
        match action {
            BreakerAction::Frozen {
                root_pid,
                name,
                written_bytes,
                budget_bytes,
                ..
            } => {
                self.send_desktop_toast(
                    "HEALTH-SSDAI — Process Frozen",
                    &format!(
                        "Paused {} (PID {}) at {} / {} budget to protect your SSD.",
                        name,
                        root_pid,
                        format_bytes(*written_bytes),
                        format_bytes(*budget_bytes)
                    ),
                );
            }
            BreakerAction::Warned {
                root_pid,
                name,
                reason,
            } => {
                self.send_desktop_toast(
                    "HEALTH-SSDAI — SSD Write Warning",
                    &format!("{} (PID {}): {}", name, root_pid, reason),
                );
            }
            BreakerAction::Resumed { .. } | BreakerAction::Killed { .. } => {}
        }
    }
}
