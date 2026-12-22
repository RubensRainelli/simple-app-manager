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

use std::fs;
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(any(target_os = "linux", target_os = "macos"))]
use crate::launcher::make_executable;
#[cfg(target_os = "linux")]
use crate::launcher::refresh_linux_desktop_database;
#[cfg(target_os = "windows")]
use crate::launcher::{create_windows_shortcut_file, render_windows_vbs};
use crate::launcher::{posix_shell_quote, prepare_named_fallback_icon, win_quote, LauncherPaths};
#[cfg(target_os = "macos")]
use crate::launcher::{prepare_macos_bundle_icon, xml_escape};
use crate::models::{
    AppKind, AppSequence, JsRunnerKind, LauncherInfo, ManagedApp, RunnerStatus, SequenceStepTarget,
};
use crate::process_manager::{
    apply_clean_env_to_command, open_url_in_browser, parse_custom_env_entries, ProcessManager,
    LIBRARY_ENV_KEYS,
};
use crate::scanner::strip_desktop_field_codes;
use crate::storage::atomic_write;

/// Returns `true` if a local TCP service is accepting connections on `127.0.0.1:port` or `[::1]:port`.
pub fn is_local_port_open(port: u16) -> bool {
    if port == 0 {
        return false;
    }
    let timeout = Duration::from_millis(150);
    let addrs = [
        SocketAddr::from(([127, 0, 0, 1], port)),
        SocketAddr::from(([0, 0, 0, 0, 0, 0, 0, 1], port)),
    ];
    addrs
        .into_iter()
        .any(|addr| TcpStream::connect_timeout(&addr, timeout).is_ok())
}

/// Polls until `port` starts accepting local TCP connections or `timeout` elapses.
pub fn wait_for_local_port(port: u16, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if is_local_port_open(port) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(250));
    }
}

/// Launches a system desktop application selected in a sequence step.
pub fn launch_desktop_app(
    exec: &str,
    desktop_file: Option<&Path>,
    enriched_path: &str,
) -> Result<u32, String> {
    let trimmed = exec.trim();
    if trimmed.is_empty() {
        return Err("Desktop application has an empty Exec command".to_string());
    }

    #[cfg(target_os = "macos")]
    if trimmed.ends_with(".app") && Path::new(trimmed).exists() {
        let child = Command::new("open")
            .arg("-a")
            .arg(trimmed)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Failed opening macOS app '{trimmed}': {e}"))?;
        return Ok(child.id());
    }

    #[cfg(target_os = "windows")]
    if trimmed.to_ascii_lowercase().ends_with(".lnk") || desktop_file.is_some() {
        let target = desktop_file
            .filter(|p| p.exists())
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| trimmed.to_string());
        open::that_detached(&target)
            .map_err(|e| format!("Failed opening shortcut '{target}': {e}"))?;
        return Ok(0);
    }

    #[cfg(not(target_os = "windows"))]
    let _ = desktop_file;

    let cleaned = strip_desktop_field_codes(trimmed);
    let tokens = shlex::split(&cleaned).unwrap_or_else(|| {
        cleaned
            .split_whitespace()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
    });
    let Some(prog) = tokens.first() else {
        return Err("Desktop application Exec line contained no command".to_string());
    };

    let mut cmd = Command::new(prog);
    cmd.args(&tokens[1..])
        .env("PATH", enriched_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    apply_clean_env_to_command(&mut cmd, true, &[]);

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed starting desktop app '{prog}': {e}"))?;
    let pid = child.id();
    let _ = thread::Builder::new()
        .name(format!("sam-reap-desk-{pid}"))
        .spawn(move || {
            let _ = child.wait();
        });
    Ok(pid)
}

