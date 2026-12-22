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

pub mod icons;
pub mod modals;
pub mod quick_list;
pub mod settings;
pub mod terminal_tab;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use egui::{Color32, CornerRadius, Margin, RichText, ScrollArea, Stroke, Vec2};

use crate::daemon::{DaemonClient, DaemonEvent, DaemonRequest, UiWindowMode};
use crate::i18n::{
    app_added_toast, app_launched_toast, app_stopped_toast, appimage_moved_toast, format_memory_mb,
    launcher_removed_toast, launcher_saved_toast, resolve_language, running_on_port,
    self_update_available_text, self_update_ready_text, seq_completed_toast,
    seq_step_progress_text, t, update_done_toast, TextKey,
};
use crate::launcher::{
    create_or_update_launcher, fetch_and_save_web_icon, is_http_url, move_appimage_to_dir_named,
    prepare_launcher_icon, remove_launcher, rename_managed_appimage_if_needed, LauncherPaths,
};
use crate::license::{current_epoch_secs, is_acceptance_valid};
use crate::models::{
    slugify, AppConfig, AppKind, AppSequence, CliCheckStatus, DiscoverySource, Language,
    LanguagePreference, ManagedApp, RunnerStatus, RunningAppState, SequenceStepTarget,
    SystemDesktopApp, UpdateConfig,
};
use crate::process_manager::{
    open_url_in_browser, snapshots_meaningfully_differ, trim_process_heap, ProcessManager,
};
use crate::scanner::{
    build_enriched_path, canonical_appimage_filename, clean_appimage_display_name,
    dedicated_applications_dir, default_appimage_folders, is_path_in_downloads_dir,
    is_path_inside_any_dir, probe_cli_target, scan_all, scan_system_desktop_apps,
    verify_cli_command, CliProbeResult,
};
use crate::sequence::{
    create_or_update_sequence_launcher, execute_sequence, remove_sequence_launcher,
};
use crate::storage::Storage;
use crate::tray::{TrayEvent, TrayHandle, TrayRunningItem, TrayStateSnapshot};
use crate::updater::{
    apply_self_appimage_update, check_self_update, current_self_appimage_path, download_appimage,
    refresh_js_app, refresh_pip_app, restart_self_appimage, DownloadResult, SelfUpdateInfo,
    CURRENT_APP_VERSION,
};

use self::icons::{accent_color_for_app, window_icon_data, AppIconCache};
use self::modals::{
    show_about_license_view, show_add_appimage_view, show_add_js_view, show_launcher_editor_modal,
    show_move_appimage_prompt, show_pefl_gate, AboutAction, AddAppImageAction, AddAppImageState,
    AddJsAction, AddJsAppState, LauncherEditorAction, LauncherEditorState, MoveAppImageAction,
    MoveAppImagePromptState, PeflGateAction, PeflGateState, PendingLauncherCreation,
};
use self::quick_list::{show_quick_list_view, QuickListAction, QuickListState};
use self::settings::{show_settings_view, SelfUpdateUiStatus, SettingsAction, SettingsViewState};
use self::terminal_tab::{show_terminal_and_sequences_tab, TerminalTabAction, TerminalTabState};

/// Startup configuration passed from `main.rs` (standalone, quick-list, or daemon GUI child).
#[derive(Debug, Clone)]
pub struct UiStartOptions {
    pub initial_mode: UiWindowMode,
    pub daemon_sock: Option<PathBuf>,
}

impl UiStartOptions {
    pub fn standalone(mode: UiWindowMode) -> Self {
        Self {
            initial_mode: mode,
            daemon_sock: None,
        }
    }

    pub fn daemon_child(mode: UiWindowMode, sock: PathBuf) -> Self {
        Self {
            initial_mode: mode,
            daemon_sock: Some(sock),
        }
    }
}

/// Launches the `eframe` desktop GUI in standalone mode or attached to the Linux tray daemon.
pub fn run_app(opts: UiStartOptions) -> eframe::Result<()> {
    let storage = Storage::new().expect("Unable to initialize Simple App Manager data directories");
    let mut config = storage.load_config();
    let clamped_zoom = config.clamped_ui_scale_percent();
    config.ui_scale_percent = clamped_zoom;
    let zoom = (clamped_zoom as f32 / 100.0).max(0.8);
    let lang = resolve_language(config.language);

    let (init_size, min_size) = match opts.initial_mode {
        UiWindowMode::Quick => (
            [460.0_f32, 580.0_f32],
            [380.0_f32 / zoom.max(1.0), 440.0_f32 / zoom.max(1.0)],
        ),
        UiWindowMode::Full => (
            [1040.0_f32, 720.0_f32],
            [720.0_f32 / zoom.max(1.0), 500.0_f32 / zoom.max(1.0)],
        ),
    };

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(t(lang, TextKey::AppTitle))
            .with_inner_size(init_size)
            .with_min_inner_size(min_size)
            .with_icon(Arc::new(window_icon_data())),
        depth_buffer: 0,
        stencil_buffer: 0,
        multisampling: 0,
        dithering: false,
        persist_window: false,
        ..Default::default()
    };

    eframe::run_native(
        "Simple App Manager",
        native_options,
        Box::new(move |cc| {
            let (tray, tray_rx, tray_fallback_reason, daemon_client, daemon_rx, is_daemon_child) =
                if let Some(sock_path) = opts.daemon_sock {
                    let ctx_clone = cc.egui_ctx.clone();
                    match DaemonClient::connect(&sock_path, move || {
                        ctx_clone.request_repaint();
                    }) {
                        Ok((client, rx)) => {
                            let _ = client.send(&DaemonRequest::RequestSnapshot);
                            (None, None, None, Some(client), Some(rx), true)
                        }
                        Err(err) => {
                            log::error!("Failed connecting to tray daemon IPC: {err}");
                            (None, None, Some(err), None, None, true)
                        }
                    }
                } else {
                    let (tray, tray_rx, reason) = TrayHandle::spawn(
                        TrayStateSnapshot {
                            language: lang,
                            window_visible: true,
                            quick_list_open: opts.initial_mode == UiWindowMode::Quick,
                            running_apps: Vec::new(),
                        },
                        cc.egui_ctx.clone(),
                    );
                    (tray, Some(tray_rx), reason, None, None, false)
                };

            Ok(Box::new(SimpleAppManagerApp::new(
                cc,
                storage,
                config,
                tray,
                tray_rx,
                tray_fallback_reason,
                daemon_client,
                daemon_rx,
                is_daemon_child,
                opts.initial_mode,
            )))
        }),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    Apps,
    TerminalAndSequences,
    AddJs,
    AddAppImage,
    Settings,
    License,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum DashboardFilter {
    #[default]
    All,
    WithLauncher,
    WithoutLauncher,
    Pip,
    Running,
}

#[derive(Debug, Clone)]
enum ToastLevel {
    Info,
    Error,
}

struct ToastMessage {
    text: String,
    level: ToastLevel,
    created_at: Instant,
}

struct PollerWake {
    apps: Vec<ManagedApp>,
    visible: bool,
    fast_until: Option<Instant>,
    wake_now: bool,
    stop: bool,
}

#[derive(Debug, Clone)]
enum IconFetchTarget {
    LauncherEditor,
    AddJs,
    AddPip,
    AddAppImage,
    SequenceEditor,
    SaveAppIcon {
        app_id: String,
        create_launcher: bool,
    },
    SaveSequenceIcon {
        seq_id: String,
    },
}

enum BgMessage {
    ScanCompleted {
        apps: Vec<ManagedApp>,
        runners: Vec<RunnerStatus>,
    },
    CliProbeCompleted(CliProbeResult),
    ProcessSnapshot(HashMap<String, RunningAppState>),
    DesktopAppsScanned(Vec<SystemDesktopApp>),
    SequenceProgress {
        seq_id: String,
        step_idx: usize,
        total: usize,
        label: String,
    },
    SequenceFinished {
        seq_id: String,
        name: String,
        result: Result<(), String>,
    },
    DownloadProgress {
        bytes: u64,
        total: Option<u64>,
    },
    AppImageInstallCompleted {
        result: Result<DownloadResult, String>,
        display_name: String,
        update_url: String,
        custom_icon: Option<PathBuf>,
        custom_icon_url: Option<String>,
        linux_png_icon_fallback: bool,
        create_launcher: bool,
    },
    AppImageUpdateCompleted {
        app_id: String,
        result: Result<DownloadResult, String>,
    },
    JsRefreshCompleted {
        app_id: String,
        result: Result<String, String>,
    },
    PipRefreshCompleted {
        app_id: String,
        result: Result<String, String>,
    },
    IconFetched {
        target: IconFetchTarget,
        result: Result<PathBuf, String>,
    },
    SelfUpdateChecked(Result<SelfUpdateInfo, String>),
    SelfUpdateProgress {
        bytes: u64,
        total: Option<u64>,
    },
    SelfUpdateCompleted {
        result: Result<DownloadResult, String>,
        version: String,
    },
}

pub struct SimpleAppManagerApp {
    storage: Storage,
    config: AppConfig,
    lang: Language,
    pefl_approved: bool,
    pefl_gate: PeflGateState,

    apps: Vec<ManagedApp>,
    sequences: Vec<AppSequence>,
    cli_statuses: HashMap<String, CliCheckStatus>,
    runners: Vec<RunnerStatus>,
    running_states: HashMap<String, RunningAppState>,
    running_sequences: HashMap<String, String>,
    updating_app_ids: HashSet<String>,

    process_manager: Option<Arc<Mutex<ProcessManager>>>,
    poller_wake: Option<Arc<(Mutex<PollerWake>, Condvar)>>,

    launcher_paths: LauncherPaths,
    icon_cache: AppIconCache,

    active_tab: ActiveTab,
    filter: DashboardFilter,
    search_query: String,
    scanning: bool,
    toast: Option<ToastMessage>,

    pending_browser_open: HashMap<String, Instant>,

    tray: Option<TrayHandle>,
    tray_rx: Option<Receiver<TrayEvent>>,
    tray_fallback_reason: Option<String>,
    last_tray_snapshot: Option<TrayStateSnapshot>,
    daemon_client: Option<DaemonClient>,
    daemon_rx: Option<Receiver<DaemonEvent>>,
    is_daemon_child: bool,
    window_visible: bool,
    quick_list_mode: bool,
    quick_list_state: QuickListState,
    saved_full_window_size: Vec2,
    quitting_for_real: bool,
    pending_zoom_percent: Option<u16>,

    bg_tx: Sender<BgMessage>,
    bg_rx: Receiver<BgMessage>,

    launcher_editor: Option<LauncherEditorState>,
    move_appimage_prompt: Option<MoveAppImagePromptState>,
    add_js_state: AddJsAppState,
    add_appimage_state: AddAppImageState,
    settings_state: SettingsViewState,
    terminal_tab_state: TerminalTabState,
    system_desktop_apps: Option<Vec<SystemDesktopApp>>,
    desktop_apps_scanning: bool,

    self_appimage_path: Option<PathBuf>,
    self_update_info: Option<SelfUpdateInfo>,
    self_update_checking: bool,
    self_update_downloading: bool,
    self_update_bytes: u64,
    self_update_total: Option<u64>,
    self_update_ready_version: Option<String>,
    self_update_error: Option<String>,
    self_update_banner_dismissed: bool,
}

fn configure_compact_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.remove("NotoEmoji-Regular");
    fonts.font_data.remove("emoji-icon-font");
    for family_fonts in fonts.families.values_mut() {
        family_fonts.retain(|name| name != "NotoEmoji-Regular" && name != "emoji-icon-font");
    }
    fonts.families.insert(
        egui::FontFamily::Proportional,
        vec!["Ubuntu-Light".to_owned(), "Hack".to_owned()],
    );
    fonts.families.insert(
        egui::FontFamily::Monospace,
        vec!["Hack".to_owned(), "Ubuntu-Light".to_owned()],
    );
    ctx.set_fonts(fonts);
}

