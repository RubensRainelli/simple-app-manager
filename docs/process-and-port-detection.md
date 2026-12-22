# Process & Port Detection / Rilevamento Processi e Porte (`src/process_manager.rs`)

Simple App Manager monitors both applications launched from its own UI/shortcuts and matching JS/AppImage processes started elsewhere on the desktop.

---

## 1. Root PID Resolution, Multi-Root Tracking & Accurate Memory Reporting

To minimize resident RAM and idle CPU usage, `ProcessManager` initializes an empty `sysinfo::System` lazily (compiled without Rayon `multithread`) and polls processes via `refresh_processes_specifics` using a minimal `ProcessRefreshKind` (omitting heavyweight `with_environ` caching for every OS PID):

1. **In-Memory Tracked PIDs & Child Reaper:** Any process spawned via `ProcessManager::launch_app` (after calling `apply_clean_env_to_command()` to strip `APPIMAGE`/`APPDIR`/`OWD`/`ARGV0`, optional `LIBRARY_ENV_KEYS`, and custom `KEY=VALUE` / `-VAR` entries) is placed in its own Unix process group (`process_group(0)`), recorded in `tracked_pids[app.id]`, persisted to `<pid_dir>/<slug>.pid`, and monitored by a dedicated `Child` reaper so exited processes never remain zombies.
2. **Wrapper Runtime PID Files:** Linux `.desktop` wrappers (including sequential launchers) write `echo $$ > <pid_dir>/<slug>.pid` prior to `exec`, preserving PID tracking even when an app is started from the OS application menu.
3. **Heuristic Multi-Root Process Matching (`find_heuristic_root_pids` / `process_matches_app`):** When an app or standalone launcher was already running before Simple App Manager opened (or spawns multiple independent AppImage roots), `process_matches_app` filters out Linux thread TIDs (`is_live_process` checks non-zombie state and `thread_kind`) and matches:
   - Adopted wrapper paths or basenames in `proc.cmd()` / `proc.exe()`.
   - For **AppImages**, `exe()`/`cmd()` paths plus Linux on-demand targeted `/proc/<pid>/environ` reads (`APPIMAGE=`) checked only on relevant candidates (e.g. `AppRun` / mount paths), tracking **all** matching topmost roots (`select_topmost_matched_pids`).
   - For **JS Runners**, normalized forward-slash `npm`/`npx`/`bunx`/`pnpm`/`node`/`deno` command lines (including `process.title` rewrites), targeted Linux `npm_package_name=` reads on Node/Bun candidates, or executable names (excluding Simple App Manager's own PID).
   - For **Python Apps (`AppKind::PipApp`)**, Python-shebang-aware matching against the entrypoint script name/path and interpreter invocation lines.
   - For **CLI Programs (`AppKind::CliCommand`)**, binary path/basename matching and command argument tokens, with an explicit **generic-interpreter guard** (`sh`, `bash`, `zsh`, `python`, `node`, `bun`, `uv`, etc.) requiring matching arguments or `working_dir` so unrelated shell/Python sessions are never misclassified.
4. **BFS Subtree Expansion & Accurate PSS/RSS RAM (`read_linux_process_pss_bytes`):** Builds a `parent_pid -> children` map across live OS processes (excluding Linux threads) and performs a breadth-first traversal starting from every root PID. On Linux, memory aggregation reads `Pss:` from `/proc/<pid>/smaps_rollup` (falling back to RSS when unreadable), preventing double-counting of shared libraries across Electron/Chromium/AppImage helpers, and formats totals dynamically in `MB`/`GB`.
5. **Single `Condvar` Poller & Heap Trimming:** A unified `Condvar` poller wakes immediately on launch/stop requests, skips expensive idle UI redraws using `snapshots_meaningfully_differ()`, releases `sysinfo` allocations when minimized/hidden, and invokes `trim_process_heap()` (`libc::malloc_trim(0)` on Linux GNU).

---

## 2. Local Listening TCP Port & Runtime URL/Token Detection

Many modern JS/Python/AI/developer tools (such as Vite apps, MCP Inspector, Jupyter, Open WebUI, or local servers) expose a web UI on `localhost:<port>`—sometimes with a one-time access token printed to stdout.

### Linux (`/proc` Socket Inode Matching)
1. Reads `/proc/net/tcp` and `/proc/net/tcp6` via `parse_proc_net_tcp_listening()`.
2. Filters sockets strictly in state `0A` (`TCP_LISTEN`), mapping decimal socket `inode -> local_port` (parsed from hexadecimal `local_address`).
3. Iterates `/proc/<pid>/fd/*` symlinks for every PID in the app's subtree, extracting `socket:[<inode>]` via `parse_socket_inode()` and matching against listening inodes.

### Windows & macOS (`listeners` / IP Helper & Darwin `libproc`)
On both `target_os = "windows"` and `target_os = "macos"`, `detect_listening_ports_for_pids` queries active OS listeners via `listeners::get_all()`, matches TCP listeners belonging to any PID in the process tree, and collects their listening port numbers.

### Runtime URL + Token Detection (`extract_local_url_from_line`)
- For **non-terminal apps launched directly by Simple App Manager**, stdout and stderr are drained asynchronously with a strict bound of **64 KiB / 60 seconds**.
- Lines are stripped of ANSI escape codes and scanned for local loopback URLs (`http://localhost:...`, `http://127.0.0.1:...`, `http://[::1]:...`), preserving query strings and access tokens.
- Captured URLs/tokens remain **strictly in memory only**—they are never persisted to `apps.json`, `config.toml`, or log files.
- **Limitation:** Apps started externally or inside a separate terminal emulator do not expose stdout to Simple App Manager, so random stdout tokens cannot be captured for them (only explicit `--token` flags visible in `/proc/<pid>/cmdline`).

### Primary Web UI Port Selection (`select_primary_http_port`)
Given one or more listening TCP ports:
1. If a runtime loopback URL/token was captured from stdout/stderr, prioritize it while honoring any configured subpath/port override.
2. Otherwise if the user configured a `custom_port` and it is listening, select it immediately.
3. Otherwise check well-known web UI ports in order: `3000, 5173, 8080, 8000, 4173, 4200, 8888, 7860, 11434, 8081, 3001, 5000, 9000, 4000, 80`.
4. Otherwise select the first unprivileged port (`>= 1024`), or fall back to the first listening port.

When **Auto-open browser** is enabled in Settings, launching an app schedules a 25-second watcher that opens the effective local URL exactly once as soon as it becomes available.

---

## 3. Reliable `Stop` vs `Force Kill` (`terminate_tree`)

- **Fresh Tree Recomputation:** Both `stop_app` and `force_kill_app` recompute the live process subtree immediately before signaling so newly spawned child helpers are never orphaned.
- **Unix Process Groups:** Apps launched by Simple App Manager spawn in their own process group (`process_group(0)`), allowing `terminate_tree()` to signal the entire group with `kill(-pgid, SIGTERM/SIGKILL)` in addition to reverse-BFS descendant traversal.
- **Stop (`stop_app`):** Sends `SIGTERM` (Unix) / `TerminateProcess` fallback (Windows) cleanly to workers first and root last.
- **Force Kill (`force_kill_app`):** Immediately sends `SIGKILL` / `TerminateProcess` to all remaining PIDs/groups in the subtree, clears in-memory runtime URLs, and deletes `<pid_dir>/<slug>.pid`.
