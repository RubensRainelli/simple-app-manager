/*
 * Personal and Educational Free License (PEF License / PEFL)
 * Version 1.0 - 2026-05-26
 * Copyright (c) 2026 Rubens Rainelli
 *
 * Contact Details:
 *   Email: rubens@rainelli.it
 *   GitHub: https://github.com/RubensRainelli/
 *   Tel: (+39) 342 811 5882
 *
 * Personal and educational free use permitted.
 * Corporate, business or enterprise use prohibited without written authorization and fee.
 * The full license can be found in the LICENSE file.
 */

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use sysinfo::{
    Pid, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, Signal, System, UpdateKind,
};

use crate::launcher::make_executable;
use crate::models::{
    strip_explicit_version, AppKind, JsRunnerKind, ManagedApp, RunnerStatus, RunningAppState,
};
use crate::storage::{atomic_write, read_pid_files_from_dir};

/// Preferred local HTTP/Web UI ports ordered by common web tool conventions.
const PREFERRED_WEB_PORTS: &[u16] = &[
    3000, 5173, 8080, 8000, 4173, 4200, 8888, 7860, 11434, 8081, 3001, 5000, 9000, 4000, 80,
];

/// AppImage runtime environment variables that must always be stripped from child processes.
pub const APPIMAGE_ENV_KEYS: &[&str] = &["APPIMAGE", "APPDIR", "OWD", "ARGV0"];

/// Host library/toolkit override variables stripped when `clean_library_env` is enabled.
pub const LIBRARY_ENV_KEYS: &[&str] = &[
    "LD_LIBRARY_PATH",
    "LD_PRELOAD",
    "GTK_PATH",
    "GTK_IM_MODULE_FILE",
    "GDK_PIXBUF_MODULE_FILE",
    "GDK_PIXBUF_MODULEDIR",
    "QT_PLUGIN_PATH",
    "QML2_IMPORT_PATH",
    "GSETTINGS_SCHEMA_DIR",
    "GIO_MODULE_DIR",
];

const URL_SCAN_MAX_BYTES: usize = 64 * 1024;
const URL_SCAN_MAX_SECS: u64 = 60;
const PIPE_CHUNK_BYTES: usize = 4096;
const MAX_LINE_BYTES: usize = 4096;

fn process_refresh_kind(include_cpu: bool) -> ProcessRefreshKind {
    let kind = ProcessRefreshKind::nothing()
        .with_memory()
        .with_exe(UpdateKind::Always)
        .with_cmd(UpdateKind::Always);
    if include_cpu {
        kind.with_cpu()
    } else {
        kind
    }
}

/// Returns `true` only for live, non-zombie, top-level TGID processes (excludes Linux threads).
#[inline]
fn is_live_process(proc_info: &sysinfo::Process) -> bool {
    proc_info.status() != ProcessStatus::Zombie && proc_info.thread_kind().is_none()
}

fn is_valid_env_key(key: &str) -> bool {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Parses custom environment override lines into `(sets, unsets)`.
/// Supports `KEY=VALUE` (set), `-KEY` (unset), and `unset KEY` (unset).
/// Empty lines, `#` comments, and invalid variable names are ignored.
pub fn parse_custom_env_entries(entries: &[String]) -> (Vec<(String, String)>, Vec<String>) {
    let mut sets = Vec::new();
    let mut unsets = Vec::new();

    for raw in entries {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("unset ") {
            let key = rest.trim();
            if is_valid_env_key(key) {
                unsets.push(key.to_string());
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('-') {
            if !rest.contains('=') {
                let key = rest.trim();
                if is_valid_env_key(key) {
                    unsets.push(key.to_string());
                }
                continue;
            }
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim();
            if is_valid_env_key(key) {
                sets.push((key.to_string(), v.to_string()));
            }
        }
    }

    (sets, unsets)
}

/// Strips AppImage runtime variables, optionally strips host library overrides, and applies custom env overrides.
pub fn apply_clean_env_to_command(
    cmd: &mut Command,
    clean_library_env: bool,
    custom_env: &[String],
) {
    for &key in APPIMAGE_ENV_KEYS {
        cmd.env_remove(key);
    }
    if clean_library_env {
        for &key in LIBRARY_ENV_KEYS {
            cmd.env_remove(key);
        }
    }
    let (sets, unsets) = parse_custom_env_entries(custom_env);
    for key in unsets {
        cmd.env_remove(key);
    }
    for (key, value) in sets {
        cmd.env(key, value);
    }
}

/// Parses `Pss:` (in KiB) from `/proc/<pid>/smaps_rollup` content and returns bytes.
pub fn parse_smaps_rollup_pss_bytes(content: &str) -> Option<u64> {
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("Pss:") {
            let kb = rest.split_whitespace().next()?.parse::<u64>().ok()?;
            return Some(kb.saturating_mul(1024));
        }
    }
    None
}

/// Reads Linux Proportional Set Size (PSS) in bytes from `/proc/<pid>/smaps_rollup`.
#[cfg(target_os = "linux")]
pub fn read_linux_process_pss_bytes(pid: u32) -> Option<u64> {
    let content = fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).ok()?;
    parse_smaps_rollup_pss_bytes(&content)
}

/// Asks glibc to return freed heap pages to the OS when idle (no-op on non-glibc targets).
pub fn trim_process_heap() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        libc::malloc_trim(0);
    }
}

/// Strips ANSI CSI (`\x1b[...`) and OSC (`\x1b]...\x07` or `\x1b]...\x1b\\`) escape sequences.
pub fn strip_ansi_codes(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch != '\x1b' {
            out.push(ch);
            continue;
        }
        match chars.peek().copied() {
            Some('[') => {
                chars.next();
                // CSI sequence terminates with a byte in 0x40..=0x7E
                for c in chars.by_ref() {
                    if ('\x40'..='\x7e').contains(&c) {
                        break;
                    }
                }
            }
            Some(']') => {
                chars.next();
                // OSC sequence terminates with BEL (\x07) or ST (\x1b\\)
                while let Some(c) = chars.next() {
                    if c == '\x07' {
                        break;
                    }
                    if c == '\x1b' && chars.peek() == Some(&'\\') {
                        chars.next();
                        break;
                    }
                }
            }
            Some(c) if ('\x40'..='\x5f').contains(&c) => {
                chars.next();
            }
            _ => {}
        }
    }

    out
}

fn is_url_token_param(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    const TOKEN_KEYS: &[&str] = &[
        "token=",
        "access_token=",
        "auth=",
        "key=",
        "secret=",
        "password=",
        "code=",
    ];
    TOKEN_KEYS.iter().any(|k| {
        if let Some(idx) = lower.find(k) {
            if idx == 0 {
                return true;
            }
            let prev = lower.as_bytes()[idx - 1];
            matches!(prev, b'?' | b'&' | b'#' | b';' | b'/')
        } else {
            false
        }
    })
}

fn score_local_url(url: &str) -> u8 {
    if is_url_token_param(url) {
        return 3;
    }
    let (_, _, suffix) = split_url_authority(url);
    if suffix.is_empty() || suffix == "/" {
        1
    } else {
        2
    }
}

fn normalize_local_url_host(url: &str) -> Option<String> {
    let (scheme, authority, suffix) = split_url_authority(url);
    if scheme != "http://" && scheme != "https://" {
        return None;
    }
    let (userinfo, host_part) = match authority.rsplit_once('@') {
        Some((u, h)) => (Some(u), h),
        None => (None, authority),
    };
    let (norm_host, port) = if let Some(rest) = host_part.strip_prefix('[') {
        let (addr, after) = rest.split_once(']')?;
        if addr != "::1" {
            return None;
        }
        let port_str = after.strip_prefix(':')?;
        let port = parse_nonzero_port(port_str)?;
        ("[::1]", port)
    } else {
        let (host, port_str) = host_part.rsplit_once(':')?;
        let port = parse_nonzero_port(port_str)?;
        let h_lower = host.to_ascii_lowercase();
        match h_lower.as_str() {
            "localhost" | "127.0.0.1" | "0.0.0.0" => ("localhost", port),
            _ => return None,
        }
    };

    Some(match userinfo {
        Some(u) => format!("{scheme}{u}@{norm_host}:{port}{suffix}"),
        None => format!("{scheme}{norm_host}:{port}{suffix}"),
    })
}

/// Extracts the highest-priority local HTTP(S) URL from a single stdout/stderr line.
/// Strips ANSI codes and normalizes `0.0.0.0`/`127.0.0.1` to `localhost`.
/// Scores: `3` = token-like parameter, `2` = non-root path or query/fragment, `1` = bare root.
pub fn extract_local_url_from_line(line: &str) -> Option<(u8, String)> {
    let cleaned = strip_ansi_codes(line);
    let mut best: Option<(u8, String)> = None;
    let mut search_from = 0usize;

    while search_from < cleaned.len() {
        let slice = &cleaned[search_from..];
        let http_pos = slice.find("http://");
        let https_pos = slice.find("https://");
        let rel = match (http_pos, https_pos) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => break,
        };
        let start = search_from + rel;
        let candidate_tail = &cleaned[start..];
        let scheme_len = if candidate_tail.starts_with("https://") {
            8
        } else {
            7
        };

        let mut end = scheme_len;
        let mut in_ipv6_brackets = false;
        for (off, ch) in candidate_tail[scheme_len..].char_indices() {
            if off == 0 && ch == '[' {
                in_ipv6_brackets = true;
                end = scheme_len + off + ch.len_utf8();
                continue;
            }
            if in_ipv6_brackets {
                end = scheme_len + off + ch.len_utf8();
                if ch == ']' {
                    in_ipv6_brackets = false;
                }
                continue;
            }
            if ch.is_whitespace()
                || ch.is_control()
                || matches!(ch, '"' | '\'' | '<' | '>' | ')' | '`' | ',' | ';')
            {
                break;
            }
            if ch == ']' {
                break;
            }
            end = scheme_len + off + ch.len_utf8();
        }

        let raw_url = candidate_tail[..end].trim_end_matches(['.', ',', ';', ')', ']', '\'', '"']);
        if let Some(norm) = normalize_local_url_host(raw_url) {
            let score = score_local_url(&norm);
            let replace = match &best {
                None => true,
                Some((prev_score, _)) => score > *prev_score,
            };
            if replace {
                best = Some((score, norm));
            }
        }

        search_from = start + end.max(scheme_len);
    }

    best
}

/// Extracts `--token=<val>` or `--token <val>` from a process argument list.
pub fn extract_token_from_args(args: &[String]) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        let raw = args[i].trim();
        if let Some(val) = raw.strip_prefix("--token=") {
            let t = val.trim().trim_matches(|c| c == '\'' || c == '"');
            if !t.is_empty() {
                return Some(t.to_string());
            }
        } else if raw == "--token" {
            if let Some(next) = args.get(i + 1) {
                let t = next.trim().trim_matches(|c| c == '\'' || c == '"');
                if !t.is_empty() && !t.starts_with('-') {
                    return Some(t.to_string());
                }
            }
        }
        i += 1;
    }
    None
}

