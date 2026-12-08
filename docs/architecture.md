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
    App --> Seq["src/sequence.rs"]
    App --> Updater["src/updater.rs"]
    App --> SubUI["src/ui/{icons,modals,settings,terminal_tab}.rs"]
    Scanner --> Models["src/models.rs"]
    Launcher --> Models
    ProcMgr --> Models
    Seq --> Models
    Updater --> Models
    Storage --> Models
```

---

## Key Modules / Moduli Principali

| Module | Responsibility | Key Crates |
| --- | --- | --- |
| `src/models.rs` | Core structs (`ManagedApp`, `AppKind` incl. `CliCommand`, `AppSequence`, `SequenceStep`, `AppConfig`, `RunningAppState`, `LauncherInfo`) & `slugify()` | `serde` |
| `src/license.rs` | Embeds verbatim `LICENSE` / `LICENSE.it` and enforces PEFL v1.0 Clause 3 (7-day max local cache) | `std::time` |
| `src/i18n.rs` | System locale detection + exhaustive compile-time `TextKey` dictionary for EN & IT | `sys-locale` |
| `src/storage.rs` | Atomic persistence of `config.toml`, `apps.json`, `sequences.json`, and runtime `.pid` files | `directories`, `toml`, `serde_json` |
| `src/scanner.rs` | Discovers JS runners, CLI tools (`verify_cli_command`), AppImage folders, `/proc` running AppImages, and lazy system desktop apps | `walkdir`, `which`, `serde_json` |
| `src/launcher.rs` | Generates Linux wrappers + `.desktop` + icons, Windows `.cmd`/`.vbs` + `.lnk` shortcuts, and macOS `.app` bundles | `mslnk` (Windows), `std::process` |
| `src/process_manager.rs` | Spawns GUI/CLI/terminal apps, tracks process trees lazily without `environ` caching, detects TCP ports, executes Stop/Kill | `sysinfo`, `open`, `listeners` |
| `src/sequence.rs` | Runs multi-step sequential app workflows with TCP port readiness checks, delays, and dedicated OS sequence launchers | `std::net::TcpStream` |
| `src/updater.rs` | Optional managed AppImage updates, startup-only AppImage self-update & restart, and manual JS cache refresh | `ureq` |
| `src/tray.rs` | Localized System Tray menu (`ksni` StatusNotifierItem on Linux, `tray-icon` on Windows/macOS) + fallback | `ksni`, `tray-icon` |
| `src/ui/*` | Native `eframe`/`egui` GUI (`0` depth/stencil/MSAA, 96px icon downscaling, tray texture eviction), CLI & Sequences tab | `eframe`, `egui`, `rfd`, `image` |

---

## Concurrency & Threading Model

- **UI Thread (`eframe` event loop):** Renders `egui` frames only on interaction or state changes (no continuous repaints while idle), processes `TrayEvent`s and `BgMessage`s via non-blocking `mpsc::Receiver::try_recv()`.
- **Background Scanner Thread:** Runs `scanner::scan_all` at startup and whenever **Rescan** or folder settings change; re-verifies registered CLI commands without `sysinfo` allocations.
- **Adaptive Low-CPU Process Polling Thread:** Reads in-memory app list, uses lightweight `sysinfo::ProcessRefreshKind` (without `environ`), suppresses redundant repaints via `snapshots_meaningfully_differ()`, releases `sysinfo` state when hidden & idle, and scales intervals adaptively (`1.5s` burst after launch → `4s` visible active → `8s` visible idle → `10s–20s` hidden in tray).
- **Startup-Only Self-Update Check:** Fires a single background check at startup when enabled (`check_self_updates_on_startup`); zero background timer polling.
- **Lazy Desktop App Picker & Sequence Runner:** System desktop entries scan on-demand only when selected in the Picker; sequences execute step-by-step on a worker thread streaming progress to the UI.

---

## PEFL v1.0 Clause 3 Gate Enforcement

`SimpleAppManagerApp` initializes `pefl_approved` using `license::is_acceptance_valid(config.pefl_accepted_at, now)`. When unaccepted or older than `7 * 24 * 60 * 60` seconds, `eframe::App::update()` renders **only** the foreground PEFL EULA gate (`show_pefl_gate`), blocking main navigation, launcher editing, and tray minimization until the user explicitly clicks **Accept & Continue** (or **Decline & Exit**).
