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

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde::Deserialize;

use crate::launcher::make_executable;
use crate::models::{
    AppKind, JsRunnerKind, ManagedApp, PipInstallerKind, RunnerStatus, VersionSpec,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateSource {
    DirectAppImage(String),
    GitHubRepo { owner: String, repo: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct GitHubAsset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
}

pub const SELF_UPDATE_REPO_URL: &str = "https://github.com/RubensRainelli/simple-app-manager";
pub const CURRENT_APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Deserialize)]
struct GitHubRelease {
    #[serde(default)]
    tag_name: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelfUpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub release_url: String,
    pub appimage_download_url: Option<String>,
    pub is_update_available: bool,
    pub self_appimage_path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadResult {
    pub installed_path: PathBuf,
    pub release_tag: Option<String>,
    pub bytes_written: u64,
}

/// Classifies an optional update/download URL as either a direct AppImage link or a GitHub repo/release page.
pub fn classify_update_url(raw_url: &str) -> Result<UpdateSource, String> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return Err("Update URL is empty".to_string());
    }
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err("Update URL must start with http:// or https://".to_string());
    }

    let without_query = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    let lower = without_query.to_ascii_lowercase();
    if lower.ends_with(".appimage") {
        return Ok(UpdateSource::DirectAppImage(trimmed.to_string()));
    }

    if let Some(rest) = without_query
        .strip_prefix("https://github.com/")
        .or_else(|| without_query.strip_prefix("http://github.com/"))
    {
        let parts: Vec<&str> = rest.trim_end_matches('/').split('/').collect();
        if parts.len() >= 2 && !parts[0].is_empty() && !parts[1].is_empty() {
            let repo = parts[1].strip_suffix(".git").unwrap_or(parts[1]);
            return Ok(UpdateSource::GitHubRepo {
                owner: parts[0].to_string(),
                repo: repo.to_string(),
            });
        }
    }

    if let Some(rest) = without_query.strip_prefix("https://api.github.com/repos/") {
        let parts: Vec<&str> = rest.trim_end_matches('/').split('/').collect();
        if parts.len() >= 2 && !parts[0].is_empty() && !parts[1].is_empty() {
            return Ok(UpdateSource::GitHubRepo {
                owner: parts[0].to_string(),
                repo: parts[1].to_string(),
            });
        }
    }

    Ok(UpdateSource::DirectAppImage(trimmed.to_string()))
}

/// Chooses the best `.AppImage` asset for the current CPU architecture from a GitHub Release.
pub fn select_github_appimage_asset(
    assets: &[GitHubAsset],
    target_arch: &str,
) -> Option<GitHubAsset> {
    let appimages: Vec<&GitHubAsset> = assets
        .iter()
        .filter(|a| {
            let low = a.name.to_ascii_lowercase();
            low.ends_with(".appimage")
                && !low.ends_with(".zsync")
                && !low.ends_with(".sha256")
                && !low.ends_with(".sig")
                && !low.ends_with(".asc")
        })
        .collect();

    if appimages.is_empty() {
        return None;
    }

    let arch_tokens: &[&str] = match target_arch {
        "aarch64" => &["aarch64", "arm64"],
        _ => &["x86_64", "amd64", "x64"],
    };
    let other_arch_tokens: &[&str] = match target_arch {
        "aarch64" => &["x86_64", "amd64", "x64", "i686", "i386"],
        _ => &["aarch64", "arm64", "armv7"],
    };

    if let Some(matched) = appimages.iter().find(|a| {
        let low = a.name.to_ascii_lowercase();
        arch_tokens.iter().any(|tok| low.contains(tok))
    }) {
        return Some((*matched).clone());
    }

    if let Some(neutral) = appimages.iter().find(|a| {
        let low = a.name.to_ascii_lowercase();
        !other_arch_tokens.iter().any(|tok| low.contains(tok))
    }) {
        return Some((*neutral).clone());
    }

    Some(appimages[0].clone())
}