/// Fallback for externally launched processes on Linux: checks `/proc/<pid>/cmdline` for `--token`.
#[cfg(target_os = "linux")]
pub fn extract_token_param_from_cmdline(pid: u32) -> Option<String> {
    let bytes = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let args: Vec<String> = bytes
        .split(|&b| b == 0)
        .filter(|part| !part.is_empty())
        .filter_map(|part| std::str::from_utf8(part).ok())
        .map(ToString::to_string)
        .collect();
    extract_token_from_args(&args)
}

#[cfg(target_os = "linux")]
fn append_token_query(url: &str, token: &str) -> String {
    if is_url_token_param(url) {
        return url.to_string();
    }
    let (base, fragment) = match url.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (url, None),
    };
    let sep = if base.contains('?') { '&' } else { '?' };
    match fragment {
        Some(f) => format!("{base}{sep}token={token}#{f}"),
        None => format!("{base}{sep}token={token}"),
    }
}

type DetectedUrlStore = Arc<Mutex<HashMap<String, (u32, u8, String)>>>;

fn spawn_pipe_drain_thread<R: Read + Send + 'static>(
    mut reader: R,
    app_id: String,
    pid: u32,
    store: DetectedUrlStore,
) {
    let _ = thread::Builder::new()
        .name(format!("sam-drain-{pid}"))
        .spawn(move || {
            let mut buf = [0u8; PIPE_CHUNK_BYTES];
            let mut line_buf = Vec::new();
            let mut total_bytes: usize = 0;
            let started = Instant::now();
            let mut scanning = true;

            loop {
                let n = match reader.read(&mut buf) {
                    Ok(0) => {
                        if scanning && !line_buf.is_empty() {
                            let line = String::from_utf8_lossy(&line_buf);
                            record_detected_url(&store, &app_id, pid, &line);
                        }
                        break;
                    }
                    Ok(n) => n,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                };

                if !scanning {
                    // Drain silently until EOF with zero allocations so children never receive SIGPIPE.
                    continue;
                }

                total_bytes = total_bytes.saturating_add(n);
                for &b in &buf[..n] {
                    if b == b'\n' || b == b'\r' {
                        if !line_buf.is_empty() {
                            let line = String::from_utf8_lossy(&line_buf);
                            if record_detected_url(&store, &app_id, pid, &line) == Some(3) {
                                scanning = false;
                                line_buf.clear();
                                line_buf.shrink_to_fit();
                                break;
                            }
                            line_buf.clear();
                        }
                    } else if line_buf.len() < MAX_LINE_BYTES {
                        line_buf.push(b);
                    }
                }

                if scanning
                    && (total_bytes >= URL_SCAN_MAX_BYTES
                        || started.elapsed() >= Duration::from_secs(URL_SCAN_MAX_SECS))
                {
                    if !line_buf.is_empty() {
                        let line = String::from_utf8_lossy(&line_buf);
                        record_detected_url(&store, &app_id, pid, &line);
                    }
                    scanning = false;
                    line_buf.clear();
                    line_buf.shrink_to_fit();
                }
            }
        });
}

fn record_detected_url(store: &DetectedUrlStore, app_id: &str, pid: u32, line: &str) -> Option<u8> {
    let (score, url) = extract_local_url_from_line(line)?;
    if let Ok(mut guard) = store.lock() {
        let should_update = match guard.get(app_id) {
            None => true,
            Some((prev_pid, prev_score, prev_url)) => {
                *prev_pid != pid
                    || score > *prev_score
                    || (score == 3 && score == *prev_score && *prev_url != url)
            }
        };
        if should_update {
            guard.insert(app_id.to_string(), (pid, score, url));
        }
    }
    Some(score)
}

#[cfg(unix)]
fn current_process_group_id() -> u32 {
    unsafe { libc::getpgrp().max(0) as u32 }
}

/// Tracks launched processes, scans system process trees, detects local TCP ports, and handles Stop/Kill.
pub struct ProcessManager {
    system: System,
    tracked_pids: HashMap<String, u32>,
    tracked_pgids: HashMap<String, u32>,
    pid_dir: PathBuf,
    detected_runtime_urls: DetectedUrlStore,
}

