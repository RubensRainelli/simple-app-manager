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

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Supported active UI & tray languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Language {
    #[default]
    En,
    It,
}

impl Language {
    pub fn code(self) -> &'static str {
        match self {
            Language::En => "en",
            Language::It => "it",
        }
    }
}

/// User language setting in configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum LanguagePreference {
    #[default]
    Auto,
    En,
    It,
}

/// Supported JavaScript/TypeScript ephemeral package runners.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum JsRunnerKind {
    #[default]
    Npx,
    Bunx,
    Pnpx,
}

impl JsRunnerKind {
    pub fn executable_name(self) -> &'static str {
        match self {
            JsRunnerKind::Npx => "npx",
            JsRunnerKind::Bunx => "bunx",
            JsRunnerKind::Pnpx => "pnpx",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            JsRunnerKind::Npx => "npx (Node.js)",
            JsRunnerKind::Bunx => "bunx (Bun)",
            JsRunnerKind::Pnpx => "pnpx (pnpm)",
        }
    }

    pub fn all() -> &'static [JsRunnerKind] {
        &[JsRunnerKind::Npx, JsRunnerKind::Bunx, JsRunnerKind::Pnpx]
    }
}

/// How a JS runner chooses the package version when executing.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum VersionSpec {
    #[default]
    Default,
    Latest,
    Pinned(String),
}

impl VersionSpec {
    /// Formats a package reference like `pkg`, `pkg@latest`, or `pkg@1.2.3`.
    pub fn format_package_arg(&self, package: &str) -> String {
        let base = strip_explicit_version(package.trim());
        match self {
            VersionSpec::Default => package.trim().to_string(),
            VersionSpec::Latest => format!("{base}@latest"),
            VersionSpec::Pinned(ver) => {
                let v = ver.trim().trim_start_matches('@');
                if v.is_empty() {
                    base.to_string()
                } else {
                    format!("{base}@{v}")
                }
            }
        }
    }
}

/// Removes an existing `@version` suffix while preserving npm `@scope/name` prefixes.
pub fn strip_explicit_version(pkg: &str) -> &str {
    if let Some(rest) = pkg.strip_prefix('@') {
        if let Some(slash_idx) = rest.find('/') {
            let after_slash = &rest[slash_idx + 1..];
            if let Some(at_idx) = after_slash.find('@') {
                let cut = 1 + slash_idx + 1 + at_idx;
                return &pkg[..cut];
            }
        }
        pkg
    } else if let Some(at_idx) = pkg.find('@') {
        &pkg[..at_idx]
    } else {
        pkg
    }
}

/// Origin of a discovered or user-created application entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum DiscoverySource {
    NpxCache,
    GlobalPackage,
    AppImageFolder,
    SystemLauncher,
    #[default]
    Manual,
}

/// Kind of runnable application managed by Simple App Manager.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppKind {
    JsRunner {
        runner: JsRunnerKind,
        package: String,
        #[serde(default)]
        version_spec: VersionSpec,
        #[serde(default)]
        extra_args: Vec<String>,
        #[serde(default)]
        binary_name: Option<String>,
        #[serde(default)]
        working_dir: Option<PathBuf>,
    },
    AppImage {
        path: PathBuf,
        #[serde(default)]
        extra_args: Vec<String>,
        #[serde(default)]
        working_dir: Option<PathBuf>,
    },
    CliCommand {
        command: String,
        #[serde(default)]
        extra_args: Vec<String>,
        #[serde(default)]
        working_dir: Option<PathBuf>,
        #[serde(default)]
        run_in_terminal: bool,
    },
}

impl AppKind {
    pub fn is_appimage(&self) -> bool {
        matches!(self, AppKind::AppImage { .. })
    }

    pub fn is_cli_command(&self) -> bool {
        matches!(self, AppKind::CliCommand { .. })
    }