/// Runs an `AppSequence` step-by-step, respecting running-app skips, port readiness waits, and inter-step delays.
pub fn execute_sequence<F>(
    sequence: &AppSequence,
    apps: &[ManagedApp],
    runners: &[RunnerStatus],
    enriched_path: &str,
    pm: &Arc<Mutex<ProcessManager>>,
    on_progress: F,
) -> Result<(), String>
where
    F: Fn(usize, usize, String),
{
    if sequence.steps.is_empty() {
        return Err(format!(
            "Sequence '{}' has no steps configured.",
            sequence.name
        ));
    }

    let total = sequence.steps.len();
    for (idx, step) in sequence.steps.iter().enumerate() {
        let label = step.display_label();
        on_progress(idx + 1, total, label.clone());

        let mut already_running = false;
        if step.skip_if_running {
            if step.wait_for_port.is_some_and(is_local_port_open) {
                already_running = true;
            } else if let SequenceStepTarget::ManagedApp { app_id, .. } = &step.target {
                let is_running = pm
                    .lock()
                    .map(|mut guard| guard.refresh_running_states(apps).contains_key(app_id))
                    .unwrap_or(false);
                if is_running {
                    already_running = true;
                }
            }
        }

        if !already_running {
            match &step.target {
                SequenceStepTarget::ManagedApp { app_id, .. } => {
                    let Some(app) = apps.iter().find(|a| &a.id == app_id) else {
                        return Err(format!(
                            "Step {} ('{}') references unknown app id '{}'",
                            idx + 1,
                            label,
                            app_id
                        ));
                    };
                    let mut guard = pm
                        .lock()
                        .map_err(|_| "Process manager lock unavailable".to_string())?;
                    guard.launch_app(app, enriched_path, runners)?;
                }
                SequenceStepTarget::DesktopApp {
                    exec, desktop_file, ..
                } => {
                    launch_desktop_app(exec, desktop_file.as_deref(), enriched_path)?;
                }
                SequenceStepTarget::OpenUrl { url } => {
                    open_url_in_browser(url)?;
                }
            }
        }

        if let Some(port) = step.wait_for_port {
            if !is_local_port_open(port) {
                let timeout = Duration::from_secs(step.port_timeout_secs.max(1));
                if !wait_for_local_port(port, timeout) {
                    return Err(format!(
                        "Step '{}' did not open localhost:{port} within {}s",
                        label,
                        timeout.as_secs()
                    ));
                }
            }
        }

        if idx + 1 < total && step.wait_after_secs > 0 {
            thread::sleep(Duration::from_secs(step.wait_after_secs));
        }
    }

    Ok(())
}

fn render_managed_app_posix_exec(app: &ManagedApp) -> String {
    match &app.kind {
        AppKind::AppImage {
            path, extra_args, ..
        } => {
            let mut parts = vec![posix_shell_quote(&path.to_string_lossy())];
            for a in extra_args {
                parts.push(posix_shell_quote(a));
            }
            parts.join(" ")
        }
        AppKind::JsRunner {
            runner,
            package,
            version_spec,
            extra_args,
            ..
        } => {
            let mut parts = vec![posix_shell_quote(runner.executable_name())];
            if *runner == JsRunnerKind::Npx {
                parts.push("--yes".to_string());
            }
            parts.push(posix_shell_quote(&version_spec.format_package_arg(package)));
            for a in extra_args {
                parts.push(posix_shell_quote(a));
            }
            parts.join(" ")
        }
        AppKind::PipApp {
            executable,
            extra_args,
            ..
        } => {
            let mut parts = vec![posix_shell_quote(&executable.to_string_lossy())];
            for a in extra_args {
                parts.push(posix_shell_quote(a));
            }
            parts.join(" ")
        }
        AppKind::CliCommand {
            command,
            extra_args,
            ..
        } => {
            let mut parts = vec![posix_shell_quote(command.trim())];
            for a in extra_args {
                parts.push(posix_shell_quote(a));
            }
            parts.join(" ")
        }
    }
}

fn render_posix_env_prefix(app: &ManagedApp) -> Vec<String> {
    let mut env_cmds = Vec::new();
    let (sets, unsets) = parse_custom_env_entries(&app.custom_env_vars);
    let mut to_unset: Vec<&str> = Vec::new();
    if app.effective_clean_library_env() {
        to_unset.extend_from_slice(LIBRARY_ENV_KEYS);
    }
    for key in &unsets {
        if !to_unset.contains(&key.as_str()) {
            to_unset.push(key.as_str());
        }
    }
    if !to_unset.is_empty() {
        env_cmds.push(format!("unset {}", to_unset.join(" ")));
    }
    for (k, v) in sets {
        env_cmds.push(format!("export {k}={}", posix_shell_quote(&v)));
    }
    env_cmds
}