impl ProcessManager {
    pub fn new(pid_dir: PathBuf) -> Self {
        Self {
            system: System::new(),
            tracked_pids: HashMap::new(),
            tracked_pgids: HashMap::new(),
            pid_dir,
            detected_runtime_urls: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn pid_dir(&self) -> &Path {
        &self.pid_dir
    }

    /// Releases cached OS process tables when hidden/idle to reclaim RAM.
    pub fn clear_cached_system(&mut self) {
        self.system = System::new();
    }

    /// Spawns an application directly (or inside a terminal emulator when configured) and tracks its root PID.
    pub fn launch_app(
        &mut self,
        app: &ManagedApp,
        enriched_path: &str,
        runners: &[RunnerStatus],
    ) -> Result<u32, String> {
        let mut is_terminal_app = false;
        let mut cmd = match &app.kind {
            AppKind::AppImage {
                path,
                extra_args,
                working_dir,
            } => {
                if !path.is_file() {
                    return Err(format!("AppImage file not found: {}", path.display()));
                }
                let _ = make_executable(path);
                let mut c = Command::new(path);
                c.args(extra_args);
                if let Some(wd) = working_dir {
                    if wd.is_dir() {
                        c.current_dir(wd);
                    }
                }
                c
            }
            AppKind::JsRunner {
                runner,
                package,
                version_spec,
                extra_args,
                working_dir,
                ..
            } => {
                let runner_exe = runners
                    .iter()
                    .find(|r| r.kind == *runner && r.available)
                    .and_then(|r| r.executable_path.clone())
                    .unwrap_or_else(|| PathBuf::from(runner.executable_name()));

                let mut c = build_runner_command(*runner, &runner_exe);
                if *runner == JsRunnerKind::Npx {
                    c.arg("--yes");
                }
                c.arg(version_spec.format_package_arg(package));
                c.args(extra_args);
                if let Some(wd) = working_dir {
                    if wd.is_dir() {
                        c.current_dir(wd);
                    }
                }
                c
            }
            AppKind::PipApp {
                package,
                executable,
                extra_args,
                working_dir,
                run_in_terminal,
                ..
            } => {
                let resolved = if executable.is_file() {
                    executable.clone()
                } else {
                    let check = crate::scanner::verify_cli_command(
                        &executable.to_string_lossy(),
                        enriched_path,
                    );
                    if !check.available {
                        return Err(format!(
                            "Python app '{}' executable not found: {} ({})",
                            package,
                            executable.display(),
                            check.detail
                        ));
                    }
                    check.resolved_path.unwrap_or_else(|| executable.clone())
                };
                is_terminal_app = *run_in_terminal;
                if *run_in_terminal {
                    build_terminal_command(
                        &resolved,
                        extra_args,
                        working_dir.as_deref(),
                        enriched_path,
                    )?
                } else {
                    let mut c = Command::new(&resolved);
                    c.args(extra_args);
                    if let Some(wd) = working_dir {
                        if wd.is_dir() {
                            c.current_dir(wd);
                        }
                    }
                    c
                }
            }
            AppKind::CliCommand {
                command,
                extra_args,
                working_dir,
                run_in_terminal,
            } => {
                let check = crate::scanner::verify_cli_command(command, enriched_path);
                if !check.available {
                    return Err(format!(
                        "Command '{}' not found ({})",
                        command, check.detail
                    ));
                }
                let resolved = check
                    .resolved_path
                    .unwrap_or_else(|| PathBuf::from(command.trim()));
                is_terminal_app = *run_in_terminal;
                if *run_in_terminal {
                    build_terminal_command(
                        &resolved,
                        extra_args,
                        working_dir.as_deref(),
                        enriched_path,
                    )?
                } else {
                    let mut c = Command::new(&resolved);
                    c.args(extra_args);
                    if let Some(wd) = working_dir {
                        if wd.is_dir() {
                            c.current_dir(wd);
                        }
                    }
                    c
                }
            }
        };

        cmd.env("PATH", enriched_path);
        apply_clean_env_to_command(
            &mut cmd,
            app.effective_clean_library_env(),
            &app.custom_env_vars,
        );

        cmd.stdin(Stdio::null());
        if is_terminal_app {
            cmd.stdout(Stdio::null()).stderr(Stdio::null());
        } else {
            let (sets, unsets) = parse_custom_env_entries(&app.custom_env_vars);
            let touches_unbuffered = sets.iter().any(|(k, _)| k == "PYTHONUNBUFFERED")
                || unsets.iter().any(|k| k == "PYTHONUNBUFFERED");
            if !touches_unbuffered {
                cmd.env("PYTHONUNBUFFERED", "1");
            }
            cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        }

        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
            cmd.creation_flags(if is_terminal_app {
                CREATE_NEW_CONSOLE
            } else {
                CREATE_NO_WINDOW
            });
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Failed starting '{}': {e}", app.name))?;
        let pid = child.id();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        // Clear any stale URL captured from a previous run of this app
        if let Ok(mut guard) = self.detected_runtime_urls.lock() {
            guard.remove(&app.id);
        }

        if let Some(out) = stdout {
            spawn_pipe_drain_thread(
                out,
                app.id.clone(),
                pid,
                Arc::clone(&self.detected_runtime_urls),
            );
        }
        if let Some(err) = stderr {
            spawn_pipe_drain_thread(
                err,
                app.id.clone(),
                pid,
                Arc::clone(&self.detected_runtime_urls),
            );
        }

        // Always reap spawned Child handles so zero zombie processes are left behind.
        let _ = thread::Builder::new()
            .name(format!("sam-reap-{pid}"))
            .spawn(move || {
                let _ = child.wait();
            });

        self.tracked_pids.insert(app.id.clone(), pid);
        #[cfg(unix)]
        {
            self.tracked_pgids.insert(app.id.clone(), pid);
        }
        let _ = fs::create_dir_all(&self.pid_dir);
        let pid_path = self.pid_dir.join(format!("{}.pid", app.slug()));
        let _ = atomic_write(&pid_path, format!("{pid}\n").as_bytes());

        Ok(pid)
    }

    /// Scans system processes and updates running state, RAM/CPU usage, and listening HTTP ports.
    pub fn refresh_running_states(
        &mut self,
        apps: &[ManagedApp],
    ) -> HashMap<String, RunningAppState> {
        self.refresh_running_states_with_options(apps, true)
    }

    /// Scans system processes with optional CPU sampling (set `include_cpu = false` when hidden/idle).
    pub fn refresh_running_states_with_options(
        &mut self,
        apps: &[ManagedApp],
        include_cpu: bool,
    ) -> HashMap<String, RunningAppState> {
        if apps.is_empty() {
            self.tracked_pids.clear();
            self.tracked_pgids.clear();
            if let Ok(mut guard) = self.detected_runtime_urls.lock() {
                guard.clear();
            }
            self.clear_cached_system();
            return HashMap::new();
        }
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            process_refresh_kind(include_cpu),
        );
        let procs = self.system.processes();

        // Build parent -> children map excluding zombies and Linux threads
        let mut parent_to_children: HashMap<u32, Vec<u32>> = HashMap::new();
        for (pid, proc_info) in procs {
            if !is_live_process(proc_info) {
                continue;
            }
            if let Some(parent) = proc_info.parent() {
                parent_to_children
                    .entry(parent.as_u32())
                    .or_default()
                    .push(pid.as_u32());
            }
        }

        let pid_files = read_pid_files_from_dir(&self.pid_dir);

        // Prune dead or zombie tracked PIDs
        self.tracked_pids
            .retain(|_, pid| procs.get(&Pid::from_u32(*pid)).is_some_and(is_live_process));
        self.tracked_pgids
            .retain(|id, _| self.tracked_pids.contains_key(id));

        let mut running_states = HashMap::new();

        for app in apps {
            let slug = app.slug();
            let mut started_by_manager = false;
            let mut tracked_root: Option<u32> = None;

            if let Some(&pid) = self.tracked_pids.get(&app.id) {
                if procs.get(&Pid::from_u32(pid)).is_some_and(is_live_process) {
                    tracked_root = Some(pid);
                    started_by_manager = true;
                }
            }

            if tracked_root.is_none() {
                if let Some(&file_pid) = pid_files.get(&slug) {
                    if procs
                        .get(&Pid::from_u32(file_pid))
                        .is_some_and(is_live_process)
                    {
                        tracked_root = Some(file_pid);
                        started_by_manager = true;
                        self.tracked_pids.insert(app.id.clone(), file_pid);
                    } else {
                        let _ = fs::remove_file(self.pid_dir.join(format!("{slug}.pid")));
                    }
                }
            }

            let heuristic_roots = find_heuristic_root_pids(app, procs);
            let mut roots: Vec<u32> = Vec::new();
            if let Some(tr) = tracked_root {
                roots.push(tr);
            }
            for hr in heuristic_roots {
                if !roots.contains(&hr) {
                    roots.push(hr);
                }
            }

            let Some(&root) = roots.first() else {
                if let Ok(mut guard) = self.detected_runtime_urls.lock() {
                    guard.remove(&app.id);
                }
                continue;
            };

            let mut tree_pids: Vec<u32> = Vec::new();
            let mut seen_pids: HashSet<u32> = HashSet::new();
            for r in &roots {
                for p in collect_descendant_pids(*r, &parent_to_children) {
                    if seen_pids.insert(p)
                        && procs.get(&Pid::from_u32(p)).is_some_and(is_live_process)
                    {
                        tree_pids.push(p);
                    }
                }
            }

            if tree_pids.is_empty() {
                continue;
            }

            let mut total_memory = 0u64;
            let mut total_cpu = 0.0f32;
            for &p in &tree_pids {
                if let Some(info) = procs.get(&Pid::from_u32(p)) {
                    if !is_live_process(info) {
                        continue;
                    }
                    #[cfg(target_os = "linux")]
                    let mem = read_linux_process_pss_bytes(p).unwrap_or_else(|| info.memory());
                    #[cfg(not(target_os = "linux"))]
                    let mem = info.memory();
                    total_memory = total_memory.saturating_add(mem);
                    if include_cpu {
                        total_cpu += info.cpu_usage();
                    }
                }
            }

            let mut listening_ports = detect_listening_ports_for_pids(&tree_pids);
            let configured_port = extract_port_override_from_args(app.kind.extra_args())
                .or(app.custom_port)
                .or_else(|| app.custom_url.as_deref().and_then(extract_port_from_url));
            if let Some(cp) = configured_port {
                if !listening_ports.contains(&cp) && crate::sequence::is_local_port_open(cp) {
                    listening_ports.push(cp);
                }
            }

            let runtime_url = self
                .detected_runtime_urls
                .lock()
                .ok()
                .and_then(|guard| guard.get(&app.id).cloned())
                .map(|(_, score, url)| (score, url));

            #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
            let mut primary_url = resolve_primary_url_with_runtime(
                &listening_ports,
                app.custom_port,
                app.custom_url.as_deref(),
                app.kind.extra_args(),
                runtime_url.as_ref().map(|(s, u)| (*s, u.as_str())),
            );

            #[cfg(target_os = "linux")]
            if !listening_ports.is_empty() {
                if let Some(url) = primary_url.as_deref() {
                    if is_local_url(url) && !is_url_token_param(url) {
                        if let Some(token) = tree_pids
                            .iter()
                            .find_map(|&pid| extract_token_param_from_cmdline(pid))
                        {
                            primary_url = Some(append_token_query(url, &token));
                        }
                    }
                }
            }

            running_states.insert(
                app.id.clone(),
                RunningAppState {
                    app_id: app.id.clone(),
                    root_pid: root,
                    pids: tree_pids,
                    listening_ports,
                    primary_url,
                    memory_bytes: total_memory,
                    cpu_percent: total_cpu,
                    started_by_manager,
                },
            );
        }

        if running_states.is_empty() {
            self.clear_cached_system();
            trim_process_heap();
        }
        running_states
    }

    /// Gracefully terminates an app's process tree (SIGTERM on Unix, TerminateProcess on Windows).
    pub fn stop_app(&mut self, app: &ManagedApp, state: &RunningAppState) -> Result<(), String> {
        self.terminate_tree(app, state, false)
    }

    /// Force-kills an app's process tree immediately (SIGKILL / TerminateProcess).
    pub fn force_kill_app(
        &mut self,
        app: &ManagedApp,
        state: &RunningAppState,
    ) -> Result<(), String> {
        self.terminate_tree(app, state, true)
    }

    fn collect_fresh_tree_for_stop(
        &self,
        app: &ManagedApp,
        state: &RunningAppState,
    ) -> (Vec<u32>, Vec<u32>) {
        let self_pid = std::process::id();
        let procs = self.system.processes();
        let mut parent_to_children: HashMap<u32, Vec<u32>> = HashMap::new();
        for (pid, proc_info) in procs {
            if !is_live_process(proc_info) {
                continue;
            }
            if let Some(parent) = proc_info.parent() {
                parent_to_children
                    .entry(parent.as_u32())
                    .or_default()
                    .push(pid.as_u32());
            }
        }

        let pid_files = read_pid_files_from_dir(&self.pid_dir);
        let slug = app.slug();
        let mut roots: Vec<u32> = Vec::new();
        for cand in [
            self.tracked_pids.get(&app.id).copied(),
            pid_files.get(&slug).copied(),
            Some(state.root_pid),
        ]
        .into_iter()
        .flatten()
        {
            if cand != self_pid
                && !roots.contains(&cand)
                && procs.get(&Pid::from_u32(cand)).is_some_and(is_live_process)
            {
                roots.push(cand);
            }
        }
        for hr in find_heuristic_root_pids(app, procs) {
            if hr != self_pid && !roots.contains(&hr) {
                roots.push(hr);
            }
        }

        // Forward BFS order: signal parents/supervisors BEFORE children so supervisors do not respawn.
        let mut tree_pids: Vec<u32> = Vec::new();
        let mut seen: HashSet<u32> = HashSet::new();
        for &r in &roots {
            for p in collect_descendant_pids(r, &parent_to_children) {
                if p != self_pid
                    && seen.insert(p)
                    && procs.get(&Pid::from_u32(p)).is_some_and(is_live_process)
                {
                    tree_pids.push(p);
                }
            }
        }

        (roots, tree_pids)
    }

    fn clear_app_tracking(&mut self, app: &ManagedApp) {
        self.tracked_pids.remove(&app.id);
        self.tracked_pgids.remove(&app.id);
        let _ = fs::remove_file(self.pid_dir.join(format!("{}.pid", app.slug())));
        if let Ok(mut guard) = self.detected_runtime_urls.lock() {
            guard.remove(&app.id);
        }
    }

    fn terminate_tree(
        &mut self,
        app: &ManagedApp,
        state: &RunningAppState,
        force: bool,
    ) -> Result<(), String> {
        let self_pid = std::process::id();
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            process_refresh_kind(false),
        );

        let (_roots, tree_pids) = self.collect_fresh_tree_for_stop(app, state);
        #[cfg(unix)]
        let valid_pgid = {
            let self_pgid = current_process_group_id();
            self.tracked_pgids
                .get(&app.id)
                .copied()
                .filter(|&pg| pg > 0 && pg != self_pid && pg != self_pgid)
        };
        #[cfg(not(unix))]
        let valid_pgid: Option<u32> = None;

        let mut signaled_any = false;
        let signal = if force { Signal::Kill } else { Signal::Term };

        #[cfg(target_os = "linux")]
        {
            let sig_num = if force { libc::SIGKILL } else { libc::SIGTERM };
            if let Some(pg) = valid_pgid {
                let rc = unsafe { libc::kill(-(pg as i32), sig_num) };
                if rc == 0 {
                    signaled_any = true;
                }
            }
        }
        #[cfg(not(target_os = "linux"))]
        let _ = valid_pgid;

        // Signal parents/supervisors before children (forward BFS order)
        let procs = self.system.processes();
        for &pid_num in &tree_pids {
            if pid_num == self_pid {
                continue;
            }
            if let Some(proc_info) = procs.get(&Pid::from_u32(pid_num)) {
                if !is_live_process(proc_info) {
                    continue;
                }
                let ok = proc_info
                    .kill_with(signal)
                    .unwrap_or_else(|| proc_info.kill());
                if ok {
                    signaled_any = true;
                }
            }
        }

        // Poll briefly to verify whether the live process tree actually exited.
        let poll_attempts = if force { 3 } else { 8 };
        let mut still_alive = !tree_pids.is_empty();
        for _ in 0..poll_attempts {
            thread::sleep(Duration::from_millis(100));
            self.system.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                process_refresh_kind(false),
            );
            let (_, remaining) = self.collect_fresh_tree_for_stop(app, state);
            if remaining.is_empty() {
                still_alive = false;
                break;
            }
            still_alive = true;
        }

