pub mod app;
pub mod demo;
pub mod receipt;
pub mod theme;
pub mod ui;

use std::io;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use crate::config::AppConfig;
use crate::model::{BreakerAction, GuardMode, LogicalTree, SystemSnapshot};
use crate::tui::app::{ActiveModal, TuiApp};
use crate::tui::theme::ThemeKind;

const TEN_GIB: u64 = 10 * 1024 * 1024 * 1024;

/// Decoupled backend interface between the TrueColor TUI and either the Live Engine or Demo Simulator.
pub trait TuiBackend {
    fn next_snapshot(&mut self, mode: GuardMode) -> (SystemSnapshot, Vec<BreakerAction>);
    fn freeze_tree(&mut self, tree: &LogicalTree) -> Result<String, String>;
    fn resume_tree(&mut self, root_pid: u32) -> Result<String, String>;
    fn kill_tree(&mut self, tree: &LogicalTree) -> Result<String, String>;
    fn bump_budget(&mut self, root_pid: u32, add_bytes: u64);
}

struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        execute!(io::stdout(), EnterAlternateScreen)?;
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
    }
}

pub fn run_tui_with_backend(
    backend: &mut dyn TuiBackend,
    cfg: AppConfig,
    initial_mode: GuardMode,
    is_demo: bool,
) -> io::Result<()> {
    // Ensure raw mode is restored even if a panic occurs.
    let orig_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
        orig_hook(info);
    }));

    let _guard = TerminalGuard::enter()?;
    let stdout = io::stdout();
    let term_backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(term_backend)?;

    let theme = ThemeKind::from_name(&cfg.default_theme);
    let mut app = TuiApp::new(theme, initial_mode, is_demo);

    let (first_snap, first_actions) = backend.next_snapshot(app.mode);
    app.ingest_tick(first_snap, first_actions);

    let tick_rate = Duration::from_millis(cfg.poll_interval_ms.max(250));
    let mut last_tick = Instant::now();

    loop {
        terminal.draw(|f| ui::draw(f, &mut app))?;

        let timeout = tick_rate
            .checked_sub(last_tick.elapsed())
            .unwrap_or(Duration::from_millis(50));

        if event::poll(timeout)? {
            if let Event::Key(key) = event::read()? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
                    app.should_quit = true;
                } else {
                    handle_key(&mut app, backend, key.code);
                }
            }
        }

        if app.should_quit {
            break;
        }

        if last_tick.elapsed() >= tick_rate {
            let (snap, actions) = backend.next_snapshot(app.mode);
            app.ingest_tick(snap, actions);
            last_tick = Instant::now();
        }
    }

    Ok(())
}

fn handle_key(app: &mut TuiApp, backend: &mut dyn TuiBackend, code: KeyCode) {
    if let Some(modal) = app.modal.clone() {
        match modal {
            ActiveModal::ConfirmKill { root_pid, .. } => match code {
                KeyCode::Char('y') | KeyCode::Char('Y') => {
                    if let Some(tree) = app
                        .snapshot
                        .trees
                        .iter()
                        .find(|t| t.root_pid == root_pid)
                        .cloned()
                    {
                        match backend.kill_tree(&tree) {
                            Ok(msg) => app.status_banner = msg,
                            Err(e) => app.status_banner = format!("ERROR: {}", e),
                        }
                    }
                    app.modal = None;
                }
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                    app.status_banner = "Kill cancelled.".to_string();
                    app.modal = None;
                }
                _ => {}
            },
            ActiveModal::ShareReceipt { .. } => {
                if matches!(
                    code,
                    KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('s') | KeyCode::Char('S')
                ) {
                    app.modal = None;
                }
            }
        }
        return;
    }

    match code {
        KeyCode::Char('q') | KeyCode::Char('Q') | KeyCode::Esc => app.should_quit = true,
        KeyCode::Down | KeyCode::Char('j') | KeyCode::Char('n') => app.select_next(),
        KeyCode::Up | KeyCode::Char('p') => app.select_prev(),
        KeyCode::Char('t') | KeyCode::Char('T') => {
            app.theme = app.theme.next();
            app.status_banner = format!("Switched TrueColor theme to {}", app.theme.label());
        }
        KeyCode::Char('g') | KeyCode::Char('G') => {
            app.mode = app.mode.cycle();
            app.status_banner = format!("Guard mode switched to {}", app.mode.label());
        }
        KeyCode::Char('x') | KeyCode::Char('X') => {
            app.privacy_mode = !app.privacy_mode;
            app.status_banner = if app.privacy_mode {
                "Privacy/Streamer Mode ON — usernames, home paths & API keys redacted.".to_string()
            } else {
                "Privacy/Streamer Mode OFF.".to_string()
            };
        }
        KeyCode::Char('a') | KeyCode::Char('A') => {
            app.ai_only_filter = !app.ai_only_filter;
            app.status_banner = if app.ai_only_filter {
                "Showing AI-tagged & Frozen trees only.".to_string()
            } else {
                "Showing all active process trees.".to_string()
            };
        }
        KeyCode::Char('f') | KeyCode::Char('F') => {
            if let Some(tree) = app.selected_tree() {
                match backend.freeze_tree(&tree) {
                    Ok(msg) => app.status_banner = msg,
                    Err(e) => app.status_banner = format!("ERROR: {}", e),
                }
            }
        }
        KeyCode::Char('r') | KeyCode::Char('R') => {
            if let Some(tree) = app.selected_tree() {
                match backend.resume_tree(tree.root_pid) {
                    Ok(msg) => app.status_banner = msg,
                    Err(e) => app.status_banner = format!("ERROR: {}", e),
                }
            }
        }
        KeyCode::Char('k') | KeyCode::Char('K') => {
            if let Some(tree) = app.selected_tree() {
                app.modal = Some(ActiveModal::ConfirmKill {
                    root_pid: tree.root_pid,
                    name: tree.name,
                });
            }
        }
        KeyCode::Char('b') | KeyCode::Char('B') | KeyCode::Char('+') => {
            if let Some(tree) = app.selected_tree() {
                backend.bump_budget(tree.root_pid, TEN_GIB);
                app.status_banner = format!(
                    "Added +10 GiB write budget to {} (PID {})",
                    tree.name, tree.root_pid
                );
            }
        }
        KeyCode::Char('s') | KeyCode::Char('S') => {
            let markdown = app.build_share_markdown();
            app.modal = Some(ActiveModal::ShareReceipt { markdown });
        }
        _ => {}
    }
}