pub fn build_http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(120))
        .user_agent(concat!(
            "SimpleAppManager/",
            env!("CARGO_PKG_VERSION"),
            " (https://github.com/RubensRainelli/simple-app-manager)"
        ))
        .build()
}

/// Appends `suffix` directly to a filename (preserving extensions cleanly for `.part`/`.bak`).
pub fn append_path_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

/// Parses a SemVer string (`v0.2.0`, `0.2`, `0.2.0-rc1`) into `(major, minor, patch, is_prerelease)`.
pub fn parse_semver_tuple(raw: &str) -> Option<(u64, u64, u64, bool)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    if trimmed.is_empty() {
        return None;
    }
    let (core_plus, has_pre) = match trimmed.split_once('-') {
        Some((c, pre)) => (c, !pre.trim().is_empty()),
        None => (trimmed, false),
    };
    let core = core_plus.split('+').next().unwrap_or(core_plus);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts
        .next()
        .map(|s| s.parse::<u64>().ok())
        .unwrap_or(Some(0))?;
    let patch = parts
        .next()
        .map(|s| s.parse::<u64>().ok())
        .unwrap_or(Some(0))?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch, has_pre))
}

/// Returns `true` when `latest_tag` represents a strictly newer version than `current`.
pub fn is_newer_version(current: &str, latest_tag: &str) -> bool {
    let Some((cmaj, cmin, cpat, cpre)) = parse_semver_tuple(current) else {
        return false;
    };
    let Some((lmaj, lmin, lpat, lpre)) = parse_semver_tuple(latest_tag) else {
        return false;
    };
    match (lmaj, lmin, lpat).cmp(&(cmaj, cmin, cpat)) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => cpre && !lpre,
    }
}

/// Returns the running AppImage file path on Linux when launched via an AppImage runtime.
pub fn current_self_appimage_path() -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        std::env::var_os("APPIMAGE")
            .map(PathBuf::from)
            .filter(|p| p.is_file())
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// Queries GitHub Releases to check whether a newer Simple App Manager release is available.
pub fn check_self_update(
    current_version: &str,
    self_appimage_path: Option<PathBuf>,
) -> Result<SelfUpdateInfo, String> {
    let agent = build_http_agent();
    let api_url = "https://api.github.com/repos/RubensRainelli/simple-app-manager/releases/latest";
    let resp = agent
        .get(api_url)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("Failed checking Simple App Manager updates: {e}"))?;

    let release: GitHubRelease = resp
        .into_json()
        .map_err(|e| format!("Failed parsing release metadata: {e}"))?;

    let latest_version = release
        .tag_name
        .clone()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "Latest GitHub release is missing tag_name".to_string())?;

    let release_url = release
        .html_url
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("{SELF_UPDATE_REPO_URL}/releases/tag/{latest_version}"));

    let appimage_download_url =
        select_github_appimage_asset(&release.assets, std::env::consts::ARCH)
            .map(|a| a.browser_download_url);

    let is_update_available = is_newer_version(current_version, &latest_version);

    Ok(SelfUpdateInfo {
        current_version: current_version.to_string(),
        latest_version,
        release_url,
        appimage_download_url,
        is_update_available,
        self_appimage_path,
    })
}

/// Downloads and atomically replaces the currently running Simple App Manager `.AppImage` file.
pub fn apply_self_appimage_update<F>(
    download_url: &str,
    self_appimage_path: &Path,
    progress_cb: F,
) -> Result<DownloadResult, String>
where
    F: Fn(u64, Option<u64>),
{
    let dest_dir = self_appimage_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    download_appimage(
        download_url,
        dest_dir,
        Some(self_appimage_path),
        None,
        progress_cb,
    )
}