        let result = if force {
            self.clear_app_tracking(app);
            if signaled_any || !still_alive {
                Ok(())
            } else {
                Err(format!(
                    "Unable to terminate process tree for '{}'",
                    app.name
                ))
            }
        } else if !still_alive {
            self.clear_app_tracking(app);
            Ok(())
        } else {
            // Keep app tracked so the UI honestly reflects it is still alive and offers Force Kill.
            Err(format!(
                "'{}' is still running after SIGTERM; use Force Kill to terminate it.",
                app.name
            ))
        };
        if self.tracked_pids.is_empty() {
            self.clear_cached_system();
            trim_process_heap();
        }
        result
    }
}

#[cfg(target_os = "windows")]
fn build_runner_command(_runner: JsRunnerKind, runner_exe: &Path) -> Command {
    let ext = runner_exe
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "cmd" || ext == "bat" {
        let mut c = Command::new("cmd");
        c.arg("/C").arg(runner_exe);
        c
    } else {
        Command::new(runner_exe)
    }
}

#[cfg(not(target_os = "windows"))]
fn build_runner_command(_runner: JsRunnerKind, runner_exe: &Path) -> Command {
    Command::new(runner_exe)
}

fn build_terminal_command(
    exe: &Path,
    extra_args: &[String],
    working_dir: Option<&Path>,
    enriched_path: &str,
) -> Result<Command, String> {
    #[cfg(target_os = "linux")]
    {
        let terminals = [
            "x-terminal-emulator",
            "kitty",
            "alacritty",
            "foot",
            "wezterm",
            "ghostty",
            "gnome-terminal",
            "konsole",
            "xfce4-terminal",
            "xterm",
        ];
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        for term in terminals {
            if let Ok(term_path) = which::which_in(term, Some(enriched_path), &cwd) {
                let mut c = Command::new(term_path);
                match term {
                    "wezterm" => {
                        c.arg("start");
                        if let Some(wd) = working_dir {
                            if wd.is_dir() {
                                c.arg("--cwd").arg(wd);
                            }
                        }
                        c.arg("--").arg(exe).args(extra_args);
                    }
                    "gnome-terminal" => {
                        if let Some(wd) = working_dir {
                            if wd.is_dir() {
                                c.current_dir(wd);
                            }
                        }
                        c.arg("--").arg(exe).args(extra_args);
                    }
                    _ => {
                        if let Some(wd) = working_dir {
                            if wd.is_dir() {
                                c.current_dir(wd);
                            }
                        }
                        c.arg("-e").arg(exe).args(extra_args);
                    }
                }
                return Ok(c);
            }
        }
        Err("No terminal emulator found in PATH (tried kitty, alacritty, foot, wezterm, ghostty, gnome-terminal, konsole, xfce4-terminal, xterm)".to_string())
    }
    #[cfg(target_os = "macos")]
    {
        use crate::launcher::posix_shell_quote;
        let mut shell_parts = Vec::new();
        if let Some(wd) = working_dir {
            if wd.is_dir() {
                shell_parts.push(format!(
                    "cd {} || exit 1",
                    posix_shell_quote(&wd.to_string_lossy())
                ));
            }
        }
        shell_parts.push(format!("export PATH={}", posix_shell_quote(enriched_path)));
        let mut exec_parts = vec![posix_shell_quote(&exe.to_string_lossy())];
        for arg in extra_args {
            exec_parts.push(posix_shell_quote(arg));
        }
        shell_parts.push(exec_parts.join(" "));
        let full_cmd = shell_parts.join("; ");
        let escaped = full_cmd.replace('\\', "\\\\").replace('"', "\\\"");
        let mut c = Command::new("/usr/bin/osascript");
        c.args([
            "-e",
            "tell application \"Terminal\"",
            "-e",
            "activate",
            "-e",
            &format!("do script \"{escaped}\""),
            "-e",
            "end tell",
        ]);
        Ok(c)
    }
    #[cfg(target_os = "windows")]
    {
        let _ = enriched_path;
        let mut c = Command::new("cmd.exe");
        if let Some(wd) = working_dir {
            if wd.is_dir() {
                c.current_dir(wd);
            }
        }
        c.arg("/K").arg(exe).args(extra_args);
        Ok(c)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        let _ = enriched_path;
        let mut c = Command::new(exe);
        c.args(extra_args);
        if let Some(wd) = working_dir {
            if wd.is_dir() {
                c.current_dir(wd);
            }
        }
        Ok(c)
    }
}

/// Returns `true` only when visible telemetry or process identity/ports changed meaningfully,
/// eliminating redundant background repaints while idle or hidden in tray.
pub fn snapshots_meaningfully_differ(
    prev: &HashMap<String, RunningAppState>,
    next: &HashMap<String, RunningAppState>,
    window_visible: bool,
) -> bool {
    if prev.len() != next.len() {
        return true;
    }
    for (id, st_next) in next {
        let Some(st_prev) = prev.get(id) else {
            return true;
        };
        if st_prev.root_pid != st_next.root_pid
            || st_prev.listening_ports != st_next.listening_ports
            || st_prev.primary_url != st_next.primary_url
        {
            return true;
        }
        if window_visible
            && (st_prev.memory_bytes.abs_diff(st_next.memory_bytes) >= 2 * 1024 * 1024
                || (st_prev.cpu_percent - st_next.cpu_percent).abs() >= 1.0)
        {
            return true;
        }
    }
    false
}

/// Opens a URL in the user's default web browser with a clean library/AppImage environment on Linux.
pub fn open_url_in_browser(url: &str) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let mut cmd = Command::new("xdg-open");
        cmd.arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        apply_clean_env_to_command(&mut cmd, true, &[]);
        if let Ok(mut child) = cmd.spawn() {
            let pid = child.id();
            let _ = thread::Builder::new()
                .name(format!("sam-reap-open-{pid}"))
                .spawn(move || {
                    let _ = child.wait();
                });
            return Ok(());
        }
    }
    open::that_detached(url).map_err(|e| format!("Failed opening browser for {url}: {e}"))
}

/// Performs BFS over `parent_to_children` to gather the entire process subtree rooted at `root`.
pub fn collect_descendant_pids(root: u32, parent_to_children: &HashMap<u32, Vec<u32>>) -> Vec<u32> {
    let mut visited = HashSet::new();
    let mut queue = VecDeque::new();
    let mut order = Vec::new();

    if visited.insert(root) {
        queue.push_back(root);
    }

    while let Some(cur) = queue.pop_front() {
        order.push(cur);
        if let Some(children) = parent_to_children.get(&cur) {
            for &child in children {
                if visited.insert(child) {
                    queue.push_back(child);
                }
            }
        }
    }

    order
}

/// Matches exact command token or basename with optional JS/Windows runner extensions.
pub fn cmd_arg_matches_binary(arg: &str, bin: &str) -> bool {
    let trimmed = arg.trim();
    if trimmed.is_empty() || bin.is_empty() {
        return false;
    }
    let basename = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed);
    if basename == bin {
        return true;
    }
    for ext in [".js", ".mjs", ".cjs", ".cmd", ".exe"] {
        if basename.len() > ext.len() {
            let split = basename.len() - ext.len();
            if basename[split..].eq_ignore_ascii_case(ext) && &basename[..split] == bin {
                return true;
            }
        }
    }
    false
}

/// Extracts the value for `key` from `KEY=VALUE` environment variable strings.
pub fn extract_env_value<'a>(environ: &'a [String], key: &str) -> Option<&'a str> {
    environ.iter().find_map(|entry| {
        let (k, v) = entry.split_once('=')?;
        if k == key {
            Some(v)
        } else {
            None
        }
    })
}

/// Returns all unmatched-parent root PIDs among `(pid, parent_pid, start_time)` candidates,
/// sorted by `(start_time, pid)`.
pub fn select_topmost_matched_pids(matched: &[(u32, Option<u32>, u64)]) -> Vec<u32> {
    if matched.is_empty() {
        return Vec::new();
    }
    let matched_set: HashSet<u32> = matched.iter().map(|&(pid, _, _)| pid).collect();
    let mut roots: Vec<(u32, u64)> = matched
        .iter()
        .filter_map(|&(pid, parent, start_time)| {
            let parent_is_matched = match parent {
                Some(p) => matched_set.contains(&p),
                None => false,
            };
            if !parent_is_matched {
                Some((pid, start_time))
            } else {
                None
            }
        })
        .collect();

    if roots.is_empty() {
        roots = matched.iter().map(|&(pid, _, st)| (pid, st)).collect();
    }

    roots.sort_by(|(pid_a, st_a), (pid_b, st_b)| st_a.cmp(st_b).then_with(|| pid_a.cmp(pid_b)));
    roots.into_iter().map(|(pid, _)| pid).collect()
}

/// Picks the topmost ancestor PID among `(pid, parent_pid, start_time)` candidates, breaking ties by `(start_time, pid)`.
pub fn select_topmost_matched_pid(matched: &[(u32, Option<u32>, u64)]) -> Option<u32> {
    select_topmost_matched_pids(matched).into_iter().next()
}

/// Returns `true` when `pkg` appears in `haystack` delimited by path or token boundaries.
/// Prevents short names like `ui`, `web`, or `dev` from matching `my-ui`, `webui`, or `devtools`.
pub fn contains_pkg_with_boundaries(haystack: &str, pkg: &str) -> bool {
    if pkg.is_empty() {
        return false;
    }
    let mut offset = 0usize;
    while let Some(rel) = haystack[offset..].find(pkg) {
        let start = offset + rel;
        let end = start + pkg.len();
        let before_ok = match haystack[..start].chars().next_back() {
            None => true,
            Some(c) => {
                c.is_whitespace()
                    || matches!(
                        c,
                        '/' | '\\' | '=' | ':' | '\'' | '"' | '(' | '[' | ',' | ';'
                    )
            }
        };
        let after_ok = match haystack[end..].chars().next() {
            None => true,
            Some(c) => {
                c.is_whitespace()
                    || matches!(
                        c,
                        '/' | '\\' | '@' | ':' | '\'' | '"' | ',' | ';' | ')' | ']'
                    )
            }
        };
        if before_ok && after_ok {
            return true;
        }
        offset = start + pkg.chars().next().map_or(1, char::len_utf8);
    }
    false
}

fn is_python_interpreter(name: &str) -> bool {
    let base = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(name)
        .to_ascii_lowercase();
    let base = base.strip_suffix(".exe").unwrap_or(&base);
    base.starts_with("python") || base.starts_with("pypy")
}

