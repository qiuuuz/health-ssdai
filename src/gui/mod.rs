use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde::Serialize;
use serde_json::json;

use crate::breaker::CircuitBreaker;
use crate::config::AppConfig;
use crate::model::{
    format_bytes, BreakerAction, GuardMode, LogicalTree, SystemSnapshot, TreeStatus,
};
use crate::telemetry::LiveTelemetryCollector;
use crate::tui::app::redact_sensitive_command;
use crate::tui::demo::DemoSimulator;
use crate::tui::TuiBackend;

const INDEX_HTML: &str = include_str!("../../ui/index.html");
const LOGO_PNG: &[u8] = include_bytes!("../../assets/logo.png");

const HISTORY_CAP: usize = 60;
const EVENTS_CAP: usize = 20;
const BUDGET_BUMP_BYTES: u64 = 10 * 1024 * 1024 * 1024; // +10 GiB
const TICK_INTERVAL: Duration = Duration::from_millis(1000);
const SOCKET_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_BODY_BYTES: usize = 16 * 1024;

struct GuiState {
    mode: GuardMode,
    demo_mode: bool,
    privacy_mode: bool,
    live_telemetry: LiveTelemetryCollector,
    live_breaker: CircuitBreaker,
    demo_sim: DemoSimulator,
    latest_snapshot: SystemSnapshot,
    disk_history_mb_s: Vec<f64>,
    swap_history_mb_m: Vec<f64>,
    recent_events: Vec<String>,
    peak_write_bps: u64,
    prevented_bytes_est: u64,
}

#[derive(Serialize)]
struct EnduranceGradeDto {
    grade: String,
    verdict: String,
}

#[derive(Serialize)]
struct ApiStateResponse {
    mode: &'static str,
    mode_label: &'static str,
    demo_mode: bool,
    privacy_mode: bool,
    snapshot: SystemSnapshot,
    endurance_grade: EnduranceGradeDto,
    disk_history_mb_s: Vec<f64>,
    swap_history_mb_m: Vec<f64>,
    recent_events: Vec<String>,
    prevented_bytes_est: u64,
    peak_write_bps: u64,
    frozen_count: usize,
}

struct HttpRequest {
    method: String,
    path: String,
    origin: Option<String>,
}

struct HttpResponse {
    status_line: &'static str,
    content_type: &'static str,
    cache_control: &'static str,
    body: Vec<u8>,
}

impl HttpResponse {
    fn html(body: &str) -> Self {
        Self {
            status_line: "200 OK",
            content_type: "text/html; charset=utf-8",
            cache_control: "no-cache",
            body: body.as_bytes().to_vec(),
        }
    }

    fn png(body: &[u8]) -> Self {
        Self {
            status_line: "200 OK",
            content_type: "image/png",
            cache_control: "public, max-age=86400",
            body: body.to_vec(),
        }
    }

    fn json_ok(body: String) -> Self {
        Self {
            status_line: "200 OK",
            content_type: "application/json; charset=utf-8",
            cache_control: "no-store",
            body: body.into_bytes(),
        }
    }

    fn json_status(status_line: &'static str, body: String) -> Self {
        Self {
            status_line,
            content_type: "application/json; charset=utf-8",
            cache_control: "no-store",
            body: body.into_bytes(),
        }
    }
}

