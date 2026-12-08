# Process & Port Detection / Rilevamento Processi e Porte (`src/process_manager.rs`)

Simple App Manager monitors both applications launched from its own UI/shortcuts and matching JS/AppImage processes started elsewhere on the desktop.

---

## 1. Root PID Resolution & Process Subtree Tracking

When polling processes via `sysinfo::System::refresh_processes`:

1. **In-Memory Tracked PIDs:** Any process spawned via `ProcessManager::launch_app` is recorded in `tracked_pids[app.id]` and persisted to `<pid_dir>/<slug>.pid`.
2. **Wrapper Runtime PID Files:** Linux `.desktop` wrappers write `echo $$ > <pid_dir>/<slug>.pid` prior to `exec`, preserving PID tracking even when an app is started from the OS application menu.
3. **Heuristic Process Matching:** If neither an active tracked PID nor a valid PID file exists, `find_heuristic_root_pid` scans process command lines (`proc.cmd()`) and executable paths (`proc.exe()`) for the AppImage filename/path or JS runner + package/binary name, picking the oldest ancestor process.
4. **BFS Subtree Expansion (`collect_descendant_pids`):** Builds a `parent_pid -> children` map across all running OS processes and performs a breadth-first traversal starting from the root PID. This accurately aggregates RAM (`info.memory()`), CPU, and child worker sockets spawned by `npx` → `sh` → `node` or AppImage AppRun wrappers.

---

## 2. Local Listening TCP Port Detection

Many modern JS/AI/developer tools (such as Vite apps, MCP Inspector, Open WebUI, or local servers) expose a web UI on `localhost:<port>` without displaying an obvious URL in GUI mode.

### Linux (`/proc` Socket Inode Matching)
1. Reads `/proc/net/tcp` and `/proc/net/tcp6` via `parse_proc_net_tcp_listening()`.
2. Filters sockets strictly in state `0A` (`TCP_LISTEN`), mapping decimal socket `inode -> local_port` (parsed from hexadecimal `local_address`).
3. Iterates `/proc/<pid>/fd/*` symlinks for every PID in the app's subtree, extracting `socket:[<inode>]` via `parse_socket_inode()` and matching against listening inodes.

### Windows & macOS (`listeners` / IP Helper & Darwin `libproc`)
On both `target_os = "windows"` and `target_os = "macos"`, `detect_listening_ports_for_pids` queries active OS listeners via `listeners::get_all()`, matches TCP listeners belonging to any PID in the process tree, and collects their listening port numbers.

### Primary Web UI Port Selection (`select_primary_http_port`)
Given one or more listening TCP ports:
1. If the user configured a `custom_port` and it is listening, select it immediately.
2. Otherwise check well-known web UI ports in order: `3000, 5173, 8080, 8000, 4173, 4200, 8888, 7860, 11434, 8081, 3001, 5000, 9000, 4000, 80`.
3. Otherwise select the first unprivileged port (`>= 1024`), or fall back to the first listening port.

When **Auto-open browser** is enabled in Settings, launching an app schedules a 25-second watcher that opens `http://localhost:<port>` exactly once as soon as the listening socket appears.

---

## 3. Clean `Stop` vs `Force Kill`

- **Stop (`stop_app`):** Traverses the process subtree in reverse BFS order (descendant workers first, root process last) and sends `Signal::Term` (`SIGTERM` on Unix; `TerminateProcess` fallback via `sysinfo` on Windows).
- **Force Kill (`force_kill_app`):** Immediately sends `Signal::Kill` (`SIGKILL` / `TerminateProcess`) to all remaining PIDs in the subtree and deletes `<pid_dir>/<slug>.pid`.
