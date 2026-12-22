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

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;

use crate::models::{AppConfig, AppSequence, ManagedApp};

/// Manages persistent storage of user settings, app catalog, and runtime PID files.
#[derive(Debug, Clone)]
pub struct Storage {
    config_dir: PathBuf,
    data_dir: PathBuf,
    pid_dir: PathBuf,
}

impl Storage {
    pub fn new() -> Result<Self, String> {
        let proj = ProjectDirs::from("it", "RubensRainelli", "simple-app-manager")
            .ok_or_else(|| "Unable to determine system configuration directory".to_string())?;

        let config_dir = proj.config_dir().to_path_buf();
        let data_dir = proj.data_local_dir().to_path_buf();

        let pid_dir = std::env::var_os("XDG_RUNTIME_DIR")
            .filter(|v| !v.is_empty())
            .map(|rt| PathBuf::from(rt).join("simple-app-manager").join("pids"))
            .unwrap_or_else(|| data_dir.join("pids"));

        let storage = Self {
            config_dir,
            data_dir,
            pid_dir,
        };
        storage.ensure_dirs()?;
        Ok(storage)
    }

    pub fn with_dirs(config_dir: PathBuf, data_dir: PathBuf, pid_dir: PathBuf) -> Self {
        Self {
            config_dir,
            data_dir,
            pid_dir,
        }
    }

    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn pid_dir(&self) -> &Path {
        &self.pid_dir
    }

    pub fn config_path(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }

    pub fn apps_path(&self) -> PathBuf {
        self.data_dir.join("apps.json")
    }

    pub fn sequences_path(&self) -> PathBuf {
        self.data_dir.join("sequences.json")
    }

    pub fn ensure_dirs(&self) -> Result<(), String> {
        fs::create_dir_all(&self.config_dir).map_err(|e| {
            format!(
                "Failed creating config dir {}: {e}",
                self.config_dir.display()
            )
        })?;
        fs::create_dir_all(&self.data_dir)
            .map_err(|e| format!("Failed creating data dir {}: {e}", self.data_dir.display()))?;
        fs::create_dir_all(&self.pid_dir)
            .map_err(|e| format!("Failed creating pid dir {}: {e}", self.pid_dir.display()))?;
        Ok(())
    }

    pub fn load_config(&self) -> AppConfig {
        let path = self.config_path();
        match fs::read_to_string(&path) {
            Ok(raw) => toml::from_str(&raw).unwrap_or_else(|err| {
                log::warn!(
                    "Invalid config.toml at {}: {err}; using defaults",
                    path.display()
                );
                AppConfig::default()
            }),
            Err(_) => AppConfig::default(),
        }
    }

    pub fn save_config(&self, cfg: &AppConfig) -> Result<(), String> {
        self.ensure_dirs()?;
        let body = toml::to_string_pretty(cfg)
            .map_err(|e| format!("Failed serializing config.toml: {e}"))?;
        atomic_write(&self.config_path(), body.as_bytes())
    }

    pub fn load_apps(&self) -> Vec<ManagedApp> {
        let path = self.apps_path();
        match fs::read_to_string(&path) {
            Ok(raw) => serde_json::from_str(&raw).unwrap_or_else(|err| {
                log::warn!(
                    "Invalid apps.json at {}: {err}; starting fresh",
                    path.display()
                );
                Vec::new()
            }),
            Err(_) => Vec::new(),
        }
    }

    pub fn save_apps(&self, apps: &[ManagedApp]) -> Result<(), String> {
        self.ensure_dirs()?;
        let body = serde_json::to_string_pretty(apps)
            .map_err(|e| format!("Failed serializing apps.json: {e}"))?;
        atomic_write(&self.apps_path(), body.as_bytes())
    }

    pub fn load_sequences(&self) -> Vec<AppSequence> {
        let path = self.sequences_path();
        match fs::read_to_string(&path) {
            Ok(raw) => serde_json::from_str(&raw).unwrap_or_else(|err| {
                log::warn!(
                    "Invalid sequences.json at {}: {err}; starting empty",
                    path.display()
                );
                Vec::new()
            }),
            Err(_) => Vec::new(),
        }
    }

    pub fn save_sequences(&self, sequences: &[AppSequence]) -> Result<(), String> {
        self.ensure_dirs()?;
        let body = serde_json::to_string_pretty(sequences)
            .map_err(|e| format!("Failed serializing sequences.json: {e}"))?;
        atomic_write(&self.sequences_path(), body.as_bytes())
    }

    pub fn write_pid_file(&self, slug: &str, pid: u32) -> Result<(), String> {
        fs::create_dir_all(&self.pid_dir).map_err(|e| format!("Failed creating pid dir: {e}"))?;
        let path = self.pid_dir.join(format!("{slug}.pid"));
        atomic_write(&path, format!("{pid}\n").as_bytes())
    }

    pub fn read_pid_files(&self) -> HashMap<String, u32> {
        read_pid_files_from_dir(&self.pid_dir)
    }

    pub fn remove_pid_file(&self, slug: &str) {
        let path = self.pid_dir.join(format!("{slug}.pid"));
        let _ = fs::remove_file(path);
    }
}

pub fn read_pid_files_from_dir(pid_dir: &Path) -> HashMap<String, u32> {
    let mut out = HashMap::new();
    let Ok(entries) = fs::read_dir(pid_dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("pid") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(pid) = content.trim().parse::<u32>() {
                out.insert(stem.to_string(), pid);
            }
        }
    }
    out
}

