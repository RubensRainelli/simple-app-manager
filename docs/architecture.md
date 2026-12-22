# Architecture / Architettura (`simple-app-manager`)

Simple App Manager is implemented as a **100% Rust** library and binary crate (`src/lib.rs` + `src/main.rs`) built around `eframe`/`egui` using the OpenGL `glow` backend. Zero WebViews and zero Node/Python runtime embedded inside the manager itself.

---

## Module Dependency Overview / Panoramica Moduli

```mermaid
flowchart TD
    Main["src/main.rs"] --> Daemon["src/daemon.rs (Linux Headless Tray Daemon)"]
    Main --> App["src/ui/mod.rs (SimpleAppManagerApp)"]
    Daemon -->|Unix Socket JSON IPC| App
    Daemon --> Tray["src/tray.rs"]
    Daemon --> ProcMgr["src/process_manager.rs"]
    Daemon --> Scanner["src/scanner.rs"]
    Daemon --> Seq["src/sequence.rs"]
    Main --> Storage["src/storage.rs"]
    App --> License["src/license.rs (PEFL Clause 3)"]
    App --> I18n["src/i18n.rs (EN / IT)"]
    App --> Scanner
    App --> Launcher["src/launcher.rs"]
    App --> ProcMgr
    App --> Seq
    App --> Updater["src/updater.rs"]
    App --> SubUI["src/ui/{icons,modals,quick_list,settings,terminal_tab}.rs"]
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
| `src/models.rs` | Core structs (`ManagedApp`, `AppKind` incl. `PipApp` & `CliCommand`, `PipInstallerKind`, `AppSequence`, `AppConfig` incl. `ui_scale_percent`, `clean_library_env`, `linux_png_icon_fallback`) & `slugify()` | `serde` |
| `src/license.rs` | Embeds verbatim `LICENSE` / `LICENSE.it` and enforces PEFL v1.0 Clause 3 (7-day max local cache) | `std::time` |
| `src/i18n.rs` | System locale detection + exhaustive compile-time `TextKey` dictionary for EN & IT | `sys-locale` |
| `src/storage.rs` | Atomic persistence of `config.toml`, `apps.json`, `sequences.json`, and runtime `.pid` files | `directories`, `toml`, `serde_json` |
| `src/daemon.rs` | **Linux headless tray daemon** (`run_linux_tray_daemon`) + newline-delimited JSON Unix socket IPC (`DaemonClient`, `try_activate_existing_daemon`), spawning the GUI subprocess on demand (`--standalone` bypasses daemon) | `std::os::unix::net`, `serde_json` |
| `src/scanner.rs` | Discovers JS runners, zero-subprocess `pip`/`pipx`/`uv` apps (`scan_pip_apps`), CLI tools, AppImage folders + canonical naming (`canonical_appimage_filename`), `/proc` running apps, and lazy desktop apps | `walkdir`, `which`, `serde_json` |
| `src/launcher.rs` | Generates Linux wrappers (with env sanitization) + `.desktop` + preserved `.svg` / lossless `.webp` / `.png` fallback icons, Windows `.cmd`/`.vbs` + `.lnk` + `.ico` (rasterized from `.svg` when needed), macOS `.app` + `.icns` (rasterized from `.svg` when needed), web icon downloads, and canonical AppImage renaming | `image`, `egui_extras` (`svg`/`resvg`), `ureq`, `mslnk` (Windows) |
| `src/process_manager.rs` | Spawns apps in Unix process groups with child reaper, env sanitization, bounded 64 KiB/60 s stdout/stderr URL+token drain, Linux PSS/RSS memory accounting, `sysinfo` clearing + `malloc_trim(0)` when 0 apps run, port detection, and Stop/Kill | `sysinfo` (no Rayon), `libc` (Linux), `open`, `listeners` |
| `src/sequence.rs` | Runs multi-step sequential app workflows with TCP port readiness checks, delays, and dedicated OS sequence launchers | `std::net::TcpStream` |
| `src/updater.rs` | Optional managed AppImage updates, startup-only AppImage self-update & restart, and manual JS / Python (`refresh_pip_app`) updates | `ureq` |
| `src/tray.rs` | Localized System Tray menu (`ksni` StatusNotifierItem on Linux, `tray-icon` on Windows/macOS) + fallback | `ksni`, `tray-icon` |
| `src/ui/*` | Native `eframe`/`egui` GUI (`UiStartOptions`, UI scaling `80%–160%`, top-bar Tray/Min/Quit, compact font atlas without Emoji TTFs, `64×64` bounded icon cache `MAX_CACHED_ICONS = 64`, inline field hints, Launcher/CLI Editors, `Quick List`, `Terminal & Sequences` tab) | `eframe` (no `accesskit`), `egui`, `egui_extras`, `rfd`, `image` |

---

## Concurrency, Daemon Architecture & RAM Optimizations (v0.3.1)

- **Linux Headless Tray Daemon + On-Demand GUI Subprocess (`src/daemon.rs`):** On Linux (unless `--standalone` is passed or no tray host is available), the resident process hosts only `ksni`, a single `Condvar`-driven process poller, and a Unix domain socket (`$XDG_RUNTIME_DIR/simple-app-manager/daemon.sock`). Opening the window or **Quick App List** spawns a short-lived GUI child (`--ui-mode=full|quick --daemon-sock=...`); closing to tray exits the GUI child cleanly, reclaiming 100% of `egui`/`glow`/OpenGL driver memory. In daemon-child GUI mode, `SimpleAppManagerApp` skips allocating a duplicate `ProcessManager` or `PollerWake`.
- **Background Scanner & Single `Condvar` Poller:** `scanner::scan_all` runs at startup and on **Rescan**. The unified `Condvar` poller wakes immediately on launch/stop/UI actions, suppresses redundant redraws via `snapshots_meaningfully_differ()`, releases cached `sysinfo::System` allocations whenever 0 managed apps are running or when idle & hidden, and invokes `trim_process_heap()` (`libc::malloc_trim(0)` on Linux GNU) to return freed heap arenas to the OS.
- **glibc Allocator & Foreground GUI Slimming (v0.3.1):** On Linux GNU (`src/main.rs`), `mallopt` caps `M_ARENA_MAX = 2` and sets `M_MMAP_THRESHOLD` / `M_TRIM_THRESHOLD` to `128 KiB`. `configure_compact_fonts()` strips `NotoEmoji-Regular` and `emoji-icon-font` TTFs from the `egui` font atlas while adding `Hack` fallback. `eframe::NativeOptions` disables `dithering` and `persist_window`, and `AppIconCache` clears above `MAX_CACHED_ICONS = 64`.
- **Dependency & Profile Slimming (`Cargo.toml`):** Removed `eframe`'s `accesskit` feature (dropping duplicate `zbus 4` from the dependency graph), `sysinfo` runs with `default-features = false, features = ["system"]` (no Rayon thread pool / `multithread` overhead), `env_logger` uses minimal features (`default-features = false`), UI icon textures cap at `64×64` thumbnails, and `[profile.release]` compiles with `opt-level = "s"`, `lto = "fat"`, `codegen-units = 1`, `strip = true`, and `panic = "abort"`.
- **Startup-Only Self-Update Check:** Fires a single background check at startup when enabled (`check_self_updates_on_startup`); zero background timer polling.
- **Child Reaper Thread:** Spawned non-terminal `Child` handles are tracked and reaped asynchronously to eliminate zombie processes while draining initial stdout/stderr strictly in memory for local URL+token detection.

---

## PEFL v1.0 Clause 3 Gate Enforcement

`SimpleAppManagerApp` initializes `pefl_approved` using `license::is_acceptance_valid(config.pefl_accepted_at, now)`. When unaccepted or older than `7 * 24 * 60 * 60` seconds, `eframe::App::update()` renders **only** the foreground PEFL EULA gate (`show_pefl_gate`), blocking main navigation, launcher editing, and tray minimization until the user explicitly clicks **Accept & Continue** (or **Decline & Exit**).
