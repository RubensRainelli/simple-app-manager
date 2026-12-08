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

use std::sync::Arc;

use simple_app_manager::i18n::{resolve_language, t, TextKey};
use simple_app_manager::storage::Storage;
use simple_app_manager::tray::{TrayHandle, TrayStateSnapshot};
use simple_app_manager::ui::icons::window_icon_data;
use simple_app_manager::ui::SimpleAppManagerApp;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!(
            "Simple App Manager {} (PEFL v1.0 — Copyright (c) 2026 Rubens Rainelli)",
            env!("CARGO_PKG_VERSION")
        );
        return Ok(());
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "Simple App Manager {}\n\
             Repository: https://github.com/RubensRainelli/simple-app-manager\n\
             License: Personal and Educational Free License (PEFL v1.0)\n\
             Spec: https://github.com/RubensRainelli/pefl-license-spec\n\n\
             USAGE:\n  simple-app-manager [--version | --help]\n",
            env!("CARGO_PKG_VERSION")
        );
        return Ok(());
    }

    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let storage = Storage::new().expect("Unable to initialize Simple App Manager data directories");
    let config = storage.load_config();
    let lang = resolve_language(config.language);

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(t(lang, TextKey::AppTitle))
            .with_inner_size([1040.0, 720.0])
            .with_min_inner_size([360.0, 420.0])
            .with_icon(Arc::new(window_icon_data())),
        depth_buffer: 0,
        stencil_buffer: 0,
        multisampling: 0,
        ..Default::default()
    };

    eframe::run_native(
        "Simple App Manager",
        native_options,
        Box::new(move |cc| {
            let (tray, tray_rx, tray_fallback_reason) = TrayHandle::spawn(
                TrayStateSnapshot {
                    language: lang,
                    window_visible: true,
                    quick_list_open: false,
                    running_apps: Vec::new(),
                },
                cc.egui_ctx.clone(),
            );

            Ok(Box::new(SimpleAppManagerApp::new(
                cc,
                storage,
                config,
                tray,
                tray_rx,
                tray_fallback_reason,
            )))
        }),
    )
}
