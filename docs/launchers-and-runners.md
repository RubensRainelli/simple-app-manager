# Launchers & JS Runners / Launcher e Runner JS

## 1. JS Runner & Version Manager Discovery (`src/scanner.rs`)

Desktop GUI sessions launched from a display manager or application launcher often inherit a minimal `PATH` that excludes user-installed Node.js/Bun/pnpm version managers. To ensure `npx`, `bunx`, and `pnpx` work reliably without opening an interactive shell, `collect_version_manager_bin_dirs()` inspects:

- Current `PATH`
- **nvm:** `$NVM_DIR/versions/node/*/bin`, `~/.nvm/versions/node/*/bin`, `/opt/nvm/current/bin`, `%NVM_HOME%`, `%APPDATA%\nvm`
- **fnm:** `$FNM_DIR/node-versions/*/installation/bin`, `~/.local/share/fnm`, `~/.fnm`
- **Volta:** `$VOLTA_HOME/bin`, `~/.volta/bin`, `%LOCALAPPDATA%\Volta\bin`
- **Bun:** `$BUN_INSTALL/bin`, `~/.bun/bin`, `/usr/local/bun/bin`
- **pnpm:** `$PNPM_HOME`, `~/.local/share/pnpm`, `~/Library/pnpm`, `%LOCALAPPDATA%\pnpm`
- **Homebrew (macOS):** `/opt/homebrew/bin` (Apple Silicon) and `/usr/local/bin` (Intel)

These directories are merged into an enriched `PATH` string (`build_enriched_path()`) that is embedded directly into generated launcher scripts and child process environments.

### `package.json` & Cache Scanning
- **`_npx` cache (`scan_npx_cache_dir`):** Inspects `$NPM_CONFIG_CACHE/_npx/*`, `~/.npm/_npx/*`, and platform cache directories, reading `dependencies` keys in each hash folder's `package.json` and resolving metadata/binaries from `node_modules/<pkg>/package.json`.
- **Global JS packages (`scan_global_js_dir`):** Scans global `node_modules` (including `@scope/package` directories) and keeps packages exposing a `"bin"` string or object.
- **Pre-existing Linux launchers (`discover_apps_from_linux_launchers`):** Scans `~/.local/share/applications/*.desktop` entries and referenced POSIX wrappers in `~/.local/bin/*`, adopting manually created `npx`/`bunx`/`pnpx` or `.AppImage` launchers alongside their custom icons, comments, working directories, and extra arguments without creating duplicates.
- **AppImage folders (`scan_appimage_folders`, default on Linux):** Walks `~/Applications`, `~/AppImages`, `~/.local/bin`, `~/Downloads` / `~/Scaricati` / XDG `download_dir`, and user-configured folders up to depth 2, matching `.AppImage`/`.appimage` files and normalizing display titles (`clean_appimage_display_name`).
- **Live running AppImages (`scan_running_appimages`, Linux):** Inspects `APPIMAGE` environment variables on active OS processes so even an `.AppImage` started from a custom folder before opening Simple App Manager is discovered and tracked automatically.

---

## 2. Cross-Platform System Launchers (`src/launcher.rs`)

