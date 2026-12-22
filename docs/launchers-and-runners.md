# Launchers & JS Runners / Launcher e Runner JS

## 1. JS Runner & Version Manager Discovery (`src/scanner.rs`)

Desktop GUI sessions launched from a display manager or application launcher often inherit a minimal `PATH` that excludes user-installed Node.js/Bun/pnpm version managers or local user binaries. To ensure `npx`, `bunx`, `pnpx`, and CLI daemons (such as `lemond`) resolve reliably without opening an interactive shell, `collect_version_manager_bin_dirs()` inspects:

- Current `PATH`
- **User & System Bin Directories:** `~/.local/bin`, `~/.cargo/bin`, `~/bin`, plus `/usr/local/bin` and `/usr/bin` on Linux
- **nvm:** `$NVM_DIR/versions/node/*/bin`, `~/.nvm/versions/node/*/bin`, `/opt/nvm/current/bin`, `%NVM_HOME%`, `%APPDATA%\nvm`
- **fnm:** `$FNM_DIR/node-versions/*/installation/bin`, `~/.local/share/fnm`, `~/.fnm`
- **Volta:** `$VOLTA_HOME/bin`, `~/.volta/bin`, `%LOCALAPPDATA%\Volta\bin`
- **Bun:** `$BUN_INSTALL/bin`, `~/.bun/bin`, `/usr/local/bun/bin`
- **pnpm:** `$PNPM_HOME`, `~/.local/share/pnpm`, `~/Library/pnpm`, `%LOCALAPPDATA%\pnpm`
- **Homebrew (macOS):** `/opt/homebrew/bin` (Apple Silicon) and `/usr/local/bin` (Intel)

These directories are merged into an enriched `PATH` string (`build_enriched_path()`) that is embedded directly into generated launcher scripts and child process environments, and used by `verify_cli_command()` to verify whether a CLI program exists on disk or in `PATH`. The on-demand `probe_cli_target()` helper goes a step further without launching long-running daemons: it checks explicit CLI port overrides (`extract_port_override_from_args()`), inspects already-live sockets for the tool, and runs a fast 1.5s-timeout `--help` probe (`parse_help_for_port_and_url()`) to prefill default ports and subpaths such as `http://localhost:13305/lemonade`. Any port flag in CLI arguments (`--port`, `-p`, `--http-port`, `--listen`, etc.) automatically overrides `custom_port` and updates the port component of `custom_url` via `replace_url_port()` while preserving the configured subpath.

### `package.json`, Cache, Python (`pip`/`pipx`/`uv`), & Lazy Desktop App Scanning
- **`_npx` cache (`scan_npx_cache_dir`):** Inspects `$NPM_CONFIG_CACHE/_npx/*`, `~/.npm/_npx/*`, and platform cache directories, reading `dependencies` keys in each hash folder's `package.json` and resolving metadata/binaries from `node_modules/<pkg>/package.json`.
- **Global JS packages (`scan_global_js_dir`):** Scans global `node_modules` (including `@scope/package` directories) and keeps packages exposing a `"bin"` string or object.
- **Python `pip` / `pipx` / `uv` apps (`scan_pip_apps`):** Zero-subprocess metadata discovery inspecting Python `entry_points.txt` (`[gui_scripts]` / `[console_scripts]`), `METADATA`, `pipx_metadata.json`, and `uv-receipt.toml` (skipping transitive dependencies), plus optional user-configured **Extra Python / Pip Bin Folders** (`extra_pip_dirs` in **Settings**).
- **Pre-existing Linux launchers (`discover_apps_from_linux_launchers`):** Scans `~/.local/share/applications/*.desktop` entries and referenced POSIX wrappers in `~/.local/bin/*`, adopting manually created `npx`/`bunx`/`pnpx`, Python, or `.AppImage` launchers alongside their custom icons, comments, working directories, and extra arguments without creating duplicates.
- **AppImage folders (`scan_appimage_folders`, default on Linux):** Walks `~/Applications`, `~/AppImages`, `~/.local/bin`, `~/Downloads` / `~/Scaricati` / XDG `download_dir`, and user-configured folders up to depth 2, matching `.AppImage`/`.appimage` files and normalizing display titles (`clean_appimage_display_name`).
- **Live running AppImages (`scan_running_appimages`, Linux):** Reads lightweight `/proc/<pid>/exe` symlinks directly and only inspects `/proc/<pid>/environ` on matching mount/AppRun candidates—avoiding allocating a heavyweight global process table during filesystem scans.
- **On-demand Desktop Apps (`scan_system_desktop_apps`):** Scans installed desktop apps (`.desktop` entries on Linux, `.app` bundles on macOS, Start Menu `.lnk` shortcuts on Windows) lazily only when the user opens the **Installed Desktop Apps** picker source inside the sequence editor.

---

## 2. Cross-Platform System Launchers, Icons & Environment (`src/launcher.rs`, `src/sequence.rs`)