/// Launches the updated AppImage cleanly without inheriting the old SquashFS mount or host library env vars.
pub fn restart_self_appimage(appimage_path: &Path) -> Result<(), String> {
    if !appimage_path.is_file() {
        return Err(format!(
            "Updated AppImage file not found: {}",
            appimage_path.display()
        ));
    }
    make_executable(appimage_path)?;
    let mut cmd = Command::new(appimage_path);
    crate::process_manager::apply_clean_env_to_command(&mut cmd, true, &[]);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            format!(
                "Failed launching updated AppImage {}: {e}",
                appimage_path.display()
            )
        })?;
    Ok(())
}

/// Resolves a direct download URL and filename (expanding GitHub repository URLs via Releases API).
pub fn resolve_appimage_download_url(
    agent: &ureq::Agent,
    update_url: &str,
) -> Result<(String, String, Option<String>), String> {
    match classify_update_url(update_url)? {
        UpdateSource::DirectAppImage(url) => {
            let clean = url.split(['?', '#']).next().unwrap_or(&url);
            let filename = clean
                .rsplit('/')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or("downloaded.AppImage");
            let final_name = if filename.to_ascii_lowercase().ends_with(".appimage") {
                filename.to_string()
            } else {
                format!("{filename}.AppImage")
            };
            Ok((url, final_name, None))
        }
        UpdateSource::GitHubRepo { owner, repo } => {
            let api_url = format!("https://api.github.com/repos/{owner}/{repo}/releases/latest");
            let resp = agent
                .get(&api_url)
                .set("Accept", "application/vnd.github+json")
                .call()
                .map_err(|e| format!("Failed querying GitHub release {api_url}: {e}"))?;

            let release: GitHubRelease = resp
                .into_json()
                .map_err(|e| format!("Failed parsing GitHub release JSON: {e}"))?;

            let asset = select_github_appimage_asset(&release.assets, std::env::consts::ARCH)
                .ok_or_else(|| {
                    format!(
                        "No .AppImage asset found in latest release of {owner}/{repo} for arch {}",
                        std::env::consts::ARCH
                    )
                })?;

            Ok((asset.browser_download_url, asset.name, release.tag_name))
        }
    }
}

/// Downloads an AppImage safely to `.part` and atomically replaces `existing_path` (with backup rollback) or installs to `dest_dir` with a canonical filename.
pub fn download_appimage<F>(
    update_url: &str,
    dest_dir: &Path,
    existing_path: Option<&Path>,
    preferred_filename: Option<&str>,
    progress_cb: F,
) -> Result<DownloadResult, String>
where
    F: Fn(u64, Option<u64>),
{
    let agent = build_http_agent();
    let (download_url, filename, release_tag) = resolve_appimage_download_url(&agent, update_url)?;

    let target_path = match existing_path {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => {
            fs::create_dir_all(dest_dir).map_err(|e| {
                format!(
                    "Failed creating destination folder {}: {e}",
                    dest_dir.display()
                )
            })?;
            let preferred = preferred_filename.unwrap_or("").trim();
            let canonical_name = crate::scanner::canonical_appimage_filename(preferred, &filename);
            dest_dir.join(canonical_name)
        }
    };

    if let Some(parent) = target_path.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            format!(
                "Failed creating destination folder {}: {e}",
                parent.display()
            )
        })?;
    }

    let part_path = append_path_suffix(&target_path, ".part");
    let resp = agent
        .get(&download_url)
        .call()
        .map_err(|e| format!("Download failed from {download_url}: {e}"))?;

    let total_bytes = resp
        .header("Content-Length")
        .and_then(|s| s.parse::<u64>().ok());

    let mut reader = resp.into_reader();
    let mut out = File::create(&part_path)
        .map_err(|e| format!("Failed creating temp file {}: {e}", part_path.display()))?;

    let mut buf = [0u8; 64 * 1024];
    let mut downloaded = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|e| {
            let _ = fs::remove_file(&part_path);
            format!("Read error during download: {e}")
        })?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| {
            let _ = fs::remove_file(&part_path);
            format!("Write error saving AppImage: {e}")
        })?;
        downloaded = downloaded.saturating_add(n as u64);
        progress_cb(downloaded, total_bytes);
    }
    drop(out);

    if downloaded == 0 {
        let _ = fs::remove_file(&part_path);
        return Err("Downloaded file was empty".to_string());
    }

    make_executable(&part_path)?;

    let backup_path = append_path_suffix(&target_path, ".bak");
    let had_existing = target_path.exists();
    if had_existing {
        let _ = fs::remove_file(&backup_path);
        fs::rename(&target_path, &backup_path).map_err(|e| {
            let _ = fs::remove_file(&part_path);
            format!("Failed backing up previous AppImage: {e}")
        })?;
    }

    if let Err(e) = fs::rename(&part_path, &target_path) {
        if had_existing {
            let _ = fs::rename(&backup_path, &target_path);
        }
        let _ = fs::remove_file(&part_path);
        return Err(format!("Failed moving new AppImage into place: {e}"));
    }

    if had_existing {
        let _ = fs::remove_file(&backup_path);
    }

    Ok(DownloadResult {
        installed_path: target_path,
        release_tag,
        bytes_written: downloaded,
    })
}