fn render_posix_sequence_script(
    seq: &AppSequence,
    apps: &[ManagedApp],
    enriched_path: &str,
    pid_dir: &Path,
    macos_mode: bool,
) -> String {
    let mut lines = vec![
        "#!/bin/sh".to_string(),
        format!("# Sequential Launcher: {} (PEFL v1.0)", seq.name),
        format!("export PATH={}", posix_shell_quote(enriched_path)),
        format!("mkdir -p {}", posix_shell_quote(&pid_dir.to_string_lossy())),
        "unset APPIMAGE APPDIR OWD ARGV0".to_string(),
        String::new(),
        "sam_port_open() {".to_string(),
        "  if command -v nc >/dev/null 2>&1; then nc -z 127.0.0.1 \"$1\" >/dev/null 2>&1 && return 0; fi".to_string(),
        "  if command -v python3 >/dev/null 2>&1; then python3 -c \"import socket,sys; s=socket.socket(); s.settimeout(0.2); s.connect(('127.0.0.1',int(sys.argv[1]))); s.close()\" \"$1\" >/dev/null 2>&1 && return 0; fi".to_string(),
        "  if command -v curl >/dev/null 2>&1; then curl -s --max-time 0.2 \"http://127.0.0.1:$1\" >/dev/null 2>&1 && return 0; fi".to_string(),
        "  return 1".to_string(),
        "}".to_string(),
        String::new(),
    ];

    let total = seq.steps.len();
    for (idx, step) in seq.steps.iter().enumerate() {
        lines.push(format!("# Step {}: {}", idx + 1, step.display_label()));

        let mut launch_lines: Vec<String> = Vec::new();
        let mut pid_file_opt: Option<PathBuf> = None;

        match &step.target {
            SequenceStepTarget::ManagedApp { app_id, .. } => {
                if let Some(app) = apps.iter().find(|a| &a.id == app_id) {
                    let pid_path = pid_dir.join(format!("{}.pid", app.slug()));
                    pid_file_opt = Some(pid_path.clone());
                    let cmd_str = render_managed_app_posix_exec(app);
                    let env_cmds = render_posix_env_prefix(app);
                    if let Some(wd) = app.kind.working_dir() {
                        let mut parts =
                            vec![format!("cd {}", posix_shell_quote(&wd.to_string_lossy()))];
                        parts.extend(env_cmds);
                        launch_lines.push(format!(
                            "({} && nohup {cmd_str} >/dev/null 2>&1 & echo $! > {})",
                            parts.join(" && "),
                            posix_shell_quote(&pid_path.to_string_lossy())
                        ));
                    } else if !env_cmds.is_empty() {
                        launch_lines.push(format!(
                            "({}; nohup {cmd_str} >/dev/null 2>&1 & echo $! > {})",
                            env_cmds.join("; "),
                            posix_shell_quote(&pid_path.to_string_lossy())
                        ));
                    } else {
                        launch_lines.push(format!("nohup {cmd_str} >/dev/null 2>&1 &"));
                        launch_lines.push(format!(
                            "echo $! > {}",
                            posix_shell_quote(&pid_path.to_string_lossy())
                        ));
                    }
                }
            }
            SequenceStepTarget::DesktopApp { exec, .. } => {
                if macos_mode && exec.trim().ends_with(".app") {
                    launch_lines.push(format!(
                        "open -a {} >/dev/null 2>&1 &",
                        posix_shell_quote(exec.trim())
                    ));
                } else {
                    let cleaned = strip_desktop_field_codes(exec);
                    let tokens = shlex::split(&cleaned).unwrap_or_else(|| {
                        cleaned
                            .split_whitespace()
                            .map(ToString::to_string)
                            .collect::<Vec<_>>()
                    });
                    if let Some((prog, rest)) = tokens.split_first() {
                        let mut parts = vec![posix_shell_quote(prog)];
                        for a in rest {
                            parts.push(posix_shell_quote(a));
                        }
                        launch_lines.push(format!("nohup {} >/dev/null 2>&1 &", parts.join(" ")));
                    }
                }
            }
            SequenceStepTarget::OpenUrl { url } => {
                let opener = if macos_mode { "open" } else { "xdg-open" };
                launch_lines.push(format!(
                    "{opener} {} >/dev/null 2>&1 &",
                    posix_shell_quote(url)
                ));
            }
        }

        if !launch_lines.is_empty() {
            if step.skip_if_running {
                if let Some(port) = step.wait_for_port {
                    lines.push(format!("if ! sam_port_open {port}; then"));
                    for l in launch_lines {
                        lines.push(format!("  {l}"));
                    }
                    lines.push("fi".to_string());
                } else if let Some(pid_path) = pid_file_opt {
                    let pid_q = posix_shell_quote(&pid_path.to_string_lossy());
                    lines.push(format!(
                        "if [ ! -f {pid_q} ] || ! kill -0 \"$(cat {pid_q} 2>/dev/null)\" 2>/dev/null; then"
                    ));
                    for l in launch_lines {
                        lines.push(format!("  {l}"));
                    }
                    lines.push("fi".to_string());
                } else {
                    lines.extend(launch_lines);
                }
            } else {
                lines.extend(launch_lines);
            }
        }

        if let Some(port) = step.wait_for_port {
            let max_ticks = step.port_timeout_secs.max(1) * 4;
            lines.push("sam_i=0".to_string());
            lines.push(format!(
                "while ! sam_port_open {port} && [ \"$sam_i\" -lt {max_ticks} ]; do sam_i=$((sam_i+1)); sleep 0.25; done"
            ));
        }

        if idx + 1 < total && step.wait_after_secs > 0 {
            lines.push(format!("sleep {}", step.wait_after_secs));
        }
        lines.push(String::new());
    }

    lines.join("\n")
}

