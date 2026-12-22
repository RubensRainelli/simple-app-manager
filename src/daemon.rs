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
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

use serde::{Deserialize, Serialize};

use crate::models::RunningAppState;

/// Requested window mode when activating or switching the GUI subprocess.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiWindowMode {
    Full,
    Quick,
}

impl UiWindowMode {
    pub fn as_flag(self) -> &'static str {
        match self {
            UiWindowMode::Full => "full",
            UiWindowMode::Quick => "quick",
        }
    }

    pub fn from_flag(flag: &str) -> Option<Self> {
        match flag.trim().to_ascii_lowercase().as_str() {
            "full" => Some(UiWindowMode::Full),
            "quick" => Some(UiWindowMode::Quick),
            _ => None,
        }
    }
}

/// Newline-delimited JSON IPC request sent from GUI subprocess (or second instance) to the Linux tray daemon.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DaemonRequest {
    Activate { mode: UiWindowMode },
    LaunchApp { app_id: String },
    StopApp { app_id: String, force: bool },
    RunSequence { seq_id: String },
    StopSequence { seq_id: String },
    ReloadState,
    RequestSnapshot,
    OpenUrl { url: String },
    QuitDaemon,
    RestartSelf { path: PathBuf },
}

/// Newline-delimited JSON IPC event sent from the Linux tray daemon to the active GUI subprocess.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DaemonEvent {
    RunningSnapshot(HashMap<String, RunningAppState>),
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
    SwitchMode(UiWindowMode),
    HideAndExit,
    TriggerRescan,
    Toast {
        text: String,
        is_error: bool,
    },
}

/// Result of attempting to run the headless Linux tray daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DaemonRunOutcome {
    ExitedCleanly,
    FallbackToStandalone,
}

#[cfg(target_os = "linux")]
mod linux_impl {
    use super::*;
    use std::collections::HashSet;
    use std::fs;
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc::{self, RecvTimeoutError};
    use std::sync::{Arc, Condvar, Mutex};
    use std::thread;
    use std::time::{Duration, Instant};

    use crate::i18n::{
        app_launched_toast, app_stopped_toast, resolve_language, seq_completed_toast,
    };
    use crate::launcher::LauncherPaths;
    use crate::models::{AppConfig, AppSequence, Language, ManagedApp, RunnerStatus};
    use crate::process_manager::{open_url_in_browser, trim_process_heap, ProcessManager};
    use crate::scanner::{build_enriched_path, detect_runners, scan_all};
    use crate::sequence::execute_sequence;
    use crate::storage::Storage;
    use crate::tray::{TrayEvent, TrayHandle, TrayRunningItem, TrayStateSnapshot};

    struct PollSignal {
        apps: Vec<ManagedApp>,
        ui_connected: bool,
        wake_now: bool,
        fast_until: Option<Instant>,
        stop: bool,
    }

    enum DaemonMsg {
        Tray(TrayEvent),
        ClientConnected {
            client_id: u64,
            writer: Arc<Mutex<UnixStream>>,
        },
        ClientRequest {
            client_id: u64,
            req: DaemonRequest,
        },
        ClientDisconnected {
            client_id: u64,
        },
        PollResult {
            snapshot: HashMap<String, RunningAppState>,
        },
        RescanDone {
            apps: Vec<ManagedApp>,
            runners: Vec<RunnerStatus>,
            enriched_path: String,
        },
        ActionToast {
            text: String,
            is_error: bool,
        },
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
    }