/// Optional manual refresh/update for JS runner apps (only invoked when the user clicks Update).
pub fn refresh_js_app(
    app: &ManagedApp,
    enriched_path: &str,
    runners: &[RunnerStatus],
) -> Result<String, String> {
    let AppKind::JsRunner {
        runner,
        package,
        version_spec,
        ..
    } = &app.kind
    else {
        return Err("Selected app is not a JS runner application".to_string());
    };

    let runner_exe = runners
        .iter()
        .find(|r| r.kind == *runner && r.available)
        .and_then(|r| r.executable_path.clone())
        .unwrap_or_else(|| PathBuf::from(runner.executable_name()));

    let pkg_arg = match version_spec {
        VersionSpec::Pinned(_) => version_spec.format_package_arg(package),
        VersionSpec::Default | VersionSpec::Latest => {
            VersionSpec::Latest.format_package_arg(package)
        }
    };

    // Check npm registry or runner cache cleanly without keeping a background daemon open
    let mut cmd = build_command(&runner_exe);
    match runner {
        JsRunnerKind::Npx => {
            cmd.arg("--yes").arg(&pkg_arg).arg("--version");
        }
        JsRunnerKind::Bunx | JsRunnerKind::Pnpx => {
            cmd.arg(&pkg_arg).arg("--version");
        }
    }

    cmd.env("PATH", enriched_path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    crate::process_manager::apply_clean_env_to_command(&mut cmd, false, &[]);

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = cmd.output().map_err(|e| {
        format!(
            "Failed refreshing {pkg_arg} via {}: {e}",
            runner.executable_name()
        )
    })?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if output.status.success() {
        let info = if stdout.is_empty() {
            format!("{pkg_arg} cache refreshed")
        } else {
            format!("{pkg_arg} ({stdout})")
        };
        Ok(info)
    } else {
        // Fallback: try `npm view <pkg> version` so users still get a useful non-destructive check
        if let Ok(npm_path) = which::which_in("npm", Some(enriched_path), ".") {
            let mut view_cmd = build_command(&npm_path);
            view_cmd
                .args([
                    "view",
                    crate::models::strip_explicit_version(package),
                    "version",
                ])
                .env("PATH", enriched_path)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            crate::process_manager::apply_clean_env_to_command(&mut view_cmd, false, &[]);
            if let Ok(view_out) = view_cmd.output() {
                if view_out.status.success() {
                    let latest = String::from_utf8_lossy(&view_out.stdout).trim().to_string();
                    if !latest.is_empty() {
                        return Ok(format!("Latest on npm: {latest}"));
                    }
                }
            }
        }
        let reason = if stderr.is_empty() { stdout } else { stderr };
        Err(format!(
            "Refresh returned non-zero status for {pkg_arg}: {reason}"
        ))
    }
}

/// Upgrades a Python package installed via pip, pipx, or uv tool (manual action only).
pub fn refresh_pip_app(
    package: &str,
    installer: PipInstallerKind,
    enriched_path: &str,
) -> Result<String, String> {
    let pkg = package.trim();
    if pkg.is_empty() {
        return Err("Package name is empty".to_string());
    }

    let mut cmd = match installer {
        PipInstallerKind::Pipx => {
            let exe = which::which_in("pipx", Some(enriched_path), ".")
                .unwrap_or_else(|_| PathBuf::from("pipx"));
            let mut c = build_command(&exe);
            c.args(["upgrade", pkg]);
            c
        }
        PipInstallerKind::UvTool => {
            let exe = which::which_in("uv", Some(enriched_path), ".")
                .unwrap_or_else(|_| PathBuf::from("uv"));
            let mut c = build_command(&exe);
            c.args(["tool", "upgrade", pkg]);
            c
        }
        PipInstallerKind::Pip => {
            #[cfg(target_os = "windows")]
            let candidates = ["python", "py", "python3"];
            #[cfg(not(target_os = "windows"))]
            let candidates = ["python3", "python"];

            if let Some(py_exe) = candidates
                .iter()
                .find_map(|name| which::which_in(name, Some(enriched_path), ".").ok())
            {
                let mut c = build_command(&py_exe);
                c.args(["-m", "pip", "install", "--user", "--upgrade", pkg]);
                c
            } else if let Ok(pip_exe) = which::which_in("pip3", Some(enriched_path), ".") {
                let mut c = build_command(&pip_exe);
                c.args(["install", "--user", "--upgrade", pkg]);
                c
            } else {
                #[cfg(target_os = "windows")]
                let fallback = "python";
                #[cfg(not(target_os = "windows"))]
                let fallback = "python3";
                let mut c = build_command(Path::new(fallback));
                c.args(["-m", "pip", "install", "--user", "--upgrade", pkg]);
                c
            }
        }
        PipInstallerKind::Venv => {
            return Err(format!(
                "'{pkg}' belongs to a virtual environment. Upgrade it using that venv's own pip executable."
            ));
        }
    };

    cmd.env("PATH", enriched_path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    crate::process_manager::apply_clean_env_to_command(&mut cmd, false, &[]);

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = cmd
        .output()
        .map_err(|e| format!("Failed upgrading {pkg} via {}: {e}", installer.as_str()))?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if output.status.success() {
        let last_line = stdout
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .map(str::trim)
            .unwrap_or("");
        if last_line.is_empty() {
            Ok(format!("{pkg} upgraded via {}", installer.as_str()))
        } else {
            Ok(format!("{pkg}: {last_line}"))
        }
    } else {
        let reason = if stderr.is_empty() { stdout } else { stderr };
        Err(format!(
            "Upgrade failed for {pkg} via {}: {reason}",
            installer.as_str()
        ))
    }
}

#[cfg(target_os = "windows")]
fn build_command(exe: &Path) -> Command {
    let ext = exe
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "cmd" || ext == "bat" {
        let mut c = Command::new("cmd");
        c.arg("/C").arg(exe);
        c
    } else {
        Command::new(exe)
    }
}

#[cfg(not(target_os = "windows"))]
fn build_command(exe: &Path) -> Command {
    Command::new(exe)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_direct_and_github_update_urls() {
        assert_eq!(
            classify_update_url("https://example.org/files/Tool-1.0.AppImage").unwrap(),
            UpdateSource::DirectAppImage("https://example.org/files/Tool-1.0.AppImage".to_string())
        );
        assert_eq!(
            classify_update_url(
                "https://github.com/obsidianmd/obsidian-releases/releases/download/v1.7.7/Obsidian-1.7.7.AppImage"
            )
            .unwrap(),
            UpdateSource::DirectAppImage(
                "https://github.com/obsidianmd/obsidian-releases/releases/download/v1.7.7/Obsidian-1.7.7.AppImage"
                    .to_string()
            )
        );
        assert_eq!(
            classify_update_url("https://github.com/obsidianmd/obsidian-releases").unwrap(),
            UpdateSource::GitHubRepo {
                owner: "obsidianmd".to_string(),
                repo: "obsidian-releases".to_string()
            }
        );
        assert_eq!(
            classify_update_url("https://github.com/owner/app/releases/latest").unwrap(),
            UpdateSource::GitHubRepo {
                owner: "owner".to_string(),
                repo: "app".to_string()
            }
        );
        assert!(classify_update_url("ftp://example.com/app.AppImage").is_err());
    }

    #[test]
    fn selects_architecture_appropriate_github_appimage() {
        let assets = vec![
            GitHubAsset {
                name: "MyApp-1.2.0-x86_64.AppImage.zsync".to_string(),
                browser_download_url: "https://ex/zsync".to_string(),
                size: 10,
            },
            GitHubAsset {
                name: "MyApp-1.2.0-arm64.AppImage".to_string(),
                browser_download_url: "https://ex/arm64".to_string(),
                size: 100,
            },
            GitHubAsset {
                name: "MyApp-1.2.0-x86_64.AppImage".to_string(),
                browser_download_url: "https://ex/x86_64".to_string(),
                size: 120,
            },
        ];

        assert_eq!(
            select_github_appimage_asset(&assets, "x86_64")
                .unwrap()
                .name,
            "MyApp-1.2.0-x86_64.AppImage"
        );
        assert_eq!(
            select_github_appimage_asset(&assets, "aarch64")
                .unwrap()
                .name,
            "MyApp-1.2.0-arm64.AppImage"
        );

        let generic = vec![GitHubAsset {
            name: "SingleTool.AppImage".to_string(),
            browser_download_url: "https://ex/single".to_string(),
            size: 50,
        }];
        assert_eq!(
            select_github_appimage_asset(&generic, "x86_64")
                .unwrap()
                .name,
            "SingleTool.AppImage"
        );
    }

    #[test]
    fn compares_semver_tags_correctly() {
        assert!(is_newer_version("0.1.2", "v0.2"));
        assert!(is_newer_version("0.1.2", "v0.2.0"));
        assert!(is_newer_version("0.1.2", "0.1.3"));
        assert!(!is_newer_version("0.2.0", "v0.2.0"));
        assert!(!is_newer_version("0.2.0", "v0.1.2"));
        assert!(is_newer_version("0.2.0-rc1", "v0.2.0"));
        assert!(!is_newer_version("0.2.0", "v0.2.0-rc1"));
    }

    #[test]
    fn appends_temp_and_backup_suffixes_cleanly() {
        assert_eq!(
            append_path_suffix(Path::new("/tmp/SimpleAppManager.AppImage"), ".part"),
            PathBuf::from("/tmp/SimpleAppManager.AppImage.part")
        );
        assert_eq!(
            append_path_suffix(Path::new("/tmp/SimpleAppManager"), ".part"),
            PathBuf::from("/tmp/SimpleAppManager.part")
        );
        assert_eq!(
            append_path_suffix(Path::new("/tmp/SimpleAppManager"), ".bak"),
            PathBuf::from("/tmp/SimpleAppManager.bak")
        );
    }

    #[test]
    fn refresh_pip_app_rejects_venv_and_empty_name() {
        let venv_err = refresh_pip_app("my-tool", PipInstallerKind::Venv, "/usr/bin").unwrap_err();
        assert!(venv_err
            .to_ascii_lowercase()
            .contains("virtual environment"));
        assert!(refresh_pip_app("   ", PipInstallerKind::Pip, "/usr/bin").is_err());
    }
}
