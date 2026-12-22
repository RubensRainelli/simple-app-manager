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

use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use directories::{BaseDirs, UserDirs};
use serde_json::Value;
use walkdir::WalkDir;

#[cfg(not(target_os = "linux"))]
use crate::launcher::detect_existing_launcher;
use crate::launcher::LauncherPaths;
#[cfg(target_os = "linux")]
use crate::launcher::{
    discover_apps_from_linux_launchers, launcher_info_from_desktop_entry,
    match_existing_desktop_entry, parse_desktop_entry_file, scan_existing_linux_launchers,
    ParsedDesktopEntry, ParsedLauncherTarget,
};
use crate::models::{
    slugify, strip_explicit_version, AppConfig, AppKind, CliCheckStatus, DiscoverySource,
    JsRunnerKind, LauncherInfo, ManagedApp, PipInstallerKind, RunnerStatus, SystemDesktopApp,
    UpdateConfig, VersionSpec,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedPackageJson {
    pub name: Option<String>,
    pub version: Option<String>,
    pub description: Option<String>,
    pub binaries: Vec<String>,
    pub dependencies: HashMap<String, String>,
}

/// Parses a `package.json` string, handling both string and object `bin` fields.
pub fn parse_package_json(content: &str) -> Result<ParsedPackageJson, String> {
    let val: Value =
        serde_json::from_str(content).map_err(|e| format!("Invalid package.json: {e}"))?;

    let obj = val
        .as_object()
        .ok_or_else(|| "package.json root must be a JSON object".to_string())?;

    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let version = obj
        .get("version")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let description = obj
        .get("description")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut binaries = Vec::new();
    match obj.get("bin") {
        Some(Value::String(path)) if !path.trim().is_empty() => {
            if let Some(pkg) = &name {
                let short = pkg.rsplit('/').next().unwrap_or(pkg).to_string();
                binaries.push(short);
            } else {
                binaries.push(path.trim().to_string());
            }
        }
        Some(Value::Object(map)) => {
            for k in map.keys() {
                if !k.trim().is_empty() {
                    binaries.push(k.trim().to_string());
                }
            }
        }
        _ => {}
    }

    let mut dependencies = HashMap::new();
    if let Some(Value::Object(deps)) = obj.get("dependencies") {
        for (k, v) in deps {
            if let Some(ver) = v.as_str() {
                dependencies.insert(k.clone(), ver.to_string());
            } else {
                dependencies.insert(k.clone(), String::new());
            }
        }
    }

    Ok(ParsedPackageJson {
        name,
        version,
        description,
        binaries,
        dependencies,
    })
}

/// Discovers bin directories managed by PATH, nvm, fnm, volta, bun, and pnpm.
pub fn collect_version_manager_bin_dirs() -> Vec<(PathBuf, String)> {
    let mut dirs: Vec<(PathBuf, String)> = Vec::new();
    let home = UserDirs::new().map(|u| u.home_dir().to_path_buf());
    let base_dirs = BaseDirs::new();

    if let Some(path_var) = env::var_os("PATH") {
        for p in env::split_paths(&path_var) {
            if p.is_dir() {
                dirs.push((p, "PATH".to_string()));
            }
        }
    }

    // NVM (Linux / macOS / custom NVM_DIR / Windows nvm-windows)
    let mut nvm_roots = Vec::new();
    if let Some(nvm_dir) = env::var_os("NVM_DIR") {
        nvm_roots.push(PathBuf::from(nvm_dir));
    }
    if let Some(nvm_home) = env::var_os("NVM_HOME") {
        nvm_roots.push(PathBuf::from(nvm_home));
    }
    if let Some(h) = &home {
        nvm_roots.push(h.join(".nvm"));
    }
    nvm_roots.push(PathBuf::from("/opt/nvm"));
    if let Some(b) = &base_dirs {
        nvm_roots.push(b.data_dir().join("nvm"));
    }
    for root in nvm_roots {
        let current_bin = root.join("current").join("bin");
        if current_bin.is_dir() {
            dirs.push((current_bin, "nvm".to_string()));
        }
        let versions_node = root.join("versions").join("node");
        for ver_dir in sorted_child_dirs_desc(&versions_node) {
            let bin = ver_dir.join("bin");
            if bin.is_dir() {
                dirs.push((bin, "nvm".to_string()));
            }
        }
        // Windows nvm-windows layout (<NVM_HOME>/v22.x.x/node.exe, npx.cmd)
        for ver_dir in sorted_child_dirs_desc(&root) {
            if ver_dir
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with('v'))
                && ver_dir.is_dir()
            {
                dirs.push((ver_dir, "nvm".to_string()));
            }
        }
    }

    // FNM
    let mut fnm_roots = Vec::new();
    if let Some(fnm_dir) = env::var_os("FNM_DIR") {
        fnm_roots.push(PathBuf::from(fnm_dir));
    }
    if let Some(h) = &home {
        fnm_roots.push(h.join(".fnm"));
        fnm_roots.push(h.join(".local/share/fnm"));
        fnm_roots.push(h.join("Library/Application Support/fnm"));
    }
    if let Some(b) = &base_dirs {
        fnm_roots.push(b.data_local_dir().join("fnm"));
        fnm_roots.push(b.data_dir().join("fnm"));
    }
    for root in fnm_roots {
        let versions = root.join("node-versions");
        for ver_dir in sorted_child_dirs_desc(&versions) {
            let bin = ver_dir.join("installation").join("bin");
            if bin.is_dir() {
                dirs.push((bin, "fnm".to_string()));
            }
            let inst = ver_dir.join("installation");
            if inst.is_dir() {
                dirs.push((inst, "fnm".to_string()));
            }
        }
    }

    // Volta
    let mut volta_roots = Vec::new();
    if let Some(v) = env::var_os("VOLTA_HOME") {
        volta_roots.push(PathBuf::from(v));
    }
    if let Some(h) = &home {
        volta_roots.push(h.join(".volta"));
    }
    if let Some(b) = &base_dirs {
        volta_roots.push(b.data_local_dir().join("Volta"));
    }
    for root in volta_roots {
        let bin = root.join("bin");
        if bin.is_dir() {
            dirs.push((bin, "volta".to_string()));
        }
    }

    // Bun
    let mut bun_roots = Vec::new();
    if let Some(b_env) = env::var_os("BUN_INSTALL") {
        bun_roots.push(PathBuf::from(b_env));
    }
    if let Some(h) = &home {
        bun_roots.push(h.join(".bun"));
    }
    bun_roots.push(PathBuf::from("/usr/local/bun"));
    for root in bun_roots {
        let bin = root.join("bin");
        if bin.is_dir() {
            dirs.push((bin, "bun".to_string()));
        }
    }

    // pnpm
    let mut pnpm_dirs = Vec::new();
    if let Some(p) = env::var_os("PNPM_HOME") {
        pnpm_dirs.push(PathBuf::from(p));
    }
    if let Some(h) = &home {
        pnpm_dirs.push(h.join(".local/share/pnpm"));
        pnpm_dirs.push(h.join("Library/pnpm"));
    }
    if let Some(b) = &base_dirs {
        pnpm_dirs.push(b.data_local_dir().join("pnpm"));
        pnpm_dirs.push(b.data_dir().join("pnpm"));
    }
    for dir in pnpm_dirs {
        if dir.is_dir() {
            dirs.push((dir, "pnpm".to_string()));
        }
    }

    // macOS Homebrew (Apple Silicon & Intel)
    #[cfg(target_os = "macos")]
    {
        for brew_bin in ["/opt/homebrew/bin", "/usr/local/bin"] {
            let p = PathBuf::from(brew_bin);
            if p.is_dir() {
                dirs.push((p, "homebrew".to_string()));
            }
        }
    }

    // Standard per-user & Linux CLI binary directories (e.g. lemond, cargo, custom tools)
    if let Some(h) = &home {
        for (rel, hint) in [
            (".local/bin", "local-bin"),
            (".cargo/bin", "cargo"),
            ("bin", "home-bin"),
        ] {
            let p = h.join(rel);
            if p.is_dir() {
                dirs.push((p, hint.to_string()));
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        for sys_bin in ["/usr/local/bin", "/usr/bin"] {
            let p = PathBuf::from(sys_bin);
            if p.is_dir() {
                dirs.push((p, "system".to_string()));
            }
        }
    }

    // Python / pyenv / pipx script directories
    if let Some(pipx_bin) = env::var_os("PIPX_BIN_DIR") {
        let p = PathBuf::from(pipx_bin);
        if p.is_dir() {
            dirs.push((p, "pipx".to_string()));
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let mut pyenv_roots = Vec::new();
        if let Some(py_env) = env::var_os("PYENV_ROOT") {
            pyenv_roots.push(PathBuf::from(py_env));
        }
        if let Some(h) = &home {
            pyenv_roots.push(h.join(".pyenv"));
        }
        for root in pyenv_roots {
            let shims = root.join("shims");
            if shims.is_dir() {
                dirs.push((shims, "pyenv".to_string()));
            }
            for ver_dir in sorted_child_dirs_desc(&root.join("versions")) {
                let bin = ver_dir.join("bin");
                if bin.is_dir() {
                    dirs.push((bin, "pyenv".to_string()));
                }
            }
        }

        let opt_pipx_bin = PathBuf::from("/opt/pipx/bin");
        if opt_pipx_bin.is_dir() {
            dirs.push((opt_pipx_bin, "pipx".to_string()));
        }

        #[cfg(target_os = "macos")]
        if let Some(h) = &home {
            for ver_dir in sorted_child_dirs_desc(&h.join("Library/Python")) {
                let bin = ver_dir.join("bin");
                if bin.is_dir() {
                    dirs.push((bin, "python-user".to_string()));
                }
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = env::var_os("APPDATA").map(PathBuf::from) {
            let py_root = appdata.join("Python");
            for ver_dir in sorted_child_dirs_desc(&py_root) {
                let scripts = ver_dir.join("Scripts");
                if scripts.is_dir() {
                    dirs.push((scripts, "python-user".to_string()));
                }
            }
        }
        if let Some(local) = env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            let progs_py = local.join("Programs").join("Python");
            for ver_dir in sorted_child_dirs_desc(&progs_py) {
                let scripts = ver_dir.join("Scripts");
                if scripts.is_dir() {
                    dirs.push((scripts, "python".to_string()));
                }
            }
            let pipx_bin = local.join("pipx").join("bin");
            if pipx_bin.is_dir() {
                dirs.push((pipx_bin, "pipx".to_string()));
            }
        }
    }

    // Deduplicate preserving first seen order
    let mut seen = HashSet::new();
    dirs.retain(|(p, _)| seen.insert(p.clone()));
    dirs
}

fn sorted_child_dirs_desc(parent: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(parent) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs.reverse();
    dirs
}

/// Builds a deduplicated PATH string combining current PATH and discovered version manager dirs.
pub fn build_enriched_path_from(dirs: &[(PathBuf, String)]) -> String {
    let mut unique = Vec::new();
    let mut seen = HashSet::new();
    for (d, _) in dirs {
        if seen.insert(d.clone()) {
            unique.push(d.clone());
        }
    }
    if let Some(cur) = env::var_os("PATH") {
        for p in env::split_paths(&cur) {
            if seen.insert(p.clone()) {
                unique.push(p);
            }
        }
    }
    env::join_paths(unique)
        .map(|os| os.to_string_lossy().into_owned())
        .unwrap_or_else(|_| env::var("PATH").unwrap_or_default())
}

pub fn build_enriched_path() -> String {
    let dirs = collect_version_manager_bin_dirs();
    build_enriched_path_from(&dirs)
}

/// Detects `npx`, `bunx`, and `pnpx` across PATH and version manager directories.
pub fn detect_runners() -> Vec<RunnerStatus> {
    let dirs = collect_version_manager_bin_dirs();
    let enriched = build_enriched_path_from(&dirs);
    let mut statuses = Vec::new();

    for &kind in JsRunnerKind::all() {
        let exe_name = kind.executable_name();
        let mut found_path: Option<PathBuf> = None;
        let mut source_hint = "not found".to_string();

        // First search discovered directories explicitly so source_hint is accurate
        for (dir, hint) in &dirs {
            if let Some(candidate) = find_executable_in_dir(dir, exe_name) {
                found_path = Some(candidate);
                source_hint = hint.clone();
                break;
            }
        }

        if found_path.is_none() {
            if let Ok(path) = which::which_in(exe_name, Some(&enriched), ".") {
                found_path = Some(path);
                source_hint = "PATH".to_string();
            }
        }

        statuses.push(RunnerStatus {
            kind,
            available: found_path.is_some(),
            executable_path: found_path,
            source_hint,
        });
    }

    statuses
}

/// Verifies whether a terminal CLI command or explicit binary path exists and is executable.
pub fn verify_cli_command(command: &str, enriched_path: &str) -> CliCheckStatus {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return CliCheckStatus {
            available: false,
            resolved_path: None,
            detail: "Empty command".to_string(),
        };
    }

    let expanded: PathBuf = if let Some(rest) = trimmed.strip_prefix("~/") {
        UserDirs::new()
            .map(|u| u.home_dir().join(rest))
            .unwrap_or_else(|| PathBuf::from(trimmed))
    } else if let Some(rest) = trimmed.strip_prefix("~\\") {
        UserDirs::new()
            .map(|u| u.home_dir().join(rest))
            .unwrap_or_else(|| PathBuf::from(trimmed))
    } else if trimmed == "~" {
        UserDirs::new()
            .map(|u| u.home_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from(trimmed))
    } else {
        PathBuf::from(trimmed)
    };

    if trimmed.contains('/') || trimmed.contains('\\') {
        if !expanded.is_file() {
            return CliCheckStatus {
                available: false,
                resolved_path: None,
                detail: format!("File not found: {}", expanded.display()),
            };
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let is_exec = fs::metadata(&expanded)
                .map(|m| (m.permissions().mode() & 0o111) != 0)
                .unwrap_or(false);
            if !is_exec {
                return CliCheckStatus {
                    available: false,
                    resolved_path: Some(expanded),
                    detail: "File exists but is not executable (+x)".to_string(),
                };
            }
        }
        return CliCheckStatus {
            available: true,
            detail: expanded.to_string_lossy().into_owned(),
            resolved_path: Some(expanded),
        };
    }

    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    match which::which_in(trimmed, Some(enriched_path), &cwd) {
        Ok(found) => CliCheckStatus {
            available: true,
            detail: found.to_string_lossy().into_owned(),
            resolved_path: Some(found),
        },
        Err(_) => CliCheckStatus {
            available: false,
            resolved_path: None,
            detail: "Not found in PATH".to_string(),
        },
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliProbeResult {
    pub port: Option<u16>,
    pub url: Option<String>,
    pub detail: String,
}

fn trim_url_token(raw: &str) -> &str {
    raw.trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | ';' | ')' | ']' | '>' | '`'))
        .trim_end_matches('.')
}

/// Parses CLI `--help` output for default local URLs, listening ports, and base/prefix subpaths.
pub fn parse_help_for_port_and_url(help_text: &str) -> (Option<u16>, Option<String>) {
    let mut found_url: Option<String> = None;
    let mut found_port: Option<u16> = None;
    let mut found_subpath: Option<String> = None;

    for raw_line in help_text.lines() {
        let lower = raw_line.to_ascii_lowercase();

        for token in raw_line.split_whitespace() {
            let cleaned = trim_url_token(token);
            let cleaned_lower = cleaned.to_ascii_lowercase();
            if found_url.is_none()
                && (cleaned_lower.starts_with("http://localhost:")
                    || cleaned_lower.starts_with("http://127.0.0.1:")
                    || cleaned_lower.starts_with("https://localhost:")
                    || cleaned_lower.starts_with("https://127.0.0.1:")
                    || cleaned_lower.starts_with("http://0.0.0.0:"))
            {
                let normalized = cleaned
                    .replace("0.0.0.0", "localhost")
                    .replace("127.0.0.1", "localhost");
                if let Some(p) = crate::process_manager::extract_port_from_url(&normalized) {
                    found_port = found_port.or(Some(p));
                    found_url = Some(normalized);
                }
            }
        }

        if found_port.is_none() && lower.contains("port") {
            let markers = ["default:", "default=", "defaults to", "default is"];
            for marker in markers {
                if let Some(pos) = lower.find(marker) {
                    let after = &raw_line[pos + marker.len()..];
                    let digits: String = after
                        .trim_start()
                        .chars()
                        .skip_while(|c| !c.is_ascii_digit())
                        .take_while(|c| c.is_ascii_digit())
                        .collect();
                    if let Ok(p) = digits.parse::<u16>() {
                        if (80..=65535).contains(&p) {
                            found_port = Some(p);
                            break;
                        }
                    }
                }
            }
        }

        if found_subpath.is_none()
            && (lower.contains("--base-url")
                || lower.contains("--base-path")
                || lower.contains("--root-path")
                || lower.contains("--prefix"))
        {
            let markers = ["default:", "default=", "defaults to", "default is"];
            for marker in markers {
                if let Some(pos) = lower.find(marker) {
                    let after = raw_line[pos + marker.len()..].trim_start();
                    if let Some(tok) = after.split_whitespace().next() {
                        let cleaned = tok.trim_matches(|c: char| {
                            matches!(c, '"' | '\'' | ',' | ';' | ')' | ']' | '`')
                        });
                        if cleaned.starts_with('/') && cleaned.len() > 1 {
                            found_subpath = Some(cleaned.to_string());
                            break;
                        }
                    }
                }
            }
        }
    }

    if found_url.is_none() {
        if let (Some(port), Some(sub)) = (found_port, found_subpath) {
            found_url = Some(format!("http://localhost:{port}{sub}"));
        }
    }

    (found_port, found_url)
}

fn run_help_probe_once(exe: &Path, args: &[&str], enriched_path: &str) -> Option<String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    let mut cmd = Command::new(exe);
    cmd.args(args)
        .env("PATH", enriched_path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    crate::process_manager::apply_clean_env_to_command(&mut cmd, true, &[]);

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd.spawn().ok()?;
    let deadline = Instant::now() + Duration::from_millis(1500);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }

    let mut combined = String::new();
    if let Some(mut out) = child.stdout.take() {
        let mut buf = Vec::new();
        if out.read_to_end(&mut buf).is_ok() {
            combined.push_str(&String::from_utf8_lossy(&buf));
        }
    }
    if let Some(mut err) = child.stderr.take() {
        let mut buf = Vec::new();
        if err.read_to_end(&mut buf).is_ok() {
            if !combined.is_empty() {
                combined.push('\n');
            }
            combined.push_str(&String::from_utf8_lossy(&buf));
        }
    }
    if combined.trim().is_empty() {
        None
    } else {
        Some(combined)
    }
}

/// Safely detects a CLI command's default/overridden port and target URL without launching the daemon itself.
/// Checks CLI arg overrides -> live listening sockets -> fast `--help` output probe (1.5s timeout).
pub fn probe_cli_target(
    command: &str,
    extra_args: &[String],
    enriched_path: &str,
    live_ports: &[u16],
) -> CliProbeResult {
    let arg_port = crate::process_manager::extract_port_override_from_args(extra_args);
    let live_port = crate::process_manager::select_primary_http_port(live_ports, arg_port);

    let check = verify_cli_command(command, enriched_path);
    let mut help_port = None;
    let mut help_url = None;

    if check.available {
        if let Some(resolved) = &check.resolved_path {
            let subcmd = extra_args
                .first()
                .map(String::as_str)
                .filter(|s| !s.is_empty() && !s.starts_with('-'));

            if let Some(sub) = subcmd {
                if let Some(txt) = run_help_probe_once(resolved, &[sub, "--help"], enriched_path) {
                    let (p, u) = parse_help_for_port_and_url(&txt);
                    help_port = p;
                    help_url = u;
                }
            }
            if help_port.is_none() && help_url.is_none() {
                if let Some(txt) = run_help_probe_once(resolved, &["--help"], enriched_path) {
                    let (p, u) = parse_help_for_port_and_url(&txt);
                    help_port = p;
                    help_url = u;
                }
            }
        }
    } else if arg_port.is_none() && live_port.is_none() {
        return CliProbeResult {
            port: None,
            url: None,
            detail: check.detail,
        };
    }

    let final_port = arg_port.or(live_port).or(help_port);
    let final_url = match (help_url, final_port) {
        (Some(u), Some(p)) => Some(crate::process_manager::replace_url_port(&u, p)),
        (Some(u), None) => Some(u),
        (None, Some(p)) => Some(format!("http://localhost:{p}")),
        (None, None) => None,
    };

    let detail = match (final_port, &final_url) {
        (Some(p), Some(u)) if arg_port == Some(p) => {
            format!("Detected from CLI args: {u}")
        }
        (Some(p), Some(u)) if live_port == Some(p) => {
            format!("Detected from live process: {u}")
        }
        (Some(_), Some(u)) => format!("Detected from --help: {u}"),
        _ => "No default port or URL found in --help; you can enter it manually.".to_string(),
    };

    CliProbeResult {
        port: final_port,
        url: final_url,
        detail,
    }
}

fn find_executable_in_dir(dir: &Path, name: &str) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let candidates = [
        format!("{name}.cmd"),
        format!("{name}.exe"),
        format!("{name}.ps1"),
        name.to_string(),
    ];
    #[cfg(not(target_os = "windows"))]
    let candidates = [name.to_string()];

    for cand in candidates {
        let p = dir.join(&cand);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Default AppImage locations across Linux distributions.
pub fn default_appimage_folders() -> Vec<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        let Some(user) = UserDirs::new() else {
            return Vec::new();
        };
        let home = user.home_dir();
        let mut out = vec![
            home.join("Applications"),
            home.join("AppImages"),
            home.join(".local/bin"),
        ];
        if let Some(dl) = user.download_dir() {
            let dl_buf = dl.to_path_buf();
            if !out.contains(&dl_buf) {
                out.push(dl_buf);
            }
        }
        for cand in [home.join("Downloads"), home.join("Scaricati")] {
            if cand.is_dir() && !out.contains(&cand) {
                out.push(cand);
            }
        }
        if user.download_dir().is_none()
            && !out.contains(&home.join("Downloads"))
            && !out.contains(&home.join("Scaricati"))
        {
            out.push(home.join("Downloads"));
        }
        out
    }
    #[cfg(not(target_os = "linux"))]
    {
        Vec::new()
    }
}

/// Dedicated per-user Applications folder (`~/Applications`).
pub fn dedicated_applications_dir() -> PathBuf {
    UserDirs::new()
        .map(|u| u.home_dir().join("Applications"))
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join("Applications")))
        .unwrap_or_else(|| PathBuf::from("Applications"))
}

