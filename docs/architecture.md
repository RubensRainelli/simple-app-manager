# Architecture / Architettura (`simple-app-manager`)

Simple App Manager is implemented as a **100% Rust** library and binary crate (`src/lib.rs` + `src/main.rs`) built around `eframe`/`egui` using the OpenGL `glow` backend. Zero WebViews, zero Node runtime embedded inside the manager itself, and zero `unsafe` blocks in application code.

---

## Module Dependency Overview / Panoramica Moduli

```mermaid
flowchart TD
    Main["src/main.rs"] --> App["src/ui/mod.rs (SimpleAppManagerApp)"]
    Main --> Storage["src/storage.rs"]
    Main --> Tray["src/tray.rs"]
    App --> License["src/license.rs (PEFL Clause 3)"]
    App --> I18n["src/i18n.rs (EN / IT)"]
    App --> Scanner["src/scanner.rs"]
    App --> Launcher["src/launcher.rs"]
    App --> ProcMgr["src/process_manager.rs"]
    App --> Updater["src/updater.rs"]
    App --> SubUI["src/ui/{icons,modals,settings}.rs"]
    Scanner --> Models["src/models.rs"]
    Launcher --> Models
    ProcMgr --> Models
    Updater --> Models
    Storage --> Models
```

---

## Key Modules / Moduli Principali

| Module | Responsibility | Key Crates |
| --- | --- | --- |
| `src/models.rs` | Core structs (`ManagedApp`, `AppKind`, `AppConfig`, `RunningAppState`, `LauncherInfo`) & `slugify()` | `serde` |
| `src/license.rs` | Embeds verbatim `LICENSE` / `LICENSE.it` and enforces PEFL v1.0 Clause 3 (7-day max local cache) | `std::time` |
| `src/i18n.rs` | System locale detection + exhaustive compile-time `TextKey` dictionary for EN & IT | `sys-locale` |
| `src/storage.rs` | Atomic persistence of `config.toml`, `apps.json`, and runtime `.pid` files | `directories`, `toml`, `serde_json` |
| `src/scanner.rs` | Discovers JS runners/version managers, `_npx` cache, global packages, and AppImage folders | `walkdir`, `which`, `serde_json` |
| `src/launcher.rs` | Generates Linux wrappers + `.desktop` + icons and Windows `.cmd`/`.vbs` + `.lnk` shortcuts | `mslnk` (Windows), `std::process` |
| `src/process_manager.rs` | Spawns apps silently, tracks process trees, detects TCP listening ports, executes Stop/Kill | `sysinfo`, `open`, `listeners` (Windows) |
| `src/updater.rs` | Optional AppImage downloads (direct URL or GitHub Releases API) and manual JS cache refresh | `ureq` |
| `src/tray.rs` | Localized System Tray menu (`ksni` StatusNotifierItem on Linux, `tray-icon` on Windows) + fallback | `ksni`, `tray-icon` |
| `src/ui/*` | Native immediate-mode desktop GUI with foreground EULA screen, cards, modals, and settings | `eframe`, `egui`, `rfd`, `image` |

---

## Concurrency & Threading Model

- **UI Thread (`eframe` event loop):** Renders `egui` frames, processes `TrayEvent`s and `BgMessage`s via non-blocking `mpsc::Receiver::try_recv()`, never blocks on network downloads or filesystem scans.
- **Background Scanner Thread:** Runs `scanner::scan_all` at startup and whenever **Rescan** or folder settings change; sends `BgMessage::ScanCompleted` and wakes the UI with `ctx.request_repaint()`.
- **Process Polling Thread:** Periodically snapshots system processes and listening TCP sockets (`poll_interval_ms`, default `2000ms`), emitting `BgMessage::ProcessSnapshot`.
- **On-Demand Worker Threads:** Handle streaming AppImage downloads (`BgMessage::DownloadProgress` / `AppImageInstallCompleted` / `AppImageUpdateCompleted`) and optional JS runner refresh (`JsRefreshCompleted`).

---

## PEFL v1.0 Clause 3 Gate Enforcement

`SimpleAppManagerApp` initializes `pefl_approved` using `license::is_acceptance_valid(config.pefl_accepted_at, now)`. When unaccepted or older than `7 * 24 * 60 * 60` seconds, `eframe::App::update()` renders **only** the foreground PEFL EULA gate (`show_pefl_gate`), blocking main navigation, launcher editing, and tray minimization until the user explicitly clicks **Accept & Continue** (or **Decline & Exit**).
