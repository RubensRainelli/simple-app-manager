# Simple App Manager

[![CI Build & Tests](https://github.com/RubensRainelli/simple-app-manager/actions/workflows/ci.yml/badge.svg)](https://github.com/RubensRainelli/simple-app-manager/actions/workflows/ci.yml)
[![Docs & Pages](https://github.com/RubensRainelli/simple-app-manager/actions/workflows/docs.yml/badge.svg)](https://github.com/RubensRainelli/simple-app-manager/actions/workflows/docs.yml)
[![License: PEFL v1.0](https://raw.githubusercontent.com/RubensRainelli/pefl-license-spec/main/badges/pefl-badge-red.svg)](LICENSE)

> 🌐 **Language / Lingua:** [English](#english) · [Italiano](#italiano)

---

<a id="english"></a>

## 🇬🇧 English

**Simple App Manager** makes it easy to use modern tools and applications that usually require typing commands in a terminal—such as tools launched with `npx`, `bunx`, `pnpx`, or standalone `AppImage` files on Linux—turning them into normal desktop apps you can open, monitor, update (only if you want), and close with a single click.

Built **100% in Rust** (no Electron, no Tauri, no WebView bloat), with an interface and system tray icon that automatically adapt to **English** or **Italian** (and let you switch language anytime).

### ✨ What Can You Do Without Opening a Terminal?

- **Find your apps automatically (even if already running):** Simple App Manager checks your common `AppImage` folders on Linux (`~/Applications`, `~/Downloads`, `~/Scaricati`, `~/.local/bin`, `~/AppImages`), live running `.AppImage` and `npx`/`npm`/`bunx`/`pnpx` processes started before opening Simple App Manager, JS tool caches (`npx`, global npm/pnpm/bun packages), and pre-existing Linux `.desktop` launchers (`~/.local/share/applications/` + `~/.local/bin/` wrappers, automatically adopting existing names, icons, and flags), even when Node.js is installed through `nvm`, `fnm`, `volta`, `bun`, `pnpm`, or **Homebrew** on macOS.
- **Verify & run terminal programs + sequential launchers (`Terminal & Sequences` tab):** In a clean dedicated tab (so **My Apps** stays uncluttered), verify whether CLI commands or daemons exist on your system (e.g. `lemond` from Lemonade), save an optional preferred port and **Target URL or path** (e.g. `http://localhost:13305/lemonade`)—with an on-demand **Detect Port / URL** helper that safely checks your CLI arguments, open ports, and `--help` text—launch, stop, or **Edit** tools cleanly, and chain ordered **Sequential Launchers** via an interactive Picker—start a backend CLI daemon first, wait automatically for its local TCP port or a delay, and then open the matching web URL or desktop app, even from an OS menu shortcut!
- **Add apps to your system menu with a custom icon (and keep Downloads tidy):** Choose any `.png`, `.svg`, `.ico`, `.jpg`, or `.webp` icon when adding an app or by clicking the app's icon tile / **Edit Launcher**. If you create a launcher for an AppImage stored in `Downloads`, Simple App Manager asks whether to move it cleanly into `~/Applications` first:
  - **Linux (X11 & Wayland):** desktop launcher + icon + executable wrapper.
  - **Windows:** Start Menu `.lnk` shortcut running silently without a flashing black console box.
  - **macOS (Apple Silicon & Intel):** native `.app` bundle inside `~/Applications/` so your JS tools appear right in Spotlight and Launchpad.
- **One-click launch & Open in Browser (including custom subpaths):** When an app starts a local web interface (like `http://localhost:3000` or `http://localhost:13305/lemonade`), Simple App Manager detects the local port automatically (and respects any port overrides passed in CLI flags like `--port` while keeping your subpath) to offer an **Open in Browser** button or open it for you automatically.
- **Quick App List & System Tray / Menu Bar (with minimal CPU/RAM at idle):** **Left-click** the tray icon near your clock to toggle the structured **Quick App List** (with search, **All / Running / Sequences** filter tabs, clean app badges, and **Launch / Open / Stop** actions in one click). **Right-click** for the full menu (**Show/Hide Full Window**, **Quick App List**, **Rescan Apps**, **Running Apps** per-app controls, and **Quit**). If your desktop lacks a tray host, Simple App Manager runs cleanly in fallback mode, and idle polling avoids wasted redraws and releases cached data when hidden.
- **Optional updates & AppImage self-update:**
  - For **Simple App Manager itself (Linux AppImage)**, it checks **once at startup only** for new GitHub releases (if enabled in **Settings**), then offers one-click **Update Now** and **Restart Now** directly from the top banner or **Settings**.
  - For **managed AppImages**, you can download an app from a direct link or GitHub Release page, or save an optional update link (`update_url`) to update it with one click whenever *you* decide.
  - For **JS apps (`npx`, `bunx`, `pnpx`)**, choose whether to keep your cached/pinned version or always run `@latest`, plus an optional manual **Update** button. Nothing is ever updated behind your back.

### 📦 Installation

#### Option 1 — Download a Pre-built App (Recommended for most users)

1. Open the **[Releases page](https://github.com/RubensRainelli/simple-app-manager/releases)** on GitHub.
2. Download the package for your computer:
   - **Linux (x86_64 AppImage — single-file app):** `SimpleAppManager-x86_64.AppImage` (`chmod +x SimpleAppManager-x86_64.AppImage` and run!)
   - **Linux (x86_64 portable archive):** `simple-app-manager-linux-x86_64.tar.gz`
   - **Windows (x86_64):** `simple-app-manager-windows-x86_64.zip`
   - **macOS (Universal — Apple Silicon M1–M4 + Intel):** `SimpleAppManager-macos-universal.dmg` (or `simple-app-manager-macos-universal.tar.gz`)
3. For `.tar.gz` / `.zip`, extract the folder anywhere (make sure to keep `LICENSE`, `LICENSE.it`, `NOTICE.md`, and `NOTICE_IT.md` alongside the app as required by PEFL); on macOS `.dmg`, drag **Simple App Manager.app** into **Applications**.
4. Open **Simple App Manager**.

#### Option 2 — Build from Source (for developers)

```bash
git clone https://github.com/RubensRainelli/simple-app-manager.git
cd simple-app-manager
cargo run --release
```

### 🧭 Everyday Guide

1. **First Launch (PEFL License Screen):** Simple App Manager displays the **Personal and Educational Free License (PEFL v1.0)** at startup. Check the box to accept (you can optionally remember your acceptance locally for up to 7 days) and click **Accept & Continue**.
2. **Browse & Filter:** Use the search bar or filter tabs (**All**, **With Launcher**, **Without Launcher**, **Running**). Any manual `.desktop` launchers you already created on Linux are linked automatically.
3. **Add a JS Tool:** Click **+ Add JS App**, pick `npx` / `bunx` / `pnpx`, enter the package name (for example `@modelcontextprotocol/inspector`), optionally choose a custom icon, and click **Add App**.
4. **Add or Download an AppImage (Linux):** Click **+ Add AppImage**, choose either a local `.AppImage` file or paste a direct download link / GitHub repository URL (with optional custom icon).
5. **Terminal Tools & Sequential Launchers:** Open **Terminal & Sequences** to verify/register CLI commands (e.g. `lemond`), set a custom target URL/subpath (or use **Detect Port / URL**), click **Edit** on any saved tool or sequence to update it later, or compose **Sequential Launchers** with the step Picker (daemon → port readiness / delay → web URL or desktop app) and optionally create an OS menu shortcut.
6. **Customize Icons & Launchers:** Click **Create Launcher** / **Edit Launcher** (or click directly on any app card's icon) to pick a friendly name, custom `.png`/`.svg`/`.ico`/`.jpg`/`.webp` icon with live preview, optional working folder, preferred port / **Target URL or path**, and optional update link.
7. **Launch, Open Web UI, or Stop:** Click **Launch**. If it is a web tool, an **Open in Browser** button appears automatically. Use **Stop** (gentle close) or **Force Kill** (immediate close) when you are done.

### ❓ FAQ & Troubleshooting

- **macOS says "Simple App Manager can't be opened because Apple cannot check it for malicious software":** Personal/unnotarized builds can be opened safely by **Right-Click (or Control-Click) → Open** in Finder (or **System Settings → Privacy & Security → Open Anyway**, or `xattr -cr "/Applications/Simple App Manager.app"`).
- **My app does not appear in the tray icon near the clock (Linux Wayland/Hyprland/Noctalia/GNOME):** Make sure a StatusNotifierItem host (e.g. `waybar` tray module, Noctalia tray, or GNOME AppIndicator extension) is active. If none is present, Simple App Manager detects this safely and closes normally when you close the window.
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

### Author's Contact Details:
- **Author:** Rubens Rainelli
- **Email:** rubens@rainelli.it
- **GitHub:** [RubensRainelli](https://github.com/RubensRainelli/)
- **Phone:** (+39) 342 811 5882

---

<a id="italiano"></a>

## 🇮🇹 Italiano

**Simple App Manager** rende semplice l'uso di strumenti e applicazioni moderni che di solito richiedono di scrivere comandi nel terminale — come programmi avviati con `npx`, `bunx`, `pnpx` oppure file `AppImage` su Linux — trasformandoli in normali app desktop che puoi aprire, controllare, aggiornare (solo se lo desideri) e chiudere con un solo clic.

Scritto **100% in Rust** (senza Electron, Tauri o WebView pesanti), con interfaccia e icona nella barra di sistema che si adattano automaticamente in **Italiano** o **Inglese** (con cambio immediato in qualsiasi momento).

### ✨ Cosa Puoi Fare Senza Aprire il Terminale?

- **Rilevamento automatico delle tue app (anche se già avviate):** Simple App Manager controlla le cartelle classiche degli `AppImage` su Linux (`~/Applications`, `~/Downloads`, `~/Scaricati`, `~/.local/bin`, `~/AppImages`), eventuali `.AppImage` e processi `npx`/`npm`/`bunx`/`pnpx` già in esecuzione prima dell'apertura dell'app, le cache/pacchetti JS (`npx`, pacchetti globali npm/pnpm/bun) e i launcher `.desktop` già creati su Linux (`~/.local/share/applications/` + wrapper in `~/.local/bin/`, adottando automaticamente nomi, icone e argomenti), trovando anche gli ambienti installati tramite `nvm`, `fnm`, `volta`, `bun`, `pnpm` oppure **Homebrew** su macOS.
- **Verifica e avvio programmi da terminale + launcher sequenziali (tab `Terminale & Sequenze`):** In una scheda dedicata (per tenere pulita la lista **Le Mie App**), verifichi subito se un comando da terminale esiste sul sistema (ad esempio `lemond` di Lemonade), salvi opzionalmente una porta e un **URL o percorso di destinazione** (es. `http://localhost:13305/lemonade`) — anche tramite **Rileva Porta / URL** che ispeziona in sicurezza argomenti CLI, porte aperte e `--help` — avvii, fermi o modifichi (**Modifica**) gli strumenti salvati e crei **Launcher Sequenziali** con il Picker (demone → attesa porta TCP o ritardo → app web/desktop, anche dal menu di sistema)!
- **Aggiungi le app al menu di sistema con un'icona personalizzata (tenendo in ordine Download/Scaricati):** Scegli qualsiasi icona `.png`, `.svg`, `.ico`, `.jpg` o `.webp` già in fase di aggiunta oppure cliccando sull'icona dell'app / su **Modifica Launcher**. Se crei un launcher per un AppImage che si trova in `Downloads`/`Scaricati`, l'app ti chiede se spostarlo prima nella cartella dedicata `~/Applications`:
  - **Linux (X11 e Wayland):** launcher `.desktop` + icona + script wrapper.
  - **Windows:** collegamento `.lnk` nel Menu Start avviato in modo silenzioso senza finestre nere del prompt.
  - **macOS (Apple Silicon & Intel):** pacchetto nativo `.app` in `~/Applications/` così le app JS compaiono in Spotlight e Launchpad.
- **Avvio con un clic e apertura nel browser (anche con sottocartelle):** Se un'app apre un'interfaccia web locale (es. `http://localhost:3000` o `http://localhost:13305/lemonade`), Simple App Manager rileva la porta locale automaticamente (rispettando eventuali override da argomenti CLI come `--port` mantenendo la sottocartella) e mostra **Apri nel browser** oppure apre la pagina subito al posto tuo.
- **Lista App Rapida & System Tray / Barra dei Menu (consumi minimi CPU/RAM a riposo):** Fai **clic sinistro** sull'icona vicino all'orologio per aprire o nascondere la **Lista App Rapida** strutturata (con ricerca, filtri **Tutte / In esecuzione / Sequenze**, badge ordinati e pulsanti **Avvia / Apri / Arresta** in un clic). Con il **clic destro** accedi al menu rapido (**Mostra/Nascondi Finestra**, **Lista App Rapida**, **Aggiorna Lista App**, sottomenu **App in Esecuzione** e **Esci**). A riposo l'app evita ridisegni inutili e libera la cache quando nascosta.
- **Aggiornamenti opzionali e auto-aggiornamento dell'AppImage:**
  - Per **Simple App Manager stesso (AppImage Linux)**, il controllo di nuove release su GitHub avviene **solo una volta all'avvio** (se abilitato in **Impostazioni**), offrendo poi **Aggiorna ora** e **Riavvia ora** con un clic dal banner in alto o da **Impostazioni**.
  - Per gli **AppImage gestiti**, puoi scaricare un'app da un link diretto o da una pagina GitHub Release e salvare un link opzionale (`update_url`) per aggiornarla con un clic solo quando lo decidi tu.
  - Per le **app JS (`npx`, `bunx`, `pnpx`)**, puoi scegliere tra versione locale/fissata oppure `@latest`, usando il pulsante manuale **Aggiorna** solo quando vuoi.

### 📦 Installazione

#### Opzione 1 — Scarica l'App Pronta (Consigliato)

1. Vai alla pagina **[Releases](https://github.com/RubensRainelli/simple-app-manager/releases)** su GitHub.
2. Scarica il pacchetto adatto al tuo computer:
   - **Linux (x86_64 AppImage — file singolo):** `SimpleAppManager-x86_64.AppImage` (`chmod +x SimpleAppManager-x86_64.AppImage` e avvia!)
   - **Linux (x86_64 archivio portatile):** `simple-app-manager-linux-x86_64.tar.gz`
   - **Windows (x86_64):** `simple-app-manager-windows-x86_64.zip`
   - **macOS (Universal — Apple Silicon M1–M4 + Intel):** `SimpleAppManager-macos-universal.dmg` (oppure `simple-app-manager-macos-universal.tar.gz`)
3. Per `.tar.gz` / `.zip`, estrai la cartella dove preferisci (ricorda di mantenere insieme all'eseguibile i file `LICENSE`, `LICENSE.it`, `NOTICE.md` e `NOTICE_IT.md` come previsto dalla licenza PEFL); su macOS `.dmg`, trascina **Simple App Manager.app** in **Applicazioni**.
4. Avvia **Simple App Manager**.

#### Opzione 2 — Compila dal Codice Sorgente (per sviluppatori)

```bash
git clone https://github.com/RubensRainelli/simple-app-manager.git
cd simple-app-manager
cargo run --release
```

### 🧭 Guida Rapida Quotidiana

1. **Primo Avvio (Finestra Licenza PEFL):** All'avvio Simple App Manager mostra la licenza **Personal and Educational Free License (PEFL v1.0)**. Spunta la casella per accettare (puoi anche scegliere di ricordare l'accettazione in locale per un massimo di 7 giorni) e premi **Accetta e Continua**.
2. **Cerca e Filtra:** Usa la barra di ricerca o i filtri (**Tutti**, **Con Launcher**, **Senza Launcher**, **In Esecuzione**). I launcher `.desktop` manuali già presenti su Linux vengono collegati automaticamente.
3. **Aggiungi un'App JS:** Apri **+ Aggiungi App JS**, scegli `npx` / `bunx` / `pnpx`, scrivi il nome del pacchetto (ad esempio `@modelcontextprotocol/inspector`), seleziona se vuoi un'icona personalizzata e clicca **Aggiungi App**.
4. **Aggiungi o Scarica un AppImage (Linux):** Apri **+ Aggiungi AppImage** per registrare un file `.AppImage` già presente sul PC oppure scaricarlo da un link diretto / repository GitHub (anche con icona personalizzata).
5. **Strumenti Terminale e Sequenze:** Apri la scheda **Terminale & Sequenze** per verificare e salvare comandi CLI (es. `lemond`), impostare un URL/sottocartella personalizzato (o usare **Rileva Porta / URL**), cliccare **Modifica** su qualsiasi strumento o sequenza per aggiornarli, oppure creare **Launcher Sequenziali** con il Picker (demone → attesa porta o ritardo → interfaccia web o app desktop) e generare il relativo collegamento nel menu di sistema.
6. **Personalizza Icone e Launcher:** Clicca **Crea Launcher** / **Modifica Launcher** su qualsiasi scheda (oppure clicca direttamente sull'icona della card) per scegliere nome, icona `.png`/`.svg`/`.ico`/`.jpg`/`.webp` con anteprima dal vivo, cartella di lavoro, porta / **URL o percorso di destinazione** e link di aggiornamento opzionale.
7. **Avvia, Apri nel Browser o Arresta:** Clicca **Avvia**. Se l'app espone un sito locale, apparirà **Apri nel browser**. Usa **Arresta** (chiusura pulita) o **Chiusura forzata** quando vuoi terminarla.

### ❓ Domande Frequenti e Risoluzione Problemi

- **macOS mostra "Impossibile aprire Simple App Manager perché Apple non può verificarne l'assenza di malware":** Per le build personali non notarizzate, fai **Clic destro (o Ctrl+clic) → Apri** nel Finder (oppure **Impostazioni di Sistema → Privacy e sicurezza → Apri comunque**, o `xattr -cr "/Applications/Simple App Manager.app"`).
- **Non vedo l'icona vicino all'orologio su Linux (Wayland/Noctalia/Hyprland/GNOME):** Verifica che sia attivo un servizio StatusNotifierItem (es. modulo tray di `waybar`, tray di Noctalia o estensione AppIndicator su GNOME). Se assente, Simple App Manager funziona comunque in sicurezza e si chiude normalmente alla chiusura della finestra.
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