impl GuiState {
    fn new(cfg: AppConfig, demo_mode: bool, initial_mode: GuardMode) -> Self {
        let mut live_telemetry = LiveTelemetryCollector::new(cfg.clone());
        let ancestors = live_telemetry.ancestor_pids_of_self();
        let live_breaker = CircuitBreaker::new_live(cfg.clone(), ancestors);
        let mut demo_sim = DemoSimulator::new();

        let initial_snapshot = if demo_mode {
            demo_sim.next_snapshot(initial_mode).0
        } else {
            let frozen_roots = live_breaker.frozen_root_pids();
            live_telemetry.poll(&frozen_roots)
        };

        let mut state = Self {
            mode: initial_mode,
            demo_mode,
            privacy_mode: false,
            live_telemetry,
            live_breaker,
            demo_sim,
            latest_snapshot: initial_snapshot,
            disk_history_mb_s: Vec::with_capacity(HISTORY_CAP),
            swap_history_mb_m: Vec::with_capacity(HISTORY_CAP),
            recent_events: Vec::with_capacity(EVENTS_CAP),
            peak_write_bps: 0,
            prevented_bytes_est: 0,
        };

        let initial_label = if demo_mode {
            "Started desktop app in Demo Simulator mode"
        } else {
            "Started desktop app in Live Telemetry mode"
        };
        state.record_event(initial_label.to_string());
        state.ingest_snapshot(state.latest_snapshot.clone());
        state
    }

    fn record_event(&mut self, msg: String) {
        if self.recent_events.len() >= EVENTS_CAP {
            self.recent_events.remove(0);
        }
        self.recent_events.push(msg);
    }

    fn push_bounded_f64(buf: &mut Vec<f64>, value: f64) {
        if buf.len() >= HISTORY_CAP {
            buf.remove(0);
        }
        buf.push(value);
    }

    fn ingest_snapshot(&mut self, snapshot: SystemSnapshot) {
        let total_write_bps: u64 = snapshot
            .trees
            .iter()
            .fold(0u64, |acc, t| acc.saturating_add(t.write_bps));
        let disk_mb_s = (total_write_bps as f64) / (1024.0 * 1024.0);
        let swap_mb_m = snapshot.swap.swap_out_mb_per_min;

        Self::push_bounded_f64(&mut self.disk_history_mb_s, disk_mb_s);
        Self::push_bounded_f64(&mut self.swap_history_mb_m, swap_mb_m);

        if total_write_bps > self.peak_write_bps {
            self.peak_write_bps = total_write_bps;
        }

        self.latest_snapshot = snapshot;
    }

    fn record_action(&mut self, action: &BreakerAction) -> String {
        let msg = match action {
            BreakerAction::Frozen {
                root_pid,
                name,
                written_bytes,
                prevented_hour_bytes,
                ..
            } => {
                self.prevented_bytes_est = self
                    .prevented_bytes_est
                    .saturating_add(*prevented_hour_bytes);
                format!(
                    "Frozen {name} (PID {root_pid}) at {} — est. {}/hr prevented",
                    format_bytes(*written_bytes),
                    format_bytes(*prevented_hour_bytes)
                )
            }
            BreakerAction::Warned {
                root_pid,
                name,
                reason,
            } => format!("Warning: {name} (PID {root_pid}) {reason}"),
            BreakerAction::Resumed { root_pid, name } => {
                format!("Resumed {name} (PID {root_pid})")
            }
            BreakerAction::Killed { root_pid, name } => {
                format!("Terminated {name} (PID {root_pid})")
            }
        };
        self.record_event(msg.clone());
        msg
    }

    fn refresh_tick(&mut self) {
        let (snapshot, actions) = if self.demo_mode {
            self.demo_sim.next_snapshot(self.mode)
        } else {
            let frozen_roots = self.live_breaker.frozen_root_pids();
            let mut snap = self.live_telemetry.poll(&frozen_roots);
            let acts = self
                .live_breaker
                .evaluate_snapshot(&mut snap, self.mode, false);
            (snap, acts)
        };

        for action in &actions {
            self.record_action(action);
        }
        self.ingest_snapshot(snapshot);
    }

    fn find_tree(&self, root_pid: u32) -> Option<LogicalTree> {
        self.latest_snapshot
            .trees
            .iter()
            .find(|t| t.root_pid == root_pid)
            .cloned()
    }

