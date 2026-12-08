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

use std::sync::mpsc::{self, Receiver, Sender};

use crate::i18n::{t, tray_tooltip, TextKey};
use crate::models::Language;

/// Events emitted by the OS System Tray to the main UI thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayEvent {
    ShowWindow,
    HideWindow,
    ToggleWindow,
    ToggleQuickList,
    Rescan,
    OpenBrowser(String),
    StopApp(String),
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayRunningItem {
    pub id: String,
    pub name: String,
    pub primary_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayStateSnapshot {
    pub language: Language,
    pub window_visible: bool,
    pub quick_list_open: bool,
    pub running_apps: Vec<TrayRunningItem>,
}

impl Default for TrayStateSnapshot {
    fn default() -> Self {
        Self {
            language: Language::En,
            window_visible: true,
            quick_list_open: false,
            running_apps: Vec::new(),
        }
    }
}

/// Generates a crisp 32x32 RGBA bitmap icon for the window & system tray.
pub fn generate_tray_icon_rgba() -> (Vec<u8>, u32, u32) {
    let size = 32usize;
    let mut rgba = vec![0u8; size * size * 4];
    let center = 15.5f32;

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32;
            let fy = y as f32;

            // Rounded-square SDF
            let dx = (fx - center).abs() - 10.0;
            let dy = (fy - center).abs() - 10.0;
            let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - 4.5;

            let idx = (y * size + x) * 4;
            if dist <= 0.6 {
                let alpha = ((-dist + 0.6).clamp(0.0, 1.0) * 255.0) as u8;
                let t_mix = (fx + fy) / 62.0;

                // Smooth indigo-to-cyan gradient
                let mut r = (37.0 * (1.0 - t_mix) + 6.0 * t_mix) as u8;
                let mut g = (99.0 * (1.0 - t_mix) + 182.0 * t_mix) as u8;
                let mut b = (235.0 * (1.0 - t_mix) + 212.0 * t_mix) as u8;

                // Inner crisp white play-arrow motif
                let in_triangle =
                    (11.5..=22.5).contains(&fx) && (fy - center).abs() <= (22.5 - fx) * 0.62;
                if in_triangle {
                    r = 255;
                    g = 255;
                    b = 255;
                }

                rgba[idx] = r;
                rgba[idx + 1] = g;
                rgba[idx + 2] = b;
                rgba[idx + 3] = alpha;
            }
        }
    }

    (rgba, size as u32, size as u32)
}

/// Converts RGBA bytes into ARGB32 big-endian bytes required by Freedesktop StatusNotifierItem (`ksni`).
pub fn rgba_to_argb_be(rgba: &[u8]) -> Vec<u8> {
    let mut argb = rgba.to_vec();
    for px in argb.as_chunks_mut::<4>().0 {
        px.rotate_right(1);
    }
    argb
}

/// Cross-platform tray controller; falls back gracefully when tray service is absent.
pub struct TrayHandle {
    #[cfg(target_os = "linux")]
    inner: linux_impl::LinuxTrayHandle,
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    inner: native_tray_impl::NativeTrayHandle,
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    _unsupported: (),
}

impl TrayHandle {
    /// Attempts to spawn the OS system tray. Never panics; returns `(Option<TrayHandle>, rx, fallback_reason)`.
    pub fn spawn(
        initial: TrayStateSnapshot,
        egui_ctx: egui::Context,
    ) -> (Option<Self>, Receiver<TrayEvent>, Option<String>) {
        let (tx, rx) = mpsc::channel();

        #[cfg(target_os = "linux")]
        {
            match linux_impl::LinuxTrayHandle::spawn(initial, tx, egui_ctx) {
                Ok(inner) => (Some(Self { inner }), rx, None),
                Err(err) => {
                    log::warn!("System tray unavailable (Linux fallback active): {err}");
                    (None, rx, Some(err))
                }
            }
        }

        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            match native_tray_impl::NativeTrayHandle::spawn(initial, tx, egui_ctx) {
                Ok(inner) => (Some(Self { inner }), rx, None),
                Err(err) => {
                    log::warn!("System tray unavailable (native fallback active): {err}");
                    (None, rx, Some(err))
                }
            }
        }

