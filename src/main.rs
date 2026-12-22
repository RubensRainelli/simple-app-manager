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

#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

use std::path::PathBuf;

use simple_app_manager::daemon::UiWindowMode;
#[cfg(target_os = "linux")]
use simple_app_manager::daemon::{
    run_linux_tray_daemon, try_activate_existing_daemon, DaemonRunOutcome,
};
use simple_app_manager::ui::{run_app, UiStartOptions};
use simple_app_manager::updater::CURRENT_APP_VERSION;

fn main() -> eframe::Result<()> {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 2);
        libc::mallopt(libc::M_MMAP_THRESHOLD, 128 * 1024);
        libc::mallopt(libc::M_TRIM_THRESHOLD, 128 * 1024);
    }

    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!(
            "Simple App Manager {CURRENT_APP_VERSION} (PEFL v1.0 — Copyright (c) 2026 Rubens Rainelli)"
        );
        return Ok(());
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "Simple App Manager {CURRENT_APP_VERSION}\n\
             Repository: https://github.com/RubensRainelli/simple-app-manager\n\
             License: Personal and Educational Free License (PEFL v1.0)\n\
             Spec: https://github.com/RubensRainelli/pefl-license-spec\n\n\
             USAGE:\n  simple-app-manager [--quick-list] [--standalone] [--version | --help]\n\n\
             OPTIONS:\n  --quick-list   Open directly in the compact Quick List view\n  --standalone   Run GUI + tray in a single process (bypass Linux tray daemon)\n  --version, -V  Print version and license notice\n  --help, -h     Show this help message\n"
        );
        return Ok(());
    }

    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let standalone = args.iter().any(|a| a == "--standalone");
    let mut mode = if args.iter().any(|a| a == "--quick-list") {
        UiWindowMode::Quick
    } else {
        UiWindowMode::Full
    };

    let mut ui_mode_flag: Option<UiWindowMode> = None;
    let mut daemon_sock: Option<PathBuf> = None;
    for arg in &args[1..] {
        if let Some(val) = arg.strip_prefix("--ui-mode=") {
            ui_mode_flag = UiWindowMode::from_flag(val);
        } else if let Some(val) = arg.strip_prefix("--daemon-sock=") {
            if !val.trim().is_empty() {
                daemon_sock = Some(PathBuf::from(val));
            }
        }
    }

    if let (Some(child_mode), Some(sock)) = (ui_mode_flag, daemon_sock) {
        return run_app(UiStartOptions::daemon_child(child_mode, sock));
    }
    if let Some(m) = ui_mode_flag {
        mode = m;
    }

    #[cfg(target_os = "linux")]
    if !standalone {
        if try_activate_existing_daemon(mode) {
            return Ok(());
        }
        match run_linux_tray_daemon(mode) {
            DaemonRunOutcome::ExitedCleanly => return Ok(()),
            DaemonRunOutcome::FallbackToStandalone => {}
        }
    }

    let _ = standalone;
    run_app(UiStartOptions::standalone(mode))
}