### Canonical `<name>.AppImage` Naming
Managed AppImages placed in `~/Applications` via download, relocation from Downloads (`move_appimage_to_dir`), or managed launcher edits (`rename_managed_appimage_if_needed`) are normalized via `canonical_appimage_filename()` into clean `<name>.AppImage` filenames. Unrelated user files outside `~/Applications` are never silently renamed.

### Web Icon Download, SVG Preservation, Lossless `.webp` Conversion & Companion Formats
- **Web URL icon fetch (`fetch_and_save_web_icon`):** Downloads remote HTTP(S) icons (capped at 8 MiB) from **+ Add JS / Pip**, **+ Add AppImage**, or **Edit Launcher**.
- **Native SVG preservation & lossless `.webp` conversion (`ensure_webp_icon`):** `.svg` icons are always preserved natively as vector assets for the SAM UI and Linux `.desktop` entries (even when `linux_png_icon_fallback` is enabled). Downloaded or existing raster icons (`.png`, `.jpg`, `.ico`, `.gif`, `.webp`) are converted to lossless `.webp` inside the managed icon directory (also triggered when saving in **Edit Launcher**).
- **Platform compatibility outputs (`rasterize_svg_to_rgba` via `egui_extras`/`resvg`):**
  - **Linux:** Uses `.svg` directly when available, otherwise `.webp` by default in `.desktop` entries; when `linux_png_icon_fallback` is toggled on, `resolve_linux_desktop_icon()` generates a companion `.png` copy only for raster icons (preserving `.svg` untouched).
  - **Windows:** `export_windows_ico_companion()` writes a companion `.ico` for `.lnk` shortcuts, automatically rasterizing `.svg` sources to RGBA (`128×128`) via `egui_extras`/`resvg`.
  - **macOS:** `prepare_macos_bundle_icon()` compiles `Contents/Resources/AppIcon.icns` via `sips` + `iconutil`, automatically rasterizing `.svg` sources to `512×512` PNG via `egui_extras`/`resvg`.

### Environment Sanitization (`apply_clean_env_to_command`)
- Always strips inherited AppImage runtime mount variables (`APPIMAGE`, `APPDIR`, `OWD`, `ARGV0`) from child processes and generated wrappers so launching one app from inside Simple App Manager's AppImage never contaminates another app.
- Optional **`clean_library_env`** toggle (enabled by default for `AppImage` apps, configurable per app in **Edit Launcher**) strips conflicting host library/toolkit overrides: `LD_LIBRARY_PATH`, `LD_PRELOAD`, `GTK_PATH`, `GTK_IM_MODULE_FILE`, `GDK_PIXBUF_MODULE_FILE`, `GDK_PIXBUF_MODULEDIR`, `QT_PLUGIN_PATH`, `QML2_IMPORT_PATH`, `GSETTINGS_SCHEMA_DIR`, and `GIO_MODULE_DIR`.
- Custom per-app environment entries support `KEY=VALUE` additions/overrides and `-VAR` unsets (applied consistently in both direct spawns and generated POSIX wrappers).