/// Evaluates whether a running OS process matches `app` via wrapper script, `APPIMAGE` env, JS runner cmdline, PipApp script, or binary name.
#[allow(clippy::too_many_arguments)]
pub fn process_matches_app(
    app: &ManagedApp,
    pid: u32,
    self_pid: u32,
    proc_name: &str,
    exe_str: &str,
    cmd_args: &[String],
    environ: &[String],
) -> bool {
    // Never match our own process (manager or GUI subprocess) for any AppKind variant.
    if pid == self_pid {
        return false;
    }

    let wrapper_match = app
        .launcher
        .as_ref()
        .and_then(|l| l.wrapper_script.as_ref())
        .is_some_and(|ws| {
            let ws_str = ws.to_string_lossy();
            let ws_name = ws.file_name().and_then(|n| n.to_str()).unwrap_or("");
            (!ws_str.is_empty() && exe_str == ws_str.as_ref())
                || cmd_args.iter().any(|arg| {
                    arg == ws_str.as_ref()
                        || (!ws_name.is_empty() && cmd_arg_matches_binary(arg, ws_name))
                })
        });

    if wrapper_match {
        return true;
    }

    let cmd_joined = cmd_args.join(" ");
    match &app.kind {
        AppKind::AppImage { path, .. } => {
            let full = path.to_string_lossy();
            let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");

            let appimage_env_match = extract_env_value(environ, "APPIMAGE").is_some_and(|val| {
                let val_trimmed = val.trim();
                if val_trimmed.is_empty() {
                    return false;
                }
                let env_path = Path::new(val_trimmed);
                if env_path == path.as_path() || (!full.is_empty() && val_trimmed == full.as_ref())
                {
                    return true;
                }
                if let (Ok(ca), Ok(cb)) = (fs::canonicalize(env_path), fs::canonicalize(path)) {
                    if ca == cb {
                        return true;
                    }
                }
                !fname.is_empty()
                    && env_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|ef| ef.eq_ignore_ascii_case(fname))
            });

            let cmd_or_exe_match = (!full.is_empty()
                && (cmd_joined.contains(full.as_ref()) || exe_str.contains(full.as_ref())))
                || (!fname.is_empty() && (cmd_joined.contains(fname) || exe_str.contains(fname)));

            appimage_env_match || cmd_or_exe_match
        }
        AppKind::JsRunner {
            runner,
            package,
            binary_name,
            ..
        } => {
            let runner_name = runner.executable_name();
            let base_pkg = strip_explicit_version(package.trim());
            let cmd_norm = cmd_joined.replace('\\', "/");
            let has_pkg = contains_pkg_with_boundaries(&cmd_norm, base_pkg);

            let runtimes = [
                "npx",
                "npm",
                "bunx",
                "bun",
                "pnpx",
                "pnpm",
                "node",
                "nodejs",
                "deno",
                runner_name,
            ];
            let exe_base = Path::new(exe_str)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(proc_name);
            let has_runtime = cmd_args
                .iter()
                .flat_map(|arg| arg.split_whitespace())
                .any(|tok| runtimes.iter().any(|rt| cmd_arg_matches_binary(tok, rt)))
                || runtimes.iter().any(|rt| {
                    cmd_arg_matches_binary(exe_base, rt) || cmd_arg_matches_binary(proc_name, rt)
                });

            let has_npm_pkg_env = !base_pkg.is_empty()
                && extract_env_value(environ, "npm_package_name")
                    .is_some_and(|v| v.trim().eq_ignore_ascii_case(base_pkg));

            let has_bin = binary_name.as_ref().is_some_and(|b| {
                !b.is_empty()
                    && (cmd_args.iter().any(|arg| cmd_arg_matches_binary(arg, b))
                        || cmd_arg_matches_binary(proc_name, b))
            });

            (has_pkg && has_runtime) || has_npm_pkg_env || has_bin
        }
        AppKind::PipApp { executable, .. } => {
            let full = executable.to_string_lossy();
            let script_base = executable
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("");
            if script_base.is_empty() && full.is_empty() {
                return false;
            }
            let exe_base = Path::new(exe_str)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(proc_name);

            let direct_match = (!full.is_empty() && exe_str == full.as_ref())
                || (!script_base.is_empty()
                    && ((!exe_base.is_empty() && cmd_arg_matches_binary(exe_base, script_base))
                        || cmd_arg_matches_binary(proc_name, script_base)
                        || cmd_args.first().is_some_and(|first| {
                            (!full.is_empty() && first == full.as_ref())
                                || cmd_arg_matches_binary(first, script_base)
                        })));
            if direct_match {
                return true;
            }

            // Python console scripts execute via `python3 /path/to/script [args...]`
            let via_python = is_python_interpreter(exe_base)
                || is_python_interpreter(proc_name)
                || cmd_args
                    .first()
                    .is_some_and(|first| is_python_interpreter(first));
            if via_python && cmd_args.len() > 1 {
                return cmd_args[1..].iter().any(|arg| {
                    (!full.is_empty() && arg == full.as_ref())
                        || (!script_base.is_empty() && cmd_arg_matches_binary(arg, script_base))
                });
            }
            false
        }
        AppKind::CliCommand {
            command,
            extra_args,
            ..
        } => {
            let trimmed = command.trim();
            let cmd_base = Path::new(trimmed)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(trimmed);
            if cmd_base.is_empty() {
                return false;
            }
            let exe_base = Path::new(exe_str)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(proc_name);
            let matches_bin = (!exe_base.is_empty() && cmd_arg_matches_binary(exe_base, cmd_base))
                || cmd_arg_matches_binary(proc_name, cmd_base)
                || cmd_args
                    .first()
                    .is_some_and(|first| cmd_arg_matches_binary(first, cmd_base));
            if !matches_bin {
                return false;
            }

            let base_lower = cmd_base
                .strip_suffix(".exe")
                .or_else(|| cmd_base.strip_suffix(".EXE"))
                .unwrap_or(cmd_base)
                .to_ascii_lowercase();
            let is_generic = matches!(
                base_lower.as_str(),
                "sh" | "bash"
                    | "zsh"
                    | "fish"
                    | "dash"
                    | "python"
                    | "python3"
                    | "ruby"
                    | "perl"
                    | "java"
                    | "cmd"
                    | "powershell"
                    | "pwsh"
                    | "env"
            );
            if is_generic {
                if extra_args.is_empty() {
                    return false;
                }
                return extra_args.iter().all(|arg| cmd_joined.contains(arg));
            }

            true
        }
    }
}

#[cfg(target_os = "linux")]
fn read_proc_env_entries_for_keys(pid: u32, keys: &[&str]) -> Vec<String> {
    let Ok(bytes) = fs::read(format!("/proc/{pid}/environ")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in bytes.split(|&b| b == 0) {
        let Ok(s) = std::str::from_utf8(entry) else {
            continue;
        };
        if let Some((k, _)) = s.split_once('=') {
            if keys.contains(&k) {
                out.push(s.to_string());
            }
        }
    }
    out
}

fn find_heuristic_root_pids(app: &ManagedApp, procs: &HashMap<Pid, sysinfo::Process>) -> Vec<u32> {
    let self_pid = std::process::id();
    let mut candidates: Vec<(u32, Option<u32>, u64)> = Vec::new();

    for (pid, proc_info) in procs {
        if !is_live_process(proc_info) {
            continue;
        }
        let pid_u32 = pid.as_u32();
        let cmd_args: Vec<String> = proc_info
            .cmd()
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        let proc_name = proc_info.name().to_string_lossy();
        let exe_str = proc_info
            .exe()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();

        #[cfg(target_os = "linux")]
        let environ: Vec<String> = match &app.kind {
            AppKind::AppImage { .. } => {
                if exe_str.is_empty()
                    || exe_str.contains("/tmp/.mount_")
                    || exe_str.to_ascii_lowercase().contains("appimage")
                {
                    read_proc_env_entries_for_keys(pid_u32, &["APPIMAGE"])
                } else {
                    Vec::new()
                }
            }
            AppKind::JsRunner { .. } => {
                let exe_base = Path::new(&exe_str)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&proc_name);
                let runtimes = [
                    "node", "nodejs", "npm", "npx", "bun", "bunx", "pnpm", "pnpx", "deno",
                ];
                let looks_js = runtimes.iter().any(|rt| {
                    cmd_arg_matches_binary(exe_base, rt)
                        || cmd_arg_matches_binary(&proc_name, rt)
                        || cmd_args
                            .first()
                            .is_some_and(|a| cmd_arg_matches_binary(a, rt))
                });
                if looks_js {
                    read_proc_env_entries_for_keys(pid_u32, &["npm_package_name"])
                } else {
                    Vec::new()
                }
            }
            AppKind::PipApp { .. } | AppKind::CliCommand { .. } => Vec::new(),
        };
        #[cfg(not(target_os = "linux"))]
        let environ: Vec<String> = Vec::new();

        if process_matches_app(
            app, pid_u32, self_pid, &proc_name, &exe_str, &cmd_args, &environ,
        ) {
            candidates.push((
                pid_u32,
                proc_info.parent().map(|p| p.as_u32()),
                proc_info.start_time(),
            ));
        }
    }

    select_topmost_matched_pids(&candidates)
}

/// Parses `"socket:[12345]"` symlink targets from `/proc/<pid>/fd/*`.
pub fn parse_socket_inode(link_target: &str) -> Option<u64> {
    let rest = link_target.trim().strip_prefix("socket:[")?;
    let num = rest.strip_suffix(']')?;
    num.parse::<u64>().ok()
}

/// Parses `/proc/net/tcp` or `/proc/net/tcp6` and returns `socket_inode -> listening_port` for state `0A` (`TCP_LISTEN`).
pub fn parse_proc_net_tcp_listening(content: &str) -> HashMap<u64, u16> {
    let mut map = HashMap::new();
    for line in content.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 10 {
            continue;
        }
        // Column 3 is `st` (0A == TCP_LISTEN)
        if !cols[3].eq_ignore_ascii_case("0A") {
            continue;
        }
        let Some((_, hex_port)) = cols[1].rsplit_once(':') else {
            continue;
        };
        let Ok(port) = u16::from_str_radix(hex_port, 16) else {
            continue;
        };
        let Ok(inode) = cols[9].parse::<u64>() else {
            continue;
        };
        if inode > 0 && port > 0 {
            map.insert(inode, port);
        }
    }
    map
}