    /// Returns the per-user Unix socket path used by the Linux headless tray daemon.
    pub fn daemon_socket_path() -> PathBuf {
        if let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
            return PathBuf::from(rt)
                .join("simple-app-manager")
                .join("daemon.sock");
        }
        if let Ok(storage) = Storage::new() {
            return storage.data_dir().join("daemon.sock");
        }
        PathBuf::from("/tmp/simple-app-manager-daemon.sock")
    }

    /// Attempts to connect to an already-running tray daemon and ask it to open/switch to `mode`.
    pub fn try_activate_existing_daemon(mode: UiWindowMode) -> bool {
        let sock = daemon_socket_path();
        if !sock.exists() {
            return false;
        }
        let Ok(mut stream) = UnixStream::connect(&sock) else {
            return false;
        };
        let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
        let Ok(mut line) = serde_json::to_string(&DaemonRequest::Activate { mode }) else {
            return false;
        };
        line.push('\n');
        if stream.write_all(line.as_bytes()).is_err() {
            return false;
        }
        let _ = stream.flush();
        true
    }

    /// IPC client used by the ephemeral GUI subprocess to talk to the headless tray daemon.
    pub struct DaemonClient {
        writer: Mutex<UnixStream>,
    }

    impl DaemonClient {
        pub fn connect(
            sock_path: &Path,
            on_event: impl Fn() + Send + 'static,
        ) -> Result<(Self, Receiver<DaemonEvent>), String> {
            let stream = UnixStream::connect(sock_path).map_err(|e| {
                format!(
                    "Failed connecting to daemon socket {}: {e}",
                    sock_path.display()
                )
            })?;
            let read_stream = stream
                .try_clone()
                .map_err(|e| format!("Failed cloning daemon IPC stream: {e}"))?;

            let (tx, rx) = mpsc::channel();
            let _ = thread::Builder::new()
                .name("sam-ipc-reader".to_string())
                .spawn(move || {
                    let reader = BufReader::new(read_stream);
                    for line_res in reader.lines() {
                        let Ok(line) = line_res else {
                            break;
                        };
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        match serde_json::from_str::<DaemonEvent>(trimmed) {
                            Ok(ev) => {
                                if tx.send(ev).is_err() {
                                    break;
                                }
                                on_event();
                            }
                            Err(err) => {
                                log::warn!("Ignoring malformed daemon IPC event: {err}");
                            }
                        }
                    }
                });

            Ok((
                Self {
                    writer: Mutex::new(stream),
                },
                rx,
            ))
        }

        pub fn send(&self, req: &DaemonRequest) -> Result<(), String> {
            let mut payload = serde_json::to_string(req)
                .map_err(|e| format!("Failed serializing daemon request: {e}"))?;
            payload.push('\n');
            let mut guard = self
                .writer
                .lock()
                .map_err(|_| "Daemon IPC writer lock poisoned".to_string())?;
            guard
                .write_all(payload.as_bytes())
                .map_err(|e| format!("Failed writing daemon request: {e}"))?;
            guard
                .flush()
                .map_err(|e| format!("Failed flushing daemon request: {e}"))?;
            Ok(())
        }
    }

    fn send_event(writer: &Arc<Mutex<UnixStream>>, ev: &DaemonEvent) -> bool {
        let Ok(mut payload) = serde_json::to_string(ev) else {
            return false;
        };
        payload.push('\n');
        let Ok(mut guard) = writer.lock() else {
            return false;
        };
        if guard.write_all(payload.as_bytes()).is_err() {
            return false;
        }
        guard.flush().is_ok()
    }

    fn build_tray_snapshot(
        lang: Language,
        gui_mode: Option<UiWindowMode>,
        apps: &[ManagedApp],
        running: &HashMap<String, RunningAppState>,
    ) -> TrayStateSnapshot {
        let mut items: Vec<TrayRunningItem> = running
            .values()
            .map(|st| {
                let name = apps
                    .iter()
                    .find(|a| a.id == st.app_id)
                    .map(|a| a.name.clone())
                    .unwrap_or_else(|| st.app_id.clone());
                TrayRunningItem {
                    id: st.app_id.clone(),
                    name,
                    primary_url: st.primary_url.clone(),
                }
            })
            .collect();
        items.sort_by_key(|a| a.name.to_lowercase());

        TrayStateSnapshot {
            language: lang,
            window_visible: gui_mode.is_some(),
            quick_list_open: gui_mode == Some(UiWindowMode::Quick),
            running_apps: items,
        }
    }

    fn spawn_gui_subprocess(mode: UiWindowMode, sock_path: &Path) -> Result<Child, String> {
        let exe = std::env::current_exe()
            .map_err(|e| format!("Unable to locate current executable for GUI spawn: {e}"))?;
        let mut cmd = Command::new(exe);
        cmd.arg(format!("--ui-mode={}", mode.as_flag()))
            .arg(format!("--daemon-sock={}", sock_path.display()))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        cmd.spawn()
            .map_err(|e| format!("Failed spawning GUI subprocess ({}): {e}", mode.as_flag()))
    }

    fn reap_if_exited(gui_child: &mut Option<Child>, gui_mode: &mut Option<UiWindowMode>) -> bool {
        let mut exited = false;
        if let Some(child) = gui_child.as_mut() {
            match child.try_wait() {
                Ok(Some(_)) | Err(_) => {
                    exited = true;
                }
                Ok(None) => {}
            }
        }
        if exited {
            *gui_child = None;
            *gui_mode = None;
        }
        exited
    }

    fn wait_gui_exit_briefly(gui_child: &mut Option<Child>, timeout: Duration) {
        let Some(mut child) = gui_child.take() else {
            return;
        };
        let deadline = Instant::now() + timeout;
        loop {
            match child.try_wait() {
                Ok(Some(_)) | Err(_) => return,
                Ok(None) => {
                    if Instant::now() >= deadline {
                        // Detach reaper so exiting daemon never leaves a zombie if GUI exits slightly late.
                        let _ = thread::Builder::new()
                            .name("sam-reap-gui".to_string())
                            .spawn(move || {
                                let _ = child.wait();
                            });
                        return;
                    }
                    thread::sleep(Duration::from_millis(50));
                }
            }
        }
    }

    fn spawn_poller_thread(
        pm: Arc<Mutex<ProcessManager>>,
        signal: Arc<(Mutex<PollSignal>, Condvar)>,
        tx: mpsc::Sender<DaemonMsg>,
    ) {
        let _ = thread::Builder::new()
            .name("sam-daemon-poller".to_string())
            .spawn(move || {
                let mut was_idle_trimmed = false;
                loop {
                    let (apps, ui_connected, wait_dur) = {
                        let (lock, cvar) = &*signal;
                        let mut guard = match lock.lock() {
                            Ok(g) => g,
                            Err(_) => break,
                        };
                        if guard.stop {
                            break;
                        }

                        if !guard.wake_now {
                            let now = Instant::now();
                            let timeout = if guard.fast_until.is_some_and(|t| now < t) {
                                Duration::from_secs(2)
                            } else if guard.ui_connected {
                                Duration::from_secs(6)
                            } else {
                                Duration::from_secs(20)
                            };
                            let (next_guard, _) = cvar
                                .wait_timeout(guard, timeout)
                                .unwrap_or_else(|e| e.into_inner());
                            guard = next_guard;
                        }

                        if guard.stop {
                            break;
                        }
                        guard.wake_now = false;
                        if guard.fast_until.is_some_and(|t| Instant::now() >= t) {
                            guard.fast_until = None;
                        }
                        (
                            guard.apps.clone(),
                            guard.ui_connected,
                            Duration::from_secs(0),
                        )
                    };
                    let _ = wait_dur;

                    let snapshot = match pm.lock() {
                        Ok(mut pm_guard) => {
                            let snap =
                                pm_guard.refresh_running_states_with_options(&apps, ui_connected);
                            if !ui_connected && snap.is_empty() {
                                pm_guard.clear_cached_system();
                            }
                            snap
                        }
                        Err(_) => break,
                    };

                    if !ui_connected && snapshot.is_empty() {
                        if !was_idle_trimmed {
                            trim_process_heap();
                            was_idle_trimmed = true;
                        }
                    } else {
                        was_idle_trimmed = false;
                    }

                    if tx.send(DaemonMsg::PollResult { snapshot }).is_err() {
                        break;
                    }
                }
            });
    }

    fn bump_poller(
        signal: &Arc<(Mutex<PollSignal>, Condvar)>,
        fast_burst: bool,
        ui_connected: Option<bool>,
        apps: Option<Vec<ManagedApp>>,
    ) {
        let (lock, cvar) = &**signal;
        if let Ok(mut guard) = lock.lock() {
            if let Some(conn) = ui_connected {
                guard.ui_connected = conn;
            }
            if let Some(new_apps) = apps {
                guard.apps = new_apps;
            }
            if fast_burst {
                guard.fast_until = Some(Instant::now() + Duration::from_secs(12));
            }
            guard.wake_now = true;
            cvar.notify_all();
        }
    }

    /// Runs the lightweight headless Linux tray daemon (`ksni` + Unix socket IPC, zero OpenGL/eframe).
    /// Returns `FallbackToStandalone` when no StatusNotifierItem tray host or IPC socket is available.
    pub fn run_linux_tray_daemon(initial_mode: UiWindowMode) -> DaemonRunOutcome {
        let Ok(storage) = Storage::new() else {
            return DaemonRunOutcome::FallbackToStandalone;
        };
        let launcher_paths = LauncherPaths::system_default(storage.pid_dir().to_path_buf());
        let mut config: AppConfig = storage.load_config();
        let mut apps: Vec<ManagedApp> = storage.load_apps();
        let mut sequences: Vec<AppSequence> = storage.load_sequences();
        let mut lang: Language = resolve_language(config.language);
        let mut enriched_path = build_enriched_path();
        let mut runners: Vec<RunnerStatus> = detect_runners();

        // Spawn StatusNotifierItem tray purely over D-Bus (zero OpenGL/eframe/Mesa context).
        let (Some(mut tray), tray_rx, _) = TrayHandle::spawn(
            TrayStateSnapshot {
                language: lang,
                window_visible: false,
                quick_list_open: false,
                running_apps: Vec::new(),
            },
            egui::Context::default(),
        ) else {
            return DaemonRunOutcome::FallbackToStandalone;
        };

        let sock_path = daemon_socket_path();
        if let Some(parent) = sock_path.parent() {
            if fs::create_dir_all(parent).is_err() {
                tray.shutdown();
                return DaemonRunOutcome::FallbackToStandalone;
            }
        }
        let _ = fs::remove_file(&sock_path);
        let listener = match UnixListener::bind(&sock_path) {
            Ok(l) => l,
            Err(err) => {
                log::warn!(
                    "Failed binding daemon IPC socket {}: {err}",
                    sock_path.display()
                );
                tray.shutdown();
                return DaemonRunOutcome::FallbackToStandalone;
            }
        };
        if let Ok(meta) = fs::metadata(&sock_path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o600);
            let _ = fs::set_permissions(&sock_path, perms);
        }

        let (ev_tx, ev_rx) = mpsc::channel::<DaemonMsg>();

        // Forward ksni TrayEvent channel into unified daemon event loop with zero polling.
        {
            let tx = ev_tx.clone();
            let _ = thread::Builder::new()
                .name("sam-tray-fwd".to_string())
                .spawn(move || {
                    while let Ok(ev) = tray_rx.recv() {
                        if tx.send(DaemonMsg::Tray(ev)).is_err() {
                            break;
                        }
                    }
                });
        }

        // Accept IPC connections from ephemeral GUI subprocesses and second-instance activations.
        {
            let tx = ev_tx.clone();
            let _ = thread::Builder::new()
                .name("sam-ipc-accept".to_string())
                .spawn(move || {
                    let mut next_id: u64 = 1;
                    for incoming in listener.incoming() {
                        let Ok(stream) = incoming else {
                            break;
                        };
                        let client_id = next_id;
                        next_id = next_id.wrapping_add(1);
                        let Ok(read_stream) = stream.try_clone() else {
                            continue;
                        };
                        let writer = Arc::new(Mutex::new(stream));
                        if tx
                            .send(DaemonMsg::ClientConnected {
                                client_id,
                                writer: Arc::clone(&writer),
                            })
                            .is_err()
                        {
                            break;
                        }
                        let tx_client = tx.clone();
                        let _ = thread::Builder::new()
                            .name(format!("sam-ipc-c{client_id}"))
                            .spawn(move || {
                                let reader = BufReader::new(read_stream);
                                for line_res in reader.lines() {
                                    let Ok(line) = line_res else {
                                        break;
                                    };
                                    let trimmed = line.trim();
                                    if trimmed.is_empty() {
                                        continue;
                                    }
                                    match serde_json::from_str::<DaemonRequest>(trimmed) {
                                        Ok(req) => {
                                            if tx_client
                                                .send(DaemonMsg::ClientRequest { client_id, req })
                                                .is_err()
                                            {
                                                break;
                                            }
                                        }
                                        Err(err) => {
                                            log::warn!("Ignoring malformed daemon request: {err}");
                                        }
                                    }
                                }
                                let _ = tx_client.send(DaemonMsg::ClientDisconnected { client_id });
                            });
                    }
                });
        }

        let pm = Arc::new(Mutex::new(ProcessManager::new(
            storage.pid_dir().to_path_buf(),
        )));
        let poll_signal = Arc::new((
            Mutex::new(PollSignal {
                apps: apps.clone(),
                ui_connected: false,
                wake_now: true,
                fast_until: Some(Instant::now() + Duration::from_secs(6)),
                stop: false,
            }),
            Condvar::new(),
        ));
        spawn_poller_thread(Arc::clone(&pm), Arc::clone(&poll_signal), ev_tx.clone());

        let mut latest_snapshot: HashMap<String, RunningAppState> = HashMap::new();
        let mut gui_child: Option<Child> = None;
        let mut gui_mode: Option<UiWindowMode> = None;
        let mut clients: HashMap<u64, Arc<Mutex<UnixStream>>> = HashMap::new();
        let mut active_client_id: Option<u64> = None;
        let mut active_sequences: HashSet<String> = HashSet::new();
        let mut restart_path: Option<PathBuf> = None;
        let mut rescan_in_flight = false;

        let active_writer = |clients: &HashMap<u64, Arc<Mutex<UnixStream>>>,
                             active_id: Option<u64>|
         -> Option<Arc<Mutex<UnixStream>>> {
            active_id.and_then(|id| clients.get(&id).cloned())
        };

        let open_or_switch_gui = |mode: UiWindowMode,
                                  gui_child: &mut Option<Child>,
                                  gui_mode: &mut Option<UiWindowMode>,
                                  clients: &HashMap<u64, Arc<Mutex<UnixStream>>>,
                                  active_id: Option<u64>| {
            reap_if_exited(gui_child, gui_mode);
            if gui_child.is_some() {
                if let Some(writer) = active_writer(clients, active_id) {
                    let _ = send_event(&writer, &DaemonEvent::SwitchMode(mode));
                }
                *gui_mode = Some(mode);
            } else {
                match spawn_gui_subprocess(mode, &sock_path) {
                    Ok(child) => {
                        *gui_child = Some(child);
                        *gui_mode = Some(mode);
                    }
                    Err(err) => {
                        log::error!("{err}");
                    }
                }
            }
        };

        let request_hide_gui = |gui_mode: &mut Option<UiWindowMode>,
                                clients: &HashMap<u64, Arc<Mutex<UnixStream>>>,
                                active_id: Option<u64>| {
            if let Some(writer) = active_writer(clients, active_id) {
                let _ = send_event(&writer, &DaemonEvent::HideAndExit);
            }
            *gui_mode = None;
        };

        let spawn_stop_worker = |app_opt: Option<ManagedApp>,
                                 state_opt: Option<RunningAppState>,
                                 force: bool,
                                 lang: Language,
                                 pm: Arc<Mutex<ProcessManager>>,
                                 poll_signal: Arc<(Mutex<PollSignal>, Condvar)>,
                                 ev_tx: mpsc::Sender<DaemonMsg>| {
            let (Some(app), Some(state)) = (app_opt, state_opt) else {
                return;
            };
            let _ = thread::Builder::new()
                .name("sam-daemon-stop".to_string())
                .spawn(move || {
                    let res = match pm.lock() {
                        Ok(mut guard) => {
                            if force {
                                guard.force_kill_app(&app, &state)
                            } else {
                                guard.stop_app(&app, &state)
                            }
                        }
                        Err(_) => Err("Process manager lock unavailable".to_string()),
                    };
                    bump_poller(&poll_signal, true, None, None);
                    let msg = match res {
                        Ok(()) => DaemonMsg::ActionToast {
                            text: app_stopped_toast(lang, &app.name),
                            is_error: false,
                        },
                        Err(err) => DaemonMsg::ActionToast {
                            text: err,
                            is_error: true,
                        },
                    };
                    let _ = ev_tx.send(msg);
                });
        };

        // Open initial GUI subprocess immediately on first startup.
        open_or_switch_gui(
            initial_mode,
            &mut gui_child,
            &mut gui_mode,
            &clients,
            active_client_id,
        );
        tray.update(build_tray_snapshot(lang, gui_mode, &apps, &latest_snapshot));

        loop {
            let msg = if gui_child.is_some() {
                match ev_rx.recv_timeout(Duration::from_secs(1)) {
                    Ok(m) => m,
                    Err(RecvTimeoutError::Timeout) => {
                        if reap_if_exited(&mut gui_child, &mut gui_mode) {
                            tray.update(build_tray_snapshot(
                                lang,
                                gui_mode,
                                &apps,
                                &latest_snapshot,
                            ));
                        }
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            } else {
                match ev_rx.recv() {
                    Ok(m) => m,
                    Err(_) => break,
                }
            };

            if reap_if_exited(&mut gui_child, &mut gui_mode) {
                tray.update(build_tray_snapshot(lang, gui_mode, &apps, &latest_snapshot));
            }

            match msg {
                DaemonMsg::Tray(tray_ev) => match tray_ev {
                    TrayEvent::ToggleQuickList => {
                        if gui_child.is_none() {
                            open_or_switch_gui(
                                UiWindowMode::Quick,
                                &mut gui_child,
                                &mut gui_mode,
                                &clients,
                                active_client_id,
                            );
                        } else if gui_mode == Some(UiWindowMode::Quick) {
                            request_hide_gui(&mut gui_mode, &clients, active_client_id);
                        } else {
                            open_or_switch_gui(
                                UiWindowMode::Quick,
                                &mut gui_child,
                                &mut gui_mode,
                                &clients,
                                active_client_id,
                            );
                        }
                        tray.update(build_tray_snapshot(lang, gui_mode, &apps, &latest_snapshot));
                    }
                    TrayEvent::ToggleWindow => {
                        if gui_child.is_none() || gui_mode == Some(UiWindowMode::Quick) {
                            open_or_switch_gui(
                                UiWindowMode::Full,
                                &mut gui_child,
                                &mut gui_mode,
                                &clients,
                                active_client_id,
                            );
                        } else {
                            request_hide_gui(&mut gui_mode, &clients, active_client_id);
                        }
                        tray.update(build_tray_snapshot(lang, gui_mode, &apps, &latest_snapshot));
                    }
                    TrayEvent::ShowWindow => {
                        open_or_switch_gui(
                            UiWindowMode::Full,
                            &mut gui_child,
                            &mut gui_mode,
                            &clients,
                            active_client_id,
                        );
                        tray.update(build_tray_snapshot(lang, gui_mode, &apps, &latest_snapshot));
                    }
                    TrayEvent::HideWindow => {
                        if gui_child.is_some() {
                            request_hide_gui(&mut gui_mode, &clients, active_client_id);
                            tray.update(build_tray_snapshot(
                                lang,
                                gui_mode,
                                &apps,
                                &latest_snapshot,
                            ));
                        }
                    }
                    TrayEvent::Rescan => {
                        if let Some(writer) = active_writer(&clients, active_client_id) {
                            let _ = send_event(&writer, &DaemonEvent::TriggerRescan);
                        } else if !rescan_in_flight {
                            rescan_in_flight = true;
                            let cfg_c = config.clone();
                            let apps_c = apps.clone();
                            let lp_c = launcher_paths.clone();
                            let storage_c = storage.clone();
                            let tx_c = ev_tx.clone();
                            let _ = thread::Builder::new()
                                .name("sam-daemon-rescan".to_string())
                                .spawn(move || {
                                    let (merged, detected_runners) =
                                        scan_all(&cfg_c, &apps_c, &lp_c);
                                    let path = build_enriched_path();
                                    let _ = storage_c.save_apps(&merged);
                                    let _ = tx_c.send(DaemonMsg::RescanDone {
                                        apps: merged,
                                        runners: detected_runners,
                                        enriched_path: path,
                                    });
                                });
                        }
                    }
                    TrayEvent::OpenBrowser(url) => {
                        if let Err(err) = open_url_in_browser(&url) {
                            log::warn!("{err}");
                        }
                    }
                    TrayEvent::StopApp(app_id) => {
                        let app_opt = apps.iter().find(|a| a.id == app_id).cloned();
                        let state_opt = latest_snapshot.get(&app_id).cloned();
                        spawn_stop_worker(
                            app_opt,
                            state_opt,
                            false,
                            lang,
                            Arc::clone(&pm),
                            Arc::clone(&poll_signal),
                            ev_tx.clone(),
                        );
                    }
                    TrayEvent::Quit => {
                        if gui_child.is_some() {
                            request_hide_gui(&mut gui_mode, &clients, active_client_id);
                            wait_gui_exit_briefly(&mut gui_child, Duration::from_secs(1));
                        }
                        break;
                    }
                },
                DaemonMsg::ClientConnected { client_id, writer } => {
                    // Record client without clobbering an already-active GUI session (a second-instance
                    // `try_activate_existing_daemon` connects briefly, sends `Activate`, and closes).
                    if send_event(
                        &writer,
                        &DaemonEvent::RunningSnapshot(latest_snapshot.clone()),
                    ) {
                        clients.insert(client_id, writer);
                        if active_client_id.is_none() && gui_child.is_some() {
                            active_client_id = Some(client_id);
                            bump_poller(&poll_signal, false, Some(true), None);
                        }
                    }
                }
                DaemonMsg::ClientDisconnected { client_id } => {
                    clients.remove(&client_id);
                    if active_client_id == Some(client_id) {
                        active_client_id = None;
                        gui_mode = None;
                        reap_if_exited(&mut gui_child, &mut gui_mode);
                        bump_poller(&poll_signal, false, Some(false), None);
                        if latest_snapshot.is_empty() {
                            trim_process_heap();
                        }
                        tray.update(build_tray_snapshot(lang, gui_mode, &apps, &latest_snapshot));
                    }
                }
                DaemonMsg::ClientRequest { client_id, req } => match req {
                    DaemonRequest::Activate { mode } => {
                        // Do not promote short-lived activation sockets to active GUI subscriber.
                        open_or_switch_gui(
                            mode,
                            &mut gui_child,
                            &mut gui_mode,
                            &clients,
                            active_client_id,
                        );
                        tray.update(build_tray_snapshot(lang, gui_mode, &apps, &latest_snapshot));
                    }
                    DaemonRequest::LaunchApp { app_id } => {
                        if let Some(app) = apps.iter().find(|a| a.id == app_id).cloned() {
                            let res = match pm.lock() {
                                Ok(mut guard) => guard.launch_app(&app, &enriched_path, &runners),
                                Err(_) => Err("Process manager lock unavailable".to_string()),
                            };
                            bump_poller(&poll_signal, true, None, None);
                            let (text, is_error) = match res {
                                Ok(pid) => (app_launched_toast(lang, &app.name, pid), false),
                                Err(err) => (err, true),
                            };
                            if let Some(writer) = active_writer(&clients, active_client_id) {
                                let _ = send_event(&writer, &DaemonEvent::Toast { text, is_error });
                            }
                        } else if let Some(writer) = active_writer(&clients, active_client_id) {
                            let _ = send_event(
                                &writer,
                                &DaemonEvent::Toast {
                                    text: format!("Unknown app id: {app_id}"),
                                    is_error: true,
                                },
                            );
                        }
                    }
                    DaemonRequest::StopApp { app_id, force } => {
                        let app_opt = apps.iter().find(|a| a.id == app_id).cloned();
                        let state_opt = latest_snapshot.get(&app_id).cloned();
                        spawn_stop_worker(
                            app_opt,
                            state_opt,
                            force,
                            lang,
                            Arc::clone(&pm),
                            Arc::clone(&poll_signal),
                            ev_tx.clone(),
                        );
                    }
                    DaemonRequest::RunSequence { seq_id } => {
                        if let Some(seq) = sequences.iter().find(|s| s.id == seq_id).cloned() {
                            if active_sequences.insert(seq.id.clone()) {
                                let apps_c = apps.clone();
                                let runners_c = runners.clone();
                                let path_c = enriched_path.clone();
                                let pm_c = Arc::clone(&pm);
                                let tx_c = ev_tx.clone();
                                let poll_c = Arc::clone(&poll_signal);
                                let seq_id_c = seq.id.clone();
                                let seq_name_c = seq.name.clone();
                                let _ = thread::Builder::new()
                                    .name("sam-daemon-seq".to_string())
                                    .spawn(move || {
                                        let tx_prog = tx_c.clone();
                                        let sid_prog = seq_id_c.clone();
                                        let res = execute_sequence(
                                            &seq,
                                            &apps_c,
                                            &runners_c,
                                            &path_c,
                                            &pm_c,
                                            move |step_idx, total, label| {
                                                let _ = tx_prog.send(DaemonMsg::SequenceProgress {
                                                    seq_id: sid_prog.clone(),
                                                    step_idx,
                                                    total,
                                                    label,
                                                });
                                            },
                                        );
                                        bump_poller(&poll_c, true, None, None);
                                        let _ = tx_c.send(DaemonMsg::SequenceFinished {
                                            seq_id: seq_id_c,
                                            name: seq_name_c,
                                            result: res,
                                        });
                                    });
                            }
                        }
                    }
                    DaemonRequest::StopSequence { seq_id } => {
                        if active_sequences.contains(&seq_id) {
                            if let Some(writer) = active_writer(&clients, active_client_id) {
                                let _ = send_event(
                                    &writer,
                                    &DaemonEvent::Toast {
                                        text: format!(
                                            "Sequence '{seq_id}' stop requested (finishing current step)."
                                        ),
                                        is_error: false,
                                    },
                                );
                            }
                        }
                    }
                    DaemonRequest::ReloadState => {
                        config = storage.load_config();
                        apps = storage.load_apps();
                        sequences = storage.load_sequences();
                        lang = resolve_language(config.language);
                        enriched_path = build_enriched_path();
                        runners = detect_runners();
                        bump_poller(&poll_signal, false, None, Some(apps.clone()));
                        tray.update(build_tray_snapshot(lang, gui_mode, &apps, &latest_snapshot));
                    }
                    DaemonRequest::RequestSnapshot => {
                        if clients.contains_key(&client_id) {
                            active_client_id = Some(client_id);
                        }
                        if let Some(writer) = active_writer(&clients, active_client_id) {
                            let _ = send_event(
                                &writer,
                                &DaemonEvent::RunningSnapshot(latest_snapshot.clone()),
                            );
                        }
                        bump_poller(&poll_signal, false, Some(true), None);
                    }
                    DaemonRequest::OpenUrl { url } => {
                        if let Err(err) = open_url_in_browser(&url) {
                            if let Some(writer) = active_writer(&clients, active_client_id) {
                                let _ = send_event(
                                    &writer,
                                    &DaemonEvent::Toast {
                                        text: err,
                                        is_error: true,
                                    },
                                );
                            }
                        }
                    }
                    DaemonRequest::QuitDaemon => {
                        if gui_child.is_some() {
                            request_hide_gui(&mut gui_mode, &clients, active_client_id);
                            wait_gui_exit_briefly(&mut gui_child, Duration::from_secs(1));
                        }
                        break;
                    }
                    DaemonRequest::RestartSelf { path } => {
                        restart_path = Some(path);
                        if gui_child.is_some() {
                            request_hide_gui(&mut gui_mode, &clients, active_client_id);
                            wait_gui_exit_briefly(&mut gui_child, Duration::from_secs(1));
                        }
                        break;
                    }
                },
                DaemonMsg::PollResult { snapshot } => {
                    latest_snapshot = snapshot;
                    if let Some(writer) = active_writer(&clients, active_client_id) {
                        let _ = send_event(
                            &writer,
                            &DaemonEvent::RunningSnapshot(latest_snapshot.clone()),
                        );
                    }
                    tray.update(build_tray_snapshot(lang, gui_mode, &apps, &latest_snapshot));
                }
                DaemonMsg::RescanDone {
                    apps: new_apps,
                    runners: new_runners,
                    enriched_path: new_path,
                } => {
                    rescan_in_flight = false;
                    apps = new_apps;
                    runners = new_runners;
                    enriched_path = new_path;
                    bump_poller(&poll_signal, false, None, Some(apps.clone()));
                    tray.update(build_tray_snapshot(lang, gui_mode, &apps, &latest_snapshot));
                }
                DaemonMsg::ActionToast { text, is_error } => {
                    if let Some(writer) = active_writer(&clients, active_client_id) {
                        let _ = send_event(&writer, &DaemonEvent::Toast { text, is_error });
                    } else if is_error {
                        log::warn!("{text}");
                    }
                }
                DaemonMsg::SequenceProgress {
                    seq_id,
                    step_idx,
                    total,
                    label,
                } => {
                    if let Some(writer) = active_writer(&clients, active_client_id) {
                        let _ = send_event(
                            &writer,
                            &DaemonEvent::SequenceProgress {
                                seq_id,
                                step_idx,
                                total,
                                label,
                            },
                        );
                    }
                }
                DaemonMsg::SequenceFinished {
                    seq_id,
                    name,
                    result,
                } => {
                    active_sequences.remove(&seq_id);
                    if let Some(writer) = active_writer(&clients, active_client_id) {
                        let toast_text = match &result {
                            Ok(()) => Some((seq_completed_toast(lang, &name), false)),
                            Err(err) => Some((err.clone(), true)),
                        };
                        let _ = send_event(
                            &writer,
                            &DaemonEvent::SequenceFinished {
                                seq_id,
                                name,
                                result,
                            },
                        );
                        if let Some((text, is_error)) = toast_text {
                            let _ = send_event(&writer, &DaemonEvent::Toast { text, is_error });
                        }
                    }
                }
            }
        }

        // Clean shutdown of poller, tray, and Unix socket.
        {
            let (lock, cvar) = &*poll_signal;
            if let Ok(mut guard) = lock.lock() {
                guard.stop = true;
                guard.wake_now = true;
                cvar.notify_all();
            }
        }
        tray.shutdown();
        let _ = fs::remove_file(&sock_path);

        if let Some(path) = restart_path {
            if let Err(err) = crate::updater::restart_self_appimage(&path) {
                log::error!("Failed restarting updated AppImage: {err}");
            }
        }

        DaemonRunOutcome::ExitedCleanly
    }
}