### Linux (`X11` & `Wayland`)
When creating or editing a launcher (`create_or_update_launcher`), Simple App Manager preserves pre-existing adopted `.desktop` / wrapper file paths in-place when available (so manual launchers aren't duplicated as `sam-*`), or generates a new pair under slug `<slug>`:
- **Downloads relocation prompt (`move_appimage_to_dir`):** When creating a new launcher for an AppImage located inside Downloads (`~/Downloads`, `~/Scaricati`, or XDG `download_dir`), a confirmation dialog asks whether to move the `.AppImage` into `~/Applications` using canonical `<name>.AppImage` naming (atomic rename with cross-device `.part` copy fallback + `chmod +x`) before writing the launcher pointing to its new path.
1. **Icon preparation (`~/.local/share/icons/simple-app-manager/sam-<slug>.<ext>`):**
   - Fetches web URL icons if supplied, converts raster icons to lossless `.webp`, writes a companion `.png` if `linux_png_icon_fallback` is enabled; otherwise
   - Safely runs `<appimage> --appimage-extract .DirIcon` inside a temporary directory with a 4-second timeout and resolves `.DirIcon` symlinks; otherwise
   - Generates a crisp 256×256 SVG monogram fallback icon.
2. **POSIX wrapper (`~/.local/bin/sam-<slug>`, mode `0755`, or adopted wrapper path):**
   - Exports the enriched `PATH` (so version managers, Python tools, and CLI daemons always resolve even from GNOME/KDE/Noctalia/Rofi/Wofi).
   - Unsets `APPIMAGE`/`APPDIR`/`OWD`/`ARGV0`, optionally unsets `LIBRARY_ENV_KEYS` when `clean_library_env` is enabled, and applies custom `KEY=VALUE` / `-VAR` entries.
   - Writes `echo $$ > "<pid_dir>/<slug>.pid"` immediately before `exec`.
   - Applies optional working directory (`cd`) and POSIX shell-quoted arguments, passing `"$@"` through to the AppImage, JS runner (`npx --yes`, `bunx`, `pnpx`), `PipApp` executable, or `AppKind::CliCommand` executable.
   - When `run_in_terminal` is enabled on a CLI tool, wraps execution in the first available Linux terminal emulator (`x-terminal-emulator`, `kitty`, `alacritty`, `wezterm`, `foot`, `ghostty`, `konsole`, `gnome-terminal`, `xfce4-terminal`, or `xterm`).
3. **Desktop entry (`~/.local/share/applications/sam-<slug>.desktop`, or adopted `.desktop` path):**
   - Standard Freedesktop v1.0 entry with `Exec`, `Icon`, `Terminal`, `Categories`, `StartupNotify=true`, and `X-SimpleAppManager-Id`.
   - Calls `update-desktop-database` best-effort so desktop menus pick up changes immediately.

### Sequential App Launchers (`src/sequence.rs`)
The **Terminal & Sequences** tab allows composing ordered multi-step pipelines (`AppSequence`):
- Each `SequenceStep` targets a **Terminal CLI Program**, a **Managed App** (JS/Pip/AppImage), an installed **Desktop App**, or a **Web URL**, with optional **Wait for TCP Port** readiness polling (`wait_for_local_port`), fixed post-step **Delay (s)**, and **Skip if already running**.
- Clicking **Run Sequence** runs steps sequentially via `execute_sequence()` on a background thread with live progress badges.
- Clicking **Create OS Launcher** calls `create_or_update_sequence_launcher()` to generate a standalone `.desktop` + POSIX wrapper (Linux), `.cmd`/`.vbs`/`.lnk` (Windows), or `.app` bundle (macOS) that executes the full sequence—including `sam_port_open` readiness checks, PID tracking (`<pid_dir>/<slug>.pid`), delays, desktop launches, and browser URL opening—even when Simple App Manager itself is closed.

### Windows (`10` / `11`)
1. **Batch runner (`%LOCALAPPDATA%\simple-app-manager\wrappers\sam-<slug>.cmd`):** Prepends discovered Node/Bun/pnpm/Python paths and runs the target package, CLI command, or multi-step sequence.
2. **Silent VBS launcher (`%LOCALAPPDATA%\simple-app-manager\wrappers\sam-<slug>.vbs`):** Runs `WshShell.Run """<cmd>""", 0, False` so GUI/web tools launch cleanly with zero flashing console window (unless terminal mode is enabled).
3. **Start Menu shortcut (`%APPDATA%\Microsoft\Windows\Start Menu\Programs\<Name>.lnk`):** Created natively in Rust using `mslnk` pointing to `C:\Windows\System32\wscript.exe //B //Nologo "<vbs_path>"` (or directly to `.cmd` if terminal mode is enabled) with companion `.ico` icon.

### macOS (`~/Applications/<Name>.app`)
1. **Bundle layout (`~/Applications/<Name>.app/Contents/`):** Generates `Info.plist` (`CFBundleExecutable = sam-launcher`, `CFBundlePackageType = APPL`, unique bundle ID `it.rubensrainelli.simple-app-manager.<slug>`).
2. **Executable (`Contents/MacOS/sam-launcher`, mode `0755`):** Exports the enriched `PATH` (including nvm/fnm/volta/bun/pnpm/Homebrew), writes `<pid_dir>/<slug>.pid`, and `exec`s the command (or full sequence) silently—or opens `Terminal.app` via `osascript` when Terminal mode is selected.
3. **Bundle Icon (`Contents/Resources/AppIcon.icns`):** Converts raster icons cleanly via macOS `sips` + `iconutil` so the app shows up cleanly in Finder, Spotlight, and Launchpad.

---

## 3. Optional Updates & AppImage Self-Update (`src/updater.rs`)

Updates are **strictly opt-in**:
- **Managed AppImages:** An optional `update_url` field accepts either a direct `.AppImage` URL or a GitHub repository/releases URL (`https://github.com/<owner>/<repo>`). GitHub URLs query `/releases/latest`, select the matching architecture asset (`x86_64` or `aarch64`), download to `.AppImage.part` using canonical `<name>.AppImage` naming in `~/Applications`, set `+x`, and atomically swap over the existing binary with `.bak` rollback protection.
- **Simple App Manager Self-Update (Startup-Only Check):** `check_self_update()` queries `https://api.github.com/repos/RubensRainelli/simple-app-manager/releases/latest` **exclusively once at application startup** when `check_self_updates_on_startup` is enabled (no periodic timers or manual re-check button) and compares SemVer versions (`is_newer_version`). When running from a Linux `.AppImage` (`$APPIMAGE`), the top notification banner and **Settings** card offer one-click **Update Now** (`apply_self_appimage_update`, atomic swap at `$APPIMAGE`) followed by **Restart Now** (`restart_self_appimage`, stripping `APPIMAGE`/`APPDIR`/`OWD`/`ARGV0` mount variables before spawning the new AppImage). Non-AppImage builds show a **View Release** link instead.
- **JS Runners:** Users select `Default`, `Pinned(version)`, or `@latest` per app; clicking **Update** runs a non-persistent check/refresh without touching user-managed global installs unless requested.
- **Python Apps (`refresh_pip_app`):** Clicking **Update** upgrades the managed package cleanly through its detected installer (`pip`, `pipx`, or `uv`).