    fn freeze_pid(&mut self, root_pid: u32) -> Result<String, String> {
        let tree = self
            .find_tree(root_pid)
            .ok_or_else(|| format!("Process tree {root_pid} not found"))?;

        if self.demo_mode {
            let msg = self.demo_sim.freeze_tree(&tree)?;
            self.record_event(msg.clone());
            self.refresh_tick();
            return Ok(msg);
        }

        let act = self
            .live_breaker
            .manual_freeze_tree(&tree, "Manual desktop app freeze")?;
        let msg = self.record_action(&act);
        self.refresh_tick();
        Ok(msg)
    }

    fn resume_pid(&mut self, root_pid: u32) -> Result<String, String> {
        if self.demo_mode {
            let msg = self.demo_sim.resume_tree(root_pid)?;
            self.record_event(msg.clone());
            self.refresh_tick();
            return Ok(msg);
        }

        let act = self.live_breaker.resume_tree(root_pid)?;
        let msg = self.record_action(&act);
        self.refresh_tick();
        Ok(msg)
    }

    fn resume_all(&mut self) -> Result<String, String> {
        if self.demo_mode {
            let frozen_pids: Vec<u32> = self
                .latest_snapshot
                .trees
                .iter()
                .filter(|t| t.status == TreeStatus::Frozen)
                .map(|t| t.root_pid)
                .collect();
            let mut count = 0usize;
            for pid in frozen_pids {
                if self.demo_sim.resume_tree(pid).is_ok() {
                    count += 1;
                }
            }
            let msg = format!("Resumed {count} simulated process tree(s)");
            self.record_event(msg.clone());
            self.refresh_tick();
            return Ok(msg);
        }

        let results = self.live_breaker.resume_all();
        let mut count = 0usize;
        for act in results.into_iter().flatten() {
            self.record_action(&act);
            count += 1;
        }
        let msg = format!("Resumed {count} frozen process tree(s)");
        self.refresh_tick();
        Ok(msg)
    }

    fn kill_pid(&mut self, root_pid: u32) -> Result<String, String> {
        let tree = self
            .find_tree(root_pid)
            .ok_or_else(|| format!("Process tree {root_pid} not found"))?;

        if self.demo_mode {
            let msg = self.demo_sim.kill_tree(&tree)?;
            self.record_event(msg.clone());
            self.refresh_tick();
            return Ok(msg);
        }

        let act = self.live_breaker.kill_tree(&tree)?;
        let msg = self.record_action(&act);
        self.refresh_tick();
        Ok(msg)
    }

    fn bump_budget_pid(&mut self, root_pid: u32) -> Result<String, String> {
        if self.demo_mode {
            self.demo_sim.bump_budget(root_pid, BUDGET_BUMP_BYTES);
        } else {
            self.live_telemetry.bump_budget(root_pid, BUDGET_BUMP_BYTES);
        }
        let msg = format!(
            "Increased write budget for PID {root_pid} by +{}",
            format_bytes(BUDGET_BUMP_BYTES)
        );
        self.record_event(msg.clone());
        self.refresh_tick();
        Ok(msg)
    }

    fn set_mode(&mut self, mode: GuardMode) -> String {
        self.mode = mode;
        let msg = format!("Guard mode switched to {}", mode_label(mode));
        self.record_event(msg.clone());
        self.refresh_tick();
        msg
    }

    fn toggle_demo(&mut self) -> (bool, String) {
        self.demo_mode = !self.demo_mode;
        let msg = if self.demo_mode {
            "Switched to Demo Simulator mode (0 B written to SSD)".to_string()
        } else {
            "Switched to Live Telemetry mode".to_string()
        };
        self.record_event(msg.clone());
        self.refresh_tick();
        (self.demo_mode, msg)
    }

    fn toggle_privacy(&mut self) -> (bool, String) {
        self.privacy_mode = !self.privacy_mode;
        let msg = if self.privacy_mode {
            "Privacy redaction enabled".to_string()
        } else {
            "Privacy redaction disabled".to_string()
        };
        self.record_event(msg.clone());
        (self.privacy_mode, msg)
    }