pub fn atomic_write(dest: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating parent dir {}: {e}", parent.display()))?;
    }
    let tmp = dest.with_extension("tmp");
    fs::write(&tmp, bytes)
        .map_err(|e| format!("Failed writing temp file {}: {e}", tmp.display()))?;
    fs::rename(&tmp, dest).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Failed committing file {}: {e}", dest.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{
        AppKind, DiscoverySource, JsRunnerKind, LanguagePreference, UpdateConfig, VersionSpec,
    };
    use tempfile::TempDir;

    #[test]
    fn round_trips_config_toml() {
        let dir = TempDir::new().unwrap();
        let storage = Storage::with_dirs(
            dir.path().join("cfg"),
            dir.path().join("data"),
            dir.path().join("pids"),
        );

        let mut cfg = AppConfig {
            language: LanguagePreference::It,
            close_to_tray: false,
            pefl_accepted_at: Some(1_800_000_123),
            ui_scale_percent: 125,
            extra_pip_dirs: vec![PathBuf::from("/tmp/pip-bin")],
            ..Default::default()
        };
        cfg.appimage_folders.push(PathBuf::from("/tmp/apps"));

        storage.save_config(&cfg).unwrap();
        let loaded = storage.load_config();
        assert_eq!(loaded, cfg);
        assert_eq!(loaded.ui_scale_percent, 125);
        assert_eq!(loaded.extra_pip_dirs, vec![PathBuf::from("/tmp/pip-bin")]);
        assert_eq!(loaded.clamped_ui_scale_percent(), 125);

        let legacy_toml = "close_to_tray = true\n";
        fs::write(storage.config_path(), legacy_toml).unwrap();
        let legacy_loaded = storage.load_config();
        assert_eq!(legacy_loaded.ui_scale_percent, 100);
        assert!(legacy_loaded.extra_pip_dirs.is_empty());
    }

    #[test]
    fn round_trips_apps_json_and_pid_files() {
        let dir = TempDir::new().unwrap();
        let storage = Storage::with_dirs(
            dir.path().join("cfg"),
            dir.path().join("data"),
            dir.path().join("pids"),
        );

        let app = ManagedApp {
            id: "js:npx:vite".to_string(),
            name: "Vite".to_string(),
            description: "Frontend dev server".to_string(),
            kind: AppKind::JsRunner {
                runner: JsRunnerKind::Npx,
                package: "vite".to_string(),
                version_spec: VersionSpec::Latest,
                extra_args: vec!["--port".to_string(), "5173".to_string()],
                binary_name: Some("vite".to_string()),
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
            clean_library_env: None,
            custom_env_vars: Vec::new(),
            linux_png_icon_fallback: false,
        };

        let pip_app = ManagedApp {
            id: "pip:pipx:open-webui".to_string(),
            name: "Open WebUI".to_string(),
            description: "Self-hosted AI UI".to_string(),
            kind: AppKind::PipApp {
                package: "open-webui".to_string(),
                executable: PathBuf::from("/home/user/.local/bin/open-webui"),
                installer: crate::models::PipInstallerKind::Pipx,
                extra_args: vec!["serve".to_string()],
                working_dir: Some(PathBuf::from("/home/user")),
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
            custom_env_vars: vec!["PORT=8080".to_string(), "FOO=bar".to_string()],
            linux_png_icon_fallback: true,
        };

        let apps = vec![app, pip_app];
        storage.save_apps(&apps).unwrap();
        let loaded = storage.load_apps();
        assert_eq!(loaded, apps);
        assert_eq!(loaded[1].clean_library_env, Some(true));
        assert!(loaded[1].effective_clean_library_env());
        assert_eq!(
            loaded[1].custom_env_vars,
            vec!["PORT=8080".to_string(), "FOO=bar".to_string()]
        );
        assert!(loaded[1].linux_png_icon_fallback);
        assert!(loaded[1].can_update());

        // Backwards compatibility: v0.2.x JSON without v0.3.0 fields loads with defaults.
        let legacy_json = r#"[{
            "id": "legacy:app",
            "name": "Legacy",
            "kind": { "AppImage": { "path": "/tmp/legacy.AppImage" } }
        }]"#;
        fs::write(storage.apps_path(), legacy_json).unwrap();
        let legacy_apps = storage.load_apps();
        assert_eq!(legacy_apps.len(), 1);
        assert_eq!(legacy_apps[0].clean_library_env, None);
        assert!(legacy_apps[0].effective_clean_library_env());
        assert!(legacy_apps[0].custom_env_vars.is_empty());
        assert!(!legacy_apps[0].linux_png_icon_fallback);

        storage.write_pid_file("vite", 4242).unwrap();
        let pids = storage.read_pid_files();
        assert_eq!(pids.get("vite").copied(), Some(4242));

        storage.remove_pid_file("vite");
        assert!(!storage.read_pid_files().contains_key("vite"));
    }

    #[test]
    fn round_trips_sequences_json() {
        let dir = TempDir::new().unwrap();
        let storage = Storage::with_dirs(
            dir.path().join("cfg"),
            dir.path().join("data"),
            dir.path().join("pids"),
        );

        let seq = AppSequence {
            id: "seq:lemonade-stack".to_string(),
            name: "Lemonade Stack".to_string(),
            description: "Start lemond then web UI".to_string(),
            steps: vec![
                crate::models::SequenceStep {
                    target: crate::models::SequenceStepTarget::ManagedApp {
                        app_id: "cli:lemond".to_string(),
                        label: "lemond".to_string(),
                    },
                    wait_after_secs: 2,
                    wait_for_port: Some(8000),
                    port_timeout_secs: 25,
                    skip_if_running: true,
                },
                crate::models::SequenceStep {
                    target: crate::models::SequenceStepTarget::OpenUrl {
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

        storage.save_sequences(std::slice::from_ref(&seq)).unwrap();
        let loaded = storage.load_sequences();
        assert_eq!(loaded, vec![seq]);
    }
}
