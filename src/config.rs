use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::model::ProcessTag;

/// User-configurable settings (`~/.config/ssdai/config.toml` or `%APPDATA%\ssdai\config.toml`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// Default per-tree session write budget in bytes (default: 10 GiB).
    pub default_budget_bytes: u64,
    /// Soft warning ratio of budget (default: 0.75).
    pub warn_ratio: f64,
    /// Write rate (`bytes/sec`) considered High I/O in UI & alerts (default: 50 MiB/s).
    pub high_io_bps: u64,
    /// Swap-out rate (`MB/min`) considered active thrashing (default: 256.0 MB/min).
    pub swap_thrash_mb_per_min: f64,
    /// Poll interval in milliseconds (default: 1000ms).
    pub poll_interval_ms: u64,
    /// Extra user-defined AI process name substrings (case-insensitive).
    pub extra_ai_signatures: Vec<String>,
    /// Default color theme name (`apple`, `slate`, `mocha`, `nord`).
    pub default_theme: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            default_budget_bytes: 10 * 1024 * 1024 * 1024, // 10 GiB
            warn_ratio: 0.75,
            high_io_bps: 50 * 1024 * 1024, // 50 MiB/s
            swap_thrash_mb_per_min: 256.0,
            poll_interval_ms: 1000,
            extra_ai_signatures: Vec::new(),
            default_theme: "apple".to_string(),
        }
    }
}

/// Built-in AI runners, LLM servers, and coding agents recognized out of the box.
pub const BUILTIN_AI_SIGNATURES: &[&str] = &[
    "ollama",
    "llama-server",
    "llama-cli",
    "llamafile",
    "lmstudio",
    "lm studio",
    "vllm",
    "koboldcpp",
    "localai",
    "jan",
    "text-generation",
    "comfyui",
    "stable-diffusion",
    "claude",
    "codex",
    "aider",
    "goose",
    "openhands",
    "open-webui",
    "mlx_lm",
    "sglang",
    "tabby",
    "antigravity",
    "cursor",
    "windsurf",
];

/// Keywords inside `python` / `node` / `bun` / `uv` command lines that indicate an AI workload.
pub const AI_CMDLINE_HINTS: &[&str] = &[
    "torch",
    "transformers",
    "vllm",
    "ollama",
    "llama",
    "langchain",
    "autogen",
    "crewai",
    "agent",
    "comfy",
    "diffusers",
    "whisper",
    "huggingface",
    "train.py",
    "finetune",
    "gguf",
    "safetensors",
    "mcp",
    "anthropic",
    "openai",
];

/// Interactive shells, terminals, and IDE hosts that act as *boundary parents*:
/// direct children spawned inside them become independent `LogicalTree` roots.
pub const BOUNDARY_PARENTS: &[&str] = &[
    "explorer",
    "windowsterminal",
    "openconsole",
    "conhost",
    "powershell",
    "pwsh",
    "cmd",
    "bash",
    "zsh",
    "fish",
    "sh",
    "tmux",
    "screen",
    "alacritty",
    "wezterm",
    "wezterm-gui",
    "kitty",
    "iterm2",
    "terminal",
    "warp",
    "ghostty",
    "code",
    "cursor",
    "windsurf",
    "zed",
    "systemd",
    "launchd",
    "init",
    "services",
    "svchost",
    "wininit",
    "userinit",
];

/// IDE or terminal executables that should not be auto-frozen by heuristic swap-thrashing breakers.
pub const IDE_OR_SHELL_NAMES: &[&str] = &[
    "code",
    "cursor",
    "windsurf",
    "zed",
    "windowsterminal",
    "powershell",
    "pwsh",
    "cmd",
    "bash",
    "zsh",
    "fish",
    "tmux",
    "alacritty",
    "wezterm",
    "kitty",
    "iterm2",
    "ghostty",
];