    pub fn runner_badge(&self) -> &'static str {
        match self {
            AppKind::JsRunner { runner, .. } => runner.executable_name(),
            AppKind::AppImage { .. } => "AppImage",
            AppKind::CliCommand { .. } => "CLI",
        }
    }

    pub fn extra_args(&self) -> &[String] {
        match self {
            AppKind::JsRunner { extra_args, .. }
            | AppKind::AppImage { extra_args, .. }
            | AppKind::CliCommand { extra_args, .. } => extra_args,
        }
    }

    pub fn working_dir(&self) -> Option<&PathBuf> {
        match self {
            AppKind::JsRunner { working_dir, .. }
            | AppKind::AppImage { working_dir, .. }
            | AppKind::CliCommand { working_dir, .. } => working_dir.as_ref(),
        }
    }
}

/// Metadata about an OS-level desktop/menu launcher created for an app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct LauncherInfo {
    pub slug: String,
    #[serde(default)]
    pub desktop_file: Option<PathBuf>,
    #[serde(default)]
    pub wrapper_script: Option<PathBuf>,
    #[serde(default)]
    pub windows_lnk: Option<PathBuf>,
    #[serde(default)]
    pub macos_app_bundle: Option<PathBuf>,
    #[serde(default)]
    pub icon_path: Option<PathBuf>,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub terminal: bool,
    #[serde(default)]
    pub exists: bool,
}

/// Optional update settings (never forced on the user).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct UpdateConfig {
    #[serde(default)]
    pub update_url: Option<String>,
    #[serde(default)]
    pub auto_check_opt_in: bool,
    #[serde(default)]
    pub last_checked: Option<String>,
    #[serde(default)]
    pub last_updated: Option<String>,
}

/// Persistent application record stored in `apps.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagedApp {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub kind: AppKind,
    #[serde(default)]
    pub launcher: Option<LauncherInfo>,
    #[serde(default)]
    pub icon_path: Option<PathBuf>,
    #[serde(default)]
    pub update: UpdateConfig,
    #[serde(default)]
    pub discovered_source: DiscoverySource,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub custom_port: Option<u16>,
    #[serde(default)]
    pub custom_url: Option<String>,
    #[serde(default)]
    pub notes: String,
}

impl ManagedApp {
    pub fn slug(&self) -> String {
        if let Some(launcher) = &self.launcher {
            if !launcher.slug.is_empty() {
                return launcher.slug.clone();
            }
        }
        slugify(&self.name)
    }

    pub fn has_active_launcher(&self) -> bool {
        self.launcher.as_ref().is_some_and(|l| l.exists)
    }

    pub fn can_update(&self) -> bool {
        match &self.kind {
            AppKind::AppImage { .. } => self
                .update
                .update_url
                .as_ref()
                .is_some_and(|u| !u.trim().is_empty()),
            AppKind::JsRunner { .. } => true,
            AppKind::CliCommand { .. } => false,
        }
    }
}

/// Live runtime telemetry for a running application.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunningAppState {
    pub app_id: String,
    pub root_pid: u32,
    pub pids: Vec<u32>,
    pub listening_ports: Vec<u16>,
    pub primary_url: Option<String>,
    pub memory_bytes: u64,
    pub cpu_percent: f32,
    pub started_by_manager: bool,
}

/// Result of verifying whether a CLI command/binary exists and is executable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliCheckStatus {
    pub available: bool,
    pub resolved_path: Option<PathBuf>,
    pub detail: String,
}

/// System-installed desktop application entry discovered lazily for sequence pickers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemDesktopApp {
    pub name: String,
    pub exec: String,
    pub desktop_file: Option<PathBuf>,
    pub comment: String,
}

fn default_step_delay_secs() -> u64 {
    2
}

fn default_port_timeout_secs() -> u64 {
    20
}

fn default_true() -> bool {
    true
}

/// Target executed by a single step in a sequential app launcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SequenceStepTarget {
    ManagedApp {
        app_id: String,
        #[serde(default)]
        label: String,
    },
    DesktopApp {
        name: String,
        exec: String,
        #[serde(default)]
        desktop_file: Option<PathBuf>,
    },
    OpenUrl {
        url: String,
    },
}

/// Single ordered step inside an `AppSequence`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SequenceStep {
    pub target: SequenceStepTarget,
    #[serde(default = "default_step_delay_secs")]
    pub wait_after_secs: u64,
    #[serde(default)]
    pub wait_for_port: Option<u16>,
    #[serde(default = "default_port_timeout_secs")]
    pub port_timeout_secs: u64,
    #[serde(default = "default_true")]
    pub skip_if_running: bool,
}

