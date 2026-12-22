# Simple App Manager

[![CI Build & Tests](https://github.com/RubensRainelli/simple-app-manager/actions/workflows/ci.yml/badge.svg)](https://github.com/RubensRainelli/simple-app-manager/actions/workflows/ci.yml)
[![Docs & Pages](https://github.com/RubensRainelli/simple-app-manager/actions/workflows/docs.yml/badge.svg)](https://github.com/RubensRainelli/simple-app-manager/actions/workflows/docs.yml)
[![License: PEFL v1.0](https://raw.githubusercontent.com/RubensRainelli/pefl-license-spec/main/badges/pefl-badge-red.svg)](LICENSE)

> 🌐 **Language / Lingua:** [English](#english) · [Italiano](#italiano)

---

<a id="english"></a>

## 🇬🇧 English

**Simple App Manager** makes it easy to use modern tools and applications that usually require typing commands in a terminal—such as tools launched with `npx`, `bunx`, `pnpx`, Python `pip` / `pipx` / `uv` apps, or standalone `AppImage` files on Linux—turning them into normal desktop apps you can open, monitor, update (only if you want), and close with a single click.

Built **100% in Rust** (no Electron, no Tauri, no WebView bloat), with an interface and system tray icon that automatically adapt to **English** or **Italian** (and let you switch language anytime).

### ✨ What Can You Do Without Opening a Terminal?

- **Find your apps automatically (even if already running):** Simple App Manager checks your common `AppImage` folders on Linux (`~/Applications`, `~/Downloads`, `~/Scaricati`, `~/.local/bin`, `~/AppImages`), live running `.AppImage`, `npx`/`npm`/`bunx`/`pnpx`, and Python processes started before opening Simple App Manager, JS tool caches (`npx`, global npm/pnpm/bun packages), **`pip` / `pipx` / `uv` Python apps** (zero-subprocess metadata discovery via `entry_points.txt`, `METADATA`, `pipx_metadata.json`, `uv-receipt.toml`, plus optional extra bin folders in **Settings**), and pre-existing Linux `.desktop` launchers (`~/.local/share/applications/` + `~/.local/bin/` wrappers, automatically adopting existing names, icons, and flags), even when Node.js is installed through `nvm`, `fnm`, `volta`, `bun`, `pnpm`, or **Homebrew** on macOS.
- **Verify & run terminal programs + sequential launchers (`Terminal & Sequences` tab):** In a clean dedicated tab (so **My Apps** stays uncluttered), verify whether CLI commands or daemons exist on your system (e.g. `lemond` from Lemonade), save an optional preferred port and **Target URL or path** (e.g. `http://localhost:13305/lemonade`)—with an on-demand **Detect Port / URL** helper that safely checks your CLI arguments, open ports, and `--help` text—launch, stop, or **Edit** tools cleanly, and chain ordered **Sequential Launchers** via an interactive Picker—start a backend CLI daemon first, wait automatically for its local TCP port or a delay, and then open the matching web URL or desktop app, even from an OS menu shortcut!
- **Add apps to your system menu with local or web icons (and clean AppImage naming):** Choose any local `.png`, `.svg`, `.ico`, `.jpg`, or `.webp` icon **or paste a web image URL** when adding an app or editing its launcher—`.svg` icons are preserved natively for the SAM UI and Linux `.desktop` entries (even when PNG fallback is enabled) and automatically rasterized to `.ico` on Windows and `.icns` on macOS, while downloaded/existing raster icons are converted to lossless `.webp` (with an optional **Linux `.desktop` PNG fallback toggle** for older desktop menus). Managed AppImages downloaded, moved from `Downloads`, or saved inside `~/Applications` use clean canonical `<name>.AppImage` filenames (without silently renaming unrelated user files):
  - **Linux (X11 & Wayland):** desktop launcher + `.svg`/`.webp` icon (optional `.png` fallback for raster icons) + executable wrapper.
  - **Windows:** Start Menu `.lnk` shortcut running silently without a flashing black console box, plus companion `.ico` icon (rasterized automatically from `.svg` when needed).
  - **macOS (Apple Silicon & Intel):** native `.app` bundle inside `~/Applications/` with `.icns` icon (rasterized automatically from `.svg` when needed) so your JS and Python tools appear right in Spotlight and Launchpad.
- **Clean launch environment & inline help:** AppImage launches automatically sanitize inherited mount variables (`APPIMAGE`, `APPDIR`, `OWD`, `ARGV0`) and—via an optional toggle enabled by default for AppImages—strip conflicting host library/toolkit overrides (`LD_LIBRARY_PATH`, `LD_PRELOAD`, GTK/Qt/GIO variables), plus support custom `KEY=VALUE` / `-VAR` entries. Concise **inline mini-explanations** guide every option inside the Launcher Editor and CLI Editor.
- **One-click launch, live URL/token detection & reliable Stop / Force Kill:** When an app starts a local web interface (like `http://localhost:3000` or `http://localhost:13305/lemonade`), Simple App Manager detects the local port automatically (respecting CLI port overrides like `--port` while keeping your subpath) and offers **Open in Browser**. For non-terminal apps launched directly by Simple App Manager, it also watches the initial stdout/stderr stream (bounded to 64 KiB / 60 s, ANSI-stripped, kept **in memory only**—never written to disk or logged) to catch one-time local URLs containing access tokens. *(Honest limitation: apps started externally or inside a terminal emulator cannot have random stdout tokens captured—only explicit `--token` flags visible in `/proc/<pid>/cmdline`.)* **Stop** / **Force Kill** reliably terminate full process trees via Unix process groups and a child reaper (zero zombies), and per-app RAM readings use accurate Linux PSS (`smaps_rollup`, falling back to RSS, excluding thread TIDs) auto-scaled in `MB`/`GB`.
- **Top-bar Window Controls, UI Scaling & ultra-low-RAM Linux Tray Daemon:** Use the top-bar **Tray / Minimize** and **Quit** buttons anytime, and resize the interface with the **UI Scaling** slider (`80%–160%`, presets, or `Ctrl+` / `Ctrl-` / `Ctrl+0`, saved in `config.toml`). **Left-click** the tray icon near your clock to toggle the structured **Quick App List** (**All / Running / Sequences** filters, search, one-click **Launch / Open / Stop**). **Right-click** for the full menu (**Show/Hide Full Window**, **Quick App List**, **Rescan Apps**, **Running Apps**, and **Quit**). On Linux, Simple App Manager runs a tiny **headless tray daemon** that spawns the GUI only on demand (pass `--standalone` to force single-process mode), freeing GPU/UI RAM completely when closed to the tray; if no tray host is available, it falls back cleanly to single-process window mode. `v0.3.1` trims foreground memory further by capping glibc arenas/mmap thresholds, dropping `accesskit`/duplicate `zbus 4` and unused Emoji TTFs from the font atlas, skipping redundant `ProcessManager`/`PollerWake` allocations in Linux daemon-child GUI mode, clearing `sysinfo` + `malloc_trim(0)` whenever 0 managed apps are running, bounding the icon texture cache (`64`), and disabling framebuffer dithering and window persistence.
- **Optional updates & AppImage self-update:**
  - For **Simple App Manager itself (Linux AppImage)**, it checks **once at startup only** for new GitHub releases (if enabled in **Settings**), then offers one-click **Update Now** and **Restart Now** directly from the top banner or **Settings**.
  - For **managed AppImages**, you can download an app from a direct link or GitHub Release page, or save an optional update link (`update_url`) to update it with one click whenever *you* decide.
  - For **JS apps (`npx`, `bunx`, `pnpx`)** and **Python apps (`pip`, `pipx`, `uv`)**, use the manual **Update** button whenever you choose (`refresh_pip_app` for Python apps; pinned or `@latest` for JS apps). Nothing is ever updated behind your back.

### 📦 Installation

#### Option 1 — Download a Pre-built App (Recommended for most users)

1. Open the **[Releases page](https://github.com/RubensRainelli/simple-app-manager/releases)** on GitHub.
2. Download the package for your computer:
   - **Linux (x86_64 AppImage — single-file app):** `SimpleAppManager-x86_64.AppImage` (`chmod +x SimpleAppManager-x86_64.AppImage` and run!)
   - **Linux (x86_64 portable archive):** `simple-app-manager-linux-x86_64.tar.gz`
   - **Windows (x86_64 installer — recommended):** `SimpleAppManager-windows-x86_64-setup.exe` (or portable `simple-app-manager-windows-x86_64.zip`)
   - **macOS (Universal — Apple Silicon M1–M4 + Intel):** `SimpleAppManager-macos-universal.dmg` (or `simple-app-manager-macos-universal.tar.gz`)
3. For `.tar.gz` / `.zip`, extract the folder anywhere (make sure to keep `LICENSE`, `LICENSE.it`, `NOTICE.md`, and `NOTICE_IT.md` alongside the app as required by PEFL); on macOS `.dmg`, drag **Simple App Manager.app** into **Applications**.
4. *(Optional — verify authenticity)* Every release asset from `v0.3.1` onward ships with keyless **GitHub Artifact Attestations (OIDC / Sigstore)** plus `SHA256SUMS.txt`. Verify any downloaded file with: `gh attestation verify <file> --owner RubensRainelli`.
5. Open **Simple App Manager**.

#### Option 2 — Build from Source (for developers)

```bash
git clone https://github.com/RubensRainelli/simple-app-manager.git
cd simple-app-manager
cargo run --release
```

*(CLI options: `--quick-list`, `--standalone`, `--version` / `-V`, `--help` / `-h`.)*

### 🧭 Everyday Guide

1. **First Launch (PEFL License Screen):** Simple App Manager displays the **Personal and Educational Free License (PEFL v1.0)** at startup. Check the box to accept (you can optionally remember your acceptance locally for up to 7 days) and click **Accept & Continue**.
2. **Browse & Filter:** Use the search bar or filter tabs (**All**, **With Launcher**, **Without Launcher**, **Python / Pip**, **Running**). Any manual `.desktop` launchers you already created on Linux are linked automatically.
3. **Add a JS or Python App:** Click **+ Add JS / Pip**, pick either a JS runner (`npx` / `bunx` / `pnpx`) or a Python installer (`pip` / `pipx` / `uv`), enter the package name (for example `@modelcontextprotocol/inspector` or `yt-dlp`), optionally provide a local or web icon, and click **Add App** / **Add Python App**.
4. **Add or Download an AppImage (Linux):** Click **+ Add AppImage**, choose either a local `.AppImage` file or paste a direct download link / GitHub repository URL (with optional local or web icon). Downloaded or relocated managed AppImages in `~/Applications` use canonical `<name>.AppImage` filenames.
5. **Terminal Tools & Sequential Launchers:** Open **Terminal & Sequences** to verify/register CLI commands (e.g. `lemond`), set a custom target URL/subpath (or use **Detect Port / URL**), click **Edit** on any saved tool or sequence to update it later, or compose **Sequential Launchers** with the step Picker (daemon → port readiness / delay → web URL or desktop app) and optionally create an OS menu shortcut.
6. **Customize Icons, Environment & Launchers:** Click **Create Launcher** / **Edit Launcher** (or click directly on any app card's icon) to pick a friendly name, local or web icon (converted losslessly to `.webp` with optional Linux `.png` fallback), working folder, preferred port / **Target URL or path**, optional **Launch Environment** overrides (`clean_library_env`, `KEY=VALUE`, `-VAR`), and optional update link.
7. **Adjust Scaling, Window Controls & Launch/Stop:** Use **Settings → UI Scale** (`80%–160%`, presets, or `Ctrl+` / `Ctrl-` / `Ctrl+0`) and the top-bar **Tray** / **Min** / **Quit** buttons. Click **Launch** to run an app, **Open in Browser** when a local URL or token is detected, and **Stop** (gentle process-group close) or **Force Kill** (immediate close) when you are done.

### ❓ FAQ & Troubleshooting

- **macOS says "Simple App Manager can't be opened because Apple cannot check it for malicious software":** Personal/unnotarized builds can be opened safely by **Right-Click (or Control-Click) → Open** in Finder (or **System Settings → Privacy & Security → Open Anyway**, or `xattr -cr "/Applications/Simple App Manager.app"`).
- **My app does not appear in the tray icon near the clock (Linux Wayland/Hyprland/Noctalia/GNOME):** Make sure a StatusNotifierItem host (e.g. `waybar` tray module, Noctalia tray, or GNOME AppIndicator extension) is active. If none is present, Simple App Manager detects this safely and falls back to standalone window mode so closing the window never leaves a hidden unreachable process. You can also force single-process mode anytime with `simple-app-manager --standalone`.
- **Why wasn't a random token URL captured for an app?** Token URL capture only reads the first 64 KiB / 60 s of stdout/stderr from non-terminal apps launched by Simple App Manager itself (kept strictly in memory). Apps started externally or inside a terminal emulator cannot have random stdout tokens captured—only explicit `--token` flags visible in `/proc/<pid>/cmdline`.
- **`npx` says "Not found" even though I have Node.js:** Open **Settings** and click **Rescan**. Simple App Manager scans `PATH`, `nvm`, `fnm`, `volta`, `bun`, `pnpm`, and Homebrew (`/opt/homebrew/bin`, `/usr/local/bin`) automatically.
- **I clicked Launch for an AppImage on Linux and nothing happened:** Ensure FUSE (`libfuse2` / `libfuse2t64` / `fuse3`) is installed on your Linux distribution so AppImages can mount and run.
- **How do I change language between English and Italian?** Click **EN / IT** in the top-right bar, or open **Settings → Interface & Tray Language**. Both the window and the system tray / menu bar update immediately.

---

## 📄 License & Usage Terms (English)

This project is licensed under the **Personal and Educational Free License (PEF License / PEFL) Version 1.0**.

[![License: PEFL v1.0](https://raw.githubusercontent.com/RubensRainelli/pefl-license-spec/main/badges/pefl-badge-red.svg)](LICENSE)

### Terms at a Glance:
* **🟢 Personal & Educational Use:** 100% Free. Anyone is allowed to use, copy, modify, and redistribute the Software free of charge for personal, domestic, academic, and non-profit/third-sector usage.
* **🔴 Corporate, Business & Enterprise Use:** **STRICTLY PROHIBITED** without written authorization and payment of the corresponding usage fee agreed upon with the author. This includes use on corporate-owned machines, servers, or work environments, as well as places of worship and religious organizations.

Please read the full [`LICENSE`](LICENSE) and [`NOTICE.md`](NOTICE.md) files (and the official specification at [`pefl-license-spec`](https://github.com/RubensRainelli/pefl-license-spec)) for details.

**Privacy Policy:** Zero telemetry, no personal data collection, and optional/user-initiated network requests only. Read [`PRIVACY.md`](PRIVACY.md) (or the [live Privacy Policy page](https://rubensrainelli.github.io/simple-app-manager/privacy)).

### Author's Contact Details:
- **Author:** Rubens Rainelli
- **Email:** rubens@rainelli.it
- **GitHub:** [RubensRainelli](https://github.com/RubensRainelli/)
- **Phone:** (+39) 342 811 5882

---

<a id="italiano"></a>

## 🇮🇹 Italiano

**Simple App Manager** rende semplice l'uso di strumenti e applicazioni moderni che di solito richiedono di scrivere comandi nel terminale — come programmi avviati con `npx`, `bunx`, `pnpx`, app Python `pip` / `pipx` / `uv` oppure file `AppImage` su Linux — trasformandoli in normali app desktop che puoi aprire, controllare, aggiornare (solo se lo desideri) e chiudere con un solo clic.

Scritto **100% in Rust** (senza Electron, Tauri o WebView pesanti), con interfaccia e icona nella barra di sistema che si adattano automaticamente in **Italiano** o **Inglese** (con cambio immediato in qualsiasi momento).

### ✨ Cosa Puoi Fare Senza Aprire il Terminale?

- **Rilevamento automatico delle tue app (anche se già avviate):** Simple App Manager controlla le cartelle classiche degli `AppImage` su Linux (`~/Applications`, `~/Downloads`, `~/Scaricati`, `~/.local/bin`, `~/AppImages`), eventuali `.AppImage`, processi `npx`/`npm`/`bunx`/`pnpx` e script Python già in esecuzione prima dell'apertura dell'app, le cache/pacchetti JS (`npx`, pacchetti globali npm/pnpm/bun), le **app Python `pip` / `pipx` / `uv`** (scansione metadata senza sottoprocessi tramite `entry_points.txt`, `METADATA`, `pipx_metadata.json`, `uv-receipt.toml`, più cartelle bin aggiuntive opzionali in **Impostazioni**) e i launcher `.desktop` già creati su Linux (`~/.local/share/applications/` + wrapper in `~/.local/bin/`, adottando automaticamente nomi, icone e argomenti), trovando anche gli ambienti installati tramite `nvm`, `fnm`, `volta`, `bun`, `pnpm` oppure **Homebrew** su macOS.
- **Verifica e avvio programmi da terminale + launcher sequenziali (tab `Terminale & Sequenze`):** In una scheda dedicata (per tenere pulita la lista **Le Mie App**), verifichi subito se un comando da terminale esiste sul sistema (ad esempio `lemond` di Lemonade), salvi opzionalmente una porta e un **URL o percorso di destinazione** (es. `http://localhost:13305/lemonade`) — anche tramite **Rileva Porta / URL** che ispeziona in sicurezza argomenti CLI, porte aperte e `--help` — avvii, fermi o modifichi (**Modifica**) gli strumenti salvati e crei **Launcher Sequenziali** con il Picker (demone → attesa porta TCP o ritardo → app web/desktop, anche dal menu di sistema)!
- **Aggiungi le app al menu di sistema con icone locali o da web (e nomi AppImage puliti):** Scegli qualsiasi icona locale `.png`, `.svg`, `.ico`, `.jpg` o `.webp` **oppure incolla un URL web** già in fase di aggiunta o in **Modifica Launcher** — le icone `.svg` vengono preservate nativamente nella UI di SAM e nei file `.desktop` Linux (anche con il fallback PNG attivo) e rasterizzate automaticamente in `.ico` su Windows e `.icns` su macOS, mentre le icone raster scaricate/esistenti vengono convertite in `.webp` lossless (con opzione **copia PNG di compatibilità** per menu Linux più datati). Gli AppImage gestiti scaricati, spostati da `Downloads`/`Scaricati` o salvati in `~/Applications` adottano nomi canonici `<nome>.AppImage` (senza rinominare silenziosamente file esterni dell'utente):
  - **Linux (X11 e Wayland):** launcher `.desktop` + icona `.svg`/`.webp` (copia `.png` opzionale per icone raster) + script wrapper.
  - **Windows:** collegamento `.lnk` nel Menu Start avviato in modo silenzioso senza finestre nere del prompt, con icona `.ico` (rasterizzata automaticamente da `.svg` se necessario).
  - **macOS (Apple Silicon & Intel):** pacchetto nativo `.app` in `~/Applications/` con icona `.icns` (rasterizzata automaticamente da `.svg` se necessario) così le app JS e Python compaiono in Spotlight e Launchpad.
- **Ambiente di avvio pulito e mini-spiegazioni integrate:** L'avvio degli AppImage ripulisce automaticamente le variabili di mount ereditate (`APPIMAGE`, `APPDIR`, `OWD`, `ARGV0`) e — tramite l'opzione attiva di default per gli AppImage — rimuove eventuali override conflittuali di librerie/toolkit (`LD_LIBRARY_PATH`, `LD_PRELOAD`, variabili GTK/Qt/GIO), supportando anche voci personalizzate `CHIAVE=VALORE` / `-VAR`. Brevi **spiegazioni contestuali** accompagnano ogni campo negli editor Launcher e CLI.
- **Avvio con un clic, rilevamento URL/token in memoria e Arresto/Chiusura forzata affidabili:** Se un'app apre un'interfaccia web locale (es. `http://localhost:3000` o `http://localhost:13305/lemonade`), Simple App Manager rileva la porta automaticamente (rispettando override da argomenti CLI come `--port` mantenendo la sottocartella) e mostra **Apri nel browser**. Per le app non da terminale avviate direttamente da Simple App Manager, legge anche i primi 64 KiB / 60 s di stdout/stderr (senza codici ANSI e **solo in memoria**, mai salvati su disco né nei log) per catturare URL locali con token dinamici. *(Nota trasparente: le app avviate esternamente o dentro un emulatore di terminale non permettono la cattura di token casuali da stdout — solo flag `--token` espliciti visibili in `/proc/<pid>/cmdline`.)* **Arresta** / **Chiusura forzata** chiudono l'intero albero di processi tramite process group Unix e reaper dedicato (zero zombie), mentre la RAM per app usa il PSS reale su Linux (`smaps_rollup`, fallback RSS, filtrando i TID dei thread) con scala automatica `MB`/`GB`.
- **Controlli finestra in alto, Scala UI e Daemon Tray Linux ultra-leggero:** Usa i pulsanti **Tray / Riduci** e **Esci** nella barra superiore e regola la dimensione dell'interfaccia in **Impostazioni → Scala UI** (`80%–160%`, preset o `Ctrl+` / `Ctrl-` / `Ctrl+0`, salvato in `config.toml`). Fai **clic sinistro** sull'icona vicino all'orologio per aprire/nascondere la **Lista App Rapida** (ricerca, filtri **Tutte / In esecuzione / Sequenze**, azioni **Avvia / Apri / Arresta**). Con il **clic destro** accedi al menu completo (**Mostra/Nascondi Finestra**, **Lista App Rapida**, **Aggiorna Lista App**, **App in Esecuzione** e **Esci**). Su Linux è attivo un piccolo **daemon tray headless** che avvia la GUI solo su richiesta (usa `--standalone` per forzare la modalità a processo singolo), liberando completamente la memoria grafica quando chiusa nella tray; in assenza di host tray passa automaticamente alla modalità finestra singola. `v0.3.1` riduce ulteriormente la RAM in primo piano limitando arene/soglie mmap di glibc (`mallopt`), rimuovendo `accesskit`/`zbus 4` duplicato e i font Emoji TTF inutilizzati dall'atlas `egui`, evitando di allocare `ProcessManager`/`PollerWake` nella GUI figlia del daemon Linux, svuotando `sysinfo` + `malloc_trim(0)` quando 0 app gestite sono in esecuzione, limitando la cache texture icone (`64`) e disattivando dithering e persistenza finestra.
- **Aggiornamenti opzionali e auto-aggiornamento dell'AppImage:**
  - Per **Simple App Manager stesso (AppImage Linux)**, il controllo di nuove release su GitHub avviene **solo una volta all'avvio** (se abilitato in **Impostazioni**), offrendo poi **Aggiorna ora** e **Riavvia ora** con un clic dal banner in alto o da **Impostazioni**.
  - Per gli **AppImage gestiti**, puoi scaricare un'app da un link diretto o da una pagina GitHub Release e salvare un link opzionale (`update_url`) per aggiornarla con un clic solo quando lo decidi tu.
  - Per le **app JS (`npx`, `bunx`, `pnpx`)** e **Python (`pip`, `pipx`, `uv`)**, usi il pulsante manuale **Aggiorna** solo quando vuoi (`refresh_pip_app` per Python; versione fissata o `@latest` per JS). Null'altro viene aggiornato di nascosto.

### 📦 Installazione

#### Opzione 1 — Scarica l'App Pronta (Consigliato)

1. Vai alla pagina **[Releases](https://github.com/RubensRainelli/simple-app-manager/releases)** su GitHub.
2. Scarica il pacchetto adatto al tuo computer:
   - **Linux (x86_64 AppImage — file singolo):** `SimpleAppManager-x86_64.AppImage` (`chmod +x SimpleAppManager-x86_64.AppImage` e avvia!)
   - **Linux (x86_64 archivio portatile):** `simple-app-manager-linux-x86_64.tar.gz`
   - **Windows (x86_64 installer — consigliato):** `SimpleAppManager-windows-x86_64-setup.exe` (oppure portatile `simple-app-manager-windows-x86_64.zip`)
   - **macOS (Universal — Apple Silicon M1–M4 + Intel):** `SimpleAppManager-macos-universal.dmg` (oppure `simple-app-manager-macos-universal.tar.gz`)
3. Per `.tar.gz` / `.zip`, estrai la cartella dove preferisci (ricorda di mantenere insieme all'eseguibile i file `LICENSE`, `LICENSE.it`, `NOTICE.md` e `NOTICE_IT.md` come previsto dalla licenza PEFL); su macOS `.dmg`, trascina **Simple App Manager.app** in **Applicazioni**.
4. *(Opzionale — verifica autenticità)* Dalla versione `v0.3.1` ogni artifact include attestazioni keyless **GitHub Artifact Attestations (OIDC / Sigstore)** oltre a `SHA256SUMS.txt`. Verifica qualsiasi file scaricato con: `gh attestation verify <file> --owner RubensRainelli`.
5. Avvia **Simple App Manager**.

#### Opzione 2 — Compila dal Codice Sorgente (per sviluppatori)

```bash
git clone https://github.com/RubensRainelli/simple-app-manager.git
cd simple-app-manager
cargo run --release
```

*(Opzioni CLI: `--quick-list`, `--standalone`, `--version` / `-V`, `--help` / `-h`.)*

### 🧭 Guida Rapida Quotidiana

1. **Primo Avvio (Finestra Licenza PEFL):** All'avvio Simple App Manager mostra la licenza **Personal and Educational Free License (PEFL v1.0)**. Spunta la casella per accettare (puoi anche scegliere di ricordare l'accettazione in locale per un massimo di 7 giorni) e premi **Accetta e Continua**.
2. **Cerca e Filtra:** Usa la barra di ricerca o i filtri (**Tutti**, **Con Launcher**, **Senza Launcher**, **Python / Pip**, **In Esecuzione**). I launcher `.desktop` manuali già presenti su Linux vengono collegati automaticamente.
3. **Aggiungi un'App JS o Python:** Apri **+ Aggiungi JS / Pip**, scegli un runner JS (`npx` / `bunx` / `pnpx`) oppure un installer Python (`pip` / `pipx` / `uv`), scrivi il nome del pacchetto (ad esempio `@modelcontextprotocol/inspector` o `yt-dlp`), imposta se vuoi un'icona locale o da URL web e clicca **Aggiungi App** / **Aggiungi App Python**.
4. **Aggiungi o Scarica un AppImage (Linux):** Apri **+ Aggiungi AppImage** per registrare un file `.AppImage` già presente sul PC oppure scaricarlo da un link diretto / repository GitHub (anche con icona locale o da web). Gli AppImage gestiti in `~/Applications` adottano il nome canonico `<nome>.AppImage`.
5. **Strumenti Terminale e Sequenze:** Apri la scheda **Terminale & Sequenze** per verificare e salvare comandi CLI (es. `lemond`), impostare un URL/sottocartella personalizzato (o usare **Rileva Porta / URL**), cliccare **Modifica** su qualsiasi strumento o sequenza per aggiornarli, oppure creare **Launcher Sequenziali** con il Picker (demone → attesa porta o ritardo → interfaccia web o app desktop) e generare il relativo collegamento nel menu di sistema.
6. **Personalizza Icone, Ambiente e Launcher:** Clicca **Crea Launcher** / **Modifica Launcher** su qualsiasi scheda (oppure clicca direttamente sull'icona della card) per scegliere nome, icona locale o da web (convertita in `.webp` lossless con copia `.png` opzionale su Linux), cartella di lavoro, porta / **URL o percorso di destinazione**, opzioni **Ambiente di Avvio** (`clean_library_env`, `CHIAVE=VALORE`, `-VAR`) e link di aggiornamento opzionale.
7. **Scala UI, Controlli Finestra e Avvio/Arresto:** Usa **Impostazioni → Scala UI** (`80%–160%`, preset o `Ctrl+` / `Ctrl-` / `Ctrl+0`) e i pulsanti **Tray** / **Riduci** / **Esci** in alto. Clicca **Avvia**, usa **Apri nel browser** quando appare l'URL locale (o il token rilevato), e **Arresta** (chiusura pulita per process group) o **Chiusura forzata** quando vuoi terminarla.

### ❓ Domande Frequenti e Risoluzione Problemi

- **macOS mostra "Impossibile aprire Simple App Manager perché Apple non può verificarne l'assenza di malware":** Per le build personali non notarizzate, fai **Clic destro (o Ctrl+clic) → Apri** nel Finder (oppure **Impostazioni di Sistema → Privacy e sicurezza → Apri comunque**, o `xattr -cr "/Applications/Simple App Manager.app"`).
- **Non vedo l'icona vicino all'orologio su Linux (Wayland/Noctalia/Hyprland/GNOME):** Verifica che sia attivo un servizio StatusNotifierItem (es. modulo tray di `waybar`, tray di Noctalia o estensione AppIndicator su GNOME). Se assente, Simple App Manager passa automaticamente alla modalità finestra singola così da non lasciare processi nascosti irraggiungibili. Puoi forzare la modalità a processo singolo con `simple-app-manager --standalone`.
- **Perché un URL con token casuale non è stato catturato?** La cattura token legge solo i primi 64 KiB / 60 s di stdout/stderr delle app non da terminale avviate direttamente da Simple App Manager (solo in memoria). Per app avviate esternamente o dentro un emulatore di terminale non è possibile catturare token casuali da stdout — solo flag `--token` espliciti visibili in `/proc/<pid>/cmdline`.
- **`npx` risulta "Non trovato" anche se ho installato Node.js:** Apri **Impostazioni** e premi **Aggiorna lista**. L'app cerca automaticamente in `PATH`, `nvm`, `fnm`, `volta`, `bun`, `pnpm` e Homebrew (`/opt/homebrew/bin`, `/usr/local/bin`).
- **Ho avviato un AppImage su Linux ma non parte:** Controlla che sulla tua distribuzione sia installato FUSE (`libfuse2`, `libfuse2t64` o `fuse3`), necessario per eseguire gli AppImage.
- **Come cambio lingua tra Italiano e Inglese?** Clicca **IT / EN** in alto a destra oppure vai su **Impostazioni → Lingua Interfaccia e Tray**. Sia la finestra sia la System Tray / Barra dei Menu cambiano lingua all'istante.

---

## 📄 Licenza e Termini d'Uso (Italiano)

Questo progetto è distribuito sotto la licenza **Personal and Educational Free License (PEF License / PEFL) Versione 1.0**.

[![Licenza: PEFL v1.0](https://raw.githubusercontent.com/RubensRainelli/pefl-license-spec/main/badges/pefl-badge-red.svg)](LICENSE.it)

### Sintesi dei Termini:
* **🟢 Uso Privato e Didattico:** Libero e gratuito al 100%. È consentito a chiunque usare, copiare, modificare e ridistribuire il Software gratis per scopi personali, domestici, didattici, accademici e per enti del terzo settore / no-profit.
* **🔴 Uso Aziendale e Business:** **SEVERAMENTE VIETATO** senza autorizzazione scritta e pagamento della relativa fee concordata con l'autore. Questo include l'uso su macchine aziendali, server, ambienti di lavoro, nonché da parte di enti di culto e organizzazioni religiose.

Si prega di leggere i file completi [`LICENSE`](LICENSE), [`LICENSE.it`](LICENSE.it), [`NOTICE.md`](NOTICE.md) e [`NOTICE_IT.md`](NOTICE_IT.md) (e la specifica ufficiale su [`pefl-license-spec`](https://github.com/RubensRainelli/pefl-license-spec)) per tutti i dettagli.

**Informativa sulla Privacy:** Zero telemetria, nessuna raccolta di dati personali e richieste di rete solo opzionali/su richiesta dell'utente. Leggi [`PRIVACY.md`](PRIVACY.md) (oppure la [pagina live dell'Informativa sulla Privacy](https://rubensrainelli.github.io/simple-app-manager/privacy)).

### Contatti dell'Autore:
- **Autore:** Rubens Rainelli
- **Email:** rubens@rainelli.it
- **GitHub:** [RubensRainelli](https://github.com/RubensRainelli/)
- **Telefono:** (+39) 342 811 5882

---

## 📚 Technical Documentation / Documentazione Tecnica

- [Documentation Index / Indice Documentazione](docs/index.md)
- [Architecture (`docs/architecture.md`)](docs/architecture.md)
- [Launchers & JS Runners (`docs/launchers-and-runners.md`)](docs/launchers-and-runners.md)
- [Process & Port Detection (`docs/process-and-port-detection.md`)](docs/process-and-port-detection.md)
- [Localization & UI (`docs/i18n-and-ui.md`)](docs/i18n-and-ui.md)
- [Contributing & CI/CD (`docs/contributing-and-ci.md`)](docs/contributing-and-ci.md)
