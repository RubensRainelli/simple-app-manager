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
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, Signal, System, UpdateKind};

use crate::launcher::make_executable;
use crate::models::{
    strip_explicit_version, AppKind, JsRunnerKind, ManagedApp, RunnerStatus, RunningAppState,
};
use crate::storage::{atomic_write, read_pid_files_from_dir};

/// Preferred local HTTP/Web UI ports ordered by common web tool conventions.
const PREFERRED_WEB_PORTS: &[u16] = &[
    3000, 5173, 8080, 8000, 4173, 4200, 8888, 7860, 11434, 8081, 3001, 5000, 9000, 4000, 80,
];

fn process_refresh_kind() -> ProcessRefreshKind {
    ProcessRefreshKind::nothing()
        .with_memory()
        .with_cpu()
        .with_exe(UpdateKind::OnlyIfNotSet)
        .with_cmd(UpdateKind::OnlyIfNotSet)
}

/// Tracks launched processes, scans system process trees, detects local TCP ports, and handles Stop/Kill.
pub struct ProcessManager {
    system: System,
    tracked_pids: HashMap<String, u32>,
    pid_dir: PathBuf,
}

impl ProcessManager {
    pub fn new(pid_dir: PathBuf) -> Self {
        Self {
            system: System::new(),
            tracked_pids: HashMap::new(),
            pid_dir,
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

        cmd.env("PATH", enriched_path)
            .env_remove("APPIMAGE")
            .env_remove("APPDIR")
            .env_remove("OWD")
            .env_remove("ARGV0")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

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
        #[cfg(not(target_os = "windows"))]
        let _ = is_terminal_app;

        let child = cmd
            .spawn()
            .map_err(|e| format!("Failed starting '{}': {e}", app.name))?;
        let pid = child.id();

        self.tracked_pids.insert(app.id.clone(), pid);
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
        if apps.is_empty() {
            self.tracked_pids.clear();
            self.clear_cached_system();
            return HashMap::new();
        }
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            process_refresh_kind(),
        );
        let procs = self.system.processes();

        // Build parent -> children map for BFS descendant tree discovery
        let mut parent_to_children: HashMap<u32, Vec<u32>> = HashMap::new();
        for (pid, proc_info) in procs {
            if let Some(parent) = proc_info.parent() {
                parent_to_children
                    .entry(parent.as_u32())
                    .or_default()
                    .push(pid.as_u32());
            }
        }

        let pid_files = read_pid_files_from_dir(&self.pid_dir);

        // Prune dead tracked PIDs
        self.tracked_pids
            .retain(|_, pid| procs.contains_key(&Pid::from_u32(*pid)));

        let mut running_states = HashMap::new();

        for app in apps {
            let slug = app.slug();
            let mut started_by_manager = false;
            let mut root_pid: Option<u32> = None;

            if let Some(&pid) = self.tracked_pids.get(&app.id) {
                if procs.contains_key(&Pid::from_u32(pid)) {
                    root_pid = Some(pid);
                    started_by_manager = true;
                }
            }

            if root_pid.is_none() {
                if let Some(&file_pid) = pid_files.get(&slug) {
                    if procs.contains_key(&Pid::from_u32(file_pid)) {
                        root_pid = Some(file_pid);
                        started_by_manager = true;
                        self.tracked_pids.insert(app.id.clone(), file_pid);
                    } else {
                        let _ = fs::remove_file(self.pid_dir.join(format!("{slug}.pid")));
                    }
                }
            }

            if root_pid.is_none() {
                root_pid = find_heuristic_root_pid(app, procs);
            }

            let Some(root) = root_pid else {
                continue;
            };

            let tree_pids = collect_descendant_pids(root, &parent_to_children);
            let mut total_memory = 0u64;
            let mut total_cpu = 0.0f32;
            for &p in &tree_pids {
                if let Some(info) = procs.get(&Pid::from_u32(p)) {
                    total_memory = total_memory.saturating_add(info.memory());
                    total_cpu += info.cpu_usage();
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
            let primary_url = resolve_primary_url(
                &listening_ports,
                app.custom_port,
                app.custom_url.as_deref(),
                app.kind.extra_args(),
            );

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

    fn terminate_tree(
        &mut self,
        app: &ManagedApp,
        state: &RunningAppState,
        force: bool,
    ) -> Result<(), String> {
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            process_refresh_kind(),
        );
        let procs = self.system.processes();
        let mut killed_any = false;

        // Kill children first, root process last
        for &pid_num in state.pids.iter().rev() {
            if let Some(proc_info) = procs.get(&Pid::from_u32(pid_num)) {
                let ok = if force {
                    proc_info
                        .kill_with(Signal::Kill)
                        .unwrap_or_else(|| proc_info.kill())
                } else {
                    proc_info
                        .kill_with(Signal::Term)
                        .unwrap_or_else(|| proc_info.kill())
                };
                if ok {
                    killed_any = true;
                }
            }
        }

        self.tracked_pids.remove(&app.id);
        let _ = fs::remove_file(self.pid_dir.join(format!("{}.pid", app.slug())));

        if killed_any || !procs.contains_key(&Pid::from_u32(state.root_pid)) {
            Ok(())
        } else {
            Err(format!(
                "Unable to terminate process tree for '{}'",
                app.name
            ))
        }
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

/// Opens a URL in the user's default web browser.
pub fn open_url_in_browser(url: &str) -> Result<(), String> {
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

/// Picks the topmost ancestor PID among `(pid, parent_pid, start_time)` candidates, breaking ties by `(start_time, pid)`.
pub fn select_topmost_matched_pid(matched: &[(u32, Option<u32>, u64)]) -> Option<u32> {
    if matched.is_empty() {
        return None;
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
    roots.first().map(|(pid, _)| *pid)
}

/// Evaluates whether a running OS process matches `app` via wrapper script, `APPIMAGE` env, JS runner cmdline, or binary name.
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
    if matches!(
        app.kind,
        AppKind::JsRunner { .. } | AppKind::CliCommand { .. }
    ) && pid == self_pid
    {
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
            let has_pkg = !base_pkg.is_empty() && cmd_norm.contains(base_pkg);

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

fn find_heuristic_root_pid(
    app: &ManagedApp,
    procs: &HashMap<Pid, sysinfo::Process>,
) -> Option<u32> {
    let self_pid = std::process::id();
    let mut candidates: Vec<(u32, Option<u32>, u64)> = Vec::new();

    for (pid, proc_info) in procs {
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
            AppKind::CliCommand { .. } => Vec::new(),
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

    select_topmost_matched_pid(&candidates)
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
}