    fn build_api_state(&self) -> ApiStateResponse {
        let mut snapshot = self.latest_snapshot.clone();
        if self.privacy_mode {
            for tree in &mut snapshot.trees {
                tree.display_command = redact_sensitive_command(&tree.display_command);
            }
        }

        let (grade, verdict) = snapshot.smart.endurance_grade(&snapshot.swap);
        let frozen_count = snapshot
            .trees
            .iter()
            .filter(|t| t.status == TreeStatus::Frozen)
            .count();

        ApiStateResponse {
            mode: mode_key(self.mode),
            mode_label: mode_label(self.mode),
            demo_mode: self.demo_mode,
            privacy_mode: self.privacy_mode,
            snapshot,
            endurance_grade: EnduranceGradeDto {
                grade: grade.to_string(),
                verdict: verdict.to_string(),
            },
            disk_history_mb_s: self.disk_history_mb_s.clone(),
            swap_history_mb_m: self.swap_history_mb_m.clone(),
            recent_events: self.recent_events.clone(),
            prevented_bytes_est: self.prevented_bytes_est,
            peak_write_bps: self.peak_write_bps,
            frozen_count,
        }
    }
}

fn mode_key(mode: GuardMode) -> &'static str {
    match mode {
        GuardMode::ArmedAi => "ArmedAi",
        GuardMode::ArmedAll => "ArmedAll",
        GuardMode::MonitorOnly => "MonitorOnly",
    }
}

fn mode_label(mode: GuardMode) -> &'static str {
    match mode {
        GuardMode::ArmedAi => "ARMED (AI)",
        GuardMode::ArmedAll => "ARMED (ALL)",
        GuardMode::MonitorOnly => "MONITOR ONLY",
    }
}

fn parse_mode_segment(segment: &str) -> Option<GuardMode> {
    match segment {
        "armed-ai" => Some(GuardMode::ArmedAi),
        "armed-all" => Some(GuardMode::ArmedAll),
        "monitor" => Some(GuardMode::MonitorOnly),
        _ => None,
    }
}

fn parse_pid_segment(segment: &str) -> Result<u32, String> {
    segment
        .parse::<u32>()
        .map_err(|_| format!("Invalid PID: '{segment}'"))
}

fn is_allowed_origin(origin: Option<&str>) -> bool {
    match origin {
        None => true,
        Some(value) => {
            let trimmed = value.trim();
            trimmed.starts_with("http://127.0.0.1:") || trimmed.starts_with("http://localhost:")
        }
    }
}

fn read_http_request(stream: &TcpStream) -> io::Result<Option<HttpRequest>> {
    let mut reader = BufReader::new(stream);
    let mut request_line = String::new();
    let bytes_read = reader.read_line(&mut request_line)?;
    if bytes_read == 0 {
        return Ok(None);
    }

    let mut parts = request_line.split_whitespace();
    let Some(method) = parts.next().map(str::to_string) else {
        return Ok(None);
    };
    let Some(raw_target) = parts.next() else {
        return Ok(None);
    };
    let path = raw_target
        .split('?')
        .next()
        .unwrap_or(raw_target)
        .to_string();

    let mut total_header_bytes = bytes_read;
    let mut origin: Option<String> = None;
    let mut content_length: usize = 0;

    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        total_header_bytes = total_header_bytes.saturating_add(n);
        if total_header_bytes > MAX_HEADER_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "HTTP headers exceed maximum allowed size",
            ));
        }

        if let Some((name, val)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("origin") {
                origin = Some(val.trim().to_string());
            } else if name.eq_ignore_ascii_case("content-length") {
                if let Ok(len) = val.trim().parse::<usize>() {
                    content_length = len.min(MAX_BODY_BYTES);
                }
            }
        }
    }

    if content_length > 0 {
        let mut discard = vec![0u8; content_length];
        let _ = reader.read_exact(&mut discard);
    }

    Ok(Some(HttpRequest {
        method,
        path,
        origin,
    }))
}