impl SequenceStep {
    pub fn display_label(&self) -> String {
        match &self.target {
            SequenceStepTarget::ManagedApp { label, app_id } => {
                if !label.trim().is_empty() {
                    label.trim().to_string()
                } else {
                    app_id.clone()
                }
            }
            SequenceStepTarget::DesktopApp { name, .. } => name.clone(),
            SequenceStepTarget::OpenUrl { url } => url.clone(),
        }
    }
}

/// Named sequential multi-app launch workflow stored in `sequences.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSequence {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub steps: Vec<SequenceStep>,
    #[serde(default)]
    pub launcher: Option<LauncherInfo>,
    #[serde(default)]
    pub icon_path: Option<PathBuf>,
}

impl AppSequence {
    pub fn slug(&self) -> String {
        if let Some(launcher) = &self.launcher {
            if !launcher.slug.is_empty() {
                return launcher.slug.clone();
            }
        }
        slugify(&self.name)
    }

    pub fn has_active_launcher(&self) -> bool {
        self.launcher.as_ref().is_some_and(|l| l.exists)
    }
}

/// Filter tabs in the main application list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AppFilter {
    #[default]
    All,
    WithLauncher,
    WithoutLauncher,
    Running,
}

/// Availability status for a discovered JS package runner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerStatus {
    pub kind: JsRunnerKind,
    pub available: bool,
    pub executable_path: Option<PathBuf>,
    pub source_hint: String,
}

/// Global user configuration saved in `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub language: LanguagePreference,
    pub appimage_folders: Vec<PathBuf>,
    pub close_to_tray: bool,
    pub auto_open_browser_on_launch: bool,
    pub poll_interval_ms: u64,
    pub preferred_runner: JsRunnerKind,
    pub theme_dark: bool,
    pub check_self_updates_on_startup: bool,
    pub pefl_accepted_at: Option<u64>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            language: LanguagePreference::Auto,
            appimage_folders: Vec::new(),
            close_to_tray: true,
            auto_open_browser_on_launch: true,
            poll_interval_ms: 4000,
            preferred_runner: JsRunnerKind::Npx,
            theme_dark: true,
            check_self_updates_on_startup: true,
            pefl_accepted_at: None,
        }
    }
}

/// Produces a clean, filesystem-safe lowercase ASCII slug.
pub fn slugify(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_dash = false;

    for ch in input.chars() {
        let mapped = match ch {
            'a'..='z' | '0'..='9' => Some(ch),
            'A'..='Z' => Some(ch.to_ascii_lowercase()),
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => Some('a'),
            'è' | 'é' | 'ê' | 'ë' => Some('e'),
            'ì' | 'í' | 'î' | 'ï' => Some('i'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => Some('o'),
            'ù' | 'ú' | 'û' | 'ü' => Some('u'),
            _ => None,
        };

        if let Some(c) = mapped {
            out.push(c);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }

    while out.ends_with('-') {
        out.pop();
    }

    if out.is_empty() {
        "app".to_string()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugify_handles_scopes_spaces_and_accents() {
        assert_eq!(
            slugify("@modelcontextprotocol/inspector"),
            "modelcontextprotocol-inspector"
        );
        assert_eq!(slugify("  My Cool App!! v2  "), "my-cool-app-v2");
        assert_eq!(slugify("Città App"), "citta-app");
        assert_eq!(slugify("___"), "app");
    }

    #[test]
    fn version_spec_formats_scoped_and_unscoped_packages() {
        assert_eq!(VersionSpec::Default.format_package_arg("vite"), "vite");
        assert_eq!(
            VersionSpec::Latest.format_package_arg("vite"),
            "vite@latest"
        );
        assert_eq!(
            VersionSpec::Pinned("5.4.0".to_string()).format_package_arg("vite@1.0.0"),
            "vite@5.4.0"
        );
        assert_eq!(
            VersionSpec::Latest.format_package_arg("@scope/tool@1.2.3"),
            "@scope/tool@latest"
        );
        assert_eq!(
            VersionSpec::Pinned("0.9.1".to_string()).format_package_arg("@scope/tool"),
            "@scope/tool@0.9.1"
        );
    }
}