        #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
        {
            let _ = (initial, tx, egui_ctx);
            (
                None,
                rx,
                Some("System tray not configured for this operating system".to_string()),
            )
        }
    }

    pub fn update(&mut self, snapshot: TrayStateSnapshot) {
        #[cfg(target_os = "linux")]
        {
            self.inner.update(snapshot);
        }
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            self.inner.update(snapshot);
        }
        #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
        {
            let _ = snapshot;
        }
    }

    pub fn shutdown(&mut self) {
        #[cfg(target_os = "linux")]
        {
            self.inner.shutdown();
        }
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            self.inner.shutdown();
        }
    }
}

#[cfg(target_os = "linux")]
mod linux_impl {
    use super::*;
    use ksni::blocking::{Handle, TrayMethods};
    use ksni::menu::{StandardItem, SubMenu};
    use ksni::{Icon, MenuItem, ToolTip, Tray};

    struct LinuxTray {
        state: TrayStateSnapshot,
        tx: Sender<TrayEvent>,
        egui_ctx: egui::Context,
        icon: Icon,
    }

    impl LinuxTray {
        fn emit(&self, ev: TrayEvent) {
            let _ = self.tx.send(ev);
            self.egui_ctx.request_repaint();
        }
    }

    impl Tray for LinuxTray {
        fn id(&self) -> String {
            "simple-app-manager".to_string()
        }

        fn title(&self) -> String {
            t(self.state.language, TextKey::AppTitle).to_string()
        }

        fn icon_pixmap(&self) -> Vec<Icon> {
            vec![self.icon.clone()]
        }

        fn tool_tip(&self) -> ToolTip {
            ToolTip {
                title: t(self.state.language, TextKey::AppTitle).to_string(),
                description: tray_tooltip(self.state.language, self.state.running_apps.len()),
                ..Default::default()
            }
        }

        fn activate(&mut self, _x: i32, _y: i32) {
            self.emit(TrayEvent::ToggleQuickList);
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            let lang = self.state.language;
            let toggle_label = if self.state.window_visible && !self.state.quick_list_open {
                t(lang, TextKey::TrayHideWindow)
            } else {
                t(lang, TextKey::TrayShowWindow)
            };
            let quick_label = if self.state.window_visible && self.state.quick_list_open {
                t(lang, TextKey::TrayHideQuickList)
            } else {
                t(lang, TextKey::TrayQuickList)
            };

            let mut items: Vec<MenuItem<Self>> = Vec::new();
            items.push(
                StandardItem {
                    label: toggle_label.to_string(),
                    activate: Box::new(|this: &mut Self| {
                        this.emit(TrayEvent::ToggleWindow);
                    }),
                    ..Default::default()
                }
                .into(),
            );

            items.push(
                StandardItem {
                    label: quick_label.to_string(),
                    activate: Box::new(|this: &mut Self| {
                        this.emit(TrayEvent::ToggleQuickList);
                    }),
                    ..Default::default()
                }
                .into(),
            );

            items.push(
                StandardItem {
                    label: t(lang, TextKey::TrayRescan).to_string(),
                    activate: Box::new(|this: &mut Self| {
                        this.emit(TrayEvent::Rescan);
                    }),
                    ..Default::default()
                }
                .into(),
            );

            items.push(MenuItem::Separator);

            if self.state.running_apps.is_empty() {
                items.push(
                    StandardItem {
                        label: t(lang, TextKey::TrayNoRunningApps).to_string(),
                        enabled: false,
                        ..Default::default()
                    }
                    .into(),
                );
            } else {
                let mut running_submenu = Vec::new();
                for app in &self.state.running_apps {
                    let mut sub = Vec::new();
                    if let Some(url) = &app.primary_url {
                        let url_clone = url.clone();
                        sub.push(
                            StandardItem {
                                label: format!("{} ({url})", t(lang, TextKey::TrayOpenInBrowser)),
                                activate: Box::new(move |this: &mut Self| {
                                    this.emit(TrayEvent::OpenBrowser(url_clone.clone()));
                                }),
                                ..Default::default()
                            }
                            .into(),
                        );
                    }
                    let id_clone = app.id.clone();
                    sub.push(
                        StandardItem {
                            label: t(lang, TextKey::TrayStopApp).to_string(),
                            activate: Box::new(move |this: &mut Self| {
                                this.emit(TrayEvent::StopApp(id_clone.clone()));
                            }),
                            ..Default::default()
                        }
                        .into(),
                    );
                    running_submenu.push(
                        SubMenu {
                            label: app.name.clone(),
                            submenu: sub,
                            ..Default::default()
                        }
                        .into(),
                    );
                }

                items.push(
                    SubMenu {
                        label: format!(
                            "{} ({})",
                            t(lang, TextKey::TrayRunningSubmenu),
                            self.state.running_apps.len()
                        ),
                        submenu: running_submenu,
                        ..Default::default()
                    }
                    .into(),
                );
            }

            items.push(MenuItem::Separator);
            items.push(
                StandardItem {
                    label: t(lang, TextKey::TrayQuit).to_string(),
                    activate: Box::new(|this: &mut Self| {
                        this.emit(TrayEvent::Quit);
                    }),
                    ..Default::default()
                }
                .into(),
            );

            items
        }
    }