fn write_http_response(stream: &mut TcpStream, resp: &HttpResponse) -> io::Result<()> {
    let header = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: {}\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        resp.status_line,
        resp.content_type,
        resp.body.len(),
        resp.cache_control,
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(&resp.body)?;
    stream.flush()
}

fn action_response(result: Result<String, String>) -> HttpResponse {
    match result {
        Ok(message) => HttpResponse::json_ok(json!({ "ok": true, "message": message }).to_string()),
        Err(error) => HttpResponse::json_status(
            "400 Bad Request",
            json!({ "ok": false, "error": error }).to_string(),
        ),
    }
}

fn route_request(req: &HttpRequest, state: &Arc<Mutex<GuiState>>) -> HttpResponse {
    if req.method == "POST" && !is_allowed_origin(req.origin.as_deref()) {
        return HttpResponse::json_status(
            "403 Forbidden",
            json!({ "ok": false, "error": "Forbidden Origin header" }).to_string(),
        );
    }

    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/") | ("GET", "/index.html") => HttpResponse::html(INDEX_HTML),
        ("GET", "/logo.png") | ("GET", "/favicon.ico") => HttpResponse::png(LOGO_PNG),
        ("GET", "/api/state") => {
            let guard = match state.lock() {
                Ok(g) => g,
                Err(_) => {
                    return HttpResponse::json_status(
                        "500 Internal Server Error",
                        json!({ "ok": false, "error": "Internal state lock poisoned" }).to_string(),
                    );
                }
            };
            let payload = guard.build_api_state();
            match serde_json::to_string(&payload) {
                Ok(body) => HttpResponse::json_ok(body),
                Err(err) => HttpResponse::json_status(
                    "500 Internal Server Error",
                    json!({ "ok": false, "error": format!("Serialization error: {err}") })
                        .to_string(),
                ),
            }
        }
        ("POST", "/api/resume-all") => {
            let mut guard = match state.lock() {
                Ok(g) => g,
                Err(_) => {
                    return HttpResponse::json_status(
                        "500 Internal Server Error",
                        json!({ "ok": false, "error": "Internal state lock poisoned" }).to_string(),
                    );
                }
            };
            action_response(guard.resume_all())
        }
        ("POST", "/api/toggle-demo") => {
            let mut guard = match state.lock() {
                Ok(g) => g,
                Err(_) => {
                    return HttpResponse::json_status(
                        "500 Internal Server Error",
                        json!({ "ok": false, "error": "Internal state lock poisoned" }).to_string(),
                    );
                }
            };
            let (demo_mode, message) = guard.toggle_demo();
            HttpResponse::json_ok(
                json!({ "ok": true, "demo_mode": demo_mode, "message": message }).to_string(),
            )
        }
        ("POST", "/api/toggle-privacy") => {
            let mut guard = match state.lock() {
                Ok(g) => g,
                Err(_) => {
                    return HttpResponse::json_status(
                        "500 Internal Server Error",
                        json!({ "ok": false, "error": "Internal state lock poisoned" }).to_string(),
                    );
                }
            };
            let (privacy_mode, message) = guard.toggle_privacy();
            HttpResponse::json_ok(
                json!({ "ok": true, "privacy_mode": privacy_mode, "message": message }).to_string(),
            )
        }
        ("POST", path) => handle_post_prefix(path, state),
        _ => HttpResponse::json_status(
            "404 Not Found",
            json!({ "ok": false, "error": "Endpoint not found" }).to_string(),
        ),
    }
}