/// Detects listening TCP ports owned by any PID in `pids`.
#[cfg(target_os = "linux")]
pub fn detect_listening_ports_for_pids(pids: &[u32]) -> Vec<u16> {
    let mut inode_to_port = HashMap::new();
    for path in ["/proc/net/tcp", "/proc/net/tcp6"] {
        if let Ok(content) = fs::read_to_string(path) {
            inode_to_port.extend(parse_proc_net_tcp_listening(&content));
        }
    }
    if inode_to_port.is_empty() {
        return Vec::new();
    }

    let mut ports = HashSet::new();
    for &pid in pids {
        let fd_dir = format!("/proc/{pid}/fd");
        let Ok(entries) = fs::read_dir(fd_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if let Ok(target) = fs::read_link(entry.path()) {
                if let Some(inode) = parse_socket_inode(&target.to_string_lossy()) {
                    if let Some(&port) = inode_to_port.get(&inode) {
                        ports.insert(port);
                    }
                }
            }
        }
    }

    let mut sorted: Vec<u16> = ports.into_iter().collect();
    sorted.sort_unstable();
    sorted
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
pub fn detect_listening_ports_for_pids(pids: &[u32]) -> Vec<u16> {
    let pid_set: HashSet<u32> = pids.iter().copied().collect();
    let Ok(all_listeners) = listeners::get_all() else {
        return Vec::new();
    };
    let mut ports = HashSet::new();
    for l in all_listeners {
        if l.protocol == listeners::Protocol::TCP && pid_set.contains(&l.process.pid) {
            let port = l.socket.port();
            if port > 0 {
                ports.insert(port);
            }
        }
    }
    let mut sorted: Vec<u16> = ports.into_iter().collect();
    sorted.sort_unstable();
    sorted
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
pub fn detect_listening_ports_for_pids(_pids: &[u32]) -> Vec<u16> {
    Vec::new()
}

/// Selects the most likely HTTP/Web UI port from a list of listening TCP ports.
pub fn select_primary_http_port(ports: &[u16], custom_port: Option<u16>) -> Option<u16> {
    if ports.is_empty() {
        return None;
    }
    if let Some(cp) = custom_port {
        if ports.contains(&cp) {
            return Some(cp);
        }
    }
    for &preferred in PREFERRED_WEB_PORTS {
        if ports.contains(&preferred) {
            return Some(preferred);
        }
    }
    if let Some(&unprivileged) = ports.iter().find(|&&p| p >= 1024) {
        return Some(unprivileged);
    }
    ports.first().copied()
}

fn parse_nonzero_port(raw: &str) -> Option<u16> {
    raw.trim().parse::<u16>().ok().filter(|&p| p > 0)
}

fn parse_host_or_port(raw: &str) -> Option<u16> {
    let trimmed = raw.trim().trim_matches(|c| c == '\'' || c == '"');
    if let Some((_, p)) = trimmed.rsplit_once(':') {
        parse_nonzero_port(p)
    } else {
        parse_nonzero_port(trimmed)
    }
}

/// Extracts an explicit port override from CLI arguments (e.g. `--port 13305`, `-p=8080`, `--listen 0.0.0.0:13305`).
/// Scans left-to-right so later flags override earlier ones.
pub fn extract_port_override_from_args(args: &[String]) -> Option<u16> {
    let mut found = None;
    let mut i = 0;
    while i < args.len() {
        let raw = args[i].trim();
        let lower = raw.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "--port"
                | "-p"
                | "--http-port"
                | "--server-port"
                | "--listen-port"
                | "--api-port"
                | "--web-port"
        ) {
            if let Some(next) = args.get(i + 1) {
                if let Some(p) = parse_nonzero_port(next) {
                    found = Some(p);
                    i += 2;
                    continue;
                }
            }
        } else if matches!(
            lower.as_str(),
            "--listen" | "--bind" | "--addr" | "--address" | "-l" | "-b"
        ) {
            if let Some(next) = args.get(i + 1) {
                if let Some(p) = parse_host_or_port(next) {
                    found = Some(p);
                    i += 2;
                    continue;
                }
            }
        } else if let Some((flag, val)) = raw.split_once('=') {
            let flag_lower = flag.trim().to_ascii_lowercase();
            if matches!(
                flag_lower.as_str(),
                "--port"
                    | "-p"
                    | "--http-port"
                    | "--server-port"
                    | "--listen-port"
                    | "--api-port"
                    | "--web-port"
                    | "port"
            ) {
                if let Some(p) = parse_nonzero_port(val) {
                    found = Some(p);
                }
            } else if matches!(
                flag_lower.as_str(),
                "--listen" | "--bind" | "--addr" | "--address"
            ) {
                if let Some(p) = parse_host_or_port(val) {
                    found = Some(p);
                }
            }
        } else if raw.starts_with("-p")
            && raw.len() > 2
            && raw[2..].bytes().all(|b| b.is_ascii_digit())
        {
            if let Some(p) = parse_nonzero_port(&raw[2..]) {
                found = Some(p);
            }
        }
        i += 1;
    }
    found
}

fn split_url_authority(url: &str) -> (&str, &str, &str) {
    let trimmed = url.trim();
    let (scheme, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        ("https://", r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        ("http://", r)
    } else {
        ("", trimmed)
    };
    let split_idx = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    (scheme, &rest[..split_idx], &rest[split_idx..])
}

fn is_local_url(url: &str) -> bool {
    let (_, authority, _) = split_url_authority(url);
    let host_part = authority
        .rsplit_once('@')
        .map(|(_, h)| h)
        .unwrap_or(authority);
    let host = if let Some(rest) = host_part.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        host_part.split(':').next().unwrap_or("")
    };
    matches!(
        host.to_ascii_lowercase().as_str(),
        "localhost" | "127.0.0.1" | "0.0.0.0" | "::1"
    )
}

/// Extracts an explicit TCP port from a URL string if present.
pub fn extract_port_from_url(url: &str) -> Option<u16> {
    let (_, authority, _) = split_url_authority(url);
    if authority.is_empty() {
        return None;
    }
    let host_part = authority
        .rsplit_once('@')
        .map(|(_, h)| h)
        .unwrap_or(authority);
    if host_part.starts_with('[') {
        let (_, port_part) = host_part.split_once("]:")?;
        parse_nonzero_port(port_part)
    } else {
        let (_, port_part) = host_part.rsplit_once(':')?;
        parse_nonzero_port(port_part)
    }
}

/// Replaces or inserts `new_port` into `url`, preserving scheme, hostname, subpath, query, and fragment.
pub fn replace_url_port(url: &str, new_port: u16) -> String {
    let (scheme, authority, suffix) = split_url_authority(url);
    let scheme = if scheme.is_empty() { "http://" } else { scheme };
    let (userinfo, host_part) = match authority.rsplit_once('@') {
        Some((u, h)) => (Some(u), h),
        None => (None, authority),
    };
    let new_host_port = if let Some(stripped) = host_part.strip_prefix('[') {
        let bracket_host = stripped.split(']').next().unwrap_or("");
        format!("[{bracket_host}]:{new_port}")
    } else {
        let host = host_part.split(':').next().unwrap_or(host_part);
        format!("{host}:{new_port}")
    };
    match userinfo {
        Some(u) => format!("{scheme}{u}@{new_host_port}{suffix}"),
        None => format!("{scheme}{new_host_port}{suffix}"),
    }
}

fn normalize_url_input(raw: &str) -> String {
    let t = raw.trim();
    if t.starts_with("http://") || t.starts_with("https://") {
        t.to_string()
    } else if t.starts_with("localhost") || t.starts_with("127.0.0.1") || t.starts_with("[::1]") {
        format!("http://{t}")
    } else if t.starts_with('/') {
        t.to_string()
    } else {
        format!("/{t}")
    }
}

/// Resolves the active browser URL from live listening ports, preferred port, custom target URL/subpath, and CLI arg overrides.
pub fn resolve_primary_url(
    listening_ports: &[u16],
    custom_port: Option<u16>,
    custom_url: Option<&str>,
    extra_args: &[String],
) -> Option<String> {
    let arg_port = extract_port_override_from_args(extra_args);
    let normalized_url = custom_url
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(normalize_url_input);
    let url_port = normalized_url
        .as_deref()
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
        .and_then(extract_port_from_url);

    let preferred_port = arg_port.or(custom_port).or(url_port);
    let detected_port = select_primary_http_port(listening_ports, preferred_port);

    if let Some(u) = normalized_url {
        if u.starts_with("http://") || u.starts_with("https://") {
            if !is_local_url(&u) {
                return Some(u);
            }
            if listening_ports.is_empty() {
                return None;
            }
            let effective_port = arg_port.or(detected_port).or(custom_port).or(url_port);
            return Some(match effective_port {
                Some(p) if url_port != Some(p) => replace_url_port(&u, p),
                _ => u,
            });
        }
        // Subpath such as `/lemonade`
        if listening_ports.is_empty() {
            return None;
        }
        let effective_port = arg_port.or(detected_port).or(custom_port)?;
        return Some(format!("http://localhost:{effective_port}{u}"));
    }

    if listening_ports.is_empty() {
        return None;
    }
    detected_port.map(|port| format!("http://localhost:{port}"))
}

/// Resolves the primary browser URL, preferring a stdout/stderr-captured runtime URL when its port
/// is actively listening and it carries a higher priority score (e.g., auth token or subpath).
pub fn resolve_primary_url_with_runtime(
    listening_ports: &[u16],
    custom_port: Option<u16>,
    custom_url: Option<&str>,
    extra_args: &[String],
    runtime_url: Option<(u8, &str)>,
) -> Option<String> {
    let base = resolve_primary_url(listening_ports, custom_port, custom_url, extra_args);
    let Some((rt_score, rt_url)) = runtime_url else {
        return base;
    };
    if listening_ports.is_empty() {
        // Never return a local runtime URL if no listening port is open.
        return base;
    }
    let rt_port = extract_port_from_url(rt_url);
    if !rt_port.is_some_and(|p| listening_ports.contains(&p)) {
        return base;
    }
    let has_custom_url = custom_url.is_some_and(|u| !u.trim().is_empty());
    if rt_score >= 3 || (!has_custom_url && rt_score >= 2) {
        return Some(rt_url.to_string());
    }
    base.or_else(|| Some(rt_url.to_string()))
}

/// Computes a non-live URL preview string and detected CLI argument port override for editor forms.
pub fn preview_target_url(
    custom_port: Option<u16>,
    custom_url: Option<&str>,
    extra_args: &[String],
) -> Option<(String, Option<u16>)> {
    let arg_port = extract_port_override_from_args(extra_args);
    let normalized = custom_url
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(normalize_url_input);

    match normalized {
        Some(u) if u.starts_with("http://") || u.starts_with("https://") => {
            if !is_local_url(&u) {
                return Some((u, arg_port));
            }
            let url_port = extract_port_from_url(&u);
            let effective_port = arg_port.or(custom_port).or(url_port);
            let final_url = match effective_port {
                Some(p) if url_port != Some(p) => replace_url_port(&u, p),
                _ => u,
            };
            Some((final_url, arg_port))
        }
        Some(subpath) => {
            let effective_port = arg_port.or(custom_port);
            let preview = match effective_port {
                Some(p) => format!("http://localhost:{p}{subpath}"),
                None => format!("http://localhost:<port>{subpath}"),
            };
            Some((preview, arg_port))
        }
        None => arg_port
            .or(custom_port)
            .map(|p| (format!("http://localhost:{p}"), arg_port)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_net_tcp_listening_ipv4_and_ipv6() {
        let sample_tcp = "\
  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 0100007F:1435 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 987654 1 00000000 100 0 0 10 0
   1: 0100007F:0BB8 0100007F:C350 01 00000000:00000000 00:00000000 00000000  1000        0 111111 1 00000000 100 0 0 10 0
";
        let sample_tcp6 = "\
  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 00000000000000000000000000000000:1F90 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 555555 1 00000000 100 0 0 10 0
";
        let mut parsed = parse_proc_net_tcp_listening(sample_tcp);
        parsed.extend(parse_proc_net_tcp_listening(sample_tcp6));

        // 0x1435 = 5173 (LISTEN 0A), 0x1F90 = 8080 (LISTEN 0A), 0x0BB8 = 3000 ignored (ESTABLISHED 01)
        assert_eq!(parsed.get(&987654).copied(), Some(5173));
        assert_eq!(parsed.get(&555555).copied(), Some(8080));
        assert!(!parsed.contains_key(&111111));
    }

    #[test]
    fn parses_socket_inode_links() {
        assert_eq!(parse_socket_inode("socket:[987654]"), Some(987654));
        assert_eq!(parse_socket_inode("pipe:[12345]"), None);
        assert_eq!(parse_socket_inode("/dev/null"), None);
    }

    #[test]
    fn selects_primary_http_port_with_heuristics() {
        assert_eq!(select_primary_http_port(&[], None), None);
        assert_eq!(
            select_primary_http_port(&[443, 9229, 5173, 8080], None),
            Some(5173)
        );
        assert_eq!(
            select_primary_http_port(&[5173, 8080, 9999], Some(9999)),
            Some(9999)
        );
        assert_eq!(select_primary_http_port(&[22, 4321], None), Some(4321));
    }

    #[test]
    fn collects_descendant_pids_via_bfs() {
        let mut tree = HashMap::new();
        tree.insert(100, vec![101, 102]);
        tree.insert(101, vec![201]);
        tree.insert(201, vec![301]);
        let pids = collect_descendant_pids(100, &tree);
        assert_eq!(pids, vec![100, 101, 102, 201, 301]);
    }

    #[test]
    fn binary_name_matching_avoids_substring_false_positives() {
        assert!(cmd_arg_matches_binary(
            "/home/u/.npm/_npx/1/node_modules/.bin/dsh",
            "dsh"
        ));
        assert!(cmd_arg_matches_binary("dsh", "dsh"));
        assert!(cmd_arg_matches_binary(r"C:\Users\u\dsh.CMD", "dsh"));
        assert!(!cmd_arg_matches_binary("/usr/sbin/sshd", "dsh"));
        assert!(!cmd_arg_matches_binary("--model=dsh-pro", "dsh"));
    }

    #[test]
    fn matches_preexisting_appimage_via_appimage_env_and_picks_topmost_ancestor() {
        let app = ManagedApp {
            id: "appimage:obsidian-1-7-7-appimage".to_string(),
            name: "Obsidian".to_string(),
            description: String::new(),
            kind: AppKind::AppImage {
                path: PathBuf::from("/home/u/Downloads/Obsidian-1.7.7.AppImage"),
                extra_args: Vec::new(),
                working_dir: None,
            },
            launcher: None,
            icon_path: None,
            update: crate::models::UpdateConfig::default(),
            discovered_source: crate::models::DiscoverySource::AppImageFolder,
            favorite: false,
            custom_port: None,
            custom_url: None,
            notes: String::new(),
            clean_library_env: None,
            custom_env_vars: Vec::new(),
            linux_png_icon_fallback: false,
        };

        assert!(process_matches_app(
            &app,
            2001,
            9999,
            "obsidian",
            "/tmp/.mount_Obsidi123/usr/bin/obsidian",
            &[
                "/tmp/.mount_Obsidi123/usr/bin/obsidian".to_string(),
                "--no-sandbox".to_string(),
            ],
            &["APPIMAGE=/home/u/Downloads/Obsidian-1.7.7.AppImage".to_string()],
        ));

        assert!(!process_matches_app(
            &app,
            2002,
            9999,
            "bash",
            "/usr/bin/bash",
            &["bash".to_string()],
            &[],
        ));

        let picked = select_topmost_matched_pid(&[
            (2005, Some(2001), 1700000000),
            (2001, Some(1000), 1700000000),
        ]);
        assert_eq!(picked, Some(2001));
    }

    #[test]
    fn matches_preexisting_npx_and_npm_exec_processes() {
        let app = ManagedApp {
            id: "js:npx:@deepseek-ai/dsh".to_string(),
            name: "DeepSeek Harness".to_string(),
            description: String::new(),
            kind: AppKind::JsRunner {
                runner: JsRunnerKind::Npx,
                package: "@deepseek-ai/dsh".to_string(),
                version_spec: crate::models::VersionSpec::Default,
                extra_args: vec!["web".to_string()],
                binary_name: Some("dsh".to_string()),
                working_dir: None,
            },
            launcher: None,
            icon_path: None,
            update: crate::models::UpdateConfig::default(),
            discovered_source: crate::models::DiscoverySource::SystemLauncher,
            favorite: false,
            custom_port: None,
            custom_url: None,
            notes: String::new(),
            clean_library_env: None,
            custom_env_vars: Vec::new(),
            linux_png_icon_fallback: false,
        };

        // Self PID must never match JS apps
        assert!(!process_matches_app(
            &app,
            9999,
            9999,
            "node",
            "/usr/bin/node",
            &[
                "npm".to_string(),
                "exec".to_string(),
                "@deepseek-ai/dsh".to_string()
            ],
            &[],
        ));

        // Direct npm exec spawned outside SAM
        assert!(process_matches_app(
            &app,
            3001,
            9999,
            "npm",
            "/usr/bin/npm",
            &[
                "npm".to_string(),
                "exec".to_string(),
                "@deepseek-ai/dsh".to_string(),
                "web".to_string(),
            ],
            &[],
        ));

        // Node running inside cached _npx directory
        assert!(process_matches_app(
            &app,
            3002,
            9999,
            "node",
            "/usr/bin/node",
            &[
                "node".to_string(),
                "/home/u/.npm/_npx/abc/node_modules/@deepseek-ai/dsh/cli.js".to_string(),
                "web".to_string(),
            ],
            &[],
        ));

        // Process exposing npm_package_name environment variable
        assert!(process_matches_app(
            &app,
            3003,
            9999,
            "node",
            "/usr/bin/node",
            &["node".to_string(), "server.js".to_string()],
            &["npm_package_name=@deepseek-ai/dsh".to_string()],
        ));

        // Process whose Linux process.title rewrites cmd[0] into a single spaced string
        assert!(process_matches_app(
            &app,
            3004,
            9999,
            "npm exec @deeps",
            "",
            &["npm exec @deepseek-ai/dsh web".to_string()],
            &[],
        ));
    }

    #[test]
    fn matches_cli_daemon_and_guards_generic_interpreters() {
        let lemond = ManagedApp {
            id: "cli:lemond".to_string(),
            name: "Lemonade Daemon".to_string(),
            description: String::new(),
            kind: AppKind::CliCommand {
                command: "lemond".to_string(),
                extra_args: vec!["serve".to_string()],
                working_dir: None,
                run_in_terminal: false,
            },
            launcher: None,
            icon_path: None,
            update: crate::models::UpdateConfig::default(),
            discovered_source: crate::models::DiscoverySource::Manual,
            favorite: false,
            custom_port: Some(8000),
            custom_url: None,
            notes: String::new(),
            clean_library_env: None,
            custom_env_vars: Vec::new(),
            linux_png_icon_fallback: false,
        };

        assert!(process_matches_app(
            &lemond,
            4001,
            9999,
            "lemond",
            "/usr/local/bin/lemond",
            &["/usr/local/bin/lemond".to_string(), "serve".to_string()],
            &[],
        ));
        assert!(!process_matches_app(
            &lemond,
            9999,
            9999,
            "lemond",
            "/usr/local/bin/lemond",
            &["lemond".to_string()],
            &[],
        ));

        let python_tool = ManagedApp {
            id: "cli:python-lemonade".to_string(),
            name: "Python Backend".to_string(),
            description: String::new(),
            kind: AppKind::CliCommand {
                command: "python3".to_string(),
                extra_args: vec!["-m".to_string(), "lemonade".to_string()],
                working_dir: None,
                run_in_terminal: false,
            },
            launcher: None,
            icon_path: None,
            update: crate::models::UpdateConfig::default(),
            discovered_source: crate::models::DiscoverySource::Manual,
            favorite: false,
            custom_port: None,
            custom_url: None,
            notes: String::new(),
            clean_library_env: None,
            custom_env_vars: Vec::new(),
            linux_png_icon_fallback: false,
        };

        assert!(process_matches_app(
            &python_tool,
            4002,
            9999,
            "python3",
            "/usr/bin/python3",
            &[
                "python3".to_string(),
                "-m".to_string(),
                "lemonade".to_string()
            ],
            &[],
        ));
        // Unrelated python3 process must NOT match generic interpreter entry
        assert!(!process_matches_app(
            &python_tool,
            4003,
            9999,
            "python3",
            "/usr/bin/python3",
            &["python3".to_string(), "other_script.py".to_string()],
            &[],
        ));
    }

    #[test]
    fn snapshot_diff_suppresses_idle_repaints() {
        let empty: HashMap<String, RunningAppState> = HashMap::new();
        assert!(!snapshots_meaningfully_differ(&empty, &empty, true));
        assert!(!snapshots_meaningfully_differ(&empty, &empty, false));

        let mut prev = HashMap::new();
        prev.insert(
            "cli:lemond".to_string(),
            RunningAppState {
                app_id: "cli:lemond".to_string(),
                root_pid: 100,
                pids: vec![100],
                listening_ports: vec![8000],
                primary_url: Some("http://localhost:8000".to_string()),
                memory_bytes: 50 * 1024 * 1024,
                cpu_percent: 0.2,
                started_by_manager: true,
            },
        );
        let mut next_minor = prev.clone();
        next_minor.get_mut("cli:lemond").unwrap().memory_bytes += 200 * 1024;
        assert!(!snapshots_meaningfully_differ(&prev, &next_minor, true));
        assert!(!snapshots_meaningfully_differ(&prev, &next_minor, false));

        let mut next_port = prev.clone();
        next_port
            .get_mut("cli:lemond")
            .unwrap()
            .listening_ports
            .push(8080);
        assert!(snapshots_meaningfully_differ(&prev, &next_port, false));
    }

    #[test]
    fn extracts_port_override_from_cli_args() {
        assert_eq!(
            extract_port_override_from_args(&["serve".into(), "--port".into(), "13305".into()]),
            Some(13305)
        );
        assert_eq!(
            extract_port_override_from_args(&["--http-port=9090".into()]),
            Some(9090)
        );
        assert_eq!(
            extract_port_override_from_args(&["--listen".into(), "0.0.0.0:8888".into()]),
            Some(8888)
        );
        assert_eq!(
            extract_port_override_from_args(&["-p3001".into()]),
            Some(3001)
        );
        // Last override wins
        assert_eq!(
            extract_port_override_from_args(&[
                "--port".into(),
                "8000".into(),
                "--port".into(),
                "13305".into(),
            ]),
            Some(13305)
        );
        assert_eq!(
            extract_port_override_from_args(&["serve".into(), "--host".into(), "127.0.0.1".into()]),
            None
        );
    }

    #[test]
    fn resolves_custom_url_with_subpath_and_port_override() {
        // Full URL with subpath & matching port
        assert_eq!(
            resolve_primary_url(
                &[13305],
                None,
                Some("http://localhost:13305/lemonade"),
                &["serve".into()],
            ),
            Some("http://localhost:13305/lemonade".to_string())
        );

        // CLI argument `--port 14000` overrides both custom_port and port inside custom_url while keeping `/lemonade`
        assert_eq!(
            resolve_primary_url(
                &[14000],
                Some(8000),
                Some("http://localhost:13305/lemonade"),
                &["serve".into(), "--port".into(), "14000".into()],
            ),
            Some("http://localhost:14000/lemonade".to_string())
        );

        // Relative subpath uses detected listening port or args override
        assert_eq!(
            resolve_primary_url(&[13305], None, Some("/lemonade"), &["--port=13305".into()],),
            Some("http://localhost:13305/lemonade".to_string())
        );

        // Waiting while local app hasn't bound any port yet returns None (unless external URL)
        assert_eq!(
            resolve_primary_url(
                &[],
                Some(13305),
                Some("http://localhost:13305/lemonade"),
                &[]
            ),
            None
        );

        // Editor preview formats subpath-only inputs with preferred port or arg override
        assert_eq!(
            preview_target_url(Some(13305), Some("/lemonade"), &[]),
            Some(("http://localhost:13305/lemonade".to_string(), None))
        );
    }

    #[test]
    fn parses_smaps_rollup_pss_bytes_correctly() {
        let sample = "\
7f9a00000000-7f9a00100000 ---p 00000000 00:00 0                          [rollup]
Rss:               45120 kB
Pss:               12345 kB
Pss_Anon:          10000 kB
Shared_Clean:       5000 kB
";
        assert_eq!(parse_smaps_rollup_pss_bytes(sample), Some(12345 * 1024));
        assert_eq!(parse_smaps_rollup_pss_bytes("Rss: 100 kB\n"), None);
        assert_eq!(parse_smaps_rollup_pss_bytes(""), None);
    }

    #[test]
    fn parses_custom_env_entries_sets_unsets_and_comments() {
        let entries = vec![
            "".to_string(),
            "   # a comment".to_string(),
            "FOO=bar=baz".to_string(),
            "  PORT = 8080".to_string(),
            "-LD_PRELOAD".to_string(),
            "unset GTK_PATH".to_string(),
            "1INVALID=nope".to_string(),
            "unset bad-name".to_string(),
            "-also-bad".to_string(),
            "EMPTY_VAL=".to_string(),
        ];
        let (sets, unsets) = parse_custom_env_entries(&entries);
        assert_eq!(
            sets,
            vec![
                ("FOO".to_string(), "bar=baz".to_string()),
                ("PORT".to_string(), " 8080".to_string()),
                ("EMPTY_VAL".to_string(), "".to_string()),
            ]
        );
        assert_eq!(
            unsets,
            vec!["LD_PRELOAD".to_string(), "GTK_PATH".to_string()]
        );
    }

    #[test]
    fn strips_ansi_codes_and_extracts_prioritized_local_urls() {
        let colored = "\x1b[32m➜\x1b[0m  Local:   \x1b[36mhttp://127.0.0.1:5173/\x1b[0m \x1b]8;;http://example.com\x07link\x1b\\";
        assert_eq!(
            strip_ansi_codes(colored),
            "➜  Local:   http://127.0.0.1:5173/ link"
        );
        assert_eq!(
            extract_local_url_from_line(colored),
            Some((1, "http://localhost:5173/".to_string()))
        );

        let token_line =
            "Open http://0.0.0.0:8888/ or http://127.0.0.1:8888/lab?token=secret123 in browser";
        assert_eq!(
            extract_local_url_from_line(token_line),
            Some((3, "http://localhost:8888/lab?token=secret123".to_string()))
        );

        let subpath_line = "Listening on http://0.0.0.0:13305/lemonade";
        assert_eq!(
            extract_local_url_from_line(subpath_line),
            Some((2, "http://localhost:13305/lemonade".to_string()))
        );

        let ipv6_line = "Server running at http://[::1]:8000/app?auth=xyz";
        assert_eq!(
            extract_local_url_from_line(ipv6_line),
            Some((3, "http://[::1]:8000/app?auth=xyz".to_string()))
        );

        // Non-local URLs are ignored
        assert_eq!(
            extract_local_url_from_line("Docs at https://example.com:8080/docs"),
            None
        );

        // Runtime URL integration: prefer tokenized runtime URL only when port is listening
        assert_eq!(
            resolve_primary_url_with_runtime(
                &[8888],
                None,
                None,
                &[],
                Some((3, "http://localhost:8888/lab?token=abc")),
            ),
            Some("http://localhost:8888/lab?token=abc".to_string())
        );
        assert_eq!(
            resolve_primary_url_with_runtime(
                &[],
                None,
                None,
                &[],
                Some((3, "http://localhost:8888/lab?token=abc")),
            ),
            None
        );
    }

    #[test]
    fn extracts_token_from_cmdline_args() {
        assert_eq!(
            extract_token_from_args(&["server".into(), "--token=abc123".into()]),
            Some("abc123".to_string())
        );
        assert_eq!(
            extract_token_from_args(&["server".into(), "--token".into(), "xyz".into()]),
            Some("xyz".to_string())
        );
        assert_eq!(
            extract_token_from_args(&["server".into(), "--token".into(), "--port".into()]),
            None
        );
    }

    #[test]
    fn matches_pip_app_direct_and_python_shebang_and_guards_self_pid() {
        let app = ManagedApp {
            id: "pip:pipx:open-webui".to_string(),
            name: "Open WebUI".to_string(),
            description: String::new(),
            kind: AppKind::PipApp {
                package: "open-webui".to_string(),
                executable: PathBuf::from("/home/u/.local/bin/open-webui"),
                installer: crate::models::PipInstallerKind::Pipx,
                extra_args: vec!["serve".to_string()],
                working_dir: None,
                run_in_terminal: false,
            },
            launcher: None,
            icon_path: None,
            update: crate::models::UpdateConfig::default(),
            discovered_source: crate::models::DiscoverySource::PipPackage,
            favorite: false,
            custom_port: Some(8080),
            custom_url: None,
            notes: String::new(),
            clean_library_env: None,
            custom_env_vars: Vec::new(),
            linux_png_icon_fallback: false,
        };

        // Direct executable match
        assert!(process_matches_app(
            &app,
            5001,
            9999,
            "open-webui",
            "/home/u/.local/bin/open-webui",
            &[
                "/home/u/.local/bin/open-webui".to_string(),
                "serve".to_string()
            ],
            &[],
        ));

        // Python shebang invocation
        assert!(process_matches_app(
            &app,
            5002,
            9999,
            "python3",
            "/usr/bin/python3.12",
            &[
                "/home/u/.local/pipx/venvs/open-webui/bin/python".to_string(),
                "/home/u/.local/bin/open-webui".to_string(),
                "serve".to_string(),
            ],
            &[],
        ));

        // Unrelated python script does not match
        assert!(!process_matches_app(
            &app,
            5003,
            9999,
            "python3",
            "/usr/bin/python3.12",
            &[
                "python3".to_string(),
                "/tmp/my-open-webui-helper.py".to_string()
            ],
            &[],
        ));

        // Self PID guard
        assert!(!process_matches_app(
            &app,
            9999,
            9999,
            "open-webui",
            "/home/u/.local/bin/open-webui",
            &["/home/u/.local/bin/open-webui".to_string()],
            &[],
        ));
    }

    #[test]
    fn js_runner_matching_requires_token_or_path_boundaries() {
        assert!(contains_pkg_with_boundaries("npx ui", "ui"));
        assert!(contains_pkg_with_boundaries(
            "/home/u/.npm/_npx/1/node_modules/ui/bin.js",
            "ui"
        ));
        assert!(contains_pkg_with_boundaries("npm exec ui@latest", "ui"));
        assert!(!contains_pkg_with_boundaries(
            "node /tmp/my-ui/server.js",
            "ui"
        ));
        assert!(!contains_pkg_with_boundaries(
            "node /tmp/webui/server.js",
            "ui"
        ));
        assert!(!contains_pkg_with_boundaries(
            "node /tmp/ui-kit/server.js",
            "ui"
        ));
        assert!(!contains_pkg_with_boundaries(
            "node /tmp/devtools/index.js",
            "dev"
        ));

        let short_app = ManagedApp {
            id: "js:npx:web".to_string(),
            name: "Web".to_string(),
            description: String::new(),
            kind: AppKind::JsRunner {
                runner: JsRunnerKind::Npx,
                package: "web".to_string(),
                version_spec: crate::models::VersionSpec::Default,
                extra_args: Vec::new(),
                binary_name: None,
                working_dir: None,
            },
            launcher: None,
            icon_path: None,
            update: crate::models::UpdateConfig::default(),
            discovered_source: crate::models::DiscoverySource::Manual,
            favorite: false,
            custom_port: None,
            custom_url: None,
            notes: String::new(),
            clean_library_env: None,
            custom_env_vars: Vec::new(),
            linux_png_icon_fallback: false,
        };

        // Unrelated `my-webapp` must NOT match `web`
        assert!(!process_matches_app(
            &short_app,
            6001,
            9999,
            "node",
            "/usr/bin/node",
            &["node".to_string(), "/home/u/my-webapp/index.js".to_string()],
            &[],
        ));
        // Real `npx web` matches
        assert!(process_matches_app(
            &short_app,
            6002,
            9999,
            "npx",
            "/usr/bin/npx",
            &["npx".to_string(), "web".to_string()],
            &[],
        ));
    }

    #[test]
    fn selects_all_unmatched_roots_for_reparented_appimage_payload() {
        let roots = select_topmost_matched_pids(&[
            (100, Some(1), 100),   // squashfuse supervisor
            (200, Some(1), 105),   // payload reparented to PID 1
            (201, Some(200), 106), // child of payload
        ]);
        assert_eq!(roots, vec![100, 200]);
    }
}
