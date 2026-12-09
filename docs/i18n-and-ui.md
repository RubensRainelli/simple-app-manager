# Localization & UI / Multilingua e Interfaccia (`src/i18n.rs`, `src/ui/`, `src/tray.rs`)

## 1. Bilingual EN / IT Localization (`src/i18n.rs`)

Every user-facing string across the main window, modals, error banners, PEFL EULA gate, and System Tray menu is driven by the exhaustive `TextKey` enum and `t(lang: Language, key: TextKey) -> &'static str`.

- **Auto-Detection (`LanguagePreference::Auto`):** On startup, `detect_system_language()` queries `sys_locale::get_locale()` (with fallback to `LC_ALL`, `LC_MESSAGES`, and `LANG`). Any Italian locale (`it`, `it_IT`, `it-IT.UTF-8`, `it_CH`) activates **Italiano (`Language::It`)**; all others default to **English (`Language::En`)**.
- **Instant Live Switching:** Toggling **EN / IT** in the top navigation bar or selecting a language in **Settings** updates the `eframe` UI on the next frame *and* pushes a fresh `TrayStateSnapshot` to the System Tray immediately.
- **Plain, Non-Technical Copy:** Labels avoid unnecessary terminal jargon (e.g., `"Open in Browser"` / `"Apri nel browser"`, `"In System Menu"` / `"Nel Menu di Sistema"`).

---

## 2. 100% Rust Desktop GUI (`src/ui/`)

- **Renderer:** `eframe` `0.31` with the OpenGL `glow` backend (`x11` + `wayland` features enabled on Linux; Win32 on Windows; Cocoa/Metal via `objc2` on macOS), ensuring lightweight memory footprint and compatibility across desktop compositors (including Arch Linux / Hyprland / Noctalia, GNOME, KDE Plasma, and XFCE). All interactive cards (including CLI commands and sequential launchers) render explicit localized text labels such as **Edit / Modifica** instead of platform-dependent icon glyphs that can render as missing boxes.
- **Native File Pickers & Custom Icons:** `rfd` `0.18` (`xdg-portal` + `wayland` on Linux, native Win32/macOS dialogs) powers custom icon pickers with live raster (`.png`, `.jpg`, `.ico`, `.webp`) and vector (`.svg` via `egui_extras::image::load_svg_bytes_with_size`) thumbnail previews inside **+ Add JS App**, **+ Add AppImage**, and the **Launcher Editor** (also accessible directly by clicking any app card's icon tile), alongside preferred port + **Target URL or path** fields with live effective URL preview.
- **Responsive Filtering:** Search across display names, package names, and AppImage paths combined with live-counted filter tabs: **All / Tutti**, **With Launcher / Con Launcher**, **Without Launcher / Senza Launcher**, and **Running / In Esecuzione**.

---

## 3. Cross-Platform System Tray & Graceful Fallback (`src/tray.rs`)

### Linux (`ksni` StatusNotifierItem over D-Bus)
- Implements `ksni::Tray` using `blocking` + `async-io` features (no Tokio runtime required).
- Converts generated 32×32 RGBA icon pixels into **ARGB32 big-endian** (`rgba_to_argb_be`) as required by the KDE/Freedesktop StatusNotifierItem D-Bus specification.
- **Left-click (`activate`):** Opens/hides the structured, multi-column **Quick App List / Lista App Rapida** window (`src/ui/quick_list.rs`, default `460×580`) featuring instant search, **All / Running / Sequences** filter pills, crisp painted monogram badges (`allocate_exact_size` + `painter`), truncated descriptions/target URLs, right-aligned **Launch / Open / Stop** actions, and a tray/Esc footer hint.
- **Right-click context menu:** Exposes **Show/Hide Full Window**, **Quick App List / Hide Quick App List**, **Rescan Apps**, dynamic **Running Apps** submenu (with **Open in Browser** and **Stop** per running app), and **Quit**.
- **Graceful Fallback:** If D-Bus or `org.kde.StatusNotifierWatcher` is unavailable (e.g., minimalist window managers or headless tests), `TrayHandle::spawn` logs a warning, returns `(None, rx, Some(reason))`, displays an informational banner, and automatically disables minimize-on-close so closing the window never leaves a hidden unreachable process.

### Windows & macOS (`tray-icon`)
- On Windows (notification area) and macOS (Menu Bar), spawns a native tray icon with `.with_menu_on_left_click(false)`: right-clicking opens the localized context menu and left-clicking toggles the structured **Quick App List** window via `TrayIconEvent::Click` -> `egui::Context::request_repaint()`.