fn handle_post_prefix(path: &str, state: &Arc<Mutex<GuiState>>) -> HttpResponse {
    if let Some(pid_str) = path.strip_prefix("/api/freeze/") {
        let pid = match parse_pid_segment(pid_str) {
            Ok(p) => p,
            Err(err) => return action_response(Err(err)),
        };
        let mut guard = match state.lock() {
            Ok(g) => g,
            Err(_) => {
                return HttpResponse::json_status(
                    "500 Internal Server Error",
                    json!({ "ok": false, "error": "Internal state lock poisoned" }).to_string(),
                );
            }
        };
        return action_response(guard.freeze_pid(pid));
    }

    if let Some(pid_str) = path.strip_prefix("/api/resume/") {
        let pid = match parse_pid_segment(pid_str) {
            Ok(p) => p,
            Err(err) => return action_response(Err(err)),
        };
        let mut guard = match state.lock() {
            Ok(g) => g,
            Err(_) => {
                return HttpResponse::json_status(
                    "500 Internal Server Error",
                    json!({ "ok": false, "error": "Internal state lock poisoned" }).to_string(),
                );
            }
        };
        return action_response(guard.resume_pid(pid));
    }

    if let Some(pid_str) = path.strip_prefix("/api/kill/") {
        let pid = match parse_pid_segment(pid_str) {
            Ok(p) => p,
            Err(err) => return action_response(Err(err)),
        };
        let mut guard = match state.lock() {
            Ok(g) => g,
            Err(_) => {
                return HttpResponse::json_status(
                    "500 Internal Server Error",
                    json!({ "ok": false, "error": "Internal state lock poisoned" }).to_string(),
                );
            }
        };
        return action_response(guard.kill_pid(pid));
    }

    if let Some(pid_str) = path.strip_prefix("/api/budget/") {
        let pid = match parse_pid_segment(pid_str) {
            Ok(p) => p,
            Err(err) => return action_response(Err(err)),
        };
        let mut guard = match state.lock() {
            Ok(g) => g,
            Err(_) => {
                return HttpResponse::json_status(
                    "500 Internal Server Error",
                    json!({ "ok": false, "error": "Internal state lock poisoned" }).to_string(),
                );
            }
        };
        return action_response(guard.bump_budget_pid(pid));
    }

    if let Some(mode_str) = path.strip_prefix("/api/mode/") {
        let Some(mode) = parse_mode_segment(mode_str) else {
            return HttpResponse::json_status(
                "400 Bad Request",
                json!({
                    "ok": false,
                    "error": format!("Invalid mode '{mode_str}'; expected armed-ai, armed-all, or monitor")
                })
                .to_string(),
            );
        };
        let mut guard = match state.lock() {
            Ok(g) => g,
            Err(_) => {
                return HttpResponse::json_status(
                    "500 Internal Server Error",
                    json!({ "ok": false, "error": "Internal state lock poisoned" }).to_string(),
                );
            }
        };
        let message = guard.set_mode(mode);
        return HttpResponse::json_ok(
            json!({
                "ok": true,
                "mode": mode_key(mode),
                "mode_label": mode_label(mode),
                "message": message
            })
            .to_string(),
        );
    }

    HttpResponse::json_status(
        "404 Not Found",
        json!({ "ok": false, "error": "Endpoint not found" }).to_string(),
    )
}

fn handle_client(mut stream: TcpStream, state: &Arc<Mutex<GuiState>>) {
    let _ = stream.set_read_timeout(Some(SOCKET_TIMEOUT));
    let _ = stream.set_write_timeout(Some(SOCKET_TIMEOUT));

    let response = match read_http_request(&stream) {
        Ok(Some(req)) => route_request(&req, state),
        Ok(None) => return,
        Err(err)
            if matches!(
                err.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
            ) =>
        {
            return;
        }
        Err(err) => HttpResponse::json_status(
            "400 Bad Request",
            json!({ "ok": false, "error": format!("Malformed HTTP request: {err}") }).to_string(),
        ),
    };

    let _ = write_http_response(&mut stream, &response);
}