/// Candidate Downloads directories across Linux/macOS locales (XDG `download_dir`, `~/Downloads`, `~/Scaricati`).
pub fn download_candidate_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(user) = UserDirs::new() {
        if let Some(dl) = user.download_dir() {
            dirs.push(dl.to_path_buf());
        }
        let home = user.home_dir();
        dirs.push(home.join("Downloads"));
        dirs.push(home.join("Scaricati"));
    } else if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
        dirs.push(home.join("Downloads"));
        dirs.push(home.join("Scaricati"));
    }
    let mut seen = HashSet::new();
    dirs.retain(|p| seen.insert(p.clone()));
    dirs
}

/// Returns `true` if `path` resides inside any directory in `dirs`.
pub fn is_path_inside_any_dir(path: &Path, dirs: &[PathBuf]) -> bool {
    for dir in dirs {
        if path.starts_with(dir) {
            return true;
        }
        if let Ok(canon_dir) = fs::canonicalize(dir) {
            if let Ok(canon_path) = fs::canonicalize(path) {
                if canon_path.starts_with(&canon_dir) {
                    return true;
                }
            } else if let Some(parent) = path.parent() {
                if let Ok(canon_parent) = fs::canonicalize(parent) {
                    if canon_parent.starts_with(&canon_dir) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// Returns `true` when `path` is inside a recognized Downloads folder.
pub fn is_path_in_downloads_dir(path: &Path) -> bool {
    is_path_inside_any_dir(path, &download_candidate_dirs())
}

/// Default npm `_npx` cache directories across Linux, macOS & Windows.
pub fn default_npx_cache_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(val) = env::var_os("NPM_CONFIG_CACHE") {
        dirs.push(PathBuf::from(val).join("_npx"));
    }
    if let Some(user) = UserDirs::new() {
        dirs.push(user.home_dir().join(".npm").join("_npx"));
    }
    if let Some(base) = BaseDirs::new() {
        dirs.push(base.cache_dir().join("npm").join("_npx"));
        dirs.push(base.data_local_dir().join("npm-cache").join("_npx"));
    }
    let mut seen = HashSet::new();
    dirs.retain(|p| seen.insert(p.clone()));
    dirs
}

/// Default global `node_modules` directories for npm/pnpm/bun.
pub fn default_global_js_dirs() -> Vec<(PathBuf, JsRunnerKind)> {
    let mut dirs = Vec::new();
    let bin_dirs = collect_version_manager_bin_dirs();
    for (bin_dir, _hint) in &bin_dirs {
        // Standard `<prefix>/bin/../lib/node_modules`
        if let Some(prefix) = bin_dir.parent() {
            let nm = prefix.join("lib").join("node_modules");
            if nm.is_dir() {
                dirs.push((nm, JsRunnerKind::Npx));
            }
            let win_nm = prefix.join("node_modules");
            if win_nm.is_dir() {
                dirs.push((win_nm, JsRunnerKind::Npx));
            }
        }
        let local_nm = bin_dir.join("node_modules");
        if local_nm.is_dir() {
            dirs.push((local_nm, JsRunnerKind::Npx));
        }
    }
    if let Some(user) = UserDirs::new() {
        let bun_nm = user.home_dir().join(".bun/install/global/node_modules");
        if bun_nm.is_dir() {
            dirs.push((bun_nm, JsRunnerKind::Bunx));
        }
        for pnpm_rel in [
            ".local/share/pnpm/global/5/node_modules",
            "Library/pnpm/global/5/node_modules",
        ] {
            let pnpm_nm = user.home_dir().join(pnpm_rel);
            if pnpm_nm.is_dir() {
                dirs.push((pnpm_nm, JsRunnerKind::Pnpx));
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        for brew_nm in [
            "/opt/homebrew/lib/node_modules",
            "/usr/local/lib/node_modules",
        ] {
            let p = PathBuf::from(brew_nm);
            if p.is_dir() {
                dirs.push((p, JsRunnerKind::Npx));
            }
        }
    }
    let mut seen = HashSet::new();
    dirs.retain(|(p, _)| seen.insert(p.clone()));
    dirs
}

/// Scans an `_npx` cache directory (`<hash>/package.json`) and returns discovered apps.
pub fn scan_npx_cache_dir(npx_dir: &Path) -> Vec<ManagedApp> {
    let Ok(entries) = fs::read_dir(npx_dir) else {
        return Vec::new();
    };
    let mut apps = Vec::new();
    let mut seen_pkgs = HashSet::new();

    for entry in entries.flatten() {
        let hash_dir = entry.path();
        if !hash_dir.is_dir() {
            continue;
        }
        let pkg_json_path = hash_dir.join("package.json");
        let Ok(raw) = fs::read_to_string(&pkg_json_path) else {
            continue;
        };
        let Ok(parsed) = parse_package_json(&raw) else {
            continue;
        };

        for dep_name in parsed.dependencies.keys() {
            if !seen_pkgs.insert(dep_name.clone()) {
                continue;
            }
            let dep_pkg_json = hash_dir
                .join("node_modules")
                .join(dep_name)
                .join("package.json");
            let meta = fs::read_to_string(dep_pkg_json)
                .ok()
                .and_then(|s| parse_package_json(&s).ok());

            let description = meta
                .as_ref()
                .and_then(|m| m.description.clone())
                .unwrap_or_default();
            let binary_name = meta
                .as_ref()
                .and_then(|m| m.binaries.first().cloned())
                .or_else(|| Some(dep_name.rsplit('/').next().unwrap_or(dep_name).to_string()));

            let display = friendly_js_display_name(dep_name);
            apps.push(ManagedApp {
                id: format!("js:npx:{dep_name}"),
                name: display,
                description,
                kind: AppKind::JsRunner {
                    runner: JsRunnerKind::Npx,
                    package: dep_name.clone(),
                    version_spec: VersionSpec::Default,
                    extra_args: Vec::new(),
                    binary_name,
                    working_dir: None,
                },
                launcher: None,
                icon_path: None,
                update: UpdateConfig::default(),
                discovered_source: DiscoverySource::NpxCache,
                favorite: false,
                custom_port: None,
                custom_url: None,
                notes: String::new(),
                clean_library_env: None,
                custom_env_vars: Vec::new(),
                linux_png_icon_fallback: false,
            });
        }
    }

    apps
}

/// Scans a `node_modules` directory for globally installed CLI/GUI packages with a `bin` entry.
pub fn scan_global_js_dir(node_modules_dir: &Path, runner: JsRunnerKind) -> Vec<ManagedApp> {
    let Ok(entries) = fs::read_dir(node_modules_dir) else {
        return Vec::new();
    };
    let mut apps = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(folder_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if folder_name.starts_with('.') {
            continue;
        }
        if folder_name.starts_with('@') {
            if let Ok(scoped) = fs::read_dir(&path) {
                for sub in scoped.flatten() {
                    let sub_path = sub.path();
                    if sub_path.is_dir() {
                        if let Some(app) = read_global_pkg_dir(&sub_path, runner) {
                            apps.push(app);
                        }
                    }
                }
            }
        } else if let Some(app) = read_global_pkg_dir(&path, runner) {
            apps.push(app);
        }
    }

    apps
}

fn read_global_pkg_dir(pkg_dir: &Path, runner: JsRunnerKind) -> Option<ManagedApp> {
    let pkg_json = pkg_dir.join("package.json");
    let raw = fs::read_to_string(pkg_json).ok()?;
    let parsed = parse_package_json(&raw).ok()?;
    if parsed.binaries.is_empty() {
        return None;
    }
    let pkg_name = parsed.name?;
    // Skip npm/corepack itself to avoid cluttering user app list
    if matches!(pkg_name.as_str(), "npm" | "corepack") {
        return None;
    }
    Some(ManagedApp {
        id: format!("js:{}:{pkg_name}", runner.executable_name()),
        name: friendly_js_display_name(&pkg_name),
        description: parsed.description.unwrap_or_default(),
        kind: AppKind::JsRunner {
            runner,
            package: pkg_name,
            version_spec: VersionSpec::Default,
            extra_args: Vec::new(),
            binary_name: parsed.binaries.into_iter().next(),
            working_dir: None,
        },
        launcher: None,
        icon_path: None,
        update: UpdateConfig::default(),
        discovered_source: DiscoverySource::GlobalPackage,
        favorite: false,
        custom_port: None,
        custom_url: None,
        notes: String::new(),
        clean_library_env: None,
        custom_env_vars: Vec::new(),
        linux_png_icon_fallback: false,
    })
}

/// Packaging/installer internals filtered out from Python app discovery.
const INTERNAL_PIP_SCRIPTS: &[&str] = &[
    "pip",
    "pip3",
    "wheel",
    "setuptools",
    "pkg-resources",
    "virtualenv",
    "pipx",
    "uv",
    "uvx",
    "easy_install",
    "normalizer",
    "chardetect",
];

fn normalize_pep503_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut prev_dash = false;
    for ch in name.trim().chars() {
        if ch == '-' || ch == '_' || ch == '.' {
            if !prev_dash && !out.is_empty() {
                out.push('-');
                prev_dash = true;
            }
        } else {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

fn is_internal_pip_script(script_name: &str) -> bool {
    let lower = script_name.trim().to_ascii_lowercase();
    let base = lower
        .strip_suffix(".exe")
        .or_else(|| lower.strip_suffix(".cmd"))
        .or_else(|| lower.strip_suffix(".bat"))
        .unwrap_or(lower.as_str());
    INTERNAL_PIP_SCRIPTS.contains(&base)
        || base.starts_with("pip3.")
        || base.starts_with("pip2.")
        || base.starts_with("easy_install-")
}

/// Parses RFC 822 header fields (`Name`, `Version`, `Summary`) from a `.dist-info/METADATA` file.
fn parse_dist_info_metadata(content: &str) -> (Option<String>, Option<String>, Option<String>) {
    let mut name = None;
    let mut version = None;
    let mut summary = None;

    for raw_line in content.lines() {
        let line = raw_line.trim_end_matches('\r');
        // Blank line terminates metadata headers before the long description body
        if line.is_empty() {
            break;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            continue;
        }
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let val = v.trim();
        if val.is_empty() {
            continue;
        }
        match k.trim().to_ascii_lowercase().as_str() {
            "name" if name.is_none() => name = Some(val.to_string()),
            "version" if version.is_none() => version = Some(val.to_string()),
            "summary" if summary.is_none() => summary = Some(val.to_string()),
            _ => {}
        }
    }

    (name, version, summary)
}

/// Parses `[gui_scripts]` and `[console_scripts]` entries from a `.dist-info/entry_points.txt` file.
fn parse_entry_points_txt(content: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut current_is_gui: Option<bool> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            current_is_gui = match section.as_str() {
                "gui_scripts" => Some(true),
                "console_scripts" => Some(false),
                _ => None,
            };
            continue;
        }
        if let Some(is_gui) = current_is_gui {
            if let Some((name_raw, _target)) = line.split_once('=') {
                let script_name = name_raw.trim();
                if !script_name.is_empty() {
                    out.push((script_name.to_string(), is_gui));
                }
            }
        }
    }

    out
}

fn find_pip_executable_in_dir(dir: &Path, name: &str) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let candidates = [
        format!("{name}.exe"),
        format!("{name}.cmd"),
        format!("{name}.bat"),
        name.to_string(),
    ];
    #[cfg(not(target_os = "windows"))]
    let candidates = [name.to_string()];

    for cand in candidates {
        let p = dir.join(&cand);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn is_site_or_dist_packages_dir(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n == "site-packages" || n == "dist-packages")
}

fn find_python_pkg_dirs_under_lib(lib_dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(lib_dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.starts_with("python") {
            continue;
        }
        for sub in ["site-packages", "dist-packages"] {
            let sp = p.join(sub);
            if sp.is_dir() {
                out.push(sp);
            }
        }
    }
    out
}

fn find_venv_site_packages_and_bin(root: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut pairs = Vec::new();

    // Unix layout: <root>/lib/python*/{site,dist}-packages + <root>/bin
    let unix_bin = root.join("bin");
    if unix_bin.is_dir() {
        for lib_name in ["lib", "lib64"] {
            for sp in find_python_pkg_dirs_under_lib(&root.join(lib_name)) {
                pairs.push((sp, unix_bin.clone()));
            }
        }
    }

    // Windows layout: <root>/Lib/site-packages + <root>/Scripts
    let win_scripts = root.join("Scripts");
    if win_scripts.is_dir() {
        for sp_rel in ["Lib/site-packages", "lib/site-packages"] {
            let sp = root.join(sp_rel);
            if sp.is_dir() {
                pairs.push((sp, win_scripts.clone()));
            }
        }
    }

    pairs
}

fn scan_dist_info_dir(
    site_packages: &Path,
    scripts_dir: &Path,
    installer: PipInstallerKind,
    allowed_packages: Option<&HashSet<String>>,
    allowed_apps: Option<&HashSet<String>>,
    fallback_exe_map: Option<&HashMap<String, PathBuf>>,
) -> Vec<ManagedApp> {
    let Ok(entries) = fs::read_dir(site_packages) else {
        return Vec::new();
    };
    let mut apps = Vec::new();

    for entry in entries.flatten() {
        let dist_dir = entry.path();
        if !dist_dir.is_dir() {
            continue;
        }
        let Some(fname) = dist_dir.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !fname.ends_with(".dist-info") {
            continue;
        }

        let entry_points_path = dist_dir.join("entry_points.txt");
        let Ok(ep_raw) = fs::read_to_string(&entry_points_path) else {
            continue;
        };
        let scripts = parse_entry_points_txt(&ep_raw);
        if scripts.is_empty() {
            continue;
        }

        let meta_raw = fs::read_to_string(dist_dir.join("METADATA")).unwrap_or_default();
        let (meta_name, meta_version, meta_summary) = parse_dist_info_metadata(&meta_raw);
        let fallback_pkg_name = fname
            .strip_suffix(".dist-info")
            .and_then(|s| s.split_once('-').map(|(n, _)| n))
            .unwrap_or(fname)
            .to_string();
        let pkg_name = meta_name.unwrap_or(fallback_pkg_name);
        let norm_pkg = normalize_pep503_name(&pkg_name);

        if let Some(allowed) = allowed_packages {
            if !allowed.contains(&norm_pkg) {
                continue;
            }
        }

        let description = match (meta_summary, meta_version) {
            (Some(sum), Some(ver)) => format!("{sum} (v{ver})"),
            (Some(sum), None) => sum,
            (None, Some(ver)) => {
                format!(
                    "Python package {pkg_name} {ver} ({})",
                    installer.display_name()
                )
            }
            (None, None) => format!("Python package {pkg_name} ({})", installer.display_name()),
        };

        for (script_name, _is_gui) in scripts {
            if is_internal_pip_script(&script_name) {
                continue;
            }
            if let Some(allowed) = allowed_apps {
                if !allowed.is_empty() && !allowed.contains(&script_name) {
                    continue;
                }
            }

            let exe_path = find_pip_executable_in_dir(scripts_dir, &script_name).or_else(|| {
                fallback_exe_map
                    .and_then(|m| m.get(&script_name))
                    .filter(|p| p.is_file())
                    .cloned()
            });
            let Some(executable) = exe_path else {
                continue;
            };

            apps.push(ManagedApp {
                id: format!("pip:{}:{}", installer.as_str(), slugify(&script_name)),
                name: friendly_js_display_name(&script_name),
                description: description.clone(),
                kind: AppKind::PipApp {
                    package: pkg_name.clone(),
                    executable,
                    installer,
                    extra_args: Vec::new(),
                    working_dir: None,
                    run_in_terminal: false,
                },
                launcher: None,
                icon_path: None,
                update: UpdateConfig::default(),
                discovered_source: DiscoverySource::PipPackage,
                favorite: false,
                custom_port: None,
                custom_url: None,
                notes: String::new(),
                clean_library_env: None,
                custom_env_vars: Vec::new(),
                linux_png_icon_fallback: false,
            });
        }
    }

    apps
}

fn scan_pipx_venv(venv_dir: &Path) -> Vec<ManagedApp> {
    let mut allowed_packages = HashSet::new();
    let mut allowed_apps = HashSet::new();
    let mut fallback_exe_map = HashMap::new();

    let meta_path = venv_dir.join("pipx_metadata.json");
    if let Ok(raw) = fs::read_to_string(&meta_path) {
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            if let Some(main_pkg) = val.get("main_package").and_then(Value::as_object) {
                if let Some(pkg) = main_pkg.get("package").and_then(Value::as_str) {
                    let norm = normalize_pep503_name(pkg);
                    if !norm.is_empty() {
                        allowed_packages.insert(norm);
                    }
                }
                if let Some(apps_arr) = main_pkg.get("apps").and_then(Value::as_array) {
                    for a in apps_arr.iter().filter_map(Value::as_str) {
                        let trimmed = a.trim();
                        if !trimmed.is_empty() {
                            allowed_apps.insert(trimmed.to_string());
                        }
                    }
                }
                if let Some(paths_arr) = main_pkg.get("app_paths").and_then(Value::as_array) {
                    for p in paths_arr.iter().filter_map(Value::as_str) {
                        let pb = PathBuf::from(p);
                        if let Some(name) = pb.file_name().and_then(|n| n.to_str()) {
                            fallback_exe_map.insert(name.to_string(), pb);
                        }
                    }
                }
            }
        }
    }

    if allowed_packages.is_empty() {
        if let Some(dir_name) = venv_dir.file_name().and_then(|n| n.to_str()) {
            let norm = normalize_pep503_name(dir_name);
            if !norm.is_empty() {
                allowed_packages.insert(norm);
            }
        }
    }

    let pkg_filter = (!allowed_packages.is_empty()).then_some(&allowed_packages);
    let app_filter = (!allowed_apps.is_empty()).then_some(&allowed_apps);

    let mut out = Vec::new();
    for (sp, bin_dir) in find_venv_site_packages_and_bin(venv_dir) {
        out.extend(scan_dist_info_dir(
            &sp,
            &bin_dir,
            PipInstallerKind::Pipx,
            pkg_filter,
            app_filter,
            Some(&fallback_exe_map),
        ));
    }
    out
}

fn scan_uv_tool_dir(tool_dir: &Path) -> Vec<ManagedApp> {
    let mut allowed_packages = HashSet::new();
    let mut allowed_apps = HashSet::new();
    let mut fallback_exe_map = HashMap::new();

    let receipt_path = tool_dir.join("uv-receipt.toml");
    if let Ok(raw) = fs::read_to_string(&receipt_path) {
        if let Ok(val) = toml::from_str::<toml::Value>(&raw) {
            if let Some(tool_tbl) = val.get("tool").and_then(toml::Value::as_table) {
                if let Some(reqs) = tool_tbl.get("requirements").and_then(toml::Value::as_array) {
                    for req in reqs {
                        let maybe_name = req
                            .as_table()
                            .and_then(|t| t.get("name"))
                            .and_then(toml::Value::as_str)
                            .or_else(|| req.as_str());
                        if let Some(name) = maybe_name {
                            let norm = normalize_pep503_name(name);
                            if !norm.is_empty() {
                                allowed_packages.insert(norm);
                            }
                        }
                    }
                }
                if let Some(eps) = tool_tbl.get("entrypoints").and_then(toml::Value::as_array) {
                    for ep in eps {
                        if let Some(ep_tbl) = ep.as_table() {
                            if let Some(ep_name) = ep_tbl.get("name").and_then(toml::Value::as_str)
                            {
                                let trimmed = ep_name.trim();
                                if !trimmed.is_empty() {
                                    allowed_apps.insert(trimmed.to_string());
                                    if let Some(inst) = ep_tbl
                                        .get("install-path")
                                        .or_else(|| ep_tbl.get("install_path"))
                                        .and_then(toml::Value::as_str)
                                    {
                                        fallback_exe_map
                                            .insert(trimmed.to_string(), PathBuf::from(inst));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if allowed_packages.is_empty() {
        if let Some(dir_name) = tool_dir.file_name().and_then(|n| n.to_str()) {
            let norm = normalize_pep503_name(dir_name);
            if !norm.is_empty() {
                allowed_packages.insert(norm);
            }
        }
    }

    let pkg_filter = (!allowed_packages.is_empty()).then_some(&allowed_packages);
    let app_filter = (!allowed_apps.is_empty()).then_some(&allowed_apps);

    let mut out = Vec::new();
    for (sp, bin_dir) in find_venv_site_packages_and_bin(tool_dir) {
        out.extend(scan_dist_info_dir(
            &sp,
            &bin_dir,
            PipInstallerKind::UvTool,
            pkg_filter,
            app_filter,
            Some(&fallback_exe_map),
        ));
    }
    out
}

fn scan_extra_pip_dir(dir: &Path) -> Vec<ManagedApp> {
    if !dir.is_dir() {
        return Vec::new();
    }

    // Check if directory itself is a pipx venv or uv tool dir
    if dir.join("pipx_metadata.json").is_file() {
        return scan_pipx_venv(dir);
    }
    if dir.join("uv-receipt.toml").is_file() {
        return scan_uv_tool_dir(dir);
    }

    // Case 1: venv root with lib/python*/site-packages (or Lib/site-packages) + bin/ (or Scripts/)
    let pairs = find_venv_site_packages_and_bin(dir);
    if !pairs.is_empty() {
        let mut out = Vec::new();
        for (sp, bin_dir) in pairs {
            out.extend(scan_dist_info_dir(
                &sp,
                &bin_dir,
                PipInstallerKind::Venv,
                None,
                None,
                None,
            ));
        }
        return out;
    }

    // Case 2: site-packages / dist-packages dir directly
    if is_site_or_dist_packages_dir(dir) {
        let mut candidates = Vec::new();
        if let Some(p1) = dir.parent() {
            candidates.push(p1.join("bin"));
            candidates.push(p1.join("Scripts"));
            if let Some(p2) = p1.parent() {
                candidates.push(p2.join("bin"));
                candidates.push(p2.join("Scripts"));
                if let Some(p3) = p2.parent() {
                    candidates.push(p3.join("bin"));
                    candidates.push(p3.join("Scripts"));
                }
            }
        }
        if let Some(user) = UserDirs::new() {
            candidates.push(user.home_dir().join(".local").join("bin"));
        }
        if let Some(scripts_dir) = candidates.into_iter().find(|c| c.is_dir()) {
            return scan_dist_info_dir(dir, &scripts_dir, PipInstallerKind::Venv, None, None, None);
        }
        return Vec::new();
    }

    // Case 3: bin / Scripts dir -> look for sibling site-packages under parent
    if dir
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("bin") || n.eq_ignore_ascii_case("Scripts"))
    {
        if let Some(parent) = dir.parent() {
            let mut out = Vec::new();
            for (sp, bin_dir) in find_venv_site_packages_and_bin(parent) {
                if bin_dir == dir {
                    out.extend(scan_dist_info_dir(
                        &sp,
                        dir,
                        PipInstallerKind::Venv,
                        None,
                        None,
                        None,
                    ));
                }
            }
            return out;
        }
    }

    Vec::new()
}

/// Pure-Rust discovery of Python CLI/GUI apps installed via `pip`, `pipx`, `uv tool`, `pyenv`, or custom venv dirs.
/// Spawns zero subprocesses and skips `/usr/lib/python3/dist-packages` to avoid system distro noise.
pub fn scan_pip_apps(extra_pip_dirs: &[PathBuf]) -> Vec<ManagedApp> {
    let mut apps = Vec::new();
    let home = UserDirs::new().map(|u| u.home_dir().to_path_buf());

    // 1. User pip site-packages ↔ scripts dir
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    if let Some(h) = &home {
        #[cfg(target_os = "linux")]
        {
            let local_bin = h.join(".local").join("bin");
            if local_bin.is_dir() {
                for sp in find_python_pkg_dirs_under_lib(&h.join(".local").join("lib")) {
                    apps.extend(scan_dist_info_dir(
                        &sp,
                        &local_bin,
                        PipInstallerKind::Pip,
                        None,
                        None,
                        None,
                    ));
                }
            }
        }
        #[cfg(target_os = "macos")]
        {
            for ver_dir in sorted_child_dirs_desc(&h.join("Library").join("Python")) {
                let bin = ver_dir.join("bin");
                let sp = ver_dir.join("lib").join("python").join("site-packages");
                if bin.is_dir() && sp.is_dir() {
                    apps.extend(scan_dist_info_dir(
                        &sp,
                        &bin,
                        PipInstallerKind::Pip,
                        None,
                        None,
                        None,
                    ));
                }
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = env::var_os("APPDATA").map(PathBuf::from) {
            for ver_dir in sorted_child_dirs_desc(&appdata.join("Python")) {
                let scripts = ver_dir.join("Scripts");
                let sp = ver_dir.join("site-packages");
                if scripts.is_dir() && sp.is_dir() {
                    apps.extend(scan_dist_info_dir(
                        &sp,
                        &scripts,
                        PipInstallerKind::Pip,
                        None,
                        None,
                        None,
                    ));
                }
            }
        }
        if let Some(local) = env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            for ver_dir in sorted_child_dirs_desc(&local.join("Programs").join("Python")) {
                let scripts = ver_dir.join("Scripts");
                let sp = ver_dir.join("Lib").join("site-packages");
                if scripts.is_dir() && sp.is_dir() {
                    apps.extend(scan_dist_info_dir(
                        &sp,
                        &scripts,
                        PipInstallerKind::Pip,
                        None,
                        None,
                        None,
                    ));
                }
            }
        }
    }

    // 2. pipx venvs (reading pipx_metadata.json to skip transitive dependencies)
    let mut pipx_venvs_dirs = Vec::new();
    if let Some(pipx_home) = env::var_os("PIPX_HOME") {
        pipx_venvs_dirs.push(PathBuf::from(pipx_home).join("venvs"));
    }
    if let Some(h) = &home {
        pipx_venvs_dirs.push(h.join(".local/pipx/venvs"));
        pipx_venvs_dirs.push(h.join(".local/share/pipx/venvs"));
        #[cfg(target_os = "macos")]
        pipx_venvs_dirs.push(h.join("Library/Application Support/pipx/venvs"));
    }
    #[cfg(not(target_os = "windows"))]
    pipx_venvs_dirs.push(PathBuf::from("/opt/pipx/venvs"));
    #[cfg(target_os = "windows")]
    if let Some(local) = env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        pipx_venvs_dirs.push(local.join("pipx").join("venvs"));
    }
    let mut seen_pipx_roots = HashSet::new();
    for venvs_root in pipx_venvs_dirs {
        if !venvs_root.is_dir() || !seen_pipx_roots.insert(venvs_root.clone()) {
            continue;
        }
        for venv_dir in sorted_child_dirs_desc(&venvs_root) {
            apps.extend(scan_pipx_venv(&venv_dir));
        }
    }

    // 3. uv tools (reading uv-receipt.toml)
    let mut uv_tool_dirs = Vec::new();
    if let Some(uv_dir) = env::var_os("UV_TOOL_DIR") {
        uv_tool_dirs.push(PathBuf::from(uv_dir));
    }
    if let Some(h) = &home {
        uv_tool_dirs.push(h.join(".local/share/uv/tools"));
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = env::var_os("APPDATA").map(PathBuf::from) {
            uv_tool_dirs.push(appdata.join("uv").join("tools"));
        }
        if let Some(local) = env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            uv_tool_dirs.push(local.join("uv").join("tools"));
        }
    }
    let mut seen_uv_roots = HashSet::new();
    for tools_root in uv_tool_dirs {
        if !tools_root.is_dir() || !seen_uv_roots.insert(tools_root.clone()) {
            continue;
        }
        for tool_dir in sorted_child_dirs_desc(&tools_root) {
            apps.extend(scan_uv_tool_dir(&tool_dir));
        }
    }

    // 4. pyenv versions & /usr/local (skip /usr/lib/python3/dist-packages!)
    #[cfg(not(target_os = "windows"))]
    {
        let mut pyenv_roots = Vec::new();
        if let Some(py_env) = env::var_os("PYENV_ROOT") {
            pyenv_roots.push(PathBuf::from(py_env));
        }
        if let Some(h) = &home {
            pyenv_roots.push(h.join(".pyenv"));
        }
        for root in pyenv_roots {
            for ver_dir in sorted_child_dirs_desc(&root.join("versions")) {
                for (sp, bin_dir) in find_venv_site_packages_and_bin(&ver_dir) {
                    apps.extend(scan_dist_info_dir(
                        &sp,
                        &bin_dir,
                        PipInstallerKind::Pip,
                        None,
                        None,
                        None,
                    ));
                }
            }
        }

        let usr_local_bin = PathBuf::from("/usr/local/bin");
        if usr_local_bin.is_dir() {
            for sp in find_python_pkg_dirs_under_lib(Path::new("/usr/local/lib")) {
                apps.extend(scan_dist_info_dir(
                    &sp,
                    &usr_local_bin,
                    PipInstallerKind::Pip,
                    None,
                    None,
                    None,
                ));
            }
        }
    }

    // 5. User-configured extra_pip_dirs
    for extra_dir in extra_pip_dirs {
        apps.extend(scan_extra_pip_dir(extra_dir));
    }

    // Deduplicate by ID and canonical executable path
    let mut seen_ids = HashSet::new();
    let mut seen_exes = HashSet::new();
    apps.retain(|app| {
        if !seen_ids.insert(app.id.clone()) {
            return false;
        }
        if let AppKind::PipApp { executable, .. } = &app.kind {
            let canon = fs::canonicalize(executable).unwrap_or_else(|_| executable.clone());
            if !seen_exes.insert(canon) {
                return false;
            }
        }
        true
    });

    apps
}

fn build_appimage_entry(path: PathBuf) -> Option<ManagedApp> {
    if !path.is_file() {
        return None;
    }
    let is_appimage = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("appimage"));
    if !is_appimage {
        return None;
    }
    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("AppImage");
    let display_name = clean_appimage_display_name(filename);
    let id = format!("appimage:{}", slugify(filename));
    let fname_lower = filename.to_ascii_lowercase();
    let update = if fname_lower.starts_with("simpleappmanager")
        || fname_lower.starts_with("simple-app-manager")
    {
        UpdateConfig {
            update_url: Some(crate::updater::SELF_UPDATE_REPO_URL.to_string()),
            ..UpdateConfig::default()
        }
    } else {
        UpdateConfig::default()
    };

    Some(ManagedApp {
        id,
        name: display_name,
        description: format!("AppImage ({})", path.display()),
        kind: AppKind::AppImage {
            path,
            extra_args: Vec::new(),
            working_dir: None,
        },
        launcher: None,
        icon_path: None,
        update,
        discovered_source: DiscoverySource::AppImageFolder,
        favorite: false,
        custom_port: None,
        custom_url: None,
        notes: String::new(),
        clean_library_env: None,
        custom_env_vars: Vec::new(),
        linux_png_icon_fallback: false,
    })
}

/// Scans configured AppImage folders up to depth 2 for `.AppImage` files.
pub fn scan_appimage_folders(folders: &[PathBuf]) -> Vec<ManagedApp> {
    let mut apps = Vec::new();
    let mut seen_paths = HashSet::new();

    for folder in folders {
        if !folder.is_dir() {
            continue;
        }
        for entry in WalkDir::new(folder)
            .max_depth(2)
            .follow_links(true)
            .into_iter()
            .flatten()
        {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let is_appimage = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("appimage"));
            if !is_appimage {
                continue;
            }
            let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
            if !seen_paths.insert(canonical) {
                continue;
            }
            if let Some(app) = build_appimage_entry(path.to_path_buf()) {
                apps.push(app);
            }
        }
    }

    apps
}

/// Discovers already-running `.AppImage` files on Linux by inspecting `/proc/<pid>/exe` and (only when mounted/AppImage) `/proc/<pid>/environ`.
#[cfg(target_os = "linux")]
pub fn scan_running_appimages() -> Vec<ManagedApp> {
    let mut apps = Vec::new();
    let mut seen_paths = HashSet::new();
    let Ok(proc_entries) = fs::read_dir("/proc") else {
        return apps;
    };

    for entry in proc_entries.flatten() {
        let fname = entry.file_name();
        let pid_str = fname.to_string_lossy();
        if pid_str.is_empty() || !pid_str.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let proc_dir = entry.path();
        let Ok(exe_target) = fs::read_link(proc_dir.join("exe")) else {
            continue;
        };
        let exe_str = exe_target.to_string_lossy();
        if !exe_str.contains("/tmp/.mount_") && !exe_str.to_ascii_lowercase().contains("appimage") {
            continue;
        }
        let Ok(raw_env) = fs::read(proc_dir.join("environ")) else {
            continue;
        };
        let Some(raw_path) = raw_env.split(|&b| b == 0).find_map(|slice| {
            let entry_str = std::str::from_utf8(slice).ok()?;
            entry_str.strip_prefix("APPIMAGE=")
        }) else {
            continue;
        };
        let trimmed = raw_path.trim();
        if trimmed.is_empty() {
            continue;
        }
        let path = PathBuf::from(trimmed);
        if !path.is_file() {
            continue;
        }
        let canonical = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if !seen_paths.insert(canonical) {
            continue;
        }
        if let Some(app) = build_appimage_entry(path) {
            apps.push(app);
        }
    }

    apps
}

/// Strips Freedesktop Exec field codes (`%u`, `%U`, `%f`, `%F`, `%i`, `%c`, `%k`, etc.) cleanly.
pub fn strip_desktop_field_codes(exec: &str) -> String {
    let tokens = shlex::split(exec.trim()).unwrap_or_else(|| {
        exec.split_whitespace()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
    });
    let filtered: Vec<String> = tokens
        .into_iter()
        .filter(|tok| {
            !matches!(
                tok.as_str(),
                "%u" | "%U"
                    | "%f"
                    | "%F"
                    | "%i"
                    | "%c"
                    | "%k"
                    | "%d"
                    | "%D"
                    | "%n"
                    | "%N"
                    | "%v"
                    | "%m"
            )
        })
        .collect();
    shlex::try_join(filtered.iter().map(String::as_str)).unwrap_or_else(|_| filtered.join(" "))
}

/// Lazily scans OS system desktop applications for interactive sequence pickers (never runs during background polls).
pub fn scan_system_desktop_apps() -> Vec<SystemDesktopApp> {
    let mut results = Vec::new();
    let mut seen_names = HashSet::new();

    #[cfg(target_os = "linux")]
    {
        let mut dirs = vec![
            PathBuf::from("/usr/share/applications"),
            PathBuf::from("/usr/local/share/applications"),
            PathBuf::from("/var/lib/flatpak/exports/share/applications"),
        ];
        if let Some(base) = BaseDirs::new() {
            dirs.push(base.data_local_dir().join("applications"));
        } else if let Some(user) = UserDirs::new() {
            dirs.push(user.home_dir().join(".local/share/applications"));
        }

        for dir in dirs {
            if !dir.is_dir() {
                continue;
            }
            for entry in WalkDir::new(dir)
                .max_depth(2)
                .follow_links(true)
                .into_iter()
                .flatten()
            {
                let path = entry.path();
                if !path.is_file()
                    || !path
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("desktop"))
                {
                    continue;
                }
                let Ok(content) = fs::read_to_string(path) else {
                    continue;
                };
                if let Some(app) = parse_system_desktop_entry(path, &content) {
                    let key = app.name.to_ascii_lowercase();
                    if seen_names.insert(key) {
                        results.push(app);
                    }
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        let mut app_dirs = vec![PathBuf::from("/Applications")];
        if let Some(user) = UserDirs::new() {
            app_dirs.push(user.home_dir().join("Applications"));
        }
        for dir in app_dirs {
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_dir()
                    || !p
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("app"))
                {
                    continue;
                }
                let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                let name = stem.to_string();
                let key = name.to_ascii_lowercase();
                if seen_names.insert(key) {
                    results.push(SystemDesktopApp {
                        name,
                        exec: p.to_string_lossy().into_owned(),
                        desktop_file: Some(p),
                        comment: "macOS .app".to_string(),
                    });
                }
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        let mut start_dirs = Vec::new();
        if let Some(pd) = env::var_os("ProgramData") {
            start_dirs.push(PathBuf::from(pd).join("Microsoft/Windows/Start Menu/Programs"));
        }
        if let Some(base) = BaseDirs::new() {
            start_dirs.push(
                base.data_dir()
                    .join("Microsoft/Windows/Start Menu/Programs"),
            );
        }
        for dir in start_dirs {
            if !dir.is_dir() {
                continue;
            }
            for entry in WalkDir::new(dir).max_depth(3).into_iter().flatten() {
                let p = entry.path();
                if !p.is_file()
                    || !p
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
                {
                    continue;
                }
                let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                let name = stem.to_string();
                let key = name.to_ascii_lowercase();
                if seen_names.insert(key) {
                    results.push(SystemDesktopApp {
                        name,
                        exec: p.to_string_lossy().into_owned(),
                        desktop_file: Some(p.to_path_buf()),
                        comment: "Windows Start Menu Shortcut".to_string(),
                    });
                }
            }
        }
    }

    let _ = &mut seen_names;
    results.sort_by_key(|a| a.name.to_lowercase());
    results
}

#[cfg(target_os = "linux")]
fn parse_system_desktop_entry(path: &Path, content: &str) -> Option<SystemDesktopApp> {
    let mut in_main = false;
    let mut is_app = false;
    let mut skip = false;
    let mut name: Option<String> = None;
    let mut exec: Option<String> = None;
    let mut comment = String::new();

    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_main = line == "[Desktop Entry]";
            continue;
        }
        if !in_main {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if key.contains('[') {
            continue;
        }
        match key {
            "Type" => is_app = val.eq_ignore_ascii_case("Application"),
            "NoDisplay" | "Hidden" => {
                if val.eq_ignore_ascii_case("true") {
                    skip = true;
                }
            }
            "Name" if !val.is_empty() => name = Some(val.to_string()),
            "Exec" if !val.is_empty() => exec = Some(val.to_string()),
            "Comment" => comment = val.to_string(),
            _ => {}
        }
    }

    if !is_app || skip {
        return None;
    }
    let name = name?;
    let cleaned_exec = strip_desktop_field_codes(&exec?);
    if cleaned_exec.is_empty() {
        return None;
    }

    Some(SystemDesktopApp {
        name,
        exec: cleaned_exec,
        desktop_file: Some(path.to_path_buf()),
        comment,
    })
}

/// Derives a friendly display title from an AppImage filename.
pub fn clean_appimage_display_name(filename: &str) -> String {
    let stem = match filename.rsplit_once('.') {
        Some((base, ext)) if ext.eq_ignore_ascii_case("appimage") => base,
        _ => filename,
    };

    let tokens: Vec<&str> = stem.split(['-', '_']).collect();
    let mut kept = Vec::new();
    for tok in tokens {
        let lower = tok.to_ascii_lowercase();
        let is_arch = matches!(
            lower.as_str(),
            "x86"
                | "x86_64"
                | "amd64"
                | "arm64"
                | "aarch64"
                | "linux"
                | "x64"
                | "i386"
                | "i686"
                | "armv7"
                | "armv7l"
                | "linux64"
                | "gnu"
                | "musl"
                | "portable"
        );
        let stripped_v = tok.trim_start_matches(['v', 'V']);
        let is_dot_version = !stripped_v.is_empty()
            && stripped_v
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit())
            && stripped_v.contains('.');
        let is_v_num = (tok.starts_with('v') || tok.starts_with('V'))
            && tok.len() > 1
            && tok[1..].chars().all(|c| c.is_ascii_digit());

        if (is_arch || is_dot_version || is_v_num) && !kept.is_empty() {
            break;
        }
        kept.push(tok);
    }

    let joined = kept.join(" ").trim().to_string();
    if joined.is_empty() {
        stem.to_string()
    } else {
        joined
    }
}

/// Computes the canonical `<slug>.AppImage` filename from a display name or fallback filename.
/// Examples:
/// - `canonical_appimage_filename("", "applicazione-1.0.3-x86.appimage")` -> `"applicazione.AppImage"`
/// - `canonical_appimage_filename("LM Studio", "fallback.AppImage")` -> `"lm-studio.AppImage"`
pub fn canonical_appimage_filename(display_name: &str, fallback_filename: &str) -> String {
    let source = if !display_name.trim().is_empty() {
        display_name.trim()
    } else {
        fallback_filename.trim()
    };
    let cleaned = clean_appimage_display_name(source);
    let slug = slugify(&cleaned);
    format!("{slug}.AppImage")
}

pub fn friendly_js_display_name(pkg: &str) -> String {
    let raw = pkg.rsplit('/').next().unwrap_or(pkg);
    raw.split(['-', '_'])
        .filter(|s| !s.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_default_generated_name(app: &ManagedApp) -> bool {
    match &app.kind {
        AppKind::JsRunner {
            package,
            binary_name,
            ..
        } => {
            app.name == friendly_js_display_name(package)
                || binary_name.as_deref().is_some_and(|b| {
                    app.name.eq_ignore_ascii_case(b)
                        || app.name.eq_ignore_ascii_case(&friendly_js_display_name(b))
                })
        }
        AppKind::PipApp { executable, .. } => executable
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|stem| {
                app.name.eq_ignore_ascii_case(stem)
                    || app
                        .name
                        .eq_ignore_ascii_case(&friendly_js_display_name(stem))
            }),
        AppKind::AppImage { path, .. } => path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|f| app.name == clean_appimage_display_name(f)),
        AppKind::CliCommand { .. } => false,
    }
}

fn find_matching_app_index(
    result: &[ManagedApp],
    by_id: &HashMap<String, usize>,
    cand: &ManagedApp,
) -> Option<usize> {
    if let Some(&idx) = by_id.get(&cand.id) {
        return Some(idx);
    }

    match &cand.kind {
        AppKind::JsRunner {
            runner: cand_runner,
            package: cand_pkg,
            ..
        } => {
            let norm_cand = strip_explicit_version(cand_pkg.trim());
            if let Some(idx) = result.iter().position(|existing| {
                matches!(
                    &existing.kind,
                    AppKind::JsRunner { runner, package, .. }
                        if runner == cand_runner
                            && strip_explicit_version(package.trim()).eq_ignore_ascii_case(norm_cand)
                )
            }) {
                return Some(idx);
            }
        }
        AppKind::PipApp {
            executable: cand_exe,
            ..
        } => {
            let cand_canon = fs::canonicalize(cand_exe).ok();
            if let Some(idx) = result.iter().position(|existing| match &existing.kind {
                AppKind::PipApp { executable, .. } => {
                    executable == cand_exe
                        || (cand_canon.is_some() && fs::canonicalize(executable).ok() == cand_canon)
                }
                _ => false,
            }) {
                return Some(idx);
            }
        }
        AppKind::AppImage {
            path: cand_path, ..
        } => {
            let cand_canon = fs::canonicalize(cand_path).ok();
            if let Some(idx) = result.iter().position(|existing| match &existing.kind {
                AppKind::AppImage { path, .. } => {
                    path == cand_path
                        || (cand_canon.is_some() && fs::canonicalize(path).ok() == cand_canon)
                }
                _ => false,
            }) {
                return Some(idx);
            }
        }
        AppKind::CliCommand {
            command: cand_cmd,
            extra_args: cand_args,
            ..
        } => {
            if let Some(idx) = result.iter().position(|existing| {
                matches!(
                    &existing.kind,
                    AppKind::CliCommand { command, extra_args, .. }
                        if command.trim().eq_ignore_ascii_case(cand_cmd.trim())
                            && extra_args == cand_args
                )
            }) {
                return Some(idx);
            }
        }
    }

    if let Some(cand_df) = cand.launcher.as_ref().and_then(|l| l.desktop_file.as_ref()) {
        if let Some(idx) = result.iter().position(|existing| {
            existing
                .launcher
                .as_ref()
                .and_then(|l| l.desktop_file.as_ref())
                == Some(cand_df)
        }) {
            return Some(idx);
        }
    }

    None
}

fn apply_detected_launcher_info(app: &mut ManagedApp, detected: LauncherInfo) {
    if app.icon_path.is_none() {
        if let Some(ic) = &detected.icon_path {
            app.icon_path = Some(ic.clone());
        }
    }

    if let Some(existing_launcher) = &mut app.launcher {
        existing_launcher.exists = detected.exists;
        if existing_launcher.desktop_file.is_none() {
            existing_launcher.desktop_file = detected.desktop_file;
        }
        if existing_launcher.wrapper_script.is_none() {
            existing_launcher.wrapper_script = detected.wrapper_script;
        }
        if existing_launcher.windows_lnk.is_none() {
            existing_launcher.windows_lnk = detected.windows_lnk;
        }
        if existing_launcher.macos_app_bundle.is_none() {
            existing_launcher.macos_app_bundle = detected.macos_app_bundle;
        }
        if existing_launcher.icon_path.is_none() {
            existing_launcher.icon_path = detected.icon_path;
        }
    } else {
        app.launcher = Some(detected);
    }
}

#[cfg(target_os = "linux")]
fn adopt_desktop_entry_into_app(
    app: &mut ManagedApp,
    entry: &ParsedDesktopEntry,
    adopt_metadata: bool,
) {
    let detected = launcher_info_from_desktop_entry(entry);
    apply_detected_launcher_info(app, detected);

    if !adopt_metadata {
        return;
    }

    if let Some(l) = &mut app.launcher {
        l.categories = entry.categories.clone();
        l.terminal = entry.terminal;
    }

    if !entry.name.trim().is_empty() && is_default_generated_name(app) {
        app.name = entry.name.clone();
    }
    if app.description.is_empty() && !entry.comment.is_empty() {
        app.description = entry.comment.clone();
    }

    match (&mut app.kind, &entry.target) {
        (
            AppKind::JsRunner {
                extra_args,
                version_spec,
                working_dir,
                ..
            },
            Some(ParsedLauncherTarget::JsRunner {
                extra_args: e_args,
                version_spec: e_vs,
                ..
            }),
        ) => {
            if extra_args.is_empty() && !e_args.is_empty() {
                *extra_args = e_args.clone();
            }
            if *version_spec == VersionSpec::Default && *e_vs != VersionSpec::Default {
                *version_spec = e_vs.clone();
            }
            if working_dir.is_none() {
                *working_dir = entry.working_dir.clone();
            }
        }
        (
            AppKind::AppImage {
                extra_args,
                working_dir,
                ..
            },
            Some(ParsedLauncherTarget::AppImage {
                extra_args: e_args, ..
            }),
        ) => {
            if extra_args.is_empty() && !e_args.is_empty() {
                *extra_args = e_args.clone();
            }
            if working_dir.is_none() {
                *working_dir = entry.working_dir.clone();
            }
        }
        (
            AppKind::JsRunner { working_dir, .. }
            | AppKind::PipApp { working_dir, .. }
            | AppKind::AppImage { working_dir, .. }
            | AppKind::CliCommand { working_dir, .. },
            _,
        ) => {
            if working_dir.is_none() {
                *working_dir = entry.working_dir.clone();
            }
        }
    }
}

/// Merges newly discovered apps into the existing saved catalog, preserving user settings.
pub fn merge_discovered_apps(
    existing: &[ManagedApp],
    discovered: Vec<ManagedApp>,
    launcher_paths: &LauncherPaths,
) -> Vec<ManagedApp> {
    let mut result: Vec<ManagedApp> = existing.to_vec();

    // Verify if stored AppImage paths still exist on disk for auto-discovered entries
    result.retain(|app| match (&app.discovered_source, &app.kind) {
        (DiscoverySource::AppImageFolder, AppKind::AppImage { path, .. }) => {
            path.exists() || app.has_active_launcher()
        }
        _ => true,
    });

    let mut by_id: HashMap<String, usize> = result
        .iter()
        .enumerate()
        .map(|(i, a)| (a.id.clone(), i))
        .collect();

    #[allow(unused_mut)]
    for mut cand in discovered {
        if let Some(idx) = find_matching_app_index(&result, &by_id, &cand) {
            let existing_app = &mut result[idx];
            if existing_app.description.is_empty() && !cand.description.is_empty() {
                existing_app.description = cand.description;
            }
            if existing_app.icon_path.is_none() && cand.icon_path.is_some() {
                existing_app.icon_path = cand.icon_path.clone();
            }
            if let (
                AppKind::AppImage { path: cur_path, .. },
                AppKind::AppImage { path: new_path, .. },
            ) = (&mut existing_app.kind, &cand.kind)
            {
                if !cur_path.exists() && new_path.exists() {
                    *cur_path = new_path.clone();
                }
            }

            if !existing_app.has_active_launcher()
                && cand.launcher.as_ref().is_some_and(|l| l.exists)
            {
                let cand_has_name = !cand.name.trim().is_empty();
                if cand_has_name && is_default_generated_name(existing_app) {
                    existing_app.name = cand.name;
                }
                match (&mut existing_app.kind, &cand.kind) {
                    (
                        AppKind::JsRunner {
                            extra_args,
                            version_spec,
                            working_dir,
                            ..
                        },
                        AppKind::JsRunner {
                            extra_args: c_args,
                            version_spec: c_vs,
                            working_dir: c_wd,
                            ..
                        },
                    ) => {
                        if extra_args.is_empty() && !c_args.is_empty() {
                            *extra_args = c_args.clone();
                        }
                        if *version_spec == VersionSpec::Default && *c_vs != VersionSpec::Default {
                            *version_spec = c_vs.clone();
                        }
                        if working_dir.is_none() && c_wd.is_some() {
                            *working_dir = c_wd.clone();
                        }
                    }
                    (
                        AppKind::AppImage {
                            extra_args,
                            working_dir,
                            ..
                        },
                        AppKind::AppImage {
                            extra_args: c_args,
                            working_dir: c_wd,
                            ..
                        },
                    ) => {
                        if extra_args.is_empty() && !c_args.is_empty() {
                            *extra_args = c_args.clone();
                        }
                        if working_dir.is_none() && c_wd.is_some() {
                            *working_dir = c_wd.clone();
                        }
                    }
                    _ => {}
                }
                if let Some(cand_launcher) = cand.launcher {
                    apply_detected_launcher_info(existing_app, cand_launcher);
                }
            }
        } else {
            #[cfg(not(target_os = "linux"))]
            if cand.launcher.is_none() {
                cand.launcher = detect_existing_launcher(&cand, launcher_paths);
            }
            by_id.insert(cand.id.clone(), result.len());
            result.push(cand);
        }
    }

    // Refresh launcher existence flags for every entry
    #[cfg(target_os = "linux")]
    {
        let desktop_entries = scan_existing_linux_launchers(launcher_paths);
        for app in &mut result {
            let had_active = app.has_active_launcher();
            if let Some(entry) = match_existing_desktop_entry(app, &desktop_entries, launcher_paths)
            {
                adopt_desktop_entry_into_app(app, entry, !had_active);
            } else if let Some(explicit_df) = app
                .launcher
                .as_ref()
                .and_then(|l| l.desktop_file.clone())
                .filter(|p| p.is_file())
            {
                if let Some(parsed) = parse_desktop_entry_file(&explicit_df, launcher_paths) {
                    adopt_desktop_entry_into_app(app, &parsed, !had_active);
                }
            } else if let Some(l) = &mut app.launcher {
                l.exists = false;
            }
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        for app in &mut result {
            if let Some(detected) = detect_existing_launcher(app, launcher_paths) {
                apply_detected_launcher_info(app, detected);
            } else if let Some(l) = &mut app.launcher {
                l.exists = false;
            }
        }
    }

    result.sort_by(|a, b| {
        b.favorite
            .cmp(&a.favorite)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    result
}

/// Performs a full system scan for JS runners, caches, global packages, pre-existing launchers, and AppImage folders.
pub fn scan_all(
    config: &AppConfig,
    existing_apps: &[ManagedApp],
    launcher_paths: &LauncherPaths,
) -> (Vec<ManagedApp>, Vec<RunnerStatus>) {
    let runners = detect_runners();
    let mut discovered = Vec::new();

    #[cfg(target_os = "linux")]
    {
        discovered.extend(discover_apps_from_linux_launchers(launcher_paths));
    }

    for npx_dir in default_npx_cache_dirs() {
        discovered.extend(scan_npx_cache_dir(&npx_dir));
    }
    for (nm_dir, runner) in default_global_js_dirs() {
        discovered.extend(scan_global_js_dir(&nm_dir, runner));
    }
    discovered.extend(scan_pip_apps(&config.extra_pip_dirs));

    let mut folders = default_appimage_folders();
    for f in &config.appimage_folders {
        if !folders.contains(f) {
            folders.push(f.clone());
        }
    }
    discovered.extend(scan_appimage_folders(&folders));
    #[cfg(target_os = "linux")]
    {
        discovered.extend(scan_running_appimages());
    }

    let merged = merge_discovered_apps(existing_apps, discovered, launcher_paths);
    (merged, runners)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn parses_package_json_with_string_and_object_bins() {
        let obj_bin = r#"{
            "name": "@scope/my-tool",
            "version": "1.4.2",
            "description": "Cool inspector",
            "bin": { "my-tool": "./bin/cli.js", "mt": "./bin/cli.js" },
            "dependencies": { "express": "^4.19.0" }
        }"#;
        let parsed = parse_package_json(obj_bin).unwrap();
        assert_eq!(parsed.name.as_deref(), Some("@scope/my-tool"));
        assert_eq!(parsed.version.as_deref(), Some("1.4.2"));
        assert_eq!(parsed.description.as_deref(), Some("Cool inspector"));
        assert_eq!(parsed.binaries.len(), 2);
        assert!(parsed.dependencies.contains_key("express"));

        let str_bin = r#"{ "name": "vite", "bin": "bin/vite.js" }"#;
        let parsed_str = parse_package_json(str_bin).unwrap();
        assert_eq!(parsed_str.binaries, vec!["vite"]);

        let lib_only = r#"{ "name": "lodash", "version": "4.17.21" }"#;
        let parsed_lib = parse_package_json(lib_only).unwrap();
        assert!(parsed_lib.binaries.is_empty());

        assert!(parse_package_json("{ not valid json").is_err());
    }

    #[test]
    fn scans_npx_cache_and_global_packages() {
        let dir = TempDir::new().unwrap();
        let npx_dir = dir.path().join("_npx");
        let hash_dir = npx_dir.join("abc123");
        let mod_dir = hash_dir.join("node_modules/@mcp/inspector");
        fs::create_dir_all(&mod_dir).unwrap();
        fs::write(
            hash_dir.join("package.json"),
            r#"{"dependencies": {"@mcp/inspector": "^1.0.0"}}"#,
        )
        .unwrap();
        fs::write(
            mod_dir.join("package.json"),
            r#"{"name": "@mcp/inspector", "description": "MCP UI", "bin": {"mcp-inspector": "./cli.js"}}"#,
        )
        .unwrap();

        let npx_apps = scan_npx_cache_dir(&npx_dir);
        assert_eq!(npx_apps.len(), 1);
        assert_eq!(npx_apps[0].id, "js:npx:@mcp/inspector");
        assert_eq!(npx_apps[0].description, "MCP UI");

        let global_dir = dir.path().join("node_modules");
        fs::create_dir_all(global_dir.join("open-webui")).unwrap();
        fs::create_dir_all(global_dir.join("plain-lib")).unwrap();
        fs::write(
            global_dir.join("open-webui/package.json"),
            r#"{"name": "open-webui", "bin": "./run.js"}"#,
        )
        .unwrap();
        fs::write(
            global_dir.join("plain-lib/package.json"),
            r#"{"name": "plain-lib"}"#,
        )
        .unwrap();

        let global_apps = scan_global_js_dir(&global_dir, JsRunnerKind::Pnpx);
        assert_eq!(global_apps.len(), 1);
        assert_eq!(global_apps[0].id, "js:pnpx:open-webui");
    }

    #[test]
    fn scans_appimage_folders_and_cleans_names() {
        assert_eq!(
            clean_appimage_display_name("Obsidian-1.7.7-x86_64.AppImage"),
            "Obsidian"
        );
        assert_eq!(
            clean_appimage_display_name("LM_Studio-0.3.5-arm64.appimage"),
            "LM Studio"
        );

        let dir = TempDir::new().unwrap();
        let appimage = dir.path().join("LM-Studio-0.3.5-x86_64.AppImage");
        let ignored = dir.path().join("notes.txt");
        fs::write(&appimage, b"dummy").unwrap();
        fs::write(&ignored, b"text").unwrap();

        let found = scan_appimage_folders(&[dir.path().to_path_buf()]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "LM Studio");
        assert!(matches!(found[0].kind, AppKind::AppImage { .. }));
    }

    #[test]
    fn merge_preserves_manual_customizations() {
        let dir = TempDir::new().unwrap();
        let paths = LauncherPaths::with_dirs(
            dir.path().join("bin"),
            dir.path().join("apps"),
            dir.path().join("icons"),
            dir.path().join("win_start"),
            dir.path().join("win_wrap"),
            dir.path().join("mac_apps"),
            dir.path().join("mac_icons"),
            dir.path().join("pids"),
        );

        let existing = vec![ManagedApp {
            id: "js:npx:vite".to_string(),
            name: "My Custom Vite".to_string(),
            description: String::new(),
            kind: AppKind::JsRunner {
                runner: JsRunnerKind::Npx,
                package: "vite".to_string(),
                version_spec: VersionSpec::Pinned("5.0.0".to_string()),
                extra_args: vec!["--host".to_string()],
                binary_name: None,
                working_dir: None,
            },
            launcher: None,
            icon_path: None,
            update: UpdateConfig::default(),
            discovered_source: DiscoverySource::Manual,
            favorite: true,
            custom_port: Some(5173),
            custom_url: None,
            notes: String::new(),
            clean_library_env: Some(true),
            custom_env_vars: vec!["FOO=bar".to_string()],
            linux_png_icon_fallback: true,
        }];

        let discovered = vec![ManagedApp {
            id: "js:npx:vite".to_string(),
            name: "Vite".to_string(),
            description: "Next Generation Frontend Tooling".to_string(),
            kind: AppKind::JsRunner {
                runner: JsRunnerKind::Npx,
                package: "vite".to_string(),
                version_spec: VersionSpec::Default,
                extra_args: Vec::new(),
                binary_name: Some("vite".to_string()),
                working_dir: None,
            },
            launcher: None,
            icon_path: None,
            update: UpdateConfig::default(),
            discovered_source: DiscoverySource::NpxCache,
            favorite: false,
            custom_port: None,
            custom_url: None,
            notes: String::new(),
            clean_library_env: None,
            custom_env_vars: Vec::new(),
            linux_png_icon_fallback: false,
        }];

        let merged = merge_discovered_apps(&existing, discovered, &paths);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].name, "My Custom Vite");
        assert_eq!(merged[0].description, "Next Generation Frontend Tooling");
        assert!(merged[0].favorite);
        assert_eq!(merged[0].custom_port, Some(5173));
        assert_eq!(merged[0].clean_library_env, Some(true));
        assert_eq!(merged[0].custom_env_vars, vec!["FOO=bar".to_string()]);
        assert!(merged[0].linux_png_icon_fallback);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn merge_adopts_preexisting_desktop_launcher_for_existing_npx_app() {
        let dir = TempDir::new().unwrap();
        let bin_dir = dir.path().join("bin");
        let apps_dir = dir.path().join("apps");
        let icons_dir = dir.path().join("icons/simple-app-manager");
        fs::create_dir_all(&bin_dir).unwrap();
        fs::create_dir_all(&apps_dir).unwrap();
        fs::create_dir_all(dir.path().join("icons")).unwrap();

        let wrapper_path = bin_dir.join("deepseek-harness");
        fs::write(
            &wrapper_path,
            "#!/usr/bin/env bash\nexec npx -y @deepseek-ai/dsh web\n",
        )
        .unwrap();

        let icon_path = dir.path().join("icons/deepseek-harness.png");
        fs::write(&icon_path, b"\x89PNG\r\n\x1a\nfake").unwrap();

        let desktop_path = apps_dir.join("deepseek-harness.desktop");
        fs::write(
            &desktop_path,
            format!(
                "[Desktop Entry]\n\
                 Type=Application\n\
                 Name=DeepSeek Harness\n\
                 Comment=Avvia DeepSeek Harness tramite npx\n\
                 Exec={}\n\
                 Icon={}\n\
                 Terminal=false\n\
                 Categories=Development;Utility;\n",
                wrapper_path.display(),
                icon_path.display()
            ),
        )
        .unwrap();

        let paths = LauncherPaths::with_dirs(
            bin_dir,
            apps_dir,
            icons_dir,
            dir.path().join("win_start"),
            dir.path().join("win_wrap"),
            dir.path().join("mac_apps"),
            dir.path().join("mac_icons"),
            dir.path().join("pids"),
        );

        let existing = vec![ManagedApp {
            id: "js:npx:@deepseek-ai/dsh".to_string(),
            name: "Dsh".to_string(),
            description: String::new(),
            kind: AppKind::JsRunner {
                runner: JsRunnerKind::Npx,
                package: "@deepseek-ai/dsh".to_string(),
                version_spec: VersionSpec::Default,
                extra_args: Vec::new(),
                binary_name: Some("dsh".to_string()),
                working_dir: None,
            },
            launcher: None,
            icon_path: None,
            update: UpdateConfig::default(),
            discovered_source: DiscoverySource::NpxCache,
            favorite: false,
            custom_port: None,
            custom_url: None,
            notes: String::new(),
            clean_library_env: None,
            custom_env_vars: Vec::new(),
            linux_png_icon_fallback: false,
        }];

        let discovered_from_launchers = crate::launcher::discover_apps_from_linux_launchers(&paths);
        let merged = merge_discovered_apps(&existing, discovered_from_launchers, &paths);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].name, "DeepSeek Harness");
        assert_eq!(merged[0].description, "Avvia DeepSeek Harness tramite npx");
        assert!(merged[0].has_active_launcher());
        assert_eq!(merged[0].icon_path.as_deref(), Some(icon_path.as_path()));
        assert_eq!(
            merged[0]
                .launcher
                .as_ref()
                .and_then(|l| l.desktop_file.as_deref()),
            Some(desktop_path.as_path())
        );
        assert_eq!(merged[0].kind.extra_args(), &["web".to_string()]);
    }

    #[test]
    fn detects_paths_inside_downloads_directories() {
        let dir = TempDir::new().unwrap();
        let downloads = dir.path().join("Downloads");
        let scaricati = dir.path().join("Scaricati");
        let nested = scaricati.join("subfolder");
        let apps = dir.path().join("Applications");
        fs::create_dir_all(&downloads).unwrap();
        fs::create_dir_all(&nested).unwrap();
        fs::create_dir_all(&apps).unwrap();

        let dl_file = downloads.join("A.AppImage");
        let it_nested_file = nested.join("B.AppImage");
        let app_file = apps.join("C.AppImage");
        fs::write(&dl_file, b"a").unwrap();
        fs::write(&it_nested_file, b"b").unwrap();
        fs::write(&app_file, b"c").unwrap();

        let dirs = vec![downloads, scaricati];
        assert!(is_path_inside_any_dir(&dl_file, &dirs));
        assert!(is_path_inside_any_dir(&it_nested_file, &dirs));
        assert!(!is_path_inside_any_dir(&app_file, &dirs));
    }

    #[test]
    fn verifies_existing_and_missing_cli_commands() {
        let dir = TempDir::new().unwrap();
        #[cfg(windows)]
        let script_name = "fake-lemond.cmd";
        #[cfg(not(windows))]
        let script_name = "fake-lemond";

        let exe_path = dir.path().join(script_name);
        fs::write(&exe_path, "#!/bin/sh\nexit 0\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&exe_path).unwrap().permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&exe_path, perms).unwrap();
        }

        let path_env = env::join_paths([dir.path()])
            .unwrap()
            .to_string_lossy()
            .into_owned();

        let by_name = verify_cli_command("fake-lemond", &path_env);
        assert!(by_name.available);
        assert_eq!(by_name.resolved_path.as_deref(), Some(exe_path.as_path()));

        let by_path = verify_cli_command(&exe_path.to_string_lossy(), &path_env);
        assert!(by_path.available);

        #[cfg(unix)]
        {
            let non_exec = dir.path().join("not-exec-tool");
            fs::write(&non_exec, "#!/bin/sh\n").unwrap();
            let res = verify_cli_command(&non_exec.to_string_lossy(), &path_env);
            assert!(!res.available);
        }

        let missing = verify_cli_command("definitely-missing-cli-binary-xyz", &path_env);
        assert!(!missing.available);
        assert!(missing.resolved_path.is_none());
    }

    #[test]
    fn strips_desktop_exec_field_codes_cleanly() {
        assert_eq!(
            strip_desktop_field_codes("/usr/bin/lemonade-app --gpu %U"),
            "/usr/bin/lemonade-app --gpu"
        );
        assert_eq!(
            strip_desktop_field_codes("\"/opt/My App/bin\" %f %i"),
            "'/opt/My App/bin'"
        );
    }

    #[test]
    fn parses_help_output_for_default_port_and_target_url() {
        let help_url = "Usage: lemond [OPTIONS]\n  --port PORT   HTTP server port (default: 13305)\n  Open http://127.0.0.1:13305/lemonade in your browser.";
        let (port, url) = parse_help_for_port_and_url(help_url);
        assert_eq!(port, Some(13305));
        assert_eq!(url.as_deref(), Some("http://localhost:13305/lemonade"));

        let help_flags = "Options:\n  --port <PORT>      Port to bind (defaults to 8080)\n  --base-path <DIR>  Base subpath (default: /ui)";
        let (port2, url2) = parse_help_for_port_and_url(help_flags);
        assert_eq!(port2, Some(8080));
        assert_eq!(url2.as_deref(), Some("http://localhost:8080/ui"));
    }

    #[test]
    fn canonical_naming_and_extended_cleaning() {
        assert_eq!(
            clean_appimage_display_name("applicazione-1.0.3-x86.appimage"),
            "applicazione"
        );
        assert_eq!(
            clean_appimage_display_name("MyTool-2.1.0-i686-musl-portable.APPIMAGE"),
            "MyTool"
        );
        assert_eq!(
            clean_appimage_display_name("Cool_App-v3-armv7l-linux64.AppImage"),
            "Cool App"
        );
        assert_eq!(
            canonical_appimage_filename("", "applicazione-1.0.3-x86.appimage"),
            "applicazione.AppImage"
        );
        assert_eq!(
            canonical_appimage_filename("LM Studio", "LM_Studio-0.3.5-arm64.appimage"),
            "lm-studio.AppImage"
        );
        assert_eq!(
            canonical_appimage_filename("applicazione-1.0.3-x86.appimage", "fallback.AppImage"),
            "applicazione.AppImage"
        );
    }

    #[test]
    fn scans_pip_dist_info_pipx_metadata_and_uv_receipt() {
        let dir = TempDir::new().unwrap();

        // 1. Plain venv with user tool + internal packaging script
        let venv_dir = dir.path().join("my-venv");
        let venv_bin = venv_dir.join("bin");
        let venv_sp = venv_dir.join("lib/python3.12/site-packages");
        fs::create_dir_all(&venv_bin).unwrap();
        fs::create_dir_all(venv_sp.join("yt_dlp-2026.1.0.dist-info")).unwrap();
        fs::create_dir_all(venv_sp.join("pip-25.0.dist-info")).unwrap();
        fs::create_dir_all(venv_sp.join("charset_normalizer-3.4.0.dist-info")).unwrap();

        fs::write(venv_bin.join("yt-dlp"), "#!/bin/sh\n").unwrap();
        fs::write(venv_bin.join("pip"), "#!/bin/sh\n").unwrap();
        fs::write(venv_bin.join("normalizer"), "#!/bin/sh\n").unwrap();

        fs::write(
            venv_sp.join("yt_dlp-2026.1.0.dist-info/METADATA"),
            "Metadata-Version: 2.1\nName: yt-dlp\nVersion: 2026.1.0\nSummary: Feature-rich downloader\n\nBody text: Name: ignored\n",
        )
        .unwrap();
        fs::write(
            venv_sp.join("yt_dlp-2026.1.0.dist-info/entry_points.txt"),
            "[console_scripts]\nyt-dlp = yt_dlp:main\nmissing-exe = yt_dlp:missing\n",
        )
        .unwrap();
        fs::write(
            venv_sp.join("pip-25.0.dist-info/entry_points.txt"),
            "[console_scripts]\npip = pip._internal.cli.main:main\n",
        )
        .unwrap();
        fs::write(
            venv_sp.join("charset_normalizer-3.4.0.dist-info/entry_points.txt"),
            "[console_scripts]\nnormalizer = charset_normalizer.cli:cli_detect\n",
        )
        .unwrap();

        // 2. pipx venv with transitive dependency that MUST be skipped
        let pipx_venv = dir.path().join("pipx-httpie");
        let pipx_bin = pipx_venv.join("bin");
        let pipx_sp = pipx_venv.join("lib/python3.12/site-packages");
        fs::create_dir_all(&pipx_bin).unwrap();
        fs::create_dir_all(pipx_sp.join("httpie-3.2.4.dist-info")).unwrap();
        fs::create_dir_all(pipx_sp.join("rich_dep-1.0.0.dist-info")).unwrap();
        fs::write(pipx_bin.join("http"), "#!/bin/sh\n").unwrap();
        fs::write(pipx_bin.join("https"), "#!/bin/sh\n").unwrap();
        fs::write(pipx_bin.join("rich-cli"), "#!/bin/sh\n").unwrap();
        fs::write(
            pipx_venv.join("pipx_metadata.json"),
            r#"{"main_package":{"package":"httpie","apps":["http"]}}"#,
        )
        .unwrap();
        fs::write(
            pipx_sp.join("httpie-3.2.4.dist-info/METADATA"),
            "Name: httpie\nVersion: 3.2.4\nSummary: Modern HTTP client\n",
        )
        .unwrap();
        fs::write(
            pipx_sp.join("httpie-3.2.4.dist-info/entry_points.txt"),
            "[console_scripts]\nhttp = httpie.__main__:main\nhttps = httpie.__main__:main\n",
        )
        .unwrap();
        fs::write(
            pipx_sp.join("rich_dep-1.0.0.dist-info/METADATA"),
            "Name: rich-dep\nVersion: 1.0.0\n",
        )
        .unwrap();
        fs::write(
            pipx_sp.join("rich_dep-1.0.0.dist-info/entry_points.txt"),
            "[console_scripts]\nrich-cli = rich_dep:main\n",
        )
        .unwrap();

        // 3. uv tool dir with uv-receipt.toml and transitive dep
        let uv_tool = dir.path().join("uv-ruff");
        let uv_bin = uv_tool.join("bin");
        let uv_sp = uv_tool.join("lib/python3.12/site-packages");
        fs::create_dir_all(&uv_bin).unwrap();
        fs::create_dir_all(uv_sp.join("ruff-0.9.0.dist-info")).unwrap();
        fs::create_dir_all(uv_sp.join("helper_dep-0.1.0.dist-info")).unwrap();
        fs::write(uv_bin.join("ruff"), "#!/bin/sh\n").unwrap();
        fs::write(uv_bin.join("helper"), "#!/bin/sh\n").unwrap();
        fs::write(
            uv_tool.join("uv-receipt.toml"),
            r#"
[tool]
requirements = [{ name = "ruff" }]
entrypoints = [{ name = "ruff", install-path = "/tmp/fake/ruff" }]
"#,
        )
        .unwrap();
        fs::write(
            uv_sp.join("ruff-0.9.0.dist-info/METADATA"),
            "Name: ruff\nVersion: 0.9.0\nSummary: Fast Python linter\n",
        )
        .unwrap();
        fs::write(
            uv_sp.join("ruff-0.9.0.dist-info/entry_points.txt"),
            "[gui_scripts]\nruff = ruff:main\n",
        )
        .unwrap();
        fs::write(
            uv_sp.join("helper_dep-0.1.0.dist-info/METADATA"),
            "Name: helper-dep\n",
        )
        .unwrap();
        fs::write(
            uv_sp.join("helper_dep-0.1.0.dist-info/entry_points.txt"),
            "[console_scripts]\nhelper = helper:main\n",
        )
        .unwrap();

        let found = scan_pip_apps(&[venv_dir.clone(), pipx_venv.clone(), uv_tool.clone()]);
        let test_found: Vec<&ManagedApp> = found
            .iter()
            .filter(|a| match &a.kind {
                AppKind::PipApp { executable, .. } => executable.starts_with(dir.path()),
                _ => false,
            })
            .collect();
        let ids: Vec<&str> = test_found.iter().map(|a| a.id.as_str()).collect();
        assert!(ids.contains(&"pip:venv:yt-dlp"), "ids={ids:?}");
        assert!(ids.contains(&"pip:pipx:http"), "ids={ids:?}");
        assert!(ids.contains(&"pip:uv:ruff"), "ids={ids:?}");
        assert_eq!(test_found.len(), 3, "unexpected extra apps: {ids:?}");

        let yt = test_found
            .iter()
            .find(|a| a.id == "pip:venv:yt-dlp")
            .unwrap();
        assert_eq!(yt.description, "Feature-rich downloader (v2026.1.0)");
        assert_eq!(yt.discovered_source, DiscoverySource::PipPackage);
        assert!(matches!(
            &yt.kind,
            AppKind::PipApp {
                package,
                installer: PipInstallerKind::Venv,
                run_in_terminal: false,
                ..
            } if package == "yt-dlp"
        ));
    }
}