#[cfg(target_os = "linux")]
pub use linux_impl::{
    daemon_socket_path, run_linux_tray_daemon, try_activate_existing_daemon, DaemonClient,
};

#[cfg(not(target_os = "linux"))]
pub fn daemon_socket_path() -> PathBuf {
    PathBuf::from("daemon.sock")
}

#[cfg(not(target_os = "linux"))]
pub fn try_activate_existing_daemon(_mode: UiWindowMode) -> bool {
    false
}

#[cfg(not(target_os = "linux"))]
pub fn run_linux_tray_daemon(_initial_mode: UiWindowMode) -> DaemonRunOutcome {
    DaemonRunOutcome::FallbackToStandalone
}

#[cfg(not(target_os = "linux"))]
pub struct DaemonClient;

#[cfg(not(target_os = "linux"))]
impl DaemonClient {
    pub fn connect(
        _sock_path: &Path,
        _on_event: impl Fn() + Send + 'static,
    ) -> Result<(Self, Receiver<DaemonEvent>), String> {
        Err("Daemon IPC is only supported on Linux".to_string())
    }

    pub fn send(&self, _req: &DaemonRequest) -> Result<(), String> {
        Err("Daemon IPC is only supported on Linux".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_window_mode_flag_round_trip() {
        assert_eq!(UiWindowMode::Full.as_flag(), "full");
        assert_eq!(UiWindowMode::Quick.as_flag(), "quick");
        assert_eq!(UiWindowMode::from_flag("full"), Some(UiWindowMode::Full));
        assert_eq!(UiWindowMode::from_flag("QUICK"), Some(UiWindowMode::Quick));
        assert_eq!(UiWindowMode::from_flag("  Full "), Some(UiWindowMode::Full));
        assert_eq!(UiWindowMode::from_flag("unknown"), None);
    }

    #[test]
    fn daemon_request_and_event_json_round_trip() {
        let requests = vec![
            DaemonRequest::Activate {
                mode: UiWindowMode::Quick,
            },
            DaemonRequest::LaunchApp {
                app_id: "pip:pipx:open-webui".to_string(),
            },
            DaemonRequest::StopApp {
                app_id: "js:npx:vite".to_string(),
                force: true,
            },
            DaemonRequest::RunSequence {
                seq_id: "seq:1".to_string(),
            },
            DaemonRequest::StopSequence {
                seq_id: "seq:1".to_string(),
            },
            DaemonRequest::ReloadState,
            DaemonRequest::RequestSnapshot,
            DaemonRequest::OpenUrl {
                url: "http://localhost:8080/?token=abc".to_string(),
            },
            DaemonRequest::QuitDaemon,
            DaemonRequest::RestartSelf {
                path: PathBuf::from("/home/u/App.AppImage"),
            },
        ];

        for req in requests {
            let encoded = serde_json::to_string(&req).expect("serialize DaemonRequest");
            let decoded: DaemonRequest =
                serde_json::from_str(&encoded).expect("deserialize DaemonRequest");
            assert_eq!(decoded, req);
        }

        let mut snap = HashMap::new();
        snap.insert(
            "cli:lemond".to_string(),
            RunningAppState {
                app_id: "cli:lemond".to_string(),
                root_pid: 4242,
                pids: vec![4242, 4243],
                listening_ports: vec![8000],
                primary_url: Some("http://localhost:8000".to_string()),
                memory_bytes: 12 * 1024 * 1024,
                cpu_percent: 1.5,
                started_by_manager: true,
            },
        );

        let events = vec![
            DaemonEvent::RunningSnapshot(snap),
            DaemonEvent::SequenceProgress {
                seq_id: "seq:1".to_string(),
                step_idx: 2,
                total: 3,
                label: "Web UI".to_string(),
            },
            DaemonEvent::SequenceFinished {
                seq_id: "seq:1".to_string(),
                name: "Stack".to_string(),
                result: Ok(()),
            },
            DaemonEvent::SequenceFinished {
                seq_id: "seq:2".to_string(),
                name: "Broken".to_string(),
                result: Err("boom".to_string()),
            },
            DaemonEvent::SwitchMode(UiWindowMode::Full),
            DaemonEvent::HideAndExit,
            DaemonEvent::TriggerRescan,
            DaemonEvent::Toast {
                text: "Done".to_string(),
                is_error: false,
            },
        ];

        for ev in events {
            let encoded = serde_json::to_string(&ev).expect("serialize DaemonEvent");
            let decoded: DaemonEvent =
                serde_json::from_str(&encoded).expect("deserialize DaemonEvent");
            assert_eq!(decoded, ev);
        }
    }
}