fn try_spawn_detached(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

#[cfg(windows)]
fn open_app_window(url: &str) {
    let app_arg = format!("--app={url}");
    let size_arg = "--window-size=1200,780";
    let app_args = [app_arg.as_str(), size_arg];

    let edge_candidates = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        "msedge.exe",
    ];
    for bin in edge_candidates {
        if try_spawn_detached(bin, &app_args) {
            return;
        }
    }

    let chrome_candidates = [
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        "chrome.exe",
    ];
    for bin in chrome_candidates {
        if try_spawn_detached(bin, &app_args) {
            return;
        }
    }

    let _ = try_spawn_detached("cmd", &["/C", "start", "", url]);
}

#[cfg(target_os = "macos")]
fn open_app_window(url: &str) {
    let app_arg = format!("--app={url}");
    let size_arg = "--window-size=1200,780";

    if try_spawn_detached(
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        &[app_arg.as_str(), size_arg],
    ) {
        return;
    }

    let _ = try_spawn_detached("/usr/bin/open", &[url]);
}

#[cfg(all(unix, not(target_os = "macos")))]
fn open_app_window(url: &str) {
    let app_arg = format!("--app={url}");
    let size_arg = "--window-size=1200,780";
    let app_args = [app_arg.as_str(), size_arg];

    for bin in ["chromium", "google-chrome", "brave-browser"] {
        if try_spawn_detached(bin, &app_args) {
            return;
        }
    }

    let _ = try_spawn_detached("xdg-open", &[url]);
}

pub fn launch_desktop_app(
    cfg: AppConfig,
    demo_mode: bool,
    initial_mode: GuardMode,
    port: Option<u16>,
    no_open: bool,
) -> io::Result<()> {
    let bind_addr = match port {
        Some(p) => format!("127.0.0.1:{p}"),
        None => "127.0.0.1:0".to_string(),
    };
    let listener = TcpListener::bind(&bind_addr)?;
    let actual_port = listener.local_addr()?.port();
    let url = format!("http://127.0.0.1:{actual_port}");

    let state = Arc::new(Mutex::new(GuiState::new(cfg, demo_mode, initial_mode)));

    let bg_state = Arc::clone(&state);
    thread::Builder::new()
        .name("ssdai-gui-telemetry".to_string())
        .spawn(move || loop {
            thread::sleep(TICK_INTERVAL);
            if let Ok(mut guard) = bg_state.lock() {
                guard.refresh_tick();
            }
        })?;

    println!("SSDAI Desktop GUI running at {url}");
    println!("Press Ctrl+C to stop the local server.");

    if !no_open {
        open_app_window(&url);
    }

    for incoming in listener.incoming() {
        match incoming {
            Ok(stream) => {
                let req_state = Arc::clone(&state);
                let _ = thread::Builder::new()
                    .name("ssdai-gui-http".to_string())
                    .spawn(move || handle_client(stream, &req_state));
            }
            Err(err) => {
                eprintln!("SSDAI GUI accept error: {err}");
                thread::sleep(Duration::from_millis(50));
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_validation_allows_loopback_and_missing() {
        assert!(is_allowed_origin(None));
        assert!(is_allowed_origin(Some("http://127.0.0.1:4242")));
        assert!(is_allowed_origin(Some("http://localhost:8080")));
        assert!(!is_allowed_origin(Some("https://evil.example")));
        assert!(!is_allowed_origin(Some("http://127.0.0.1.evil.example:80")));
        assert!(!is_allowed_origin(Some("null")));
    }

    #[test]
    fn parses_mode_segments() {
        assert_eq!(parse_mode_segment("armed-ai"), Some(GuardMode::ArmedAi));
        assert_eq!(parse_mode_segment("armed-all"), Some(GuardMode::ArmedAll));
        assert_eq!(parse_mode_segment("monitor"), Some(GuardMode::MonitorOnly));
        assert_eq!(parse_mode_segment("unknown"), None);
    }

    #[test]
    fn parses_pid_segments() {
        assert_eq!(parse_pid_segment("1234"), Ok(1234));
        assert!(parse_pid_segment("abc").is_err());
        assert!(parse_pid_segment("").is_err());
    }
}