    pub struct LinuxTrayHandle {
        handle: Handle<LinuxTray>,
    }

    impl LinuxTrayHandle {
        pub fn spawn(
            initial: TrayStateSnapshot,
            tx: Sender<TrayEvent>,
            egui_ctx: egui::Context,
        ) -> Result<Self, String> {
            let (rgba, w, h) = generate_tray_icon_rgba();
            let icon = Icon {
                width: w as i32,
                height: h as i32,
                data: rgba_to_argb_be(&rgba),
            };
            let tray = LinuxTray {
                state: initial,
                tx,
                egui_ctx,
                icon,
            };
            let handle = tray
                .spawn()
                .map_err(|e| format!("StatusNotifierItem spawn failed: {e}"))?;
            Ok(Self { handle })
        }

        pub fn update(&self, snapshot: TrayStateSnapshot) {
            let _ = self.handle.update(|t| {
                t.state = snapshot;
            });
        }

        pub fn shutdown(&self) {
            self.handle.shutdown();
        }
    }
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
mod native_tray_impl {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu};
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };

    pub struct NativeTrayHandle {
        tray: Option<TrayIcon>,
        action_map: Arc<Mutex<HashMap<MenuId, TrayEvent>>>,
        last_snapshot: Option<TrayStateSnapshot>,
    }

    impl NativeTrayHandle {
        pub fn spawn(
            initial: TrayStateSnapshot,
            tx: Sender<TrayEvent>,
            egui_ctx: egui::Context,
        ) -> Result<Self, String> {
            let (rgba, w, h) = generate_tray_icon_rgba();
            let icon = Icon::from_rgba(rgba, w, h)
                .map_err(|e| format!("Failed creating native tray icon: {e}"))?;
            let action_map = Arc::new(Mutex::new(HashMap::new()));
            let menu = build_native_menu(&initial, &action_map)?;

            let tray = TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .with_tooltip(tray_tooltip(initial.language, initial.running_apps.len()))
                .with_icon(icon)
                .build()
                .map_err(|e| format!("Failed creating native TrayIcon: {e}"))?;

            let map_clone = Arc::clone(&action_map);
            let tx_menu = tx.clone();
            let ctx_menu = egui_ctx.clone();
            std::thread::spawn(move || {
                let menu_rx = MenuEvent::receiver();
                while let Ok(ev) = menu_rx.recv() {
                    let mapped = map_clone.lock().ok().and_then(|m| m.get(&ev.id).cloned());
                    if let Some(tray_ev) = mapped {
                        if tx_menu.send(tray_ev).is_err() {
                            break;
                        }
                        ctx_menu.request_repaint();
                    }
                }
            });

            std::thread::spawn(move || {
                let icon_rx = TrayIconEvent::receiver();
                while let Ok(ev) = icon_rx.recv() {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = ev
                    {
                        if tx.send(TrayEvent::ToggleQuickList).is_err() {
                            break;
                        }
                        egui_ctx.request_repaint();
                    }
                }
            });

            Ok(Self {
                tray: Some(tray),
                action_map,
                last_snapshot: Some(initial),
            })
        }

        pub fn update(&mut self, snapshot: TrayStateSnapshot) {
            if self.last_snapshot.as_ref() == Some(&snapshot) {
                return;
            }
            if let Some(tray) = &self.tray {
                if let Ok(menu) = build_native_menu(&snapshot, &self.action_map) {
                    tray.set_menu(Some(Box::new(menu)));
                    let _ = tray.set_tooltip(Some(tray_tooltip(
                        snapshot.language,
                        snapshot.running_apps.len(),
                    )));
                    self.last_snapshot = Some(snapshot);
                }
            }
        }

        pub fn shutdown(&mut self) {
            self.tray.take();
        }
    }

    fn build_native_menu(
        snapshot: &TrayStateSnapshot,
        action_map: &Arc<Mutex<HashMap<MenuId, TrayEvent>>>,
    ) -> Result<Menu, String> {
        let lang = snapshot.language;
        let menu = Menu::new();
        let mut map = HashMap::new();

        let toggle_label = if snapshot.window_visible && !snapshot.quick_list_open {
            t(lang, TextKey::TrayHideWindow)
        } else {
            t(lang, TextKey::TrayShowWindow)
        };
        let toggle_item = MenuItem::new(toggle_label, true, None);
        map.insert(toggle_item.id().clone(), TrayEvent::ToggleWindow);
        let _ = menu.append(&toggle_item);

        let quick_label = if snapshot.window_visible && snapshot.quick_list_open {
            t(lang, TextKey::TrayHideQuickList)
        } else {
            t(lang, TextKey::TrayQuickList)
        };
        let quick_item = MenuItem::new(quick_label, true, None);
        map.insert(quick_item.id().clone(), TrayEvent::ToggleQuickList);
        let _ = menu.append(&quick_item);

        let rescan_item = MenuItem::new(t(lang, TextKey::TrayRescan), true, None);
        map.insert(rescan_item.id().clone(), TrayEvent::Rescan);
        let _ = menu.append(&rescan_item);
        let _ = menu.append(&PredefinedMenuItem::separator());

        if snapshot.running_apps.is_empty() {
            let empty_item = MenuItem::new(t(lang, TextKey::TrayNoRunningApps), false, None);
            let _ = menu.append(&empty_item);
        } else {
            let running_sub = Submenu::new(
                format!(
                    "{} ({})",
                    t(lang, TextKey::TrayRunningSubmenu),
                    snapshot.running_apps.len()
                ),
                true,
            );
            for app in &snapshot.running_apps {
                let app_sub = Submenu::new(&app.name, true);
                if let Some(url) = &app.primary_url {
                    let open_item = MenuItem::new(
                        format!("{} ({url})", t(lang, TextKey::TrayOpenInBrowser)),
                        true,
                        None,
                    );
                    map.insert(open_item.id().clone(), TrayEvent::OpenBrowser(url.clone()));
                    let _ = app_sub.append(&open_item);
                }
                let stop_item = MenuItem::new(t(lang, TextKey::TrayStopApp), true, None);
                map.insert(stop_item.id().clone(), TrayEvent::StopApp(app.id.clone()));
                let _ = app_sub.append(&stop_item);
                let _ = running_sub.append(&app_sub);
            }
            let _ = menu.append(&running_sub);
        }

        let _ = menu.append(&PredefinedMenuItem::separator());
        let quit_item = MenuItem::new(t(lang, TextKey::TrayQuit), true, None);
        map.insert(quit_item.id().clone(), TrayEvent::Quit);
        let _ = menu.append(&quit_item);

        if let Ok(mut guard) = action_map.lock() {
            *guard = map;
        }

        Ok(menu)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_tray_icon_and_argb_bytes() {
        let (rgba, w, h) = generate_tray_icon_rgba();
        assert_eq!(w, 32);
        assert_eq!(h, 32);
        assert_eq!(rgba.len(), 32 * 32 * 4);

        let sample = [10u8, 20, 30, 255];
        assert_eq!(rgba_to_argb_be(&sample), vec![255, 10, 20, 30]);
    }
}
