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

use sysinfo::{Pid, ProcessesToUpdate, Signal, System};

use crate::launcher::make_executable;
use crate::models::{AppKind, JsRunnerKind, ManagedApp, RunnerStatus, RunningAppState};
use crate::storage::{atomic_write, read_pid_files_from_dir};

/// Preferred local HTTP/Web UI ports ordered by common web tool conventions.
const PREFERRED_WEB_PORTS: &[u16] = &[
    3000, 5173, 8080, 8000, 4173, 4200, 8888, 7860, 11434, 8081, 3001, 5000, 9000, 4000, 80,
];

/// Tracks launched processes, scans system process trees, detects local TCP ports, and handles Stop/Kill.
pub struct ProcessManager {
    system: System,
    tracked_pids: HashMap<String, u32>,
    pid_dir: PathBuf,
}

impl ProcessManager {
    pub fn new(pid_dir: PathBuf) -> Self {
        let mut system = System::new();
        system.refresh_processes(ProcessesToUpdate::All, true);
        Self {
            system,
            tracked_pids: HashMap::new(),
            pid_dir,
        }
    }

    pub fn pid_dir(&self) -> &Path {
        &self.pid_dir
    }

    /// Spawns an application directly without a terminal window and tracks its root PID.
    pub fn launch_app(
        &mut self,
        app: &ManagedApp,
        enriched_path: &str,
        runners: &[RunnerStatus],
    ) -> Result<u32, String> {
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
        };

        cmd.env("PATH", enriched_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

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
        self.system.refresh_processes(ProcessesToUpdate::All, true);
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

            let listening_ports = detect_listening_ports_for_pids(&tree_pids);
            let primary_port = select_primary_http_port(&listening_ports, app.custom_port);
            let primary_url = primary_port.map(|port| format!("http://localhost:{port}"));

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
        self.system.refresh_processes(ProcessesToUpdate::All, true);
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

fn find_heuristic_root_pid(
    app: &ManagedApp,
    procs: &HashMap<Pid, sysinfo::Process>,
) -> Option<u32> {
    let mut candidates: Vec<(u32, u64)> = Vec::new();
    let wrapper_script = app
        .launcher
        .as_ref()
        .and_then(|l| l.wrapper_script.as_ref());

    for (pid, proc_info) in procs {
        let cmd_args: Vec<String> = proc_info
            .cmd()
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        let cmd_joined = cmd_args.join(" ");
        let exe_str = proc_info
            .exe()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();

        let wrapper_match = wrapper_script.is_some_and(|ws| {
            let ws_str = ws.to_string_lossy();
            let ws_name = ws.file_name().and_then(|n| n.to_str()).unwrap_or("");
            (!ws_str.is_empty() && exe_str == ws_str.as_ref())
                || cmd_args.iter().any(|arg| {
                    arg == ws_str.as_ref()
                        || (!ws_name.is_empty() && cmd_arg_matches_binary(arg, ws_name))
                })
        });

        let kind_match = match &app.kind {
            AppKind::AppImage { path, .. } => {
                let full = path.to_string_lossy();
                let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                (!full.is_empty()
                    && (cmd_joined.contains(full.as_ref()) || exe_str.contains(full.as_ref())))
                    || (!fname.is_empty() && cmd_joined.contains(fname))
            }
            AppKind::JsRunner {
                runner,
                package,
                binary_name,
                ..
            } => {
                let runner_name = runner.executable_name();
                let has_pkg = cmd_joined.contains(package.as_str());
                let has_runner = cmd_args
                    .iter()
                    .any(|arg| cmd_arg_matches_binary(arg, runner_name))
                    || cmd_joined.contains(runner_name);
                let has_bin = binary_name.as_ref().is_some_and(|b| {
                    !b.is_empty() && cmd_args.iter().any(|arg| cmd_arg_matches_binary(arg, b))
                });
                (has_runner && has_pkg) || (has_pkg && cmd_joined.contains("node")) || has_bin
            }
        };

        if wrapper_match || kind_match {
            candidates.push((pid.as_u32(), proc_info.start_time()));
        }
    }

    // Prefer the oldest matching ancestor process
    candidates.sort_by_key(|(_, start_time)| *start_time);
    candidates.first().map(|(pid, _)| *pid)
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
}