### Linux (`X11` & `Wayland`)
When creating or editing a launcher (`create_or_update_launcher`), Simple App Manager preserves pre-existing adopted `.desktop` / wrapper file paths in-place when available (so manual launchers aren't duplicated as `sam-*`), or generates a new pair under slug `<slug>`:
- **Downloads relocation prompt (`move_appimage_to_dir`):** When creating a new launcher for an AppImage located inside Downloads (`~/Downloads`, `~/Scaricati`, or XDG `download_dir`), a confirmation dialog asks whether to move the `.AppImage` into `~/Applications` (atomic rename with cross-device `.part` copy fallback + `chmod +x`) before writing the launcher pointing to its new path.
1. **Icon preparation (`~/.local/share/icons/simple-app-manager/sam-<slug>.<ext>`):**
   - Copies a user-selected icon (`.png`, `.svg`, `.ico`, `.jpg`, `.webp`, skipping self-overwrite when editing in-place) if provided; otherwise
   - Safely runs `<appimage> --appimage-extract .DirIcon` inside a temporary directory with a 4-second timeout and resolves `.DirIcon` symlinks; otherwise
   - Generates a crisp 256×256 SVG monogram fallback icon.
2. **POSIX wrapper (`~/.local/bin/sam-<slug>`, mode `0755`, or adopted wrapper path):**
   - Exports the enriched `PATH` (so version managers always resolve even from GNOME/KDE/Noctalia/Rofi/Wofi).
   - Writes `echo $$ > "<pid_dir>/<slug>.pid"` immediately before `exec`.
   - Applies optional working directory (`cd`) and POSIX shell-quoted arguments, passing `"$@"` through to the AppImage or JS runner (`npx --yes`, `bunx`, or `pnpx`).
3. **Desktop entry (`~/.local/share/applications/sam-<slug>.desktop`, or adopted `.desktop` path):**
   - Standard Freedesktop v1.0 entry with `Exec`, `Icon`, `Terminal`, `Categories`, `StartupNotify=true`, and `X-SimpleAppManager-Id`.
   - Calls `update-desktop-database` best-effort so desktop menus pick up changes immediately.

### Windows (`10` / `11`)
1. **Batch runner (`%LOCALAPPDATA%\simple-app-manager\wrappers\sam-<slug>.cmd`):** Prepends discovered Node/Bun/pnpm paths and runs the target package or executable.
2. **Silent VBS launcher (`%LOCALAPPDATA%\simple-app-manager\wrappers\sam-<slug>.vbs`):** Runs `WshShell.Run """<cmd>""", 0, False` so GUI/web tools launch cleanly with zero flashing console window (unless the user explicitly selects terminal mode).
3. **Start Menu shortcut (`%APPDATA%\Microsoft\Windows\Start Menu\Programs\<Name>.lnk`):** Created natively in Rust using `mslnk` pointing to `C:\Windows\System32\wscript.exe //B //Nologo "<vbs_path>"` (or directly to `.cmd` if terminal mode is enabled).

### macOS (`~/Applications/<Name>.app`)
1. **Bundle layout (`~/Applications/<Name>.app/Contents/`):** Generates `Info.plist` (`CFBundleExecutable = sam-launcher`, `CFBundlePackageType = APPL`, unique bundle ID `it.rubensrainelli.simple-app-manager.<slug>`).
2. **Executable (`Contents/MacOS/sam-launcher`, mode `0755`):** Exports the enriched `PATH` (including nvm/fnm/volta/bun/pnpm/Homebrew), writes `<pid_dir>/<slug>.pid`, and `exec`s the command silently—or opens `Terminal.app` via `osascript` when Terminal mode is selected.
3. **Bundle Icon (`Contents/Resources/AppIcon.icns`):** Converts raster icons cleanly via macOS `sips` + `iconutil` so the app shows up cleanly in Finder, Spotlight, and Launchpad.

---

## 3. Optional Updates & AppImage Self-Update (`src/updater.rs`)

Updates are **strictly opt-in**:
- **Managed AppImages:** An optional `update_url` field accepts either a direct `.AppImage` URL or a GitHub repository/releases URL (`https://github.com/<owner>/<repo>`). GitHub URLs query `/releases/latest`, select the matching architecture asset (`x86_64` or `aarch64`), download to `.AppImage.part`, set `+x`, and atomically swap over the existing binary with `.bak` rollback protection.
- **Simple App Manager Self-Update:** `check_self_update()` queries `https://api.github.com/repos/RubensRainelli/simple-app-manager/releases/latest` (auto-checked at startup when `check_self_updates_on_startup` is enabled, or manually via **Settings → Simple App Manager Updates**) and compares SemVer versions (`is_newer_version`). When running from a Linux `.AppImage` (`$APPIMAGE`), the top notification banner and **Settings** card offer one-click **Update Now** (`apply_self_appimage_update`, atomic swap at `$APPIMAGE`) followed by **Restart Now** (`restart_self_appimage`, stripping `APPIMAGE`/`APPDIR`/`OWD`/`ARGV0` mount variables before spawning the new AppImage). Non-AppImage builds show a **View Release** link instead.
- **JS Runners:** Users select `Default`, `Pinned(version)`, or `@latest` per app; clicking **Update** runs a non-persistent check/refresh without touching user-managed global installs unless requested.