pub const DEV_TOOL_NAMES: &[&str] = &[
    "cargo",
    "rustc",
    "rust-analyzer",
    "node",
    "bun",
    "deno",
    "python",
    "python3",
    "uv",
    "docker",
    "git",
    "gcc",
    "clang",
    "go",
    "java",
    "gradle",
    "dotnet",
    "npm",
    "pnpm",
];

pub const SYSTEM_PROCESS_NAMES: &[&str] = &[
    "system",
    "registry",
    "smss",
    "csrss",
    "wininit",
    "services",
    "lsass",
    "svchost",
    "dwm",
    "explorer",
    "spoolsv",
    "searchindexer",
    "msmpeng",
    "systemd",
    "launchd",
    "kernel_task",
    "windowserver",
    "usernoted",
    "sshd",
    "dbus-daemon",
    "journald",
    "systemd-journald",
    "udevd",
];

/// Normalizes an executable name (`"Ollama.EXE"` -> `"ollama"`).
pub fn normalize_exe_stem(name: &str) -> String {
    let base = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(name)
        .trim()
        .to_ascii_lowercase();
    base.strip_suffix(".exe").unwrap_or(&base).to_string()
}

/// Returns `true` if `name` is a shell/terminal/launcher whose children should form separate trees.
pub fn is_boundary_shell(name: &str) -> bool {
    let stem = normalize_exe_stem(name);
    BOUNDARY_PARENTS.iter().any(|b| stem == *b)
}

impl AppConfig {
    pub fn config_dir() -> PathBuf {
        #[cfg(windows)]
        {
            if let Ok(appdata) = std::env::var("APPDATA") {
                return PathBuf::from(appdata).join("ssdai");
            }
        }
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg).join("ssdai");
        }
        if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
            return PathBuf::from(home).join(".config").join("ssdai");
        }
        std::env::temp_dir().join("ssdai-config")
    }

    pub fn data_dir() -> PathBuf {
        #[cfg(windows)]
        {
            if let Ok(local) = std::env::var("LOCALAPPDATA") {
                return PathBuf::from(local).join("ssdai");
            }
        }
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            return PathBuf::from(xdg).join("ssdai");
        }
        if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("ssdai");
        }
        std::env::temp_dir().join("ssdai-data")
    }

    pub fn load_or_default() -> Self {
        let path = Self::config_dir().join("config.toml");
        if let Ok(raw) = fs::read_to_string(path) {
            if let Ok(cfg) = toml::from_str::<Self>(&raw) {
                return cfg;
            }
        }
        Self::default()
    }

    /// Classifies a process by executable name and command line, returning `(ProcessTag, is_ide_or_shell)`.
    pub fn classify_process(&self, name: &str, cmd: &str) -> (ProcessTag, bool) {
        let stem = normalize_exe_stem(name);
        let cmd_lower = cmd.to_ascii_lowercase();
        let is_ide_shell = IDE_OR_SHELL_NAMES.iter().any(|s| stem == *s);

        if SYSTEM_PROCESS_NAMES.iter().any(|s| stem == *s) {
            return (ProcessTag::System, is_ide_shell);
        }

        if stem == "agy"
            || BUILTIN_AI_SIGNATURES.iter().any(|sig| stem.contains(sig))
            || self
                .extra_ai_signatures
                .iter()
                .any(|sig| !sig.is_empty() && stem.contains(&sig.to_ascii_lowercase()))
        {
            return (ProcessTag::Ai, is_ide_shell);
        }

        let is_script_runner = matches!(
            stem.as_str(),
            "python" | "python3" | "py" | "uv" | "node" | "bun" | "deno"
        );
        if is_script_runner && AI_CMDLINE_HINTS.iter().any(|h| cmd_lower.contains(h)) {
            return (ProcessTag::Ai, is_ide_shell);
        }

        if DEV_TOOL_NAMES.iter().any(|d| stem == *d) || is_ide_shell {
            return (ProcessTag::Dev, is_ide_shell);
        }

        (ProcessTag::Other, is_ide_shell)
    }
}