/// Renders a Linux `/bin/sh` sequential launcher wrapper script.
pub fn render_sequence_linux_wrapper(
    seq: &AppSequence,
    apps: &[ManagedApp],
    enriched_path: &str,
    pid_dir: &Path,
) -> String {
    render_posix_sequence_script(seq, apps, enriched_path, pid_dir, false)
}

/// Renders a macOS `sam-launcher` sequential launcher script.
pub fn render_sequence_macos_script(
    seq: &AppSequence,
    apps: &[ManagedApp],
    enriched_path: &str,
    pid_dir: &Path,
) -> String {
    render_posix_sequence_script(seq, apps, enriched_path, pid_dir, true)
}

/// Renders a Windows `.cmd` script executing a multi-step application sequence.
pub fn render_sequence_windows_cmd(
    seq: &AppSequence,
    apps: &[ManagedApp],
    enriched_path: &str,
) -> String {
    let mut lines = vec![
        "@echo off".to_string(),
        "setlocal".to_string(),
        format!("set \"PATH={enriched_path};%PATH%\""),
        "set \"APPIMAGE=\"".to_string(),
        "set \"APPDIR=\"".to_string(),
        "set \"OWD=\"".to_string(),
        "set \"ARGV0=\"".to_string(),
        String::new(),
    ];

    let total = seq.steps.len();
    for (idx, step) in seq.steps.iter().enumerate() {
        lines.push(format!("rem Step {}: {}", idx + 1, step.display_label()));
        let mut step_env_lines: Vec<String> = Vec::new();
        let cmd_line = match &step.target {
            SequenceStepTarget::ManagedApp { app_id, .. } => {
                apps.iter().find(|a| &a.id == app_id).map(|app| {
                    let (sets, unsets) = parse_custom_env_entries(&app.custom_env_vars);
                    if app.effective_clean_library_env() {
                        for &key in LIBRARY_ENV_KEYS {
                            step_env_lines.push(format!("set \"{key}=\""));
                        }
                    }
                    for key in unsets {
                        step_env_lines.push(format!("set \"{key}=\""));
                    }
                    for (k, v) in sets {
                        let safe_v = v.replace('"', "\"\"").replace('%', "%%");
                        step_env_lines.push(format!("set \"{k}={safe_v}\""));
                    }

                    match &app.kind {
                        AppKind::AppImage {
                            path, extra_args, ..
                        } => {
                            let mut p = vec![format!("\"{}\"", path.to_string_lossy())];
                            p.extend(extra_args.iter().map(|a| win_quote(a)));
                            format!("start \"\" {}", p.join(" "))
                        }
                        AppKind::JsRunner {
                            runner,
                            package,
                            version_spec,
                            extra_args,
                            ..
                        } => {
                            let mut p = vec![runner.executable_name().to_string()];
                            if *runner == JsRunnerKind::Npx {
                                p.push("--yes".to_string());
                            }
                            p.push(win_quote(&version_spec.format_package_arg(package)));
                            p.extend(extra_args.iter().map(|a| win_quote(a)));
                            format!("start \"\" cmd /c {}", p.join(" "))
                        }
                        AppKind::PipApp {
                            executable,
                            extra_args,
                            run_in_terminal,
                            ..
                        } => {
                            let mut p = vec![win_quote(&executable.to_string_lossy())];
                            p.extend(extra_args.iter().map(|a| win_quote(a)));
                            if *run_in_terminal {
                                format!("start \"\" cmd /k {}", p.join(" "))
                            } else {
                                format!("start \"\" {}", p.join(" "))
                            }
                        }
                        AppKind::CliCommand {
                            command,
                            extra_args,
                            run_in_terminal,
                            ..
                        } => {
                            let mut p = vec![win_quote(command.trim())];
                            p.extend(extra_args.iter().map(|a| win_quote(a)));
                            if *run_in_terminal {
                                format!("start \"\" cmd /k {}", p.join(" "))
                            } else {
                                format!("start \"\" {}", p.join(" "))
                            }
                        }
                    }
                })
            }
            SequenceStepTarget::DesktopApp {
                exec, desktop_file, ..
            } => {
                let target = desktop_file
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_else(|| exec.clone());
                Some(format!("start \"\" {}", win_quote(&target)))
            }
            SequenceStepTarget::OpenUrl { url } => Some(format!("start \"\" {}", win_quote(url))),
        };

        if let Some(c) = cmd_line {
            if !step_env_lines.is_empty() {
                lines.push("setlocal".to_string());
                lines.extend(step_env_lines);
                lines.push(c);
                lines.push("endlocal".to_string());
            } else {
                lines.push(c);
            }
        }

        if let Some(port) = step.wait_for_port {
            let secs = step.port_timeout_secs.max(1);
            lines.push(format!(
                "powershell -NoProfile -Command \"for($i=0;$i -lt {secs}*4;$i++){{ try{{ $c=New-Object Net.Sockets.TcpClient('127.0.0.1',{port}); $c.Close(); break }}catch{{ Start-Sleep -Milliseconds 250 }} }}\""
            ));
        }

        if idx + 1 < total && step.wait_after_secs > 0 {
            lines.push(format!("timeout /t {} /nobreak >nul", step.wait_after_secs));
        }
        lines.push(String::new());
    }

    lines.join("\r\n")
}