impl SimpleAppManagerApp {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        storage: Storage,
        mut config: AppConfig,
        tray: Option<TrayHandle>,
        tray_rx: Option<Receiver<TrayEvent>>,
        tray_fallback_reason: Option<String>,
        daemon_client: Option<DaemonClient>,
        daemon_rx: Option<Receiver<DaemonEvent>>,
        is_daemon_child: bool,
        initial_mode: UiWindowMode,
    ) -> Self {
        let clamped_zoom = config.clamped_ui_scale_percent();
        config.ui_scale_percent = clamped_zoom;
        let lang = resolve_language(config.language);
        let pefl_approved = is_acceptance_valid(config.pefl_accepted_at, current_epoch_secs());
        let pefl_gate = PeflGateState::new(lang);

        let apps = storage.load_apps();
        let sequences = storage.load_sequences();
        let enriched_init = build_enriched_path();
        let cli_statuses = verify_all_cli_apps(&apps, &enriched_init);
        let launcher_paths = LauncherPaths::system_default(storage.pid_dir().to_path_buf());
        let (process_manager, poller_wake) = if daemon_client.is_some() {
            (None, None)
        } else {
            (
                Some(Arc::new(Mutex::new(ProcessManager::new(
                    storage.pid_dir().to_path_buf(),
                )))),
                Some(Arc::new((
                    Mutex::new(PollerWake {
                        apps: apps.clone(),
                        visible: true,
                        fast_until: Some(Instant::now() + Duration::from_secs(6)),
                        wake_now: true,
                        stop: false,
                    }),
                    Condvar::new(),
                ))),
            )
        };

        let (bg_tx, bg_rx) = mpsc::channel();
        let default_appimage_dir = default_appimage_folders()
            .into_iter()
            .next()
            .unwrap_or_else(|| PathBuf::from("."));
        let self_appimage_path = current_self_appimage_path();
        let quick_list_mode = initial_mode == UiWindowMode::Quick && pefl_approved;

        let mut app = Self {
            storage,
            config,
            lang,
            pefl_approved,
            pefl_gate,
            apps,
            sequences,
            cli_statuses,
            runners: Vec::new(),
            running_states: HashMap::new(),
            running_sequences: HashMap::new(),
            updating_app_ids: HashSet::new(),
            process_manager,
            poller_wake,
            launcher_paths,
            icon_cache: AppIconCache::default(),
            active_tab: ActiveTab::Apps,
            filter: DashboardFilter::All,
            search_query: String::new(),
            scanning: false,
            toast: None,
            pending_browser_open: HashMap::new(),
            tray,
            tray_rx,
            tray_fallback_reason,
            last_tray_snapshot: None,
            daemon_client,
            daemon_rx,
            is_daemon_child,
            window_visible: true,
            quick_list_mode,
            quick_list_state: QuickListState {
                focus_search: quick_list_mode,
                ..QuickListState::default()
            },
            saved_full_window_size: egui::vec2(1040.0, 720.0),
            quitting_for_real: false,
            pending_zoom_percent: Some(clamped_zoom),
            bg_tx,
            bg_rx,
            launcher_editor: None,
            move_appimage_prompt: None,
            add_js_state: AddJsAppState::default(),
            add_appimage_state: AddAppImageState::with_default_folder(default_appimage_dir),
            settings_state: SettingsViewState::default(),
            terminal_tab_state: TerminalTabState::default(),
            system_desktop_apps: None,
            desktop_apps_scanning: false,
            self_appimage_path,
            self_update_info: None,
            self_update_checking: false,
            self_update_downloading: false,
            self_update_bytes: 0,
            self_update_total: None,
            self_update_ready_version: None,
            self_update_error: None,
            self_update_banner_dismissed: false,
        };

        configure_compact_fonts(&cc.egui_ctx);
        app.apply_theme(&cc.egui_ctx);
        cc.egui_ctx.set_zoom_factor(clamped_zoom as f32 / 100.0);
        app.start_background_scan(&cc.egui_ctx);
        if !app.is_daemon_child {
            app.start_process_poller(&cc.egui_ctx);
        }
        // Self-update check executes automatically ONCE at startup only
        if app.config.check_self_updates_on_startup {
            app.start_self_update_check(&cc.egui_ctx);
        }
        app.sync_tray();
        app
    }

    fn apply_theme(&self, ctx: &egui::Context) {
        if self.config.theme_dark {
            ctx.set_visuals(egui::Visuals::dark());
        } else {
            ctx.set_visuals(egui::Visuals::light());
        }
    }

    fn apply_ui_scale(&mut self, ctx: &egui::Context, percent: u16) {
        let clamped = percent.clamp(80, 160);
        self.config.ui_scale_percent = clamped;
        self.pending_zoom_percent = Some(clamped);
        ctx.set_zoom_factor(clamped as f32 / 100.0);
        let _ = self.storage.save_config(&self.config);
        let zoom = (clamped as f32 / 100.0).max(1.0);
        let min_size = if self.quick_list_mode {
            egui::vec2(380.0 / zoom, 440.0 / zoom)
        } else {
            egui::vec2(720.0 / zoom, 500.0 / zoom)
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(min_size));
    }

    fn sync_zoom_from_ctx(&mut self, ctx: &egui::Context) {
        let current = ctx.zoom_factor();
        if !current.is_finite() || current <= 0.0 {
            return;
        }
        let raw_pct = (current * 100.0).round() as i32;
        if let Some(pending) = self.pending_zoom_percent {
            if raw_pct == pending as i32 {
                self.pending_zoom_percent = None;
            }
            return;
        }
        let clamped = raw_pct.clamp(80, 160) as u16;
        if raw_pct != clamped as i32 {
            self.pending_zoom_percent = Some(clamped);
            ctx.set_zoom_factor(clamped as f32 / 100.0);
        }
        if clamped != self.config.ui_scale_percent {
            self.config.ui_scale_percent = clamped;
            let _ = self.storage.save_config(&self.config);
        }
    }

    fn set_toast(&mut self, text: impl Into<String>, level: ToastLevel) {
        self.toast = Some(ToastMessage {
            text: text.into(),
            level,
            created_at: Instant::now(),
        });
    }

    fn start_background_scan(&mut self, ctx: &egui::Context) {
        if self.scanning {
            return;
        }
        self.scanning = true;
        let cfg = self.config.clone();
        let existing = self.apps.clone();
        let paths = self.launcher_paths.clone();
        let tx = self.bg_tx.clone();
        let ctx_clone = ctx.clone();

        thread::spawn(move || {
            let (apps, runners) = scan_all(&cfg, &existing, &paths);
            let _ = tx.send(BgMessage::ScanCompleted { apps, runners });
            ctx_clone.request_repaint();
        });
    }

    fn sync_poller_apps(&self) {
        if let Some(poller_wake) = &self.poller_wake {
            let (lock, _) = &**poller_wake;
            if let Ok(mut guard) = lock.lock() {
                guard.apps = self.apps.clone();
            }
        }
    }

    fn bump_fast_poll(&self) {
        if let Some(poller_wake) = &self.poller_wake {
            let (lock, cvar) = &**poller_wake;
            if let Ok(mut guard) = lock.lock() {
                guard.fast_until = Some(Instant::now() + Duration::from_secs(15));
                guard.wake_now = true;
                cvar.notify_all();
            }
        }
    }

    fn start_process_poller(&self, ctx: &egui::Context) {
        let (Some(pm), Some(poller_wake)) = (&self.process_manager, &self.poller_wake) else {
            return;
        };
        let pm = Arc::clone(pm);
        let poller_wake = Arc::clone(poller_wake);
        let tx = self.bg_tx.clone();
        let ctx_clone = ctx.clone();
        let base_interval_ms = self.config.poll_interval_ms.max(1500);

        thread::spawn(move || {
            let mut last_snapshot: HashMap<String, RunningAppState> = HashMap::new();
            let mut sent_once = false;
            let mut was_idle_trimmed = false;
            loop {
                let (apps, visible) = {
                    let (lock, _) = &*poller_wake;
                    let Ok(mut guard) = lock.lock() else {
                        break;
                    };
                    if guard.stop {
                        break;
                    }
                    guard.wake_now = false;
                    if guard.fast_until.is_some_and(|t| Instant::now() >= t) {
                        guard.fast_until = None;
                    }
                    (guard.apps.clone(), guard.visible)
                };

                let snapshot = if let Ok(mut guard) = pm.lock() {
                    let snap = guard.refresh_running_states_with_options(&apps, visible);
                    if !visible && snap.is_empty() {
                        guard.clear_cached_system();
                    }
                    snap
                } else {
                    HashMap::new()
                };

                if !visible && snapshot.is_empty() {
                    if !was_idle_trimmed {
                        trim_process_heap();
                        was_idle_trimmed = true;
                    }
                } else {
                    was_idle_trimmed = false;
                }

                if !sent_once || snapshots_meaningfully_differ(&last_snapshot, &snapshot, visible) {
                    if tx
                        .send(BgMessage::ProcessSnapshot(snapshot.clone()))
                        .is_err()
                    {
                        break;
                    }
                    ctx_clone.request_repaint();
                    sent_once = true;
                }
                last_snapshot = snapshot;

                let (lock, cvar) = &*poller_wake;
                let mut guard = match lock.lock() {
                    Ok(g) => g,
                    Err(_) => break,
                };
                if guard.stop {
                    break;
                }
                if guard.wake_now {
                    continue;
                }
                let in_fast = guard.fast_until.is_some_and(|until| Instant::now() < until);
                let target_wait = if in_fast {
                    Duration::from_millis(1500)
                } else if guard.visible && !last_snapshot.is_empty() {
                    Duration::from_millis(base_interval_ms)
                } else if guard.visible {
                    Duration::from_secs(8)
                } else if !last_snapshot.is_empty() {
                    Duration::from_secs(10)
                } else {
                    Duration::from_secs(20)
                };
                let (next_guard, _) = cvar
                    .wait_timeout(guard, target_wait)
                    .unwrap_or_else(|e| e.into_inner());
                guard = next_guard;
                if guard.stop {
                    break;
                }
            }
        });
    }

    fn trigger_immediate_process_refresh(&self, _ctx: &egui::Context) {
        if let Some(client) = &self.daemon_client {
            let _ = client.send(&DaemonRequest::RequestSnapshot);
            return;
        }
        if let Some(poller_wake) = &self.poller_wake {
            let (lock, cvar) = &**poller_wake;
            if let Ok(mut guard) = lock.lock() {
                guard.apps = self.apps.clone();
                guard.wake_now = true;
                cvar.notify_all();
            }
        }
    }

    fn save_all_state(&self) {
        self.sync_poller_apps();
        let _ = self.storage.save_config(&self.config);
        let _ = self.storage.save_apps(&self.apps);
        let _ = self.storage.save_sequences(&self.sequences);
        if let Some(client) = &self.daemon_client {
            let _ = client.send(&DaemonRequest::ReloadState);
        }
    }

    fn sync_tray(&mut self) {
        if self.tray.is_none() {
            return;
        }
        let mut running_items: Vec<TrayRunningItem> = self
            .apps
            .iter()
            .filter_map(|app| {
                self.running_states.get(&app.id).map(|st| TrayRunningItem {
                    id: app.id.clone(),
                    name: app.name.clone(),
                    primary_url: st.primary_url.clone(),
                })
            })
            .collect();
        running_items.sort_by_key(|a| a.name.to_lowercase());

        let snapshot = TrayStateSnapshot {
            language: self.lang,
            window_visible: self.window_visible,
            quick_list_open: self.quick_list_mode,
            running_apps: running_items,
        };

        if self.last_tray_snapshot.as_ref() != Some(&snapshot) {
            if let Some(tray) = &mut self.tray {
                tray.update(snapshot.clone());
            }
            self.last_tray_snapshot = Some(snapshot);
        }
    }

    fn toggle_language_quick(&mut self) {
        let next = match self.lang {
            Language::En => LanguagePreference::It,
            Language::It => LanguagePreference::En,
        };
        self.config.language = next;
        self.lang = resolve_language(next);
        self.pefl_gate.view_language = self.lang;
        let _ = self.storage.save_config(&self.config);
        if let Some(client) = &self.daemon_client {
            let _ = client.send(&DaemonRequest::ReloadState);
        }
        self.sync_tray();
    }

    fn quit_app(&mut self, ctx: &egui::Context) {
        self.save_all_state();
        self.quitting_for_real = true;
        if let Some(poller_wake) = &self.poller_wake {
            let (lock, cvar) = &**poller_wake;
            if let Ok(mut guard) = lock.lock() {
                guard.stop = true;
                guard.wake_now = true;
                cvar.notify_all();
            }
        }
        if let Some(client) = &self.daemon_client {
            let _ = client.send(&DaemonRequest::QuitDaemon);
        }
        if let Some(tray) = &mut self.tray {
            tray.shutdown();
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn launch_app_by_id(&mut self, app_id: &str, ctx: &egui::Context) {
        let Some(app) = self.apps.iter().find(|a| a.id == app_id).cloned() else {
            return;
        };
        if let Some(client) = &self.daemon_client {
            if let Err(err) = client.send(&DaemonRequest::LaunchApp {
                app_id: app.id.clone(),
            }) {
                self.set_toast(err, ToastLevel::Error);
            } else if self.config.auto_open_browser_on_launch {
                self.pending_browser_open
                    .insert(app.id.clone(), Instant::now());
            }
            return;
        }
        let enriched = build_enriched_path();
        let res = if let Some(pm) = &self.process_manager {
            if let Ok(mut guard) = pm.lock() {
                guard.launch_app(&app, &enriched, &self.runners)
            } else {
                Err("Process manager lock unavailable".to_string())
            }
        } else {
            Err("Process manager unavailable".to_string())
        };

        match res {
            Ok(pid) => {
                self.set_toast(
                    app_launched_toast(self.lang, &app.name, pid),
                    ToastLevel::Info,
                );
                if self.config.auto_open_browser_on_launch {
                    self.pending_browser_open
                        .insert(app.id.clone(), Instant::now());
                }
                self.bump_fast_poll();
                self.trigger_immediate_process_refresh(ctx);
            }
            Err(err) => {
                self.set_toast(err, ToastLevel::Error);
            }
        }
    }

    fn stop_app_by_id(&mut self, app_id: &str, force: bool, ctx: &egui::Context) {
        let Some(app) = self.apps.iter().find(|a| a.id == app_id).cloned() else {
            return;
        };
        let Some(state) = self.running_states.get(app_id).cloned() else {
            return;
        };
        if let Some(client) = &self.daemon_client {
            if let Err(err) = client.send(&DaemonRequest::StopApp {
                app_id: app.id.clone(),
                force,
            }) {
                self.set_toast(err, ToastLevel::Error);
            }
            return;
        }

        let res = if let Some(pm) = &self.process_manager {
            if let Ok(mut guard) = pm.lock() {
                if force {
                    guard.force_kill_app(&app, &state)
                } else {
                    guard.stop_app(&app, &state)
                }
            } else {
                Err("Process manager lock unavailable".to_string())
            }
        } else {
            Err("Process manager unavailable".to_string())
        };

        match res {
            Ok(()) => {
                self.running_states.remove(app_id);
                self.pending_browser_open.remove(app_id);
                self.set_toast(app_stopped_toast(self.lang, &app.name), ToastLevel::Info);
                self.sync_tray();
                self.bump_fast_poll();
                self.trigger_immediate_process_refresh(ctx);
            }
            Err(err) => {
                // Keep app in running_states so the user can click Force Kill.
                self.set_toast(err, ToastLevel::Error);
                self.bump_fast_poll();
                self.trigger_immediate_process_refresh(ctx);
            }
        }
    }

    fn run_sequence_by_id(&mut self, seq_id: &str, ctx: &egui::Context) {
        if self.running_sequences.contains_key(seq_id) {
            return;
        }
        let Some(seq) = self.sequences.iter().find(|s| s.id == seq_id).cloned() else {
            return;
        };
        if let Some(client) = &self.daemon_client {
            if let Err(err) = client.send(&DaemonRequest::RunSequence {
                seq_id: seq.id.clone(),
            }) {
                self.set_toast(err, ToastLevel::Error);
            } else {
                let total = seq.steps.len().max(1);
                self.running_sequences.insert(
                    seq.id.clone(),
                    seq_step_progress_text(self.lang, 1, total, &seq.name),
                );
            }
            return;
        }
        let Some(pm) = &self.process_manager else {
            self.set_toast("Process manager unavailable".to_string(), ToastLevel::Error);
            return;
        };
        let total = seq.steps.len().max(1);
        self.running_sequences.insert(
            seq.id.clone(),
            seq_step_progress_text(self.lang, 1, total, &seq.name),
        );
        let apps = self.apps.clone();
        let runners = self.runners.clone();
        let pm = Arc::clone(pm);
        let enriched = build_enriched_path();
        let tx = self.bg_tx.clone();
        let ctx_clone = ctx.clone();
        let seq_id_owned = seq.id.clone();
        let seq_id_prog = seq.id.clone();
        let tx_prog = tx.clone();
        let ctx_prog = ctx_clone.clone();
        let name = seq.name.clone();

        self.bump_fast_poll();
        thread::spawn(move || {
            let result = execute_sequence(
                &seq,
                &apps,
                &runners,
                &enriched,
                &pm,
                move |step_idx, total_steps, label| {
                    let _ = tx_prog.send(BgMessage::SequenceProgress {
                        seq_id: seq_id_prog.clone(),
                        step_idx,
                        total: total_steps,
                        label,
                    });
                    ctx_prog.request_repaint();
                },
            );
            let _ = tx.send(BgMessage::SequenceFinished {
                seq_id: seq_id_owned,
                name,
                result,
            });
            ctx_clone.request_repaint();
        });
    }

    fn stop_sequence_by_id(&mut self, seq_id: &str, ctx: &egui::Context) {
        if let Some(client) = &self.daemon_client {
            if self.running_sequences.contains_key(seq_id) {
                let _ = client.send(&DaemonRequest::StopSequence {
                    seq_id: seq_id.to_string(),
                });
            }
        }
        let step_ids: Vec<String> = self
            .sequences
            .iter()
            .find(|s| s.id == seq_id)
            .map(|seq| {
                seq.steps
                    .iter()
                    .rev()
                    .filter_map(|st| match &st.target {
                        SequenceStepTarget::ManagedApp { app_id, .. } => Some(app_id.clone()),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        for app_id in step_ids {
            if self.running_states.contains_key(&app_id) {
                self.stop_app_by_id(&app_id, false, ctx);
            }
        }
    }

    fn trigger_app_update(&mut self, app_id: &str, ctx: &egui::Context) {
        let Some(app) = self.apps.iter().find(|a| a.id == app_id).cloned() else {
            return;
        };
        if !self.updating_app_ids.insert(app.id.clone()) {
            return;
        }

        let tx = self.bg_tx.clone();
        let ctx_clone = ctx.clone();

        match &app.kind {
            AppKind::AppImage { path, .. } => {
                let Some(url) = app
                    .update
                    .update_url
                    .clone()
                    .filter(|u| !u.trim().is_empty())
                else {
                    self.updating_app_ids.remove(&app.id);
                    return;
                };
                let existing_path = path.clone();
                let dest_dir = existing_path
                    .parent()
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("."));
                let id_clone = app.id.clone();

                thread::spawn(move || {
                    let result =
                        download_appimage(&url, &dest_dir, Some(&existing_path), None, |_, _| {});
                    let _ = tx.send(BgMessage::AppImageUpdateCompleted {
                        app_id: id_clone,
                        result,
                    });
                    ctx_clone.request_repaint();
                });
            }
            AppKind::JsRunner { .. } => {
                let runners = self.runners.clone();
                let enriched = build_enriched_path();
                let id_clone = app.id.clone();
                thread::spawn(move || {
                    let result = refresh_js_app(&app, &enriched, &runners);
                    let _ = tx.send(BgMessage::JsRefreshCompleted {
                        app_id: id_clone,
                        result,
                    });
                    ctx_clone.request_repaint();
                });
            }
            AppKind::PipApp {
                package, installer, ..
            } => {
                let package = package.clone();
                let installer = *installer;
                let enriched = build_enriched_path();
                let id_clone = app.id.clone();
                thread::spawn(move || {
                    let result = refresh_pip_app(&package, installer, &enriched);
                    let _ = tx.send(BgMessage::PipRefreshCompleted {
                        app_id: id_clone,
                        result,
                    });
                    ctx_clone.request_repaint();
                });
            }
            AppKind::CliCommand { .. } => {
                self.updating_app_ids.remove(&app.id);
            }
        }
    }

    fn active_icons_dir(&self) -> &std::path::Path {
        #[cfg(target_os = "macos")]
        {
            &self.launcher_paths.macos_icons_dir
        }
        #[cfg(not(target_os = "macos"))]
        {
            &self.launcher_paths.linux_icons_dir
        }
    }

    fn start_icon_fetch(
        &mut self,
        url: String,
        slug: String,
        target: IconFetchTarget,
        ctx: &egui::Context,
    ) {
        match &target {
            IconFetchTarget::LauncherEditor => {
                if let Some(ed) = &mut self.launcher_editor {
                    ed.icon_fetching = true;
                }
            }
            IconFetchTarget::AddJs => {
                self.add_js_state.icon_fetching = true;
            }
            IconFetchTarget::AddPip => {
                self.add_js_state.pip_icon_fetching = true;
            }
            IconFetchTarget::AddAppImage => {
                self.add_appimage_state.icon_fetching = true;
            }
            IconFetchTarget::SequenceEditor => {
                if let Some(ed) = &mut self.terminal_tab_state.seq_editor {
                    ed.icon_fetching = true;
                }
            }
            IconFetchTarget::SaveAppIcon { .. } | IconFetchTarget::SaveSequenceIcon { .. } => {}
        }

        let icons_dir = self.active_icons_dir().to_path_buf();
        let tx = self.bg_tx.clone();
        let ctx_clone = ctx.clone();
        thread::spawn(move || {
            let result = fetch_and_save_web_icon(&url, &icons_dir, &slug);
            let _ = tx.send(BgMessage::IconFetched { target, result });
            ctx_clone.request_repaint();
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn start_appimage_download(
        &mut self,
        url: String,
        target_folder: PathBuf,
        display_name: String,
        save_update_url: String,
        custom_icon: Option<PathBuf>,
        custom_icon_url: Option<String>,
        linux_png_icon_fallback: bool,
        create_launcher: bool,
        ctx: &egui::Context,
    ) {
        let tx = self.bg_tx.clone();
        let ctx_clone = ctx.clone();
        let fallback_name = url
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("app.AppImage");
        let preferred_filename = if display_name.trim().is_empty() {
            None
        } else {
            Some(canonical_appimage_filename(&display_name, fallback_name))
        };

        thread::spawn(move || {
            let tx_prog = tx.clone();
            let ctx_prog = ctx_clone.clone();
            let result = download_appimage(
                &url,
                &target_folder,
                None,
                preferred_filename.as_deref(),
                move |bytes, total| {
                    let _ = tx_prog.send(BgMessage::DownloadProgress { bytes, total });
                    ctx_prog.request_repaint();
                },
            );
            let _ = tx.send(BgMessage::AppImageInstallCompleted {
                result,
                display_name,
                update_url: save_update_url,
                custom_icon,
                custom_icon_url,
                linux_png_icon_fallback,
                create_launcher,
            });
            ctx_clone.request_repaint();
        });
    }

    fn start_self_update_check(&mut self, ctx: &egui::Context) {
        if self.self_update_checking || self.self_update_downloading {
            return;
        }
        self.self_update_checking = true;
        let tx = self.bg_tx.clone();
        let ctx_clone = ctx.clone();
        let self_path = self.self_appimage_path.clone();

        thread::spawn(move || {
            let result = check_self_update(CURRENT_APP_VERSION, self_path);
            let _ = tx.send(BgMessage::SelfUpdateChecked(result));
            ctx_clone.request_repaint();
        });
    }

    fn start_self_appimage_update(&mut self, ctx: &egui::Context) {
        if self.self_update_downloading {
            return;
        }
        let Some(appimage_path) = self.self_appimage_path.clone() else {
            return;
        };
        let Some(info) = &self.self_update_info else {
            return;
        };
        let Some(download_url) = info.appimage_download_url.clone() else {
            return;
        };
        let version = info.latest_version.clone();

        self.self_update_downloading = true;
        self.self_update_bytes = 0;
        self.self_update_total = None;
        self.self_update_error = None;

        let tx = self.bg_tx.clone();
        let ctx_clone = ctx.clone();

        thread::spawn(move || {
            let tx_prog = tx.clone();
            let ctx_prog = ctx_clone.clone();
            let result =
                apply_self_appimage_update(&download_url, &appimage_path, move |bytes, total| {
                    let _ = tx_prog.send(BgMessage::SelfUpdateProgress { bytes, total });
                    ctx_prog.request_repaint();
                });
            let _ = tx.send(BgMessage::SelfUpdateCompleted { result, version });
            ctx_clone.request_repaint();
        });
    }

    fn restart_after_self_update(&mut self, ctx: &egui::Context) {
        let Some(appimage_path) = self.self_appimage_path.clone() else {
            return;
        };
        if let Some(client) = &self.daemon_client {
            let _ = client.send(&DaemonRequest::RestartSelf {
                path: appimage_path,
            });
            self.quitting_for_real = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        match restart_self_appimage(&appimage_path) {
            Ok(()) => {
                self.quitting_for_real = true;
                if let Some(tray) = &mut self.tray {
                    tray.shutdown();
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(err) => {
                self.set_toast(err, ToastLevel::Error);
            }
        }
    }

    fn drain_background_messages(&mut self, ctx: &egui::Context) {
        let messages: Vec<BgMessage> = self.bg_rx.try_iter().collect();
        for msg in messages {
            match msg {
                BgMessage::ScanCompleted { apps, runners } => {
                    self.apps = apps;
                    self.runners = runners;
                    self.scanning = false;
                    self.icon_cache.clear();
                    self.cli_statuses = verify_all_cli_apps(&self.apps, &build_enriched_path());
                    self.save_all_state();
                    self.bump_fast_poll();
                    self.trigger_immediate_process_refresh(ctx);
                    trim_process_heap();
                }
                BgMessage::ProcessSnapshot(snapshot) => {
                    self.running_states = snapshot;
                    self.auto_open_pending_browsers();
                    self.sync_tray();
                }
                BgMessage::DesktopAppsScanned(dapps) => {
                    self.system_desktop_apps = Some(dapps);
                    self.desktop_apps_scanning = false;
                }
                BgMessage::SequenceProgress {
                    seq_id,
                    step_idx,
                    total,
                    label,
                } => {
                    self.running_sequences.insert(
                        seq_id,
                        seq_step_progress_text(self.lang, step_idx, total, &label),
                    );
                }
                BgMessage::SequenceFinished {
                    seq_id,
                    name,
                    result,
                } => {
                    self.running_sequences.remove(&seq_id);
                    match result {
                        Ok(()) => {
                            self.set_toast(seq_completed_toast(self.lang, &name), ToastLevel::Info);
                        }
                        Err(err) => {
                            self.set_toast(err, ToastLevel::Error);
                        }
                    }
                    self.bump_fast_poll();
                    self.trigger_immediate_process_refresh(ctx);
                }
                BgMessage::DownloadProgress { bytes, total } => {
                    self.add_appimage_state.progress_bytes = bytes;
                    self.add_appimage_state.progress_total = total;
                }
                BgMessage::AppImageInstallCompleted {
                    result,
                    display_name,
                    update_url,
                    custom_icon,
                    custom_icon_url,
                    linux_png_icon_fallback,
                    create_launcher,
                } => {
                    self.add_appimage_state.downloading = false;
                    match result {
                        Ok(dl) => {
                            let fname = dl
                                .installed_path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("AppImage");
                            let title = if display_name.is_empty() {
                                clean_appimage_display_name(fname)
                            } else {
                                display_name
                            };
                            let stem = dl
                                .installed_path
                                .file_stem()
                                .and_then(|n| n.to_str())
                                .unwrap_or(fname);
                            let mut app = ManagedApp {
                                id: format!("appimage:{}", slugify(stem)),
                                name: title.clone(),
                                description: format!("AppImage ({})", dl.installed_path.display()),
                                kind: AppKind::AppImage {
                                    path: dl.installed_path,
                                    extra_args: Vec::new(),
                                    working_dir: None,
                                },
                                launcher: None,
                                icon_path: custom_icon.clone(),
                                update: UpdateConfig {
                                    update_url: Some(update_url),
                                    last_updated: Some(chrono::Utc::now().to_rfc3339()),
                                    ..UpdateConfig::default()
                                },
                                discovered_source: DiscoverySource::Manual,
                                favorite: false,
                                custom_port: None,
                                custom_url: None,
                                notes: String::new(),
                                clean_library_env: None,
                                custom_env_vars: Vec::new(),
                                linux_png_icon_fallback,
                            };

                            if create_launcher && custom_icon_url.is_none() {
                                let enriched = build_enriched_path();
                                if let Err(e) = create_or_update_launcher(
                                    &mut app,
                                    &self.launcher_paths,
                                    &enriched,
                                    vec!["Utility".to_string()],
                                    false,
                                    custom_icon.as_deref(),
                                ) {
                                    self.set_toast(e, ToastLevel::Error);
                                }
                            } else if let Some(ic) = custom_icon.as_deref() {
                                let slug = app.slug();
                                if let Ok(dest) = prepare_launcher_icon(
                                    &app,
                                    &slug,
                                    self.active_icons_dir(),
                                    Some(ic),
                                ) {
                                    app.icon_path = Some(dest);
                                }
                            }
                            if let Some(p) = &app.icon_path {
                                self.icon_cache.invalidate(p);
                            }

                            let app_id = app.id.clone();
                            let app_slug = app.slug();
                            self.apps.retain(|a| a.id != app.id);
                            self.apps.push(app);
                            self.save_all_state();

                            if let Some(icon_url) = custom_icon_url {
                                self.start_icon_fetch(
                                    icon_url,
                                    app_slug,
                                    IconFetchTarget::SaveAppIcon {
                                        app_id,
                                        create_launcher,
                                    },
                                    ctx,
                                );
                            }

                            self.add_appimage_state.download_url.clear();
                            self.add_appimage_state.name.clear();
                            self.add_appimage_state.custom_icon.clear();
                            self.active_tab = ActiveTab::Apps;
                            self.set_toast(update_done_toast(self.lang, &title), ToastLevel::Info);
                        }
                        Err(err) => {
                            self.add_appimage_state.error = Some(err.clone());
                            self.set_toast(err, ToastLevel::Error);
                        }
                    }
                }
                BgMessage::AppImageUpdateCompleted { app_id, result } => {
                    self.updating_app_ids.remove(&app_id);
                    match result {
                        Ok(dl) => {
                            if let Some(app) = self.apps.iter_mut().find(|a| a.id == app_id) {
                                app.update.last_updated = Some(chrono::Utc::now().to_rfc3339());
                                if let AppKind::AppImage { path, .. } = &mut app.kind {
                                    *path = dl.installed_path;
                                }
                                let detail = dl.release_tag.unwrap_or_else(|| app.name.clone());
                                self.set_toast(
                                    update_done_toast(self.lang, &detail),
                                    ToastLevel::Info,
                                );
                            }
                            self.save_all_state();
                        }
                        Err(err) => {
                            self.set_toast(err, ToastLevel::Error);
                        }
                    }
                }
                BgMessage::JsRefreshCompleted { app_id, result }
                | BgMessage::PipRefreshCompleted { app_id, result } => {
                    self.updating_app_ids.remove(&app_id);
                    match result {
                        Ok(detail) => {
                            if let Some(app) = self.apps.iter_mut().find(|a| a.id == app_id) {
                                app.update.last_checked = Some(chrono::Utc::now().to_rfc3339());
                            }
                            self.save_all_state();
                            self.set_toast(update_done_toast(self.lang, &detail), ToastLevel::Info);
                        }
                        Err(err) => {
                            self.set_toast(err, ToastLevel::Error);
                        }
                    }
                }
                BgMessage::IconFetched { target, result } => match target {
                    IconFetchTarget::LauncherEditor => {
                        if let Some(ed) = &mut self.launcher_editor {
                            ed.icon_fetching = false;
                            match result {
                                Ok(path) => {
                                    self.icon_cache.invalidate(&path);
                                    ed.custom_icon_str = path.to_string_lossy().into_owned();
                                }
                                Err(err) => self.set_toast(err, ToastLevel::Error),
                            }
                        }
                    }
                    IconFetchTarget::AddJs => {
                        self.add_js_state.icon_fetching = false;
                        match result {
                            Ok(path) => {
                                self.icon_cache.invalidate(&path);
                                self.add_js_state.custom_icon = path.to_string_lossy().into_owned();
                            }
                            Err(err) => self.set_toast(err, ToastLevel::Error),
                        }
                    }
                    IconFetchTarget::AddPip => {
                        self.add_js_state.pip_icon_fetching = false;
                        match result {
                            Ok(path) => {
                                self.icon_cache.invalidate(&path);
                                self.add_js_state.pip_custom_icon =
                                    path.to_string_lossy().into_owned();
                            }
                            Err(err) => self.set_toast(err, ToastLevel::Error),
                        }
                    }
                    IconFetchTarget::AddAppImage => {
                        self.add_appimage_state.icon_fetching = false;
                        match result {
                            Ok(path) => {
                                self.icon_cache.invalidate(&path);
                                self.add_appimage_state.custom_icon =
                                    path.to_string_lossy().into_owned();
                            }
                            Err(err) => self.set_toast(err, ToastLevel::Error),
                        }
                    }
                    IconFetchTarget::SequenceEditor => {
                        if let Some(ed) = &mut self.terminal_tab_state.seq_editor {
                            ed.icon_fetching = false;
                            match result {
                                Ok(path) => {
                                    self.icon_cache.invalidate(&path);
                                    ed.custom_icon = path.to_string_lossy().into_owned();
                                }
                                Err(err) => self.set_toast(err, ToastLevel::Error),
                            }
                        }
                    }
                    IconFetchTarget::SaveAppIcon {
                        app_id,
                        create_launcher,
                    } => match result {
                        Ok(path) => {
                            self.icon_cache.invalidate(&path);
                            let mut err_toast: Option<String> = None;
                            if let Some(app) = self.apps.iter_mut().find(|a| a.id == app_id) {
                                app.icon_path = Some(path.clone());
                                if create_launcher || app.has_active_launcher() {
                                    let enriched = build_enriched_path();
                                    let cats = app
                                        .launcher
                                        .as_ref()
                                        .map(|l| l.categories.clone())
                                        .filter(|c| !c.is_empty())
                                        .unwrap_or_else(|| vec!["Utility".to_string()]);
                                    let terminal =
                                        app.launcher.as_ref().is_some_and(|l| l.terminal);
                                    if let Err(e) = create_or_update_launcher(
                                        app,
                                        &self.launcher_paths,
                                        &enriched,
                                        cats,
                                        terminal,
                                        Some(path.as_path()),
                                    ) {
                                        err_toast = Some(e);
                                    }
                                    if let Some(new_icon) = &app.icon_path {
                                        self.icon_cache.invalidate(new_icon);
                                    }
                                }
                            }
                            if let Some(e) = err_toast {
                                self.set_toast(e, ToastLevel::Error);
                            }
                            self.save_all_state();
                        }
                        Err(err) => self.set_toast(err, ToastLevel::Error),
                    },
                    IconFetchTarget::SaveSequenceIcon { seq_id } => match result {
                        Ok(path) => {
                            self.icon_cache.invalidate(&path);
                            let apps_snapshot = self.apps.clone();
                            let paths = self.launcher_paths.clone();
                            let mut err_toast: Option<String> = None;
                            if let Some(seq) = self.sequences.iter_mut().find(|s| s.id == seq_id) {
                                seq.icon_path = Some(path.clone());
                                if seq.has_active_launcher() {
                                    let enriched = build_enriched_path();
                                    if let Err(e) = create_or_update_sequence_launcher(
                                        seq,
                                        &apps_snapshot,
                                        &paths,
                                        &enriched,
                                        Some(path.as_path()),
                                    ) {
                                        err_toast = Some(e);
                                    }
                                    if let Some(new_icon) = &seq.icon_path {
                                        self.icon_cache.invalidate(new_icon);
                                    }
                                }
                            }
                            if let Some(e) = err_toast {
                                self.set_toast(e, ToastLevel::Error);
                            }
                            self.save_all_state();
                        }
                        Err(err) => self.set_toast(err, ToastLevel::Error),
                    },
                },
                BgMessage::SelfUpdateChecked(result) => {
                    self.self_update_checking = false;
                    if let Ok(info) = result {
                        self.self_update_error = None;
                        if info.is_update_available {
                            self.self_update_banner_dismissed = false;
                        }
                        self.self_update_info = Some(info);
                    }
                    trim_process_heap();
                }
                BgMessage::SelfUpdateProgress { bytes, total } => {
                    self.self_update_bytes = bytes;
                    self.self_update_total = total;
                }
                BgMessage::SelfUpdateCompleted { result, version } => {
                    self.self_update_downloading = false;
                    match result {
                        Ok(dl) => {
                            self.self_appimage_path = Some(dl.installed_path);
                            self.self_update_ready_version = Some(version.clone());
                            self.self_update_error = None;
                            self.self_update_banner_dismissed = false;
                            self.set_toast(
                                self_update_ready_text(self.lang, &version),
                                ToastLevel::Info,
                            );
                        }
                        Err(err) => {
                            self.self_update_error = Some(err.clone());
                            self.set_toast(err, ToastLevel::Error);
                        }
                    }
                }
                BgMessage::CliProbeCompleted(probe) => {
                    let ed = &mut self.terminal_tab_state.cli_editor;
                    ed.probing = false;
                    ed.probe_status = Some(probe.detail.clone());
                    if let Some(p) = probe.port {
                        ed.custom_port = p.to_string();
                    }
                    if let Some(detected_url) = probe.url {
                        let existing_trimmed = ed.custom_url.trim();
                        if existing_trimmed.is_empty() {
                            ed.custom_url = detected_url;
                        } else if existing_trimmed.starts_with('/') {
                            if let Some(p) = probe.port {
                                ed.custom_url = format!("http://localhost:{p}{existing_trimmed}");
                            }
                        } else {
                            let existing_has_path = existing_trimmed
                                .split("://")
                                .nth(1)
                                .is_some_and(|after_scheme| {
                                    after_scheme
                                        .find('/')
                                        .is_some_and(|idx| after_scheme[idx..].len() > 1)
                                });
                            if existing_has_path {
                                if let Some(p) = probe.port {
                                    ed.custom_url = crate::process_manager::replace_url_port(
                                        existing_trimmed,
                                        p,
                                    );
                                }
                            } else {
                                ed.custom_url = detected_url;
                            }
                        }
                    }
                }
            }
        }
    }

    fn auto_open_pending_browsers(&mut self) {
        let now = Instant::now();
        self.pending_browser_open
            .retain(|_, t| now.duration_since(*t) <= Duration::from_secs(25));
        let mut opened_ids = Vec::new();
        for app_id in self.pending_browser_open.keys() {
            if let Some(st) = self.running_states.get(app_id) {
                if let Some(url) = &st.primary_url {
                    let _ = open_url_in_browser(url);
                    opened_ids.push(app_id.clone());
                }
            }
        }
        for id in opened_ids {
            self.pending_browser_open.remove(&id);
        }
    }

    fn on_window_hidden_to_tray(&mut self) {
        self.window_visible = false;
        if let Some(poller_wake) = &self.poller_wake {
            let (lock, cvar) = &**poller_wake;
            if let Ok(mut guard) = lock.lock() {
                guard.visible = false;
                cvar.notify_all();
            }
        }
        self.icon_cache.clear();
        if self.terminal_tab_state.seq_editor.is_none() {
            self.system_desktop_apps = None;
        }
        if self.running_states.is_empty() {
            if let Some(pm) = &self.process_manager {
                if let Ok(mut guard) = pm.lock() {
                    guard.clear_cached_system();
                }
            }
        }
        trim_process_heap();
    }

    fn on_window_shown(&mut self, ctx: &egui::Context) {
        self.window_visible = true;
        if let Some(poller_wake) = &self.poller_wake {
            let (lock, cvar) = &**poller_wake;
            if let Ok(mut guard) = lock.lock() {
                guard.visible = true;
                guard.fast_until = Some(Instant::now() + Duration::from_secs(15));
                guard.wake_now = true;
                cvar.notify_all();
            }
        }
        self.trigger_immediate_process_refresh(ctx);
    }

    fn enter_quick_list(&mut self, ctx: &egui::Context) {
        if !self.pefl_approved {
            self.on_window_shown(ctx);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            self.sync_tray();
            return;
        }
        if self.window_visible && !self.quick_list_mode {
            if let Some(rect) = ctx.input(|i| i.viewport().inner_rect) {
                self.saved_full_window_size = rect.size();
            }
        }
        self.quick_list_mode = true;
        self.quick_list_state.search.clear();
        self.quick_list_state.focus_search = true;
        self.on_window_shown(ctx);
        let zoom = ctx.zoom_factor().max(1.0);
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(
            380.0 / zoom,
            440.0 / zoom,
        )));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(460.0, 580.0)));
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        self.sync_tray();
    }

    fn exit_quick_list_to_full(&mut self, ctx: &egui::Context) {
        self.quick_list_mode = false;
        let zoom = ctx.zoom_factor().max(1.0);
        let min_w = 720.0 / zoom;
        let min_h = 500.0 / zoom;
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(
            min_w, min_h,
        )));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
            self.saved_full_window_size.x.max(min_w),
            self.saved_full_window_size.y.max(min_h),
        )));
        self.on_window_shown(ctx);
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        self.sync_tray();
    }

    fn hide_window_to_tray(&mut self, ctx: &egui::Context) {
        if self.is_daemon_child {
            self.save_all_state();
            self.quitting_for_real = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if self.window_visible && !self.quick_list_mode {
            if let Some(rect) = ctx.input(|i| i.viewport().inner_rect) {
                self.saved_full_window_size = rect.size();
            }
        }
        self.quick_list_mode = false;
        self.on_window_hidden_to_tray();
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        self.sync_tray();
    }

    fn drain_tray_events(&mut self, ctx: &egui::Context) {
        let events: Vec<TrayEvent> = self
            .tray_rx
            .as_ref()
            .map(|rx| rx.try_iter().collect())
            .unwrap_or_default();
        for ev in events {
            match ev {
                TrayEvent::ShowWindow => {
                    self.exit_quick_list_to_full(ctx);
                }
                TrayEvent::HideWindow => {
                    self.hide_window_to_tray(ctx);
                }
                TrayEvent::ToggleWindow => {
                    if self.window_visible && !self.quick_list_mode {
                        self.hide_window_to_tray(ctx);
                    } else {
                        self.exit_quick_list_to_full(ctx);
                    }
                }
                TrayEvent::ToggleQuickList => {
                    if self.window_visible && self.quick_list_mode {
                        self.hide_window_to_tray(ctx);
                    } else {
                        self.enter_quick_list(ctx);
                    }
                }
                TrayEvent::Rescan => {
                    self.start_background_scan(ctx);
                }
                TrayEvent::OpenBrowser(url) => {
                    if let Err(e) = open_url_in_browser(&url) {
                        self.set_toast(e, ToastLevel::Error);
                    }
                }
                TrayEvent::StopApp(id) => {
                    self.stop_app_by_id(&id, false, ctx);
                }
                TrayEvent::Quit => {
                    self.quit_app(ctx);
                }
            }
        }
    }

    fn drain_daemon_events(&mut self, ctx: &egui::Context) {
        let events: Vec<DaemonEvent> = self
            .daemon_rx
            .as_ref()
            .map(|rx| rx.try_iter().collect())
            .unwrap_or_default();
        for ev in events {
            match ev {
                DaemonEvent::RunningSnapshot(snapshot) => {
                    self.running_states = snapshot;
                    self.auto_open_pending_browsers();
                }
                DaemonEvent::SequenceProgress {
                    seq_id,
                    step_idx,
                    total,
                    label,
                } => {
                    self.running_sequences.insert(
                        seq_id,
                        seq_step_progress_text(self.lang, step_idx, total, &label),
                    );
                }
                DaemonEvent::SequenceFinished {
                    seq_id,
                    name,
                    result,
                } => {
                    self.running_sequences.remove(&seq_id);
                    match result {
                        Ok(()) => {
                            self.set_toast(seq_completed_toast(self.lang, &name), ToastLevel::Info);
                        }
                        Err(err) => {
                            self.set_toast(err, ToastLevel::Error);
                        }
                    }
                }
                DaemonEvent::SwitchMode(mode) => match mode {
                    UiWindowMode::Quick => self.enter_quick_list(ctx),
                    UiWindowMode::Full => self.exit_quick_list_to_full(ctx),
                },
                DaemonEvent::HideAndExit => {
                    self.save_all_state();
                    self.quitting_for_real = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                DaemonEvent::TriggerRescan => {
                    self.start_background_scan(ctx);
                }
                DaemonEvent::Toast { text, is_error } => {
                    self.set_toast(
                        text,
                        if is_error {
                            ToastLevel::Error
                        } else {
                            ToastLevel::Info
                        },
                    );
                }
            }
        }
    }

    fn handle_window_close_request(&mut self, ctx: &egui::Context) {
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        if !close_requested || self.quitting_for_real {
            return;
        }
        if self.is_daemon_child {
            self.save_all_state();
            if self.config.close_to_tray || self.quick_list_mode || !self.pefl_approved {
                // Closing the GUI subprocess drops RAM to headless daemon while keeping tray alive.
                self.quitting_for_real = true;
            } else if let Some(client) = &self.daemon_client {
                let _ = client.send(&DaemonRequest::QuitDaemon);
                self.quitting_for_real = true;
            }
            return;
        }
        if (self.config.close_to_tray || self.quick_list_mode)
            && self.tray.is_some()
            && self.pefl_approved
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_window_to_tray(ctx);
        } else if let Some(tray) = &mut self.tray {
            tray.shutdown();
        }
    }

    fn apply_launcher_editor_save(&mut self, ctx: &egui::Context) {
        let Some(editor) = self.launcher_editor.take() else {
            return;
        };
        if !editor.is_edit {
            if let Some(app) = self.apps.iter().find(|a| a.id == editor.app_id) {
                if let AppKind::AppImage { path, .. } = &app.kind {
                    let apps_dir = dedicated_applications_dir();
                    if is_path_in_downloads_dir(path)
                        && !is_path_inside_any_dir(path, std::slice::from_ref(&apps_dir))
                    {
                        let fallback = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("app.AppImage");
                        let app_name = if editor.name.trim().is_empty() {
                            app.name.clone()
                        } else {
                            editor.name.trim().to_string()
                        };
                        let canonical = canonical_appimage_filename(&app_name, fallback);
                        let target_path = apps_dir.join(canonical);
                        self.move_appimage_prompt = Some(MoveAppImagePromptState {
                            app_name,
                            current_path: path.clone(),
                            target_dir: apps_dir,
                            target_path,
                            pending: PendingLauncherCreation::FromEditor(Box::new(editor)),
                        });
                        return;
                    }
                }
            }
        }
        self.finalize_launcher_editor_save(editor, None, ctx);
    }

    fn finalize_launcher_editor_save(
        &mut self,
        editor: LauncherEditorState,
        move_to_dir: Option<&std::path::Path>,
        ctx: &egui::Context,
    ) {
        let Some(idx) = self.apps.iter().position(|a| a.id == editor.app_id) else {
            return;
        };

        let mut app = self.apps[idx].clone();
        if !editor.name.trim().is_empty() {
            app.name = editor.name.trim().to_string();
        }
        app.description = editor.description.trim().to_string();
        app.clean_library_env = Some(editor.clean_library_env);
        app.custom_env_vars = editor.parsed_custom_env_vars();
        app.linux_png_icon_fallback = editor.linux_png_icon_fallback;

        let mut moved_to: Option<PathBuf> = None;
        if let Some(dest_dir) = move_to_dir {
            if let AppKind::AppImage { path, .. } = &mut app.kind {
                let old_path = path.clone();
                let is_self_appimage = self.self_appimage_path.as_ref().is_some_and(|sp| {
                    sp == &old_path
                        || sp.canonicalize().ok().is_some_and(|cs| {
                            old_path.canonicalize().ok().is_some_and(|co| cs == co)
                        })
                });
                match move_appimage_to_dir_named(&old_path, dest_dir, &app.name) {
                    Ok(new_path) => {
                        *path = new_path.clone();
                        let old_default_desc = format!("AppImage ({})", old_path.display());
                        if app.description.is_empty() || app.description == old_default_desc {
                            app.description = format!("AppImage ({})", new_path.display());
                        }
                        if is_self_appimage {
                            self.self_appimage_path = Some(new_path.clone());
                        }
                        moved_to = Some(new_path);
                    }
                    Err(err) => {
                        self.set_toast(err, ToastLevel::Error);
                        return;
                    }
                }
            }
        } else if let AppKind::AppImage { path, .. } = &app.kind {
            let old_path = path.clone();
            let is_self_appimage = self.self_appimage_path.as_ref().is_some_and(|sp| {
                sp == &old_path
                    || sp
                        .canonicalize()
                        .ok()
                        .is_some_and(|cs| old_path.canonicalize().ok().is_some_and(|co| cs == co))
            });
            match rename_managed_appimage_if_needed(&mut app, &dedicated_applications_dir()) {
                Ok(true) => {
                    if let AppKind::AppImage { path: new_path, .. } = &app.kind {
                        let old_default_desc = format!("AppImage ({})", old_path.display());
                        if app.description.is_empty() || app.description == old_default_desc {
                            app.description = format!("AppImage ({})", new_path.display());
                        }
                        if is_self_appimage {
                            self.self_appimage_path = Some(new_path.clone());
                        }
                    }
                }
                Ok(false) => {}
                Err(err) => {
                    self.set_toast(err, ToastLevel::Error);
                }
            }
        }

        app.custom_port = editor.custom_port_str.trim().parse::<u16>().ok();
        app.custom_url = Some(editor.custom_url_str.trim().to_string()).filter(|s| !s.is_empty());
        if matches!(app.kind, AppKind::AppImage { .. }) {
            app.update.update_url =
                Some(editor.update_url_str.trim().to_string()).filter(|s| !s.is_empty());
        }

        let extra_args = editor.parsed_extra_args();
        let working_dir = Some(PathBuf::from(editor.working_dir_str.trim()))
            .filter(|p| !p.as_os_str().is_empty());
        let version_spec = editor.parsed_version_spec();

        match &mut app.kind {
            AppKind::JsRunner {
                extra_args: ea,
                working_dir: wd,
                version_spec: vs,
                ..
            } => {
                *ea = extra_args;
                *wd = working_dir;
                *vs = version_spec;
            }
            AppKind::PipApp {
                extra_args: ea,
                working_dir: wd,
                run_in_terminal: rt,
                ..
            } => {
                *ea = extra_args;
                *wd = working_dir;
                *rt = editor.terminal;
            }
            AppKind::AppImage {
                extra_args: ea,
                working_dir: wd,
                ..
            } => {
                *ea = extra_args;
                *wd = working_dir;
            }
            AppKind::CliCommand {
                extra_args: ea,
                working_dir: wd,
                run_in_terminal: rt,
                ..
            } => {
                *ea = extra_args;
                *wd = working_dir;
                *rt = editor.terminal;
            }
        }

        let icon_trim = editor.custom_icon_str.trim();
        let pending_icon_url = if is_http_url(icon_trim) {
            Some(icon_trim.to_string())
        } else {
            None
        };
        let custom_icon = if pending_icon_url.is_none() {
            Some(PathBuf::from(icon_trim)).filter(|p| p.is_file())
        } else {
            None
        };
        if let Some(prev) = &app.icon_path {
            self.icon_cache.invalidate(prev);
        }
        if let Some(prev_launcher_icon) = app.launcher.as_ref().and_then(|l| l.icon_path.as_ref()) {
            self.icon_cache.invalidate(prev_launcher_icon);
        }
        if custom_icon.is_none() && icon_trim.is_empty() {
            app.icon_path = None;
        }

        let enriched = build_enriched_path();
        let cats = editor.parsed_categories();
        let app_id = app.id.clone();
        let app_slug = app.slug();
        match create_or_update_launcher(
            &mut app,
            &self.launcher_paths,
            &enriched,
            cats,
            editor.terminal,
            custom_icon.as_deref(),
        ) {
            Ok(_) => {
                if let Some(new_icon) = &app.icon_path {
                    self.icon_cache.invalidate(new_icon);
                }
                let msg = match moved_to {
                    Some(dest) => appimage_moved_toast(self.lang, &app.name, &dest),
                    None => launcher_saved_toast(self.lang, &app.name),
                };
                self.apps[idx] = app;
                self.save_all_state();
                self.set_toast(msg, ToastLevel::Info);
            }
            Err(err) => {
                self.apps[idx] = app;
                self.save_all_state();
                self.set_toast(err, ToastLevel::Error);
            }
        }

        if let Some(icon_url) = pending_icon_url {
            self.start_icon_fetch(
                icon_url,
                app_slug,
                IconFetchTarget::SaveAppIcon {
                    app_id,
                    create_launcher: true,
                },
                ctx,
            );
        }
    }

    fn finalize_register_local_appimage(
        &mut self,
        mut app: ManagedApp,
        create_now: bool,
        move_to_dir: Option<&std::path::Path>,
        custom_icon_url: Option<String>,
        ctx: &egui::Context,
    ) {
        let mut moved_to: Option<PathBuf> = None;
        if let Some(dest_dir) = move_to_dir {
            if let AppKind::AppImage { path, .. } = &mut app.kind {
                let old_path = path.clone();
                let is_self_appimage = self.self_appimage_path.as_ref().is_some_and(|sp| {
                    sp == &old_path
                        || sp.canonicalize().ok().is_some_and(|cs| {
                            old_path.canonicalize().ok().is_some_and(|co| cs == co)
                        })
                });
                match move_appimage_to_dir_named(&old_path, dest_dir, &app.name) {
                    Ok(new_path) => {
                        *path = new_path.clone();
                        let old_default_desc = format!("AppImage ({})", old_path.display());
                        if app.description.is_empty() || app.description == old_default_desc {
                            app.description = format!("AppImage ({})", new_path.display());
                        }
                        if is_self_appimage {
                            self.self_appimage_path = Some(new_path.clone());
                        }
                        moved_to = Some(new_path);
                    }
                    Err(err) => {
                        self.set_toast(err, ToastLevel::Error);
                        return;
                    }
                }
            }
        }

        let custom_icon = app.icon_path.clone();
        if create_now && custom_icon_url.is_none() {
            let enriched = build_enriched_path();
            if let Err(e) = create_or_update_launcher(
                &mut app,
                &self.launcher_paths,
                &enriched,
                vec!["Utility".to_string()],
                false,
                custom_icon.as_deref(),
            ) {
                self.set_toast(e, ToastLevel::Error);
            }
        } else if let Some(ic) = custom_icon.as_deref() {
            let slug = app.slug();
            if let Ok(dest) = prepare_launcher_icon(&app, &slug, self.active_icons_dir(), Some(ic))
            {
                app.icon_path = Some(dest);
            }
        }
        if let Some(p) = &app.icon_path {
            self.icon_cache.invalidate(p);
        }

        let app_id = app.id.clone();
        let app_slug = app.slug();
        let name = app.name.clone();
        self.apps.retain(|a| a.id != app.id);
        self.apps.push(app);
        self.save_all_state();

        if let Some(icon_url) = custom_icon_url {
            self.start_icon_fetch(
                icon_url,
                app_slug,
                IconFetchTarget::SaveAppIcon {
                    app_id,
                    create_launcher: create_now,
                },
                ctx,
            );
        }

        self.add_appimage_state.local_path.clear();
        self.add_appimage_state.name.clear();
        self.add_appimage_state.update_url.clear();
        self.add_appimage_state.custom_icon.clear();
        self.active_tab = ActiveTab::Apps;

        let toast_msg = match moved_to {
            Some(dest) => appimage_moved_toast(self.lang, &name, &dest),
            None => app_added_toast(self.lang, &name),
        };
        self.set_toast(toast_msg, ToastLevel::Info);
    }

    fn apply_launcher_editor_remove(&mut self) {
        let Some(editor) = self.launcher_editor.take() else {
            return;
        };
        let Some(idx) = self.apps.iter().position(|a| a.id == editor.app_id) else {
            return;
        };
        let mut app = self.apps[idx].clone();
        match remove_launcher(&mut app, &self.launcher_paths) {
            Ok(()) => {
                let msg = launcher_removed_toast(self.lang, &app.name);
                self.apps[idx] = app;
                self.save_all_state();
                self.set_toast(msg, ToastLevel::Info);
            }
            Err(err) => {
                self.set_toast(err, ToastLevel::Error);
            }
        }
    }

    fn draw_apps_dashboard(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let lang = self.lang;

        // Filter counts (Terminal CLI commands live in the dedicated Terminal & Sequences tab)
        let dashboard_apps: Vec<&ManagedApp> = self
            .apps
            .iter()
            .filter(|a| !a.kind.is_cli_command())
            .collect();
        let total_count = dashboard_apps.len();
        let with_launcher_count = dashboard_apps
            .iter()
            .filter(|a| a.has_active_launcher())
            .count();
        let without_launcher_count = total_count.saturating_sub(with_launcher_count);
        let pip_count = dashboard_apps
            .iter()
            .filter(|a| a.kind.is_pip_app())
            .count();
        let running_count = dashboard_apps
            .iter()
            .filter(|a| self.running_states.contains_key(&a.id))
            .count();

        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.search_query)
                    .desired_width(260.0)
                    .hint_text(t(lang, TextKey::SearchPlaceholder)),
            );
            ui.separator();

            for (filter_val, key, count) in [
                (DashboardFilter::All, TextKey::FilterAll, total_count),
                (
                    DashboardFilter::WithLauncher,
                    TextKey::FilterWithLauncher,
                    with_launcher_count,
                ),
                (
                    DashboardFilter::WithoutLauncher,
                    TextKey::FilterWithoutLauncher,
                    without_launcher_count,
                ),
                (DashboardFilter::Pip, TextKey::FilterPip, pip_count),
                (
                    DashboardFilter::Running,
                    TextKey::FilterRunning,
                    running_count,
                ),
            ] {
                let label = format!("{} ({count})", t(lang, key));
                if ui
                    .selectable_label(self.filter == filter_val, label)
                    .clicked()
                {
                    self.filter = filter_val;
                }
            }
        });

        ui.add_space(8.0);

        if self.scanning {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(t(lang, TextKey::ScanningInProgress));
            });
            ui.add_space(6.0);
        }

        if total_count == 0 {
            egui::Frame::group(ui.style())
                .inner_margin(Margin::same(24))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.heading(t(lang, TextKey::EmptyAppsTitle));
                        ui.add_space(6.0);
                        ui.label(t(lang, TextKey::EmptyAppsHint));
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button(t(lang, TextKey::TabAddJsOrPip)).clicked() {
                                self.active_tab = ActiveTab::AddJs;
                            }
                            if ui.button(t(lang, TextKey::TabAddAppImage)).clicked() {
                                self.active_tab = ActiveTab::AddAppImage;
                            }
                        });
                    });
                });
            return;
        }

        let query = self.search_query.trim().to_ascii_lowercase();
        let filtered_apps: Vec<ManagedApp> = self
            .apps
            .iter()
            .filter(|app| !app.kind.is_cli_command())
            .filter(|app| match self.filter {
                DashboardFilter::All => true,
                DashboardFilter::WithLauncher => app.has_active_launcher(),
                DashboardFilter::WithoutLauncher => !app.has_active_launcher(),
                DashboardFilter::Pip => app.kind.is_pip_app(),
                DashboardFilter::Running => self.running_states.contains_key(&app.id),
            })
            .filter(|app| {
                if query.is_empty() {
                    return true;
                }
                let extra_str = match &app.kind {
                    AppKind::JsRunner { package, .. } => package.to_ascii_lowercase(),
                    AppKind::PipApp {
                        package,
                        executable,
                        installer,
                        ..
                    } => format!(
                        "{} {} {}",
                        installer.as_str(),
                        package,
                        executable.display()
                    )
                    .to_ascii_lowercase(),
                    AppKind::AppImage { path, .. } => path.to_string_lossy().to_ascii_lowercase(),
                    AppKind::CliCommand { command, .. } => command.to_ascii_lowercase(),
                };
                app.name.to_ascii_lowercase().contains(&query)
                    || app.description.to_ascii_lowercase().contains(&query)
                    || extra_str.contains(&query)
            })
            .cloned()
            .collect();

        if filtered_apps.is_empty() {
            ui.label(t(lang, TextKey::NoMatchingApps));
            return;
        }

        let mut action_launch: Option<String> = None;
        let mut action_stop: Option<(String, bool)> = None;
        let mut action_open_url: Option<String> = None;
        let mut action_edit_launcher: Option<ManagedApp> = None;
        let mut action_update: Option<String> = None;
        let mut action_remove_app: Option<String> = None;

        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for app in &filtered_apps {
                    let running = self.running_states.get(&app.id);
                    let is_updating = self.updating_app_ids.contains(&app.id);
                    let accent = accent_color_for_app(&app.kind);
                    let stroke_color = if running.is_some() {
                        Color32::from_rgb(16, 185, 129)
                    } else {
                        ui.visuals().widgets.noninteractive.bg_stroke.color
                    };

                    egui::Frame::group(ui.style())
                        .stroke(Stroke::new(
                            if running.is_some() { 1.5_f32 } else { 1.0_f32 },
                            stroke_color,
                        ))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                // Clickable icon tile (42x42)
                                let tile_resp =
                                    if let Some(tex) = self.icon_cache.get_or_load(ctx, app) {
                                        ui.add(
                                            egui::Image::new(tex)
                                                .fit_to_exact_size(Vec2::splat(42.0))
                                                .corner_radius(CornerRadius::same(8))
                                                .sense(egui::Sense::click()),
                                        )
                                    } else {
                                        let initials: String = app
                                            .name
                                            .split_whitespace()
                                            .filter_map(|w| w.chars().next())
                                            .take(2)
                                            .map(|c| c.to_ascii_uppercase())
                                            .collect();
                                        let tile_text = if initials.is_empty() {
                                            "AP".to_string()
                                        } else {
                                            initials
                                        };
                                        let frame_resp = egui::Frame::new()
                                            .fill(accent)
                                            .corner_radius(CornerRadius::same(8))
                                            .inner_margin(Margin::same(0))
                                            .show(ui, |ui| {
                                                ui.set_min_size(Vec2::splat(42.0));
                                                ui.set_max_size(Vec2::splat(42.0));
                                                ui.centered_and_justified(|ui| {
                                                    ui.label(
                                                        RichText::new(tile_text)
                                                            .color(Color32::WHITE)
                                                            .strong()
                                                            .size(16.0),
                                                    );
                                                });
                                            });
                                        ui.interact(
                                            frame_resp.response.rect,
                                            ui.id().with(("icon_tile", &app.id)),
                                            egui::Sense::click(),
                                        )
                                    };
                                let tile_resp = tile_resp
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text(t(lang, TextKey::IconTileTooltip));
                                if tile_resp.clicked() {
                                    action_edit_launcher = Some(app.clone());
                                }

                                ui.add_space(6.0);

                                // Main details column
                                ui.vertical(|ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(RichText::new(&app.name).size(16.0).strong());

                                        draw_pill(ui, app.kind.runner_badge(), accent);

                                        if app.has_active_launcher() {
                                            draw_pill(
                                                ui,
                                                t(lang, TextKey::BadgeHasLauncher),
                                                Color32::from_rgb(37, 99, 235),
                                            );
                                        } else {
                                            draw_pill(
                                                ui,
                                                t(lang, TextKey::BadgeNoLauncher),
                                                Color32::from_rgb(107, 114, 128),
                                            );
                                        }

                                        let source_label = match app.discovered_source {
                                            DiscoverySource::NpxCache => {
                                                t(lang, TextKey::BadgeSourceNpx)
                                            }
                                            DiscoverySource::GlobalPackage => {
                                                t(lang, TextKey::BadgeSourceGlobal)
                                            }
                                            DiscoverySource::PipPackage => match lang {
                                                Language::En => "pip pkg",
                                                Language::It => "pacchetto pip",
                                            },
                                            DiscoverySource::AppImageFolder => {
                                                t(lang, TextKey::BadgeSourceFolder)
                                            }
                                            DiscoverySource::SystemLauncher => {
                                                t(lang, TextKey::BadgeSourceLauncher)
                                            }
                                            DiscoverySource::Manual => {
                                                t(lang, TextKey::BadgeSourceManual)
                                            }
                                        };
                                        draw_pill(ui, source_label, Color32::from_rgb(75, 85, 99));

                                        if let Some(st) = running {
                                            draw_pill(
                                                ui,
                                                t(lang, TextKey::BadgeRunning),
                                                Color32::from_rgb(16, 185, 129),
                                            );
                                            ui.label(
                                                RichText::new(format!(
                                                    "PID {} • {}: {}",
                                                    st.root_pid,
                                                    t(lang, TextKey::MemoryLabel),
                                                    format_memory_mb(st.memory_bytes)
                                                ))
                                                .small(),
                                            );
                                            if let Some(port) = st.listening_ports.first() {
                                                draw_pill(
                                                    ui,
                                                    &running_on_port(lang, *port),
                                                    Color32::from_rgb(14, 116, 144),
                                                );
                                            }
                                        }
                                    });

                                    if !app.description.is_empty() {
                                        ui.label(RichText::new(&app.description).small().weak());
                                    }

                                    let sub_detail = match &app.kind {
                                        AppKind::JsRunner {
                                            runner,
                                            package,
                                            version_spec,
                                            ..
                                        } => {
                                            format!(
                                                "{} {}",
                                                runner.executable_name(),
                                                version_spec.format_package_arg(package)
                                            )
                                        }
                                        AppKind::PipApp {
                                            installer,
                                            package,
                                            executable,
                                            ..
                                        } => {
                                            format!(
                                                "{} {} ({})",
                                                installer.as_str(),
                                                package,
                                                executable.display()
                                            )
                                        }
                                        AppKind::AppImage { path, .. } => {
                                            path.to_string_lossy().into_owned()
                                        }
                                        AppKind::CliCommand { command, .. } => command.clone(),
                                    };
                                    ui.label(RichText::new(sub_detail).small().monospace().weak());

                                    ui.add_space(6.0);

                                    // Action buttons bar
                                    ui.horizontal_wrapped(|ui| {
                                        if running.is_none() {
                                            if ui
                                                .button(
                                                    RichText::new(format!(
                                                        "▶ {}",
                                                        t(lang, TextKey::BtnLaunch)
                                                    ))
                                                    .strong(),
                                                )
                                                .clicked()
                                            {
                                                action_launch = Some(app.id.clone());
                                            }
                                        } else {
                                            if let Some(st) = running {
                                                if let Some(url) = &st.primary_url {
                                                    if ui
                                                        .button(
                                                            RichText::new(t(
                                                                lang,
                                                                TextKey::BtnOpenBrowser,
                                                            ))
                                                            .strong(),
                                                        )
                                                        .clicked()
                                                    {
                                                        action_open_url = Some(url.clone());
                                                    }
                                                }
                                            }
                                            if ui.button(t(lang, TextKey::BtnStop)).clicked() {
                                                action_stop = Some((app.id.clone(), false));
                                            }
                                            if ui.button(t(lang, TextKey::BtnForceKill)).clicked() {
                                                action_stop = Some((app.id.clone(), true));
                                            }
                                        }

                                        let launcher_btn_text = if app.has_active_launcher() {
                                            t(lang, TextKey::BtnEditLauncher)
                                        } else {
                                            t(lang, TextKey::BtnCreateLauncher)
                                        };
                                        if ui.button(launcher_btn_text).clicked() {
                                            action_edit_launcher = Some(app.clone());
                                        }

                                        if app.can_update() {
                                            let upd_label = if is_updating {
                                                t(lang, TextKey::BtnUpdating)
                                            } else {
                                                t(lang, TextKey::BtnUpdate)
                                            };
                                            if ui
                                                .add_enabled(
                                                    !is_updating,
                                                    egui::Button::new(upd_label),
                                                )
                                                .clicked()
                                            {
                                                action_update = Some(app.id.clone());
                                            }
                                        }

                                        if app.discovered_source == DiscoverySource::Manual
                                            && running.is_none()
                                            && ui
                                                .small_button(t(lang, TextKey::BtnRemoveApp))
                                                .clicked()
                                        {
                                            action_remove_app = Some(app.id.clone());
                                        }
                                    });
                                });
                            });
                        });

                    ui.add_space(8.0);
                }
            });

        if let Some(id) = action_launch {
            self.launch_app_by_id(&id, ctx);
        }
        if let Some((id, force)) = action_stop {
            self.stop_app_by_id(&id, force, ctx);
        }
        if let Some(url) = action_open_url {
            if let Err(e) = open_url_in_browser(&url) {
                self.set_toast(e, ToastLevel::Error);
            }
        }
        if let Some(app) = action_edit_launcher {
            self.launcher_editor = Some(LauncherEditorState::from_app(&app));
        }
        if let Some(id) = action_update {
            self.trigger_app_update(&id, ctx);
        }
        if let Some(id) = action_remove_app {
            if let Some(idx) = self.apps.iter().position(|a| a.id == id) {
                let mut app = self.apps.remove(idx);
                let _ = remove_launcher(&mut app, &self.launcher_paths);
                self.cli_statuses.remove(&id);
                self.save_all_state();
            }
        }
    }
}