/// Creates or updates a standalone OS launcher (`.desktop`, `.lnk`, or `.app`) for an `AppSequence`.
pub fn create_or_update_sequence_launcher(
    seq: &mut AppSequence,
    apps: &[ManagedApp],
    paths: &LauncherPaths,
    enriched_path: &str,
    custom_icon: Option<&Path>,
) -> Result<LauncherInfo, String> {
    if seq.steps.is_empty() {
        return Err(format!("Sequence '{}' has no steps.", seq.name));
    }
    let base_slug = seq.slug();
    let full_slug = if base_slug.starts_with("seq-") {
        base_slug
    } else {
        format!("seq-{base_slug}")
    };

    #[cfg(target_os = "macos")]
    let icons_dir = &paths.macos_icons_dir;
    #[cfg(not(target_os = "macos"))]
    let icons_dir = &paths.linux_icons_dir;

    let icon_path = prepare_named_fallback_icon(
        &seq.name,
        false,
        &full_slug,
        icons_dir,
        seq.icon_path.as_deref(),
        custom_icon,
    )?;
    seq.icon_path = Some(icon_path.clone());

    let mut info = LauncherInfo {
        slug: full_slug.clone(),
        desktop_file: None,
        wrapper_script: None,
        windows_lnk: None,
        macos_app_bundle: None,
        icon_path: Some(icon_path.clone()),
        categories: vec!["Utility".to_string()],
        terminal: false,
        exists: false,
    };

    #[cfg(target_os = "linux")]
    {
        fs::create_dir_all(&paths.linux_bin_dir).map_err(|e| {
            format!(
                "Failed creating bin dir {}: {e}",
                paths.linux_bin_dir.display()
            )
        })?;
        fs::create_dir_all(&paths.linux_applications_dir).map_err(|e| {
            format!(
                "Failed creating applications dir {}: {e}",
                paths.linux_applications_dir.display()
            )
        })?;

        let wrapper_path = paths.wrapper_path_for_slug(&full_slug);
        let desktop_path = paths.desktop_path_for_slug(&full_slug);

        let script = render_sequence_linux_wrapper(seq, apps, enriched_path, &paths.pid_dir);
        atomic_write(&wrapper_path, script.as_bytes())?;
        make_executable(&wrapper_path)?;

        let comment = if seq.description.trim().is_empty() {
            format!("Sequential launcher ({} steps)", seq.steps.len())
        } else {
            seq.description
                .replace(['\n', '\r'], " ")
                .trim()
                .to_string()
        };
        let exec_str = {
            let p = wrapper_path.to_string_lossy();
            if p.contains(' ') {
                format!("\"{}\"", p.replace('"', "\\\""))
            } else {
                p.into_owned()
            }
        };
        let desktop_entry = format!(
            "[Desktop Entry]\n\
             Version=1.0\n\
             Type=Application\n\
             Name={}\n\
             Comment={comment}\n\
             Exec={exec_str}\n\
             Icon={}\n\
             Terminal=false\n\
             Categories=Utility;\n\
             StartupNotify=true\n\
             X-SimpleAppManager-Id={}\n",
            seq.name.replace(['\n', '\r'], " ").trim(),
            icon_path.to_string_lossy(),
            seq.id
        );
        atomic_write(&desktop_path, desktop_entry.as_bytes())?;
        refresh_linux_desktop_database(&paths.linux_applications_dir);

        info.wrapper_script = Some(wrapper_path);
        info.desktop_file = Some(desktop_path);
        info.exists = true;
    }

    #[cfg(target_os = "windows")]
    {
        fs::create_dir_all(&paths.windows_wrappers_dir)
            .map_err(|e| format!("Failed creating wrapper dir: {e}"))?;
        let cmd_path = paths.windows_cmd_for_slug(&full_slug);
        let vbs_path = paths.windows_vbs_for_slug(&full_slug);
        let lnk_path = paths.windows_lnk_for_name(&seq.name, &full_slug);

        let cmd_body = render_sequence_windows_cmd(seq, apps, enriched_path);
        atomic_write(&cmd_path, cmd_body.as_bytes())?;
        let vbs_body = render_windows_vbs(&cmd_path);
        atomic_write(&vbs_path, vbs_body.as_bytes())?;

        let win_icon_path = {
            let ext = icon_path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if ext == "ico" {
                Some(icon_path.clone())
            } else if matches!(
                ext.as_str(),
                "svg" | "webp" | "png" | "jpg" | "jpeg" | "gif"
            ) {
                crate::launcher::export_windows_ico_companion(&icon_path, icons_dir, &full_slug)
                    .ok()
            } else {
                None
            }
        };

        let wscript = PathBuf::from(r"C:\Windows\System32\wscript.exe");
        let args = format!("//B //Nologo \"{}\"", vbs_path.to_string_lossy());
        create_windows_shortcut_file(
            &wscript,
            &args,
            None,
            &seq.description,
            win_icon_path.as_deref(),
            &lnk_path,
        )?;

        info.wrapper_script = Some(cmd_path);
        info.windows_lnk = Some(lnk_path);
        info.exists = true;
    }

    #[cfg(target_os = "macos")]
    {
        let bundle_dir = paths.macos_app_bundle_for_name(&seq.name, &full_slug);
        let contents_dir = bundle_dir.join("Contents");
        let macos_dir = contents_dir.join("MacOS");
        let resources_dir = contents_dir.join("Resources");
        fs::create_dir_all(&macos_dir)
            .map_err(|e| format!("Failed creating macOS bundle {}: {e}", macos_dir.display()))?;
        fs::create_dir_all(&resources_dir).map_err(|e| {
            format!(
                "Failed creating macOS Resources {}: {e}",
                resources_dir.display()
            )
        })?;

        let exec_path = macos_dir.join("sam-launcher");
        let script = render_sequence_macos_script(seq, apps, enriched_path, &paths.pid_dir);
        atomic_write(&exec_path, script.as_bytes())?;
        make_executable(&exec_path)?;

        let has_icns = prepare_macos_bundle_icon(&icon_path, &full_slug, &resources_dir);
        let escaped_name = xml_escape(seq.name.trim());
        let escaped_slug = xml_escape(&full_slug);
        let icon_entry = if has_icns {
            "  <key>CFBundleIconFile</key>\n  <string>AppIcon</string>\n"
        } else {
            ""
        };
        let plist = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n\
             <dict>\n\
               <key>CFBundleName</key>\n\
               <string>{escaped_name}</string>\n\
               <key>CFBundleDisplayName</key>\n\
               <string>{escaped_name}</string>\n\
               <key>CFBundleIdentifier</key>\n\
               <string>it.rubensrainelli.simple-app-manager.{escaped_slug}</string>\n\
               <key>CFBundleVersion</key>\n\
               <string>1.0</string>\n\
               <key>CFBundleShortVersionString</key>\n\
               <string>1.0</string>\n\
               <key>CFBundleExecutable</key>\n\
               <string>sam-launcher</string>\n\
               <key>CFBundlePackageType</key>\n\
               <string>APPL</string>\n\
               <key>LSUIElement</key>\n\
               <false/>\n\
             {icon_entry}</dict>\n\
             </plist>\n"
        );
        atomic_write(&contents_dir.join("Info.plist"), plist.as_bytes())?;

        info.wrapper_script = Some(exec_path);
        info.macos_app_bundle = Some(bundle_dir);
        info.exists = true;
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    let _ = (apps, enriched_path);

    seq.launcher = Some(info.clone());
    Ok(info)
}