impl eframe::App for SimpleAppManagerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_background_messages(ctx);
        self.drain_tray_events(ctx);
        self.drain_daemon_events(ctx);
        self.sync_zoom_from_ctx(ctx);
        self.handle_window_close_request(ctx);

        // Enforce PEFL Clause 3 foreground startup acceptance BEFORE exposing any app controls
        if !self.pefl_approved {
            match show_pefl_gate(ctx, &mut self.pefl_gate) {
                PeflGateAction::None => {}
                PeflGateAction::SwitchedLanguage(new_lang) => {
                    self.lang = new_lang;
                }
                PeflGateAction::Accepted { remember_7_days } => {
                    self.pefl_approved = true;
                    if remember_7_days {
                        self.config.pefl_accepted_at = Some(current_epoch_secs());
                    } else {
                        self.config.pefl_accepted_at = None;
                    }
                    let _ = self.storage.save_config(&self.config);
                }
                PeflGateAction::Declined => {
                    self.quit_app(ctx);
                }
            }
            return;
        }

        if self.quick_list_mode {
            let toast_owned = self
                .toast
                .as_ref()
                .filter(|t| t.created_at.elapsed() <= Duration::from_secs(9))
                .map(|t| (t.text.clone(), matches!(t.level, ToastLevel::Error)));
            if toast_owned.is_none() {
                self.toast = None;
            }
            let act = show_quick_list_view(
                ctx,
                self.lang,
                &self.apps,
                &self.running_states,
                &self.sequences,
                &self.running_sequences,
                toast_owned.as_ref().map(|(s, e)| (s.as_str(), *e)),
                &mut self.icon_cache,
                &mut self.quick_list_state,
            );
            match act {
                QuickListAction::None => {}
                QuickListAction::LaunchApp(id) => self.launch_app_by_id(&id, ctx),
                QuickListAction::StopApp(id) => self.stop_app_by_id(&id, false, ctx),
                QuickListAction::OpenUrl(url) => {
                    if let Err(e) = open_url_in_browser(&url) {
                        self.set_toast(e, ToastLevel::Error);
                    }
                }
                QuickListAction::RunSequence(seq_id) => self.run_sequence_by_id(&seq_id, ctx),
                QuickListAction::StopSequence(seq_id) => self.stop_sequence_by_id(&seq_id, ctx),
                QuickListAction::OpenFullWindow => self.exit_quick_list_to_full(ctx),
                QuickListAction::HideToTray => {
                    if self.tray.is_some() || self.is_daemon_child {
                        self.hide_window_to_tray(ctx);
                    } else {
                        self.exit_quick_list_to_full(ctx);
                    }
                }
            }
            return;
        }

        let lang = self.lang;
        let has_tray = self.tray.is_some() || self.daemon_client.is_some();

        // Top Navigation Bar
        egui::TopBottomPanel::top("top_nav").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.heading(RichText::new(t(lang, TextKey::AppTitle)).strong());
                ui.separator();

                ui.selectable_value(
                    &mut self.active_tab,
                    ActiveTab::Apps,
                    t(lang, TextKey::TabApps),
                );
                ui.selectable_value(
                    &mut self.active_tab,
                    ActiveTab::TerminalAndSequences,
                    t(lang, TextKey::TabTerminalAndSequences),
                );
                ui.selectable_value(
                    &mut self.active_tab,
                    ActiveTab::AddJs,
                    t(lang, TextKey::TabAddJsOrPip),
                );
                ui.selectable_value(
                    &mut self.active_tab,
                    ActiveTab::AddAppImage,
                    t(lang, TextKey::TabAddAppImage),
                );
                ui.selectable_value(
                    &mut self.active_tab,
                    ActiveTab::Settings,
                    t(lang, TextKey::TabSettings),
                );
                ui.selectable_value(
                    &mut self.active_tab,
                    ActiveTab::License,
                    t(lang, TextKey::TabLicense),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let quit_btn = egui::Button::new(t(lang, TextKey::BtnQuitApp))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(239, 68, 68)));
                    if ui
                        .add(quit_btn)
                        .on_hover_text(t(lang, TextKey::TooltipQuitApp))
                        .clicked()
                    {
                        self.quit_app(ctx);
                    }
                    if has_tray {
                        if ui
                            .button(t(lang, TextKey::BtnMinimizeToTray))
                            .on_hover_text(t(lang, TextKey::TooltipMinimizeToTray))
                            .clicked()
                        {
                            self.hide_window_to_tray(ctx);
                        }
                    } else if ui
                        .button(t(lang, TextKey::BtnMinimizeWindow))
                        .on_hover_text(t(lang, TextKey::TooltipMinimizeWindow))
                        .clicked()
                    {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    }
                    ui.separator();
                    if ui.button(t(lang, TextKey::QuickLangToggle)).clicked() {
                        self.toggle_language_quick();
                    }
                    if ui
                        .add_enabled(
                            !self.scanning,
                            egui::Button::new(t(lang, TextKey::BtnRescan)),
                        )
                        .clicked()
                    {
                        self.start_background_scan(ctx);
                    }
                });
            });
            ui.label(RichText::new(t(lang, TextKey::AppSubtitle)).small().weak());
            ui.add_space(4.0);
        });

        // Main Workspace
        egui::CentralPanel::default().show(ctx, |ui| {
            // Optional fallback notice when System Tray service is missing
            if !has_tray && self.active_tab == ActiveTab::Apps {
                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(245, 158, 11, 22))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(245, 158, 11)))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(t(lang, TextKey::TrayUnavailableNotice))
                                .color(Color32::from_rgb(217, 119, 6))
                                .small(),
                        );
                    });
                ui.add_space(6.0);
            }

            // Self-Update Notification Banner (when a newer release is found or ready to restart)
            if let Some(ready_ver) = self.self_update_ready_version.clone() {
                let color = Color32::from_rgb(16, 185, 129);
                let mut do_restart = false;
                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(
                        color.r(),
                        color.g(),
                        color.b(),
                        24,
                    ))
                    .stroke(Stroke::new(1.0_f32, color))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(self_update_ready_text(lang, &ready_ver))
                                    .color(color)
                                    .strong(),
                            );
                            if ui
                                .button(RichText::new(t(lang, TextKey::BtnRestartNow)).strong())
                                .clicked()
                            {
                                do_restart = true;
                            }
                        });
                    });
                ui.add_space(6.0);
                if do_restart {
                    self.restart_after_self_update(ctx);
                }
            } else if let Some(info) = self.self_update_info.clone() {
                if info.is_update_available && !self.self_update_banner_dismissed {
                    let color = Color32::from_rgb(59, 130, 246);
                    let mut do_update = false;
                    let mut open_releases = false;
                    let mut dismiss = false;
                    egui::Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(
                            color.r(),
                            color.g(),
                            color.b(),
                            24,
                        ))
                        .stroke(Stroke::new(1.0_f32, color))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(self_update_available_text(
                                        lang,
                                        &info.latest_version,
                                    ))
                                    .color(Color32::from_rgb(96, 165, 250))
                                    .strong(),
                                );
                                if self.self_update_downloading {
                                    let frac = self
                                        .self_update_total
                                        .filter(|&tot| tot > 0)
                                        .map(|tot| {
                                            (self.self_update_bytes as f32 / tot as f32)
                                                .clamp(0.0, 1.0)
                                        })
                                        .unwrap_or(0.0);
                                    ui.add(
                                        egui::ProgressBar::new(frac)
                                            .desired_width(140.0)
                                            .animate(true),
                                    );
                                } else if self.self_appimage_path.is_some()
                                    && info.appimage_download_url.is_some()
                                    && ui
                                        .button(
                                            RichText::new(t(lang, TextKey::BtnUpdateSelfNow))
                                                .strong(),
                                        )
                                        .clicked()
                                {
                                    do_update = true;
                                }
                                if ui.button(t(lang, TextKey::BtnOpenReleases)).clicked() {
                                    open_releases = true;
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("×").clicked() {
                                            dismiss = true;
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(6.0);
                    if do_update {
                        self.start_self_appimage_update(ctx);
                    }
                    if open_releases {
                        if let Err(e) = open_url_in_browser(&info.release_url) {
                            self.set_toast(e, ToastLevel::Error);
                        }
                    }
                    if dismiss {
                        self.self_update_banner_dismissed = true;
                    }
                }
            }

            // Toast notification banner
            let mut dismiss_toast = false;
            if let Some(toast) = &self.toast {
                if toast.created_at.elapsed() > Duration::from_secs(9) {
                    dismiss_toast = true;
                } else {
                    let color = match toast.level {
                        ToastLevel::Info => Color32::from_rgb(16, 185, 129),
                        ToastLevel::Error => Color32::from_rgb(239, 68, 68),
                    };
                    egui::Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(
                            color.r(),
                            color.g(),
                            color.b(),
                            22,
                        ))
                        .stroke(Stroke::new(1.0_f32, color))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&toast.text).color(color));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("×").clicked() {
                                            dismiss_toast = true;
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(6.0);
                }
            }
            if dismiss_toast {
                self.toast = None;
            }

            match self.active_tab {
                ActiveTab::Apps => self.draw_apps_dashboard(ui, ctx),
                ActiveTab::TerminalAndSequences => {
                    match show_terminal_and_sequences_tab(
                        ui,
                        ctx,
                        lang,
                        &self.apps,
                        &self.cli_statuses,
                        &self.running_states,
                        &self.sequences,
                        &self.running_sequences,
                        self.system_desktop_apps.as_deref(),
                        self.desktop_apps_scanning,
                        &mut self.icon_cache,
                        &mut self.terminal_tab_state,
                    ) {
                        TerminalTabAction::None => {}
                        TerminalTabAction::CheckCliInput(cmd) => {
                            let enriched = build_enriched_path();
                            self.terminal_tab_state.cli_editor.check_result =
                                Some(verify_cli_command(&cmd, &enriched));
                        }
                        TerminalTabAction::ProbeCliTarget {
                            command,
                            args,
                            editing_id,
                        } => {
                            let enriched = build_enriched_path();
                            let live_ports = editing_id
                                .as_deref()
                                .and_then(|id| self.running_states.get(id))
                                .map(|st| st.listening_ports.clone())
                                .unwrap_or_default();
                            let tx = self.bg_tx.clone();
                            let ctx_clone = ctx.clone();
                            thread::spawn(move || {
                                let probe =
                                    probe_cli_target(&command, &args, &enriched, &live_ports);
                                let _ = tx.send(BgMessage::CliProbeCompleted(probe));
                                ctx_clone.request_repaint();
                            });
                        }
                        TerminalTabAction::SaveCliApp(boxed_app) => {
                            let mut app = *boxed_app;
                            let enriched = build_enriched_path();
                            if let AppKind::CliCommand { command, .. } = &app.kind {
                                self.cli_statuses
                                    .insert(app.id.clone(), verify_cli_command(command, &enriched));
                            }
                            if app.has_active_launcher() {
                                let cats = app
                                    .launcher
                                    .as_ref()
                                    .map(|l| l.categories.clone())
                                    .filter(|c| !c.is_empty())
                                    .unwrap_or_else(|| vec!["Utility".to_string()]);
                                let terminal = match &app.kind {
                                    AppKind::CliCommand {
                                        run_in_terminal, ..
                                    } => *run_in_terminal,
                                    _ => false,
                                };
                                let icon = app.icon_path.clone();
                                if let Err(e) = create_or_update_launcher(
                                    &mut app,
                                    &self.launcher_paths,
                                    &enriched,
                                    cats,
                                    terminal,
                                    icon.as_deref(),
                                ) {
                                    self.set_toast(e, ToastLevel::Error);
                                }
                            }
                            let name = app.name.clone();
                            if let Some(existing) = self.apps.iter_mut().find(|a| a.id == app.id) {
                                *existing = app;
                            } else {
                                self.apps.push(app);
                            }
                            self.save_all_state();
                            self.bump_fast_poll();
                            self.trigger_immediate_process_refresh(ctx);
                            self.set_toast(app_added_toast(lang, &name), ToastLevel::Info);
                        }
                        TerminalTabAction::VerifyCliApp(id) => {
                            let cmd_opt = self.apps.iter().find(|a| a.id == id).and_then(|a| {
                                if let AppKind::CliCommand { command, .. } = &a.kind {
                                    Some(command.clone())
                                } else {
                                    None
                                }
                            });
                            if let Some(command) = cmd_opt {
                                let enriched = build_enriched_path();
                                self.cli_statuses
                                    .insert(id, verify_cli_command(&command, &enriched));
                            }
                        }
                        TerminalTabAction::LaunchApp(id) => {
                            self.launch_app_by_id(&id, ctx);
                        }
                        TerminalTabAction::StopApp(id, force) => {
                            self.stop_app_by_id(&id, force, ctx);
                        }
                        TerminalTabAction::OpenUrl(url) => {
                            if let Err(e) = open_url_in_browser(&url) {
                                self.set_toast(e, ToastLevel::Error);
                            }
                        }
                        TerminalTabAction::EditAppLauncher(app) => {
                            self.launcher_editor = Some(LauncherEditorState::from_app(&app));
                        }
                        TerminalTabAction::RemoveCliApp(id) => {
                            if let Some(idx) = self.apps.iter().position(|a| a.id == id) {
                                let mut app = self.apps.remove(idx);
                                let _ = remove_launcher(&mut app, &self.launcher_paths);
                                self.cli_statuses.remove(&id);
                                self.save_all_state();
                            }
                        }
                        TerminalTabAction::RequestDesktopAppsScan => {
                            if !self.desktop_apps_scanning {
                                self.desktop_apps_scanning = true;
                                let tx = self.bg_tx.clone();
                                let ctx_clone = ctx.clone();
                                thread::spawn(move || {
                                    let dapps = scan_system_desktop_apps();
                                    let _ = tx.send(BgMessage::DesktopAppsScanned(dapps));
                                    ctx_clone.request_repaint();
                                });
                            }
                        }
                        TerminalTabAction::FetchSequenceIcon(url) => {
                            let slug = self
                                .terminal_tab_state
                                .seq_editor
                                .as_ref()
                                .map(|ed| {
                                    if ed.name.trim().is_empty() {
                                        "seq-preview".to_string()
                                    } else {
                                        slugify(&ed.name)
                                    }
                                })
                                .unwrap_or_else(|| "seq-preview".to_string());
                            self.start_icon_fetch(url, slug, IconFetchTarget::SequenceEditor, ctx);
                        }
                        TerminalTabAction::SaveSequence {
                            seq: boxed_seq,
                            custom_icon_url,
                        } => {
                            let mut seq = *boxed_seq;
                            if seq.has_active_launcher() && custom_icon_url.is_none() {
                                let enriched = build_enriched_path();
                                let icon = seq.icon_path.clone();
                                if let Err(e) = create_or_update_sequence_launcher(
                                    &mut seq,
                                    &self.apps,
                                    &self.launcher_paths,
                                    &enriched,
                                    icon.as_deref(),
                                ) {
                                    self.set_toast(e, ToastLevel::Error);
                                }
                            }
                            let seq_id = seq.id.clone();
                            let seq_slug = seq.slug();
                            let name = seq.name.clone();
                            if let Some(existing) =
                                self.sequences.iter_mut().find(|s| s.id == seq.id)
                            {
                                *existing = seq;
                            } else {
                                self.sequences.push(seq);
                            }
                            self.save_all_state();
                            if let Some(icon_url) = custom_icon_url {
                                self.start_icon_fetch(
                                    icon_url,
                                    seq_slug,
                                    IconFetchTarget::SaveSequenceIcon { seq_id },
                                    ctx,
                                );
                            }
                            self.set_toast(app_added_toast(lang, &name), ToastLevel::Info);
                        }
                        TerminalTabAction::RemoveSequence(id) => {
                            if let Some(idx) = self.sequences.iter().position(|s| s.id == id) {
                                let mut seq = self.sequences.remove(idx);
                                let _ = remove_sequence_launcher(&mut seq, &self.launcher_paths);
                                self.save_all_state();
                            }
                        }
                        TerminalTabAction::RunSequence(seq_id) => {
                            self.run_sequence_by_id(&seq_id, ctx);
                        }
                        TerminalTabAction::StopSequence(seq_id) => {
                            self.stop_sequence_by_id(&seq_id, ctx);
                        }
                        TerminalTabAction::CreateSequenceLauncher(seq_id) => {
                            let apps_snapshot = self.apps.clone();
                            let paths = self.launcher_paths.clone();
                            let enriched = build_enriched_path();
                            let res: Result<Option<String>, String> = if let Some(seq) =
                                self.sequences.iter_mut().find(|s| s.id == seq_id)
                            {
                                let icon_opt = seq.icon_path.clone();
                                let name = seq.name.clone();
                                create_or_update_sequence_launcher(
                                    seq,
                                    &apps_snapshot,
                                    &paths,
                                    &enriched,
                                    icon_opt.as_deref(),
                                )
                                .map(|_| Some(name))
                            } else {
                                Ok(None)
                            };
                            match res {
                                Ok(Some(name)) => {
                                    self.save_all_state();
                                    self.set_toast(
                                        launcher_saved_toast(lang, &name),
                                        ToastLevel::Info,
                                    );
                                }
                                Ok(None) => {}
                                Err(e) => {
                                    self.set_toast(e, ToastLevel::Error);
                                }
                            }
                        }
                        TerminalTabAction::RemoveSequenceLauncher(seq_id) => {
                            let paths = self.launcher_paths.clone();
                            let res = if let Some(seq) =
                                self.sequences.iter_mut().find(|s| s.id == seq_id)
                            {
                                let name = seq.name.clone();
                                remove_sequence_launcher(seq, &paths).map(|()| name)
                            } else {
                                Ok(String::new())
                            };
                            match res {
                                Ok(name) if !name.is_empty() => {
                                    self.save_all_state();
                                    self.set_toast(
                                        launcher_removed_toast(lang, &name),
                                        ToastLevel::Info,
                                    );
                                }
                                Ok(_) => {}
                                Err(e) => {
                                    self.set_toast(e, ToastLevel::Error);
                                }
                            }
                        }
                    }
                }
                ActiveTab::AddJs => {
                    let detected_pip: Vec<&ManagedApp> =
                        self.apps.iter().filter(|a| a.kind.is_pip_app()).collect();
                    match show_add_js_view(
                        ui,
                        ctx,
                        lang,
                        &mut self.add_js_state,
                        &self.runners,
                        &detected_pip,
                        &mut self.icon_cache,
                    ) {
                        AddJsAction::None => {}
                        AddJsAction::FetchIcon { url, is_pip } => {
                            let raw_name = if is_pip {
                                if !self.add_js_state.pip_name.trim().is_empty() {
                                    &self.add_js_state.pip_name
                                } else {
                                    &self.add_js_state.pip_package
                                }
                            } else if !self.add_js_state.name.trim().is_empty() {
                                &self.add_js_state.name
                            } else {
                                &self.add_js_state.package
                            };
                            let slug = if raw_name.trim().is_empty() {
                                if is_pip {
                                    "pip-preview".to_string()
                                } else {
                                    "js-preview".to_string()
                                }
                            } else {
                                slugify(raw_name)
                            };
                            let target = if is_pip {
                                IconFetchTarget::AddPip
                            } else {
                                IconFetchTarget::AddJs
                            };
                            self.start_icon_fetch(url, slug, target, ctx);
                        }
                        AddJsAction::Create {
                            app: boxed_app,
                            create_launcher,
                            custom_icon_url,
                        } => {
                            let mut app = *boxed_app;
                            let custom_icon = app.icon_path.clone();
                            let terminal = matches!(
                                app.kind,
                                AppKind::PipApp {
                                    run_in_terminal: true,
                                    ..
                                }
                            );
                            if create_launcher && custom_icon_url.is_none() {
                                let enriched = build_enriched_path();
                                if let Err(e) = create_or_update_launcher(
                                    &mut app,
                                    &self.launcher_paths,
                                    &enriched,
                                    vec!["Utility".to_string()],
                                    terminal,
                                    custom_icon.as_deref(),
                                ) {
                                    self.set_toast(e, ToastLevel::Error);
                                }
                            } else if let Some(ic) = custom_icon.as_deref() {
                                let slug = app.slug();
                                if let Ok(dest) = prepare_launcher_icon(
                                    &app,
                                    &slug,
                                    self.active_icons_dir(),
                                    Some(ic),
                                ) {
                                    app.icon_path = Some(dest);
                                }
                            }
                            if let Some(p) = &app.icon_path {
                                self.icon_cache.invalidate(p);
                            }
                            let app_id = app.id.clone();
                            let app_slug = app.slug();
                            let name = app.name.clone();
                            self.apps.retain(|a| a.id != app.id);
                            self.apps.push(app);
                            self.save_all_state();
                            if let Some(icon_url) = custom_icon_url {
                                self.start_icon_fetch(
                                    icon_url,
                                    app_slug,
                                    IconFetchTarget::SaveAppIcon {
                                        app_id,
                                        create_launcher,
                                    },
                                    ctx,
                                );
                            }
                            self.add_js_state = AddJsAppState::default();
                            self.active_tab = ActiveTab::Apps;
                            self.set_toast(app_added_toast(lang, &name), ToastLevel::Info);
                        }
                    }
                }
                ActiveTab::AddAppImage => {
                    match show_add_appimage_view(
                        ui,
                        ctx,
                        lang,
                        &mut self.add_appimage_state,
                        &mut self.icon_cache,
                    ) {
                        AddAppImageAction::None => {}
                        AddAppImageAction::FetchIcon(url) => {
                            let slug = if self.add_appimage_state.name.trim().is_empty() {
                                "appimage-preview".to_string()
                            } else {
                                slugify(&self.add_appimage_state.name)
                            };
                            self.start_icon_fetch(url, slug, IconFetchTarget::AddAppImage, ctx);
                        }
                        AddAppImageAction::RegisterLocal {
                            app: boxed_app,
                            create_launcher,
                            custom_icon_url,
                        } => {
                            let mut prompt_state: Option<MoveAppImagePromptState> = None;
                            if create_launcher && custom_icon_url.is_none() {
                                if let AppKind::AppImage { path, .. } = &boxed_app.kind {
                                    let apps_dir = dedicated_applications_dir();
                                    if is_path_in_downloads_dir(path)
                                        && !is_path_inside_any_dir(
                                            path,
                                            std::slice::from_ref(&apps_dir),
                                        )
                                    {
                                        let fallback = path
                                            .file_name()
                                            .and_then(|n| n.to_str())
                                            .unwrap_or("app.AppImage");
                                        let canonical =
                                            canonical_appimage_filename(&boxed_app.name, fallback);
                                        let target_path = apps_dir.join(canonical);
                                        prompt_state = Some(MoveAppImagePromptState {
                                            app_name: boxed_app.name.clone(),
                                            current_path: path.clone(),
                                            target_dir: apps_dir,
                                            target_path,
                                            pending: PendingLauncherCreation::FromRegisterLocal(
                                                Box::new(*boxed_app.clone()),
                                            ),
                                        });
                                    }
                                }
                            }
                            if let Some(prompt) = prompt_state {
                                self.move_appimage_prompt = Some(prompt);
                            } else {
                                self.finalize_register_local_appimage(
                                    *boxed_app,
                                    create_launcher,
                                    None,
                                    custom_icon_url,
                                    ctx,
                                );
                            }
                        }
                        AddAppImageAction::StartDownload {
                            url,
                            target_folder,
                            display_name,
                            save_update_url,
                            custom_icon,
                            custom_icon_url,
                            linux_png_icon_fallback,
                            create_launcher,
                        } => {
                            self.start_appimage_download(
                                url,
                                target_folder,
                                display_name,
                                save_update_url,
                                custom_icon,
                                custom_icon_url,
                                linux_png_icon_fallback,
                                create_launcher,
                                ctx,
                            );
                        }
                    }
                }
                ActiveTab::Settings => {
                    let self_update_status = SelfUpdateUiStatus {
                        current_version: CURRENT_APP_VERSION,
                        self_appimage_path: self.self_appimage_path.as_deref(),
                        checking: self.self_update_checking,
                        downloading: self.self_update_downloading,
                        progress_bytes: self.self_update_bytes,
                        progress_total: self.self_update_total,
                        info: self.self_update_info.as_ref(),
                        ready_version: self.self_update_ready_version.as_deref(),
                        error: self.self_update_error.as_deref(),
                    };
                    let act = show_settings_view(
                        ui,
                        lang,
                        &mut self.config,
                        &self.runners,
                        has_tray,
                        self.tray_fallback_reason.as_deref(),
                        &mut self.settings_state,
                        &self_update_status,
                    );
                    match act {
                        SettingsAction::None => {}
                        SettingsAction::ChangedOnly => {
                            self.lang = resolve_language(self.config.language);
                            self.pefl_gate.view_language = self.lang;
                            self.apply_theme(ctx);
                            let _ = self.storage.save_config(&self.config);
                            if let Some(client) = &self.daemon_client {
                                let _ = client.send(&DaemonRequest::ReloadState);
                            }
                            self.sync_tray();
                        }
                        SettingsAction::SetUiScale(pct) => {
                            self.apply_ui_scale(ctx, pct);
                        }
                        SettingsAction::ChangedAndRescan => {
                            let _ = self.storage.save_config(&self.config);
                            if let Some(client) = &self.daemon_client {
                                let _ = client.send(&DaemonRequest::ReloadState);
                            }
                            self.start_background_scan(ctx);
                        }
                        SettingsAction::RefreshRunners => {
                            self.start_background_scan(ctx);
                        }
                        SettingsAction::ApplySelfUpdate => {
                            self.start_self_appimage_update(ctx);
                        }
                        SettingsAction::RestartAfterSelfUpdate => {
                            self.restart_after_self_update(ctx);
                        }
                        SettingsAction::OpenReleasesUrl(url) => {
                            if let Err(e) = open_url_in_browser(&url) {
                                self.set_toast(e, ToastLevel::Error);
                            }
                        }
                    }
                }
                ActiveTab::License => {
                    if let AboutAction::ReviewEulaPrompt =
                        show_about_license_view(ui, lang, self.config.pefl_accepted_at)
                    {
                        self.pefl_gate = PeflGateState::new(self.lang);
                        self.pefl_approved = false;
                    }
                }
            }
        });

        // Launcher Editor Modal
        if let Some(editor) = &mut self.launcher_editor {
            match show_launcher_editor_modal(ctx, lang, editor, &mut self.icon_cache) {
                LauncherEditorAction::None => {}
                LauncherEditorAction::Save => self.apply_launcher_editor_save(ctx),
                LauncherEditorAction::RemoveLauncher => self.apply_launcher_editor_remove(),
                LauncherEditorAction::FetchIcon(url) => {
                    let slug = if editor.name.trim().is_empty() {
                        slugify(&editor.app_id)
                    } else {
                        slugify(&editor.name)
                    };
                    self.start_icon_fetch(url, slug, IconFetchTarget::LauncherEditor, ctx);
                }
                LauncherEditorAction::Cancel => {
                    self.launcher_editor = None;
                }
            }
        }

        // Downloads -> ~/Applications Move Confirmation Modal
        if let Some(prompt) = self.move_appimage_prompt.take() {
            match show_move_appimage_prompt(ctx, lang, &prompt) {
                MoveAppImageAction::None => {
                    self.move_appimage_prompt = Some(prompt);
                }
                MoveAppImageAction::MoveAndCreate => {
                    let target_dir = prompt.target_dir;
                    match prompt.pending {
                        PendingLauncherCreation::FromEditor(editor) => {
                            self.finalize_launcher_editor_save(*editor, Some(&target_dir), ctx);
                        }
                        PendingLauncherCreation::FromRegisterLocal(app) => {
                            self.finalize_register_local_appimage(
                                *app,
                                true,
                                Some(&target_dir),
                                None,
                                ctx,
                            );
                        }
                    }
                }
                MoveAppImageAction::KeepInDownloadsAndCreate => match prompt.pending {
                    PendingLauncherCreation::FromEditor(editor) => {
                        self.finalize_launcher_editor_save(*editor, None, ctx);
                    }
                    PendingLauncherCreation::FromRegisterLocal(app) => {
                        self.finalize_register_local_appimage(*app, true, None, None, ctx);
                    }
                },
                MoveAppImageAction::Cancel => {
                    if let PendingLauncherCreation::FromEditor(editor) = prompt.pending {
                        self.launcher_editor = Some(*editor);
                    }
                }
            }
        }
    }
}

pub(crate) fn draw_pill(ui: &mut egui::Ui, label: &str, color: Color32) {
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            32,
        ))
        .stroke(Stroke::new(1.0_f32, color))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(label).color(color).small().strong());
        });
}

fn verify_all_cli_apps(
    apps: &[ManagedApp],
    enriched_path: &str,
) -> HashMap<String, CliCheckStatus> {
    let mut map = HashMap::new();
    for app in apps {
        if let AppKind::CliCommand { command, .. } = &app.kind {
            map.insert(app.id.clone(), verify_cli_command(command, enriched_path));
        }
    }
    map
}