/// Removes OS launcher artifacts associated with an `AppSequence`.
pub fn remove_sequence_launcher(
    seq: &mut AppSequence,
    paths: &LauncherPaths,
) -> Result<(), String> {
    if let Some(info) = &seq.launcher {
        for f in [
            info.desktop_file.as_ref(),
            info.wrapper_script.as_ref(),
            info.windows_lnk.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            if f.exists() {
                let _ = fs::remove_file(f);
            }
        }
        if let Some(bundle) = &info.macos_app_bundle {
            if bundle.is_dir() {
                let _ = fs::remove_dir_all(bundle);
            }
        }
    }
    #[cfg(target_os = "linux")]
    refresh_linux_desktop_database(&paths.linux_applications_dir);
    #[cfg(not(target_os = "linux"))]
    let _ = paths;

    seq.launcher = None;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{DiscoverySource, SequenceStep, UpdateConfig};
    use std::net::TcpListener;

    #[test]
    fn renders_linux_sequence_wrapper_with_port_wait_and_url() {
        let lemond = ManagedApp {
            id: "cli:lemond".to_string(),
            name: "lemond".to_string(),
            description: String::new(),
            kind: AppKind::CliCommand {
                command: "lemond".to_string(),
                extra_args: vec!["serve".to_string()],
                working_dir: None,
                run_in_terminal: false,
            },
            launcher: None,
            icon_path: None,
            update: UpdateConfig::default(),
            discovered_source: DiscoverySource::Manual,
            favorite: false,
            custom_port: Some(8000),
            custom_url: None,
            notes: String::new(),
            clean_library_env: None,
            custom_env_vars: Vec::new(),
            linux_png_icon_fallback: false,
        };

        let seq = AppSequence {
            id: "seq:lemonade".to_string(),
            name: "Lemonade Suite".to_string(),
            description: "Backend + Web UI".to_string(),
            steps: vec![
                SequenceStep {
                    target: SequenceStepTarget::ManagedApp {
                        app_id: "cli:lemond".to_string(),
                        label: "lemond".to_string(),
                    },
                    wait_after_secs: 2,
                    wait_for_port: Some(8000),
                    port_timeout_secs: 15,
                    skip_if_running: true,
                },
                SequenceStep {
                    target: SequenceStepTarget::OpenUrl {
                        url: "http://localhost:8000".to_string(),
                    },
                    wait_after_secs: 0,
                    wait_for_port: None,
                    port_timeout_secs: 10,
                    skip_if_running: false,
                },
            ],
            launcher: None,
            icon_path: None,
        };

        let script = render_sequence_linux_wrapper(
            &seq,
            &[lemond],
            "/usr/local/bin:/usr/bin",
            Path::new("/tmp/pids"),
        );
        assert!(script.starts_with("#!/bin/sh\n"));
        assert!(script.contains("sam_port_open 8000"));
        assert!(script.contains("nohup lemond serve >/dev/null 2>&1 &"));
        assert!(script.contains("sleep 2"));
        assert!(script.contains("xdg-open http://localhost:8000"));
    }

    #[test]
    fn renders_pip_app_and_env_overrides_in_sequences() {
        let pip_app = ManagedApp {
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
            update: UpdateConfig::default(),
            discovered_source: DiscoverySource::PipPackage,
            favorite: false,
            custom_port: Some(8080),
            custom_url: None,
            notes: String::new(),
            clean_library_env: Some(true),
            custom_env_vars: vec![
                "PORT=8080".to_string(),
                "-LD_PRELOAD".to_string(),
                "unset DEBUG".to_string(),
            ],
            linux_png_icon_fallback: false,
        };

        let seq = AppSequence {
            id: "seq:pip".to_string(),
            name: "Pip Seq".to_string(),
            description: String::new(),
            steps: vec![SequenceStep {
                target: SequenceStepTarget::ManagedApp {
                    app_id: "pip:pipx:open-webui".to_string(),
                    label: "Open WebUI".to_string(),
                },
                wait_after_secs: 0,
                wait_for_port: None,
                port_timeout_secs: 5,
                skip_if_running: false,
            }],
            launcher: None,
            icon_path: None,
        };

        let posix = render_sequence_linux_wrapper(
            &seq,
            std::slice::from_ref(&pip_app),
            "/usr/bin",
            Path::new("/tmp/pids"),
        );
        assert!(posix.contains("unset LD_LIBRARY_PATH"));
        assert!(posix.contains("DEBUG"));
        assert!(posix.contains("export PORT=8080"));
        assert!(posix.contains("nohup /home/u/.local/bin/open-webui serve >/dev/null 2>&1 &"));

        let win = render_sequence_windows_cmd(&seq, &[pip_app], r"C:\Windows\System32");
        assert!(win.contains("set \"PORT=8080\""));
        assert!(win.contains("set \"LD_LIBRARY_PATH=\""));
        assert!(win.contains("set \"DEBUG=\""));
        assert!(win.contains("open-webui"));
    }

    #[test]
    fn renders_windows_sequence_cmd_cleanly() {
        let seq = AppSequence {
            id: "seq:test".to_string(),
            name: "Test Seq".to_string(),
            description: String::new(),
            steps: vec![SequenceStep {
                target: SequenceStepTarget::OpenUrl {
                    url: "http://localhost:8000".to_string(),
                },
                wait_after_secs: 1,
                wait_for_port: None,
                port_timeout_secs: 5,
                skip_if_running: false,
            }],
            launcher: None,
            icon_path: None,
        };
        let cmd = render_sequence_windows_cmd(&seq, &[], r"C:\Windows\System32");
        assert!(cmd.contains("@echo off"));
        assert!(cmd.contains("start \"\" http://localhost:8000"));
    }

    #[test]
    fn detects_open_and_closed_local_tcp_port() {
        assert!(!is_local_port_open(0));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(is_local_port_open(port));
        drop(listener);
        let mut closed = false;
        for _ in 0..40 {
            if !is_local_port_open(port) {
                closed = true;
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        assert!(closed, "port {port} remained open after dropping listener");
    }
}
